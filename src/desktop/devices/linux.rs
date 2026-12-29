//! Drives as lsblk sees them, mounted by udisks.
use super::*;

fn visit(d: &Value, parent: &Value, result: &mut Vec<Value>) {
    for child in d["children"].as_array().into_iter().flatten() {
        visit(child, d, result);
    }
    let fs = string(&d["fstype"]);
    if d["type"] == "loop"
        || matches!(
            fs,
            "" | "swap" | "crypto_LUKS" | "LVM2_member" | "linux_raid_member"
        )
    {
        return;
    }
    let mounts = strings(&d["mountpoints"]);
    if mounts
        .iter()
        .any(|&p| matches!(p, "/boot" | "/boot/efi" | "[SWAP]") || p.starts_with("/snap"))
    {
        return;
    }
    // lsblk emits one mountpoint per Btrfs subvolume in reverse mount order.
    let mnt = if mounts.contains(&"/") {
        "/"
    } else {
        mounts.first().copied().unwrap_or_default()
    };
    let removable = [d, parent]
        .iter()
        .any(|item| item["rm"] == true || item["hotplug"] == true);
    let bytes = d["size"].as_u64().unwrap_or_default();
    let title = string(&d["label"]);
    let device_name = string(&d["name"]);
    let path = d["path"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("/dev/{device_name}"));
    let (free, used) = usage(mnt).map_or((-1, -1.), |(_, free, used)| (free as i64, used));
    result.push(json!({
        "nome":if !title.is_empty(){title.to_owned()}else{format!("{} {fs}",items::size(bytes))},
        "caminho":mnt,"dispositivo":path,"montado":!mnt.is_empty(),"removivel":removable,"sistema":fs,
        "tamanho":bytes,"livre":free,"uso":used,"raiz":mnt=="/","codigo":format!("DEV_{}",device_name.to_uppercase()),
        "icone":if removable {"drive-removable-media-usb"} else if mnt=="/" {"drive-harddisk-root"}else{"drive-harddisk"},
        "modelo":parent["model"].as_str().or_else(||d["model"].as_str()).unwrap_or_default()
    }));
}

pub fn probe() -> Vec<Value> {
    let Ok(output) = bounded_command("lsblk")
        .args([
            "-J",
            "-b",
            "-o",
            "NAME,PATH,LABEL,SIZE,FSTYPE,MOUNTPOINTS,RM,HOTPLUG,TYPE,MODEL",
        ])
        .output()
    else {
        return vec![];
    };
    let Ok(tree) = serde_json::from_slice::<Value>(&output.stdout) else {
        return vec![];
    };
    let mut result = Vec::new();
    for entry in tree["blockdevices"].as_array().into_iter().flatten() {
        visit(entry, &Value::Null, &mut result);
    }
    result.sort_by_cached_key(|d| {
        (
            d["raiz"] != true,
            d["removivel"] == true,
            items::natural(string(&d["nome"])),
        )
    });
    result
}

/// Changes whenever drives come, go or are mounted.
pub fn signature() -> String {
    let mut signature = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let mut ids: Vec<_> = fs::read_dir("/dev/disk/by-uuid")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    ids.sort();
    for id in ids {
        signature.push_str(&id.to_string_lossy());
    }
    signature
}
pub fn act(method: &str, d: &Value) -> Result<String, String> {
    let path = string(&d["dispositivo"]);
    if !exists("udisksctl") {
        return Err(tr("erro.semUdisks").into());
    }
    let run = |verb: &str| {
        let mut cmd = std::process::Command::new("udisksctl");
        output(cmd.args([verb, "-b", path]))
    };
    if method == "ejetar" && d["montado"] == true {
        run("unmount")?;
    }
    run(match method {
        "montar" => "mount",
        "desmontar" => "unmount",
        _ => "power-off",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lsblk_ignores_non_filesystems_and_protects_root() {
        let disk = json!({"name":"example","model":"Test disk","type":"disk","rm":true,"children":[
            {"name":"a1","type":"part","fstype":"swap","mountpoints":["[SWAP]"]},
            {"name":"a2","type":"part","fstype":"vfat","mountpoints":["/boot/efi"]},
            {"name":"a3","type":"part","fstype":"btrfs","mountpoints":["/home","/"]},
            {"name":"a4","type":"part","fstype":"ext4","mountpoints":[null],"size":1024,"label":"Sample"},
            {"name":"a5","type":"loop","fstype":"ext4","mountpoints":[]}
        ]});
        let mut list = Vec::new();
        visit(&disk, &Value::Null, &mut list);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["raiz"], true);
        assert_eq!(list[0]["caminho"], "/");
        assert_eq!(list[1]["dispositivo"], "/dev/a4");
        assert_eq!(list[1]["nome"], "Sample");
        assert_eq!(list[1]["modelo"], "Test disk");
        assert_eq!(list[1]["removivel"], true);
        assert_eq!(list[1]["montado"], false);
        assert_eq!(list[1]["livre"], -1);
    }
}

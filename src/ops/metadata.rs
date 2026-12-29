use super::*;
use crate::items::{COMMENT, RATING, TAGS, decode_tags, encode_tags};
use walkdir::WalkDir;
use worker::Worker;

/// The groups a file may be given to.
#[cfg(unix)]
pub fn groups() -> Vec<String> {
    use nix::unistd::{Gid, Group};
    let ids = sys::unix::groups().into_iter();
    let mut names: Vec<_> = ids
        .filter_map(|gid| Group::from_gid(Gid::from_raw(gid)).ok().flatten())
        .map(|g| g.name)
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}
#[cfg(windows)]
pub fn groups() -> Vec<String> {
    vec![]
}
#[cfg(windows)]
pub(super) fn group(_args: &Value) -> (Value, bool) {
    (json!(tr("erro.grupo")), false)
}
/// The message, and whether it was for want of permission.
#[cfg(unix)]
pub(super) fn group(args: &Value) -> (Value, bool) {
    use nix::unistd::Group;
    let mine = sys::unix::groups();
    let Some(gid) = Group::from_name(strval(&args[1]))
        .ok()
        .flatten()
        .map(|g| g.gid.as_raw())
        .filter(|gid| crate::admin::elevated() || mine.contains(gid))
    else {
        return (json!(tr("erro.grupo")), false);
    };
    let errors: Vec<_> = paths(&args[0])
        .iter()
        .filter_map(|p| std::os::unix::fs::lchown(p, None, Some(gid)).err())
        .collect();
    let denied = |e: &io::Error| e.kind() == io::ErrorKind::PermissionDenied;
    if errors.is_empty() {
        (json!(""), false)
    } else {
        let text = tr("erro.algunsItens").replace("{n}", &errors.len().to_string());
        (json!(text), errors.iter().any(denied))
    }
}
pub(super) fn apply_mode(mut mode: u32, rule: &str, directory: bool) -> Option<u32> {
    let rule = rule.trim();
    if matches!(rule.len(), 3 | 4) && rule.bytes().all(|c| matches!(c, b'0'..=b'7')) {
        return u32::from_str_radix(rule, 8).ok();
    }
    mode &= 0o7777;
    for part in rule.split(',') {
        let (groups, rest) = part.split_at(part.find(['-', '+', '='])?);
        if !groups.chars().all(|c| "ugoa".contains(c)) {
            return None;
        }
        let (op, bits) = rest.split_at(1);
        let mut clear = 0;
        let mut add = 0;
        for (g, shift) in [('u', 6), ('g', 3), ('o', 0)] {
            if !groups.is_empty() && !groups.contains('a') && !groups.contains(g) {
                continue;
            }
            clear |= 7 << shift;
            for bit in bits.chars() {
                add |= match bit {
                    'r' => 4 << shift,
                    'w' => 2 << shift,
                    'x' => 1 << shift,
                    'X' if directory || mode & 0o111 != 0 => 1 << shift,
                    's' if g == 'u' => 0o4000,
                    's' if g == 'g' => 0o2000,
                    't' if g == 'o' => 0o1000,
                    'X' | 's' | 't' => 0,
                    _ => return None,
                };
            }
        }
        mode = match op {
            "+" => mode | add,
            "-" => mode & !add,
            _ => mode & !clear | add,
        };
    }
    Some(mode)
}
pub(super) fn set_mode(p: &Path, mode: u32, expected: &Stamp) -> io::Result<()> {
    sys::set_mode(p, mode, |id| id == expected.id).map(drop)
}
fn change_mode(p: &Path, rule: &str) -> io::Result<Option<Change>> {
    let m = p.symlink_metadata()?;
    if m.is_symlink() {
        return Ok(None);
    }
    let old = sys::mode(&m) & 0o7777;
    let mode = apply_mode(old, rule, m.is_dir()).ok_or_else(|| err("Invalid permissions"))?;
    if old == mode {
        return Ok(None);
    }
    let stamp = Stamp::new(p, &m);
    set_mode(p, mode, &stamp)?;
    Ok(Some(Change::Mode(p.into(), stamp, old)))
}
pub(super) fn modes(
    w: &mut Worker,
    paths: &[PathBuf],
    rule: &str,
    recursive: bool,
) -> io::Result<()> {
    let mut entries = vec![];
    for p in paths {
        if recursive {
            for e in WalkDir::new(p)
                .follow_root_links(false)
                .contents_first(true)
            {
                w.check()?;
                entries.push(e?.into_path());
            }
        } else {
            entries.push(p.clone())
        }
    }
    w.total(entries.len());
    for p in entries {
        w.check()?;
        w.current(&p);
        match change_mode(&p, rule) {
            Ok(Some(change)) => w.changes.push(change),
            Err(e) => w.failed(&p, e),
            _ => {}
        }
        w.advance(1, 0);
    }
    Ok(())
}
pub(super) fn attr(p: &Path, key: &str, bytes: Option<&[u8]>) -> io::Result<()> {
    sys::set_attr(p, key, bytes)
}
fn write_tag(
    p: &Path,
    method: &str,
    arg: &Value,
    key: &'static str,
    known: &mut Vec<String>,
) -> io::Result<Change> {
    let stamp = Stamp::of(p)?;
    let old = sys::attr(p, key)?;
    let value = match key {
        RATING => {
            let rating = arg.as_i64().unwrap_or(0).clamp(0, 10);
            if rating == 0 {
                vec![]
            } else {
                rating.to_string().into_bytes()
            }
        }
        COMMENT => strval(arg).as_bytes().to_vec(),
        _ => {
            let previous = decode_tags(old.as_deref().unwrap_or_default());
            let mut tags = vec![];
            let mut add = |s: &str| {
                let value = s.trim().replace(',', " ");
                if !value.is_empty() && !tags.contains(&value) {
                    tags.push(value)
                }
            };
            if method == "definirTags" {
                for tag in arg.as_array().into_iter().flatten() {
                    add(strval(tag))
                }
            } else {
                for tag in &previous {
                    if method != "removerTag" || tag != strval(arg) {
                        add(tag)
                    }
                }
                if method == "adicionarTag" {
                    add(strval(arg))
                }
            }
            for tag in &tags {
                if !known.contains(tag) {
                    known.push(tag.clone())
                }
            }
            encode_tags(&tags)
        }
    };
    attr(p, key, (!value.is_empty()).then_some(&value[..]))?;
    Ok(Change::Attr(p.into(), stamp, key, old))
}
impl Ops {
    pub(super) fn mode(&mut self, args: &Value) -> Value {
        let p = Path::new(strval(&args[0]));
        if !valid_path(p) {
            return json!(tr("erro.nomeInvalido"));
        }
        match change_mode(p, strval(&args[1])) {
            Ok(Some(change)) => {
                self.remember(Undo {
                    kind: "permissoes",
                    when: 0,
                    label: tr("op.permissoes").replace("{nome}", name(p)),
                    changes: vec![change],
                });
                self.events.push(json!(["refresh"]));
                json!("")
            }
            Ok(None) => json!(""),
            Err(e) => {
                if e.kind() == io::ErrorKind::PermissionDenied {
                    self.denied("alterarPermissoes", args)
                }
                json!(e.to_string())
            }
        }
    }
    pub(super) fn change_tags(&mut self, method: &str, args: &Value) -> Value {
        let (key, label) = match method {
            "definirAvaliacao" => (RATING, "op.avaliacao"),
            "definirComentario" => (COMMENT, "op.comentario"),
            _ => (TAGS, "op.tags"),
        };
        let mut changes = vec![];
        let mut errors = 0;
        let mut denied = false;
        let mut known = vec![];
        for p in paths(&args[0]) {
            match write_tag(&p, method, &args[1], key, &mut known) {
                Ok(change) => changes.push(change),
                Err(e) => {
                    errors += 1;
                    denied |= e.kind() == io::ErrorKind::PermissionDenied
                }
            }
        }
        if !changes.is_empty() {
            self.remember(Undo {
                kind: "tags",
                when: 0,
                label: tr(label).into(),
                changes,
            });
            if !known.is_empty() {
                self.events.push(json!(["tags", known]))
            }
            self.events.push(json!(["refresh"]));
        }
        if denied {
            self.denied(method, args)
        }
        if errors == 0 {
            json!("")
        } else if denied {
            json!(tr("erro.algunsItens").replace("{n}", &errors.to_string()))
        } else {
            json!(tr("erro.semXattr").replace("{n}", &errors.to_string()))
        }
    }
}

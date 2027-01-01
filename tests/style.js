// Walk through the views at each place from modern to futuristic, take a picture
// of each, and check that nothing but the look changes on the way. The places,
// the pictures and the folder for them come from style.py as `plan`.
const w = janela, a = arquivos
let checks = 0
function check(ok, what) { if (!ok) throw Error(what); checks++ }
function quit(error) {
    if (error) { console.error("STYLE_FAILED", error, error.stack); Qt.exit(1) }
    else { console.log("STYLE_OK", checks); Qt.quit() }
}
const base = a.aba.caminho, tab = a.aba
function pick(...names) {
    a.aba.selecionarIndices(names.map(n => a.aba.indiceDe(base + "/" + n)), false)
    a.aba.atual = a.aba.indiceDe(base + "/" + names[0])
}
function view(name) { return () => { a.aba.visao = name; pick("Projects") } }
function find(item, fits) {
    if (fits(item)) return item
    for (const child of item.children) { const found = find(child, fits); if (found) return found }
    return null
}
function dialog(open, shut, wait) { return { open: open, shut: shut, wait: wait } }
let written = []
const scenes = {
    stacks: view("pilhas"), list: view("lista"), grid: view("grade"), racks: view("racks"),
    settings: dialog(() => w.openSettings(), () => w.settingsDialog.fechar()),
    menu: dialog(() => { a.aba.visao = "lista"; pick("notes.md"); w.menuItem(a.aba.indiceDe(base + "/notes.md"), Qt.point(w.width * 0.4, 190)) }, () => w.contextMenu.fechar()),
    properties: dialog(() => { pick("notes.md"); w.propriedades() }, () => w.propertiesDialog.fechar()),
    commands: dialog(() => w.openCommands(), () => w.commandPalette.fechar()),
    icons: dialog(() => w.browserSettings.show(), () => w.browserSettings.fechar()),
    // It stays open, so name it last.
    preview: () => { pick("notes.md"); w.abrirPrevia() },
    split: dialog(() => { a.alternarDivisao(); a.aba.visao = "grade" }, () => a.alternarDivisao()),
    terminal: dialog(() => w.toggleTerminal(), () => w.toggleTerminal()),
    filters: dialog(() => { find(w.contentItem, c => c.objectName === "toggleSearch").clicado(); find(w.contentItem, c => c.objectName === "searchFilters").clicado() },
                    () => find(w.contentItem, c => c.objectName === "toggleSearch").clicado()),
    groups: dialog(() => { a.aba.visao = "pilhas"; a.aba.agruparTipos = true }, () => { a.aba.agruparTipos = false }),
}
// Files that are just being written, and then erased.
for (const [name, style] of [["writing", "grade"], ["stacking", "pilhas"], ["lining", "lista"], ["racking", "racks"]]) {
    scenes[name] = [
        dialog(() => { a.aba.visao = style; pick("Projects") }, null, 900),
        dialog(() => { written = ["copy.md", "copy.rs"].map(n => a.novoArquivo(base, n)) }, null, plan.part),
        dialog(() => a.lixeira(written), () => {}, plan.part),
    ]
}
const steps = []
for (const place of plan.places) {
    steps.push([plan.wait, () => {
        if (plan.live) {
            // What the user has open and chosen stays as it is while the look changes.
            const before = JSON.stringify([a.aba.caminho, a.aba.visao, a.aba.selecionados, a.abas.length]), item = w.visao
            a.customize("holoStyle", place)
            check(JSON.stringify([a.aba.caminho, a.aba.visao, a.aba.selecionados, a.abas.length]) === before, "state at " + place)
            check(w.visao === item, "the view was made again at " + place)
        }
    }])
    for (const name of plan.scenes) {
        const all = Array.isArray(scenes[name]) ? scenes[name] : [scenes[name]]
        all.forEach((s, i) => {
            const file = plan.out + "/" + name + (i ? i : "") + "-" + String(place).padStart(3, "0") + plan.suffix + ".png"
            steps.push([s.wait || plan.wait, s.open || s])
            steps.push([all.length > 1 ? 1600 : 300, () => w.contentItem.grabToImage(r => r.saveToFile(file))])
            if (s.shut) steps.push([500, s.shut])
        })
    }
}
function next() {
    const step = steps.shift()
    if (!step) { w.depois(500, quit); return }
    try { step[1]() } catch (e) { quit(e); return }
    w.depois(step[0], next)
}
w.depois(600, next)

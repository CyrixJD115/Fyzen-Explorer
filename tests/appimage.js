// Exercise the menu, the question and the launcher in the fixture from appimage.sh.
const t = arquivos.aba, m = janela.contextMenu, base = t.caminho
if (!base.endsWith("/apps")) throw Error("Run appimage.sh in a private home")
const said = []
arquivos.notificar.connect((level, text) => said.push(level + ": " + text))
function check(condition, why) { if (!condition) { console.log("APPIMAGE_FAILED " + why + " " + JSON.stringify(said)); throw Error(why) } }
function item(name) {
    janela.menuItem(t.indiceDe(base + "/" + name), Qt.point(200, 200))
    const row = m.itens.find(x => x.key === "launcher")
    m.fechar()
    return row
}
check(!item("notes.txt"), "only applications")
check(item("Known.AppImage").desabilitado, "an entry of another tool stays")
check(item("Paper Fox.AppImage").texto === "Add to the launcher", "offered")
item("Paper Fox.AppImage").acao()
check(said.pop() === "ok: Paper Fox is in the launcher now.", "added")
check(item("Paper Fox.AppImage").texto === "Remove from the launcher", "known")
item("Paper Fox.AppImage").acao()
check(said.pop().includes("no longer"), "removed")
item("Other.AppImage").acao()
said.length = 0

// Adding made it executable, so this one still has to be asked about.
let asked = ""
arquivos.pedirExecutar.connect((path, name) => asked = name + "|" + path)
arquivos.abrir(base + "/Empty.AppImage")
check(asked === "Empty|" + base + "/Empty.AppImage", "asked with the name of the file")
const question = janela.allowDialog
check(question.aberto, "question is open")
question.fechar()
arquivos.permitirAbrir(base + "/Paper Fox.AppImage")
check(!said.length, "started")
janela.propertiesDialog.mostrar(base + "/Paper Fox.AppImage")
arquivos.propriedadesProntas.connect((path, p) => {
    check(p.app.nome === "Paper Fox" && p.app.versao === "1.4.2" && p.app.descricao === "Folds paper in English", "properties")
    console.log("APPIMAGE_OK")
})

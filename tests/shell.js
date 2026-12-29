// The terminal in the window runs the shell of this system: it answers, knows
// its folder, notices a running program and says when it ended.
const base = arquivos.aba.caminho, windows = opcoes.sistema === "windows"
if (!base.endsWith("/fyzen-shell-fixture")) throw Error("Run ui.py, which gives this a private home")
const events = Qt.createQmlObject("import QtTest; TestEvent {}", janela.contentItem)
let step = 0, since = Date.now(), terminal = null
function send(line) {
    Native.copy([line], "text")
    terminal.paste()
    events.keyClick(Qt.Key_Return, Qt.NoModifier, 1)
}
const same = (a, b) => windows ? a.toLowerCase() === b.toLowerCase() : a === b
const steps = [
    ["open", () => { janela.toggleTerminal(); terminal = janela.terminalPanel.terminal }, () => terminal.running],
    ["prompt", () => {}, () => terminal.text().trim() !== "" && Date.now() - since > (windows ? 4000 : 1200)],
    ["answer", () => send(windows ? 'echo "fyzen$(6*7)"' : 'echo "fyzen$((6*7))"'), () => terminal.text().includes("fyzen42")],
    ["folder", () => send("cd inner"), () => same(terminal.directory, base + "/inner")],
    ["busy", () => send(windows ? "ping -n 4 127.0.0.1" : "sleep 3"), () => terminal.busy],
    ["idle", () => {}, () => !terminal.busy],
    ["size", () => { janela.width -= 200 }, () => terminal.columns > 20 && terminal.running],
    ["end", () => send("exit"), () => !terminal.running],
]
let begun = false
const timer = Qt.createQmlObject("import QtQuick; Timer { interval: 60; repeat: true; running: true }", janela.contentItem)
timer.triggered.connect(() => {
    const [name, act, done] = steps[step]
    try {
        if (!begun) { begun = true; since = Date.now(); act(); return }
        if (done()) {
            begun = false
            if (++step === steps.length) { timer.stop(); console.log("SHELL_OK"); Qt.exit(0) }
        } else if (Date.now() - since > 25000) throw Error("waited for " + name + " in vain; " + terminal.directory + " " + terminal.status + "\n" + terminal.text())
    } catch (e) { timer.stop(); console.log("SHELL_FAILED " + e); Qt.exit(1) }
})

// Press Cancel in setup as soon as the first file is written, twice.
let rounds = 0
janela.realChanged.connect(() => { if (janela.phase === "work" && janela.real.feitos && !janela.stopping) janela.leave() })
function look() {
    if (janela.phase === "work") { janela.depois(30, look); return }
    if (janela.phase !== "ask") { console.log("CANCEL_FAILED", janela.phase, janela.problem); Qt.exit(1); return }
    if (++rounds === 2) { console.log("CANCEL_OK"); Qt.exit(0); return }
    janela.begin(); look()
}
janela.begin(); look()

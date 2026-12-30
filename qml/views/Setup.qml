import QtQuick
import QtQuick.Dialogs
import QtQuick.Window
import "../components"

// Setup on macOS and Windows. Fyzen is written onto the computer in front of
// the user: every cell is a file, and the emblem is as complete as the copy.
// What is shown never runs ahead of what is done.
Window {
    id: janela
    width: 820; height: 540
    minimumWidth: width; maximumWidth: width
    minimumHeight: height; maximumHeight: height
    visible: true
    flags: Qt.Window | Qt.FramelessWindowHint | Qt.WindowMinimizeButtonHint
    color: "transparent"
    title: removing ? "Remove Fyzen Explorer" : "Fyzen Explorer Setup"

    readonly property bool removing: opcoes.setup === "remove"
    readonly property var info: Native.call("setup.info", [])
    readonly property bool update: !removing && !!info.instalada
    // ask, work, done or failed
    property string phase: "ask"
    property string folder: info.pasta
    property string problem: ""
    property bool shortcut: true
    property bool folderMenu: true
    property bool settingsToo: false
    property int job: 0
    // Asked to stop, and to close as well once that is done.
    property bool stopping: false
    property bool closing: false
    // What has been done, and as much of it as has been shown.
    property var real: ({ feitos: 0, total: info.arquivos, bytes: 0, todos: info.bytes, nome: "" })
    readonly property real target: real.todos > 0 ? real.bytes / real.todos : 0
    property real shown: 0
    // Copying can take less than a second. The picture may take a little longer,
    // so that there is something to see, but it only follows.
    readonly property int pace: Tema.reduzir ? 0 : Tema.subtle ? 500 : 2600
    property real clock: 0
    readonly property int cellsLit: Math.floor(shown * info.arquivos + 0.0001)
    readonly property bool settled: phase === "done" && shown >= 1
    property alias emblem: mark
    property string roteiroJs: ""

    onRoteiroJsChanged: if (roteiroJs) { try { (new Function("janela", "arquivos", "opcoes", "Native", roteiroJs))(janela, arquivos, opcoes, Native) } catch (e) { console.error("Test script failed", e); Qt.exit(1) } }
    function depois(ms, f) {
        const t = Qt.createQmlObject("import QtQuick; Timer { repeat: false }", janela)
        t.interval = ms
        t.triggered.connect(() => { f(); t.destroy() })
        t.start()
    }
    Binding { target: Tema; property: "efeitos"; value: janela.contentItem.GraphicsInfo.api !== GraphicsInfo.Software }
    Binding { target: Ds; property: "catalogo"; value: arquivos.textos }
    Component.onCompleted: Ds.janela = janela

    FrameAnimation {
        running: janela.phase === "work" || janela.phase === "done" && janela.shown < 1
        onTriggered: {
            janela.clock += frameTime * 1000
            const step = janela.pace ? frameTime * 1000 / janela.pace : 1
            janela.shown = Math.min(janela.phase === "done" ? 1 : janela.target, janela.shown + step)
        }
    }
    Connections {
        target: Native
        // It may have been too late to stop, and then there is a result.
        function onStopped(token, result, error) {
            if (token !== janela.job) return
            delete arquivos.callbacks[token]
            janela.finish(result, error)
        }
        function onPartial(token, value) { if (token === janela.job && value) janela.real = value }
    }
    function begin() {
        if (phase === "work" || phase === "done") return
        problem = ""
        shown = 0
        real = { feitos: 0, total: info.arquivos, bytes: 0, todos: info.bytes, nome: "" }
        phase = "work"
        job = removing ? arquivos.start("setup.remove", [settingsToo], finish)
                       : arquivos.start("setup.install", [{ pasta: folder, area: shortcut, menu: folderMenu }], finish)
    }
    function finish(result, error) {
        job = 0
        const stopped = stopping
        stopping = false
        // Not at work any more, or closing would be refused once again.
        if (closing) { phase = "ask"; Qt.quit(); return }
        if (stopped && !result) { shown = 0; phase = "ask"; return }
        if (error) { problem = error; phase = "failed"; return }
        if (result) folder = result
        phase = "done"
    }
    function leave() {
        // Half of a removal helps nobody, so that one runs to its end.
        if (phase === "work") { if (!removing) { stopping = true; Native.cancel(job) } return }
        frame.dismiss()
    }
    function openIt() {
        Native.call("setup.open", [folder])
        frame.dismiss()
    }
    function justOpen() { Native.call("setup.justOpen", []); frame.dismiss() }
    onClosing: (e) => { if (phase === "work") { e.accepted = false; closing = true; leave() } }

    FolderDialog {
        id: chooser
        currentFolder: Native.uri(Ds.paiDe(janela.folder))
        onAccepted: {
            const picked = Native.local(selectedFolder.toString())
            janela.folder = Ds.mac || picked.endsWith("Fyzen Explorer") ? picked : picked.replace(/\/$/, "") + "/Fyzen Explorer"
        }
    }

    component Line: Text {
        textFormat: Text.PlainText
        font.family: Tema.fTexto; font.pixelSize: 13; color: Tema.texto2
        wrapMode: Text.WordWrap
    }
    component Mono: Text {
        textFormat: Text.PlainText
        font.family: Tema.fMono; font.pixelSize: 10; color: Tema.texto3
    }
    // Stay in place and change over, so nothing in the window jumps.
    component Page: Item {
        property bool shows: false
        anchors.fill: parent
        opacity: shows ? 1 : 0
        visible: opacity > 0
        enabled: shows
        transform: Translate { x: Tema.full ? (1 - opacity) * 18 : 0 }
        Behavior on opacity { NumberAnimation { duration: Tema.padrao; easing.type: Easing.OutCubic } }
    }

    DenReveal {
        id: frame
        anchors.fill: parent
        anchors.margins: 14
        onDismissed: Qt.quit()
        DenFrame { focusLight: 0.4 + 0.6 * (janela.phase === "work" ? 1 : 0) }
        Rectangle { anchors.fill: parent; visible: !Tema.desktop; color: Tema.base; border.color: Tema.destaque }
        FundoTecnico { id: ground; anchors.fill: parent; anchors.margins: 12 }

        // The top is the handle of the window.
        Item {
            id: bar
            width: parent.width; height: 40; z: 3
            DragHandler { target: null; onActiveChanged: if (active) janela.startSystemMove() }
            Row {
                x: 20; anchors.verticalCenter: parent.verticalCenter; spacing: 10
                Text { textFormat: Text.PlainText; text: janela.removing ? "REMOVE" : "SETUP"; font.family: Tema.fIdentidade; font.pixelSize: 11; font.bold: true; font.letterSpacing: 2; color: Tema.destaque; anchors.verticalCenter: parent.verticalCenter }
                CodigoVivo { prefixo: "LINK"; semente: 7341; anchors.verticalCenter: parent.verticalCenter }
            }
            Row {
                anchors.right: parent.right; anchors.rightMargin: 16; anchors.verticalCenter: parent.verticalCenter; spacing: 6
                component Sign: Item {
                    id: sign
                    property string text: ""
                    property string name: ""
                    property color tone: Tema.destaque
                    signal clicked()
                    width: 26; height: 22
                    Accessible.role: Accessible.Button
                    Accessible.name: name
                    Accessible.onPressAction: clicked()
                    Chanfro { anchors.fill: parent; corte: 5; preenchimento: Tema.alfa(sign.tone, press.pressed ? 0.5 : hover.hovered ? 0.3 : 0.06); borda: Tema.alfa(sign.tone, hover.hovered ? 1 : 0.4) }
                    Text { anchors.centerIn: parent; textFormat: Text.PlainText; text: sign.text; font.pixelSize: 12; color: Tema.texto }
                    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { id: press; onTapped: sign.clicked() }
                }
                Sign { text: "—"; name: "Minimize"; onClicked: janela.showMinimized() }
                Sign { text: "✕"; name: janela.phase === "work" ? "Cancel" : "Close"; tone: Tema.alerta; opacity: janela.phase === "work" && janela.removing ? 0.3 : 1; onClicked: janela.leave() }
            }
        }

        Item {
            id: left
            x: 24; y: 46; width: 290; height: parent.height - y - 24
            Chanfro { anchors.fill: parent; corte: 14; preenchimento: Tema.alfa(Tema.fundo, 0.55); borda: Tema.alfa(Tema.destaque, 0.35) }
            Item {
                id: mark
                readonly property real part: janela.removing ? 1 - janela.shown : janela.shown
                width: 190; height: 190
                anchors.horizontalCenter: parent.horizontalCenter; y: 26
                // The plan of it, there from the start.
                Image {
                    anchors.fill: parent
                    source: "qrc:/assets/org.furarchy.FyzenExplorer.svg"; sourceSize: Qt.size(380, 380)
                    opacity: 0.24 + 0.06 * Math.sin(janela.clock / 420)
                }
                Item {
                    // Without a graphics card it grows as a whole.
                    y: Tema.efeitos ? 0 : parent.height - height
                    width: parent.width; height: Tema.efeitos ? parent.height : parent.height * mark.part
                    clip: !Tema.efeitos
                    visible: mark.part > 0
                    Image {
                        anchors.bottom: parent.bottom
                        width: mark.width; height: mark.height
                        source: "qrc:/assets/org.furarchy.FyzenExplorer.svg"; sourceSize: Qt.size(380, 380)
                        layer.enabled: writing.camada
                        layer.effect: writing.efeito
                    }
                }
                Digital {
                    id: writing
                    anchors.fill: parent
                    progresso: mark.part; tempo: janela.clock; apagar: janela.removing; celula: 9; nome: "Fyzen Explorer"
                    leitura: false
                    visible: Tema.efeitos
                }
            }
            Column {
                y: 236; width: parent.width; spacing: 5
                TextoGlitch { anchors.horizontalCenter: parent.horizontalCenter; text: "FYZEN EXPLORER"; font.family: Tema.fIdentidade; font.pixelSize: 19; font.bold: true; color: Tema.texto }
                Mono { anchors.horizontalCenter: parent.horizontalCenter; color: Tema.destaque; text: "VERSION " + (janela.removing ? janela.info.instalada || janela.info.versao : janela.info.versao) }
            }
            CodigoBarras { x: 24; y: 300; width: parent.width - 48; height: 22; texto: "FYZEN" + janela.info.versao; cor: Tema.alfa(Tema.destaque, 0.55) }
            // A cell for every file, in the order they are written.
            Item {
                id: cells
                x: 24; width: parent.width - 48
                y: 336; height: parent.height - y - 22
                readonly property int count: Math.max(1, janela.info.arquivos)
                readonly property int columns: Math.max(1, Math.ceil(Math.sqrt(count * width / Math.max(1, height))))
                readonly property real side: width / columns
                readonly property int lines: Math.ceil(count / columns)
                Canvas {
                    id: grid
                    anchors.fill: parent
                    readonly property int lit: janela.removing ? cells.count - janela.cellsLit : janela.cellsLit
                    onLitChanged: requestPaint()
                    onWidthChanged: requestPaint()
                    Component.onCompleted: requestPaint()
                    Connections { target: Tema; function onDestaqueChanged() { grid.requestPaint() } }
                    onPaint: {
                        const c = getContext("2d"), s = cells.side, h = Math.min(s, height / cells.lines)
                        c.reset()
                        const off = Tema.alfa(Tema.destaque, 0.13), on = Tema.alfa(Tema.destaque, 0.85), edge = janela.removing ? Tema.alerta : Tema.secundaria
                        const working = janela.phase === "work" || janela.phase === "done" && janela.shown < 1
                        for (let i = 0; i < cells.count; i++) {
                            const near = working && Math.abs(i - lit) < 3
                            c.fillStyle = near ? edge : i < lit ? on : off
                            c.fillRect((i % cells.columns) * s + 1, Math.floor(i / cells.columns) * h + 1, Math.max(1, s - 2), Math.max(1, h - 2))
                        }
                    }
                }
            }
        }

        Item {
            id: right
            anchors.left: left.right; anchors.leftMargin: 26
            y: 46; width: parent.width - x - 28; height: left.height

            Page {
                shows: janela.phase === "ask" || janela.phase === "failed"
                Column {
                    width: parent.width; spacing: 12; y: 6
                    Rotulo {
                        width: parent.width; tamanho: 24; color: Tema.destaque
                        text: janela.removing ? "Remove Fyzen Explorer?" : janela.update ? (janela.info.instalada === janela.info.versao ? "Install it again" : "Update to " + janela.info.versao) : "Ready to write"
                    }
                    Line {
                        width: parent.width
                        text: janela.removing ? "The program and its shortcuts go. Your files stay where they are."
                            : janela.update ? "Version " + janela.info.instalada + " is on this computer. Your settings stay as they are."
                            : Ds.mac ? "Fyzen Explorer goes into your Applications folder." : "A file manager with depth. It installs for your account only, so Windows asks for no administrator."
                    }
                    Item { width: 1; height: 2 }
                    Column {
                        visible: !janela.removing; width: parent.width; spacing: 6
                        Rotulo { text: "Where"; tamanho: 13; color: Tema.texto2 }
                        Row {
                            width: parent.width; spacing: 8
                            Item {
                                width: parent.width - change.width - 8; height: 34
                                Chanfro { anchors.fill: parent; corte: 6; preenchimento: Tema.entrada; borda: Tema.linha }
                                Text { textFormat: Text.PlainText; x: 10; width: parent.width - 20; anchors.verticalCenter: parent.verticalCenter; elide: Text.ElideMiddle; text: Ds.comoVisto(janela.folder); font.family: Tema.fMono; font.pixelSize: 11; color: Tema.texto }
                            }
                            Botao { id: change; text: "Change"; tamanho: 12; onClicado: chooser.open() }
                        }
                        Mono { text: janela.info.arquivos + " FILES · " + (janela.info.bytes / 1048576).toFixed(0) + " MB" }
                    }
                    Item { width: 1; height: 2 }
                    Column {
                        visible: Ds.windows && !janela.removing; spacing: 10
                        Marcador { texto: "Icon on the desktop"; marcado: janela.shortcut; onAlternado: (on) => janela.shortcut = on }
                        Marcador { texto: "“Open in Fyzen Explorer” in the menu of folders"; marcado: janela.folderMenu; onAlternado: (on) => janela.folderMenu = on }
                    }
                    Marcador { visible: janela.removing; texto: "Remove my settings too"; onAlternado: (on) => janela.settingsToo = on }
                    Item {
                        visible: janela.problem !== ""
                        width: parent.width; height: why.implicitHeight + 20
                        Chanfro { anchors.fill: parent; corte: 7; preenchimento: Tema.alfa(Tema.alerta, 0.12); borda: Tema.alerta }
                        Line { id: why; x: 12; y: 10; width: parent.width - 24; text: janela.problem; color: Tema.texto }
                    }
                }
            }

            Page {
                shows: janela.phase === "work" || janela.phase === "done" && !janela.settled
                Column {
                    width: parent.width; spacing: 14; y: 6
                    Rotulo { tamanho: 24; color: janela.removing ? Tema.alerta : Tema.destaque; text: janela.removing ? "Erasing" : "Writing" }
                    Text {
                        textFormat: Text.PlainText
                        text: Math.floor(janela.shown * 100).toString().padStart(2, "0") + "%"
                        font.family: Tema.fIdentidade; font.pixelSize: 68; font.bold: true; color: Tema.texto
                    }
                    BarraSegmentada { width: parent.width; height: 14; valor: janela.shown; cor: janela.removing ? Tema.alerta : Tema.destaque }
                    Mono {
                        font.pixelSize: 11; color: Tema.texto2
                        text: janela.cellsLit + " / " + janela.info.arquivos + " FILES · " + (janela.shown * janela.info.bytes / 1048576).toFixed(1) + " MB"
                    }
                    // The last names, still turning into text.
                    Column {
                        width: parent.width; spacing: 3
                        Repeater {
                            model: 7
                            Mono {
                                required property int index
                                width: parent.width; elide: Text.ElideLeft
                                opacity: 1 - index / 8
                                color: index ? Tema.texto3 : Tema.destaque
                                text: { const n = log.names[index] || ""; return n ? "> " + Ds.decifrar(n, index ? 1 : (janela.clock % 160) / 160) : "" }
                            }
                        }
                    }
                }
                QtObject {
                    id: log
                    property var names: []
                }
                Connections {
                    target: janela
                    function onRealChanged() { if (janela.real.nome) log.names = [janela.real.nome].concat(log.names).slice(0, 7) }
                }
            }

            Page {
                shows: janela.settled
                Column {
                    width: parent.width; spacing: 14; y: 6
                    Rotulo { tamanho: 24; color: Tema.sucesso; text: janela.removing ? "Gone" : "Everything is in place" }
                    Line {
                        width: parent.width
                        text: janela.removing ? "Fyzen Explorer is no longer on this computer. Thank you for trying it."
                            : Ds.mac ? "You can eject the disk image now." : "It is in your Start menu" + (janela.shortcut ? " and on your desktop." : ".")
                    }
                    Column {
                        visible: !janela.removing; width: parent.width; spacing: 7
                        Rotulo { text: "First steps"; tamanho: 13; color: Tema.texto2 }
                        Repeater {
                            model: [["commands", "Every action by name"], ["visaoRacks", "Walk through a folder as a hall of racks"], ["terminal", "A terminal in the same window"]]
                            Row {
                                required property var modelData
                                spacing: 12
                                Item {
                                    width: 74; height: 24
                                    Chanfro { anchors.fill: parent; corte: 5; preenchimento: Tema.entrada; borda: Tema.linhaMarca }
                                    Mono { anchors.centerIn: parent; color: Tema.destaque; text: Ds.tecla(arquivos.atalhos[modelData[0]]) }
                                }
                                Line { anchors.verticalCenter: parent.verticalCenter; text: modelData[1] }
                            }
                        }
                    }
                }
            }

            Row {
                anchors.right: parent.right; anchors.bottom: parent.bottom; anchors.bottomMargin: 2
                spacing: 10
                layoutDirection: Qt.RightToLeft
                Botao {
                    id: main
                    objectName: "main"
                    focus: true
                    tipo: "primario"
                    cor: janela.removing && janela.phase !== "done" ? Tema.alerta : Tema.destaque
                    opacity: janela.phase === "work" || janela.phase === "done" && !janela.settled ? 0 : 1
                    visible: opacity > 0
                    Behavior on opacity { NumberAnimation { duration: Tema.padrao } }
                    text: janela.settled ? (janela.removing ? "Close" : "Open Fyzen Explorer")
                        : janela.phase === "failed" ? "Try again" : janela.removing ? "Remove" : janela.update ? "Update" : "Install"
                    onClicado: { if (!janela.settled) janela.begin(); else if (janela.removing) janela.leave(); else janela.openIt() }
                }
                Botao {
                    visible: !janela.settled && janela.phase !== "done" && !(janela.phase === "work" && janela.removing)
                    text: janela.phase === "work" ? "Cancel" : Ds.mac && !janela.removing ? "Just open it" : "Not now"
                    tipo: "sutil"
                    onClicado: { if (Ds.mac && !janela.removing && janela.phase !== "work") janela.justOpen(); else janela.leave() }
                }
                Botao { visible: janela.settled && !janela.removing; text: "Close"; tipo: "sutil"; onClicado: janela.leave() }
            }
        }
        Varredura { id: sweep }
    }
    onSettledChanged: if (settled) { ground.passar(); if (sweep.passar) sweep.passar() }
}

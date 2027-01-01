import QtQuick

// The same shader and uniform layout as shell/parts/Holo.qml of Mirai: one
// frame for every place from modern to futuristic. Only create GPU effects on a
// scene graph backend that can run it.
Item {
    id: frame
    anchors.fill: parent
    visible: Tema.desktop && width > 0 && height > 0
    property color tone: Tema.destaque
    property color ink: Qt.tint(Tema.escuro, Tema.alfa(tone, 0.035))
    // The raised surface of the modern end.
    readonly property color surface: Tema.mistura(ink, Tema.mistura(Tema.fundo, Tema.linha, 0.2), Tema.soft)
    readonly property color steel: Tema.alfa(Tema.linha, 0.8)
    property real focusLight: 0.12
    // One of several that has the keys. Only this one is lit at the modern end.
    property bool chosen: false
    readonly property real lighting: focusLight * (1 - (chosen ? 0.35 : 0.85) * Tema.soft)
    property real progress: 1
    property real travel: 1
    property bool centered: true
    property bool vertical: false
    property real round: 18         // at the modern end, px
    readonly property real radius: Tema.radius * round / 24
    readonly property real solid: Math.min(1, 0.97 * Tema.body / 0.94)
    Behavior on focusLight { NumberAnimation { duration: Tema.padrao } }

    Loader {
        anchors.fill: parent
        anchors.margins: -14
        active: frame.visible && Tema.efeitos
        sourceComponent: ShaderEffect {
            property real margin: 14
            property real open: frame.progress
            property real travel: frame.travel
            property real centered: frame.centered ? 1 : 0
            property real flat_: frame.vertical ? 1 : 0
            property real cut: Tema.cut
            property real radius: frame.radius
            property real shade: Tema.soft
            property real shadow: Tema.shadow
            property real ticks: Tema.ticks ? 1 : 0
            property real glow: 0.55 * Tema.glow
            property real body: frame.solid
            property real grid: 0.65 * Tema.grid
            property real lit: frame.lighting
            property vector2d size: Qt.vector2d(width, height)
            property real heavy: Tema.frame.heavy ? 1 : 0
            property real line: Tema.beam
            property color accent: frame.tone
            property color inside: frame.surface
            property color steel: frame.steel
            fragmentShader: "qrc:/assets/shaders/holo.frag.qsb"
        }
    }
    Loader { // the same shape without a graphics card
        anchors.fill: parent
        active: frame.visible && !Tema.efeitos
        sourceComponent: Chanfro {
            readonly property color bright: Tema.alfa(frame.tone, Math.min(1, (0.24 + frame.lighting * 0.38) * Tema.frame.line))
            preenchimento: frame.surface
            luz: 0.8 * Tema.soft
            borda: Tema.soft > 0 ? Tema.mistura(frame.steel, frame.tone, Math.max(Math.min(1, Tema.beam) * 0.33, frame.lighting * 0.6)) : bright
            corte: Tema.frame.heavy ? 14 : 9
            macio: frame.round
            cortaSD: true
            cortaIE: true
            cortaSE: false
            cortaID: false
            Repeater {
                model: 2
                Item {
                    required property int index
                    width: Tema.frame.heavy ? 24 : 13
                    height: width
                    x: index ? parent.width - width : 0
                    y: index ? parent.height - height : 0
                    rotation: index * 180
                    opacity: Math.min(1, 0.8 * Tema.frame.line) * Math.max(0, Tema.marks - Tema.soft * 1.5)
                    visible: opacity > 0
                    Rectangle { width: parent.width; height: Tema.frame.heavy ? 3 : 1; color: frame.tone }
                    Rectangle { height: parent.height; width: Tema.frame.heavy ? 3 : 1; color: frame.tone }
                }
            }
        }
    }
}

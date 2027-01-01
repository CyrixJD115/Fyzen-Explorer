import QtQuick
import "../components"

// Where Fyzen stands from modern to futuristic: one line with nine places that
// have a name, and every one between is as good. The window follows the hand.
Item {
    id: slider
    height: 32
    readonly property var names: Native.call("styles", [])
    readonly property int saved: Math.round(arquivos.profile.holoStyle ?? 100)
    property int value: 100
    readonly property int minimumValue: 0
    readonly property int maximumValue: 100
    readonly property int stepSize: 1
    readonly property var near: names.reduce((best, n) => !best || Math.abs(n.at - value) < Math.abs(best.at - value) ? n : best, null)
    readonly property real span: line.width - 16
    Component.onCompleted: value = saved
    onSavedChanged: if (!hand.pressed && !later.running) value = saved

    // Each one is written to a file, so the hand is not followed at every pixel.
    function put(v, now) {
        value = Math.max(0, Math.min(100, Math.round(v)))
        if (now) { later.stop(); save() } else if (!later.running) later.start()
    }
    function save() { if (value !== saved) arquivos.customize("holoStyle", value) }
    function named(d) {
        const l = names.map(n => n.at).filter(at => d > 0 ? at > value : at < value)
        if (l.length) put(d > 0 ? l[0] : l[l.length - 1], true)
    }
    Timer { id: later; interval: 90; onTriggered: slider.save() }

    activeFocusOnTab: true
    Accessible.role: Accessible.Slider
    Accessible.name: "Look, from modern to futuristic"
    Accessible.description: near ? near.name + ". " + near.help : ""
    Accessible.onIncreaseAction: put(value + 1, true)
    Accessible.onDecreaseAction: put(value - 1, true)
    Keys.onPressed: e => {
        const by = { [Qt.Key_Left]: -1, [Qt.Key_Down]: -1, [Qt.Key_Right]: 1, [Qt.Key_Up]: 1 }[e.key]
        if (by) put(value + by, true)
        else if (e.key === Qt.Key_PageUp || e.key === Qt.Key_PageDown) named(e.key === Qt.Key_PageUp ? 1 : -1)
        else if (e.key === Qt.Key_Home || e.key === Qt.Key_End) put(e.key === Qt.Key_End ? 100 : 0, true)
        else return
        e.accepted = true
    }

    Item {
        id: line
        width: 392; height: parent.height
        Rectangle { x: 8; width: slider.span; height: 4; y: 14; radius: Tema.rounded(0, 2); color: Tema.painel; border.color: Tema.linhaMarca }
        Rectangle { x: 8; width: knob.x + knob.width / 2 - 8; height: 4; y: 14; radius: Tema.rounded(0, 2); color: Tema.alfa(Tema.destaque, 0.7) }
        Repeater {
            model: slider.names
            Rectangle {
                required property var modelData
                readonly property bool on: modelData.at === slider.value
                x: 8 + slider.span * modelData.at / 100 - width / 2; y: 23
                width: on ? 3 : 1.5; height: on ? 7 : 5; radius: Tema.rounded(0, 1.5)
                color: on ? Tema.destaque : Tema.texto3
            }
        }
        Rectangle {
            id: knob
            x: 8 + slider.span * slider.value / 100 - width / 2; y: 16 - height / 2
            width: Tema.radius > 9 ? 16 : 10; height: 16
            radius: Tema.rounded(0, 8)
            color: hand.pressed ? Tema.texto : Tema.destaque
            border.width: slider.activeFocus ? 2 : 0; border.color: Tema.secundaria
            Behavior on width { NumberAnimation { duration: Tema.rapido } }
            Behavior on x { enabled: !hand.pressed; NumberAnimation { duration: Tema.rapido; easing.type: Easing.OutCubic } }
        }
        MouseArea {
            id: hand
            anchors.fill: parent; anchors.leftMargin: -4; anchors.rightMargin: -4
            hoverEnabled: true; preventStealing: true; cursorShape: Qt.PointingHandCursor
            // The named places hold on to the pointer a little.
            function follow(x, now) {
                const at = 100 * (x - 12) / slider.span
                const stop = slider.names.find(n => Math.abs(n.at - at) * slider.span < 400)
                slider.put(stop ? stop.at : at, now)
            }
            onPressed: e => { slider.forceActiveFocus(); follow(e.x, false) }
            onPositionChanged: e => { if (pressed) follow(e.x, false) }
            onReleased: e => slider.put(slider.value, true)
        }
    }
    Text {
        id: number
        x: line.width + 8; width: 32; anchors.verticalCenter: parent.verticalCenter
        horizontalAlignment: Text.AlignRight
        text: slider.value; textFormat: Text.PlainText
        font: Tema.numero(13); color: Tema.destaque
    }
    Text {
        x: number.x + number.width + 12; width: slider.width - x; anchors.verticalCenter: parent.verticalCenter
        text: slider.near ? slider.near.name : ""; textFormat: Text.PlainText; elide: Text.ElideRight
        font: Tema.nome(12); color: Tema.texto2
        HoverHandler { id: over }
        DicaTexto { sobre: over.hovered; acima: true; texto: slider.near ? slider.near.help : "" }
    }
}

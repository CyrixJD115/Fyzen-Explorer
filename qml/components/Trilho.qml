import QtQuick

// The plain form of the bars made of segments. It gives way to them as the
// light comes in.
Item {
    id: t
    property real valor: 0
    property bool indeterminado: false
    property color cor: Tema.destaque
    readonly property bool anima: !Tema.reduzir
    visible: opacity > 0
    opacity: 1 - Tema.marks
    Rectangle { anchors.fill: parent; radius: height / 2; color: Tema.alfa(t.cor, 0.16) }
    Rectangle {
        property real vai: 0
        x: t.indeterminado ? (t.width - width) * vai : 0
        width: t.indeterminado ? t.width * 0.3 : t.valor > 0 ? Math.max(height, t.width * Math.min(1, t.valor)) : 0
        height: t.height; radius: height / 2
        color: t.cor
        Behavior on width { enabled: t.anima && !t.indeterminado; NumberAnimation { duration: Tema.padrao; easing.type: Easing.OutCubic } }
        SequentialAnimation on vai {
            running: t.indeterminado && t.visible && t.anima; loops: Animation.Infinite
            NumberAnimation { to: 1; duration: 900; easing.type: Easing.InOutSine }
            NumberAnimation { to: 0; duration: 900; easing.type: Easing.InOutSine }
        }
    }
}

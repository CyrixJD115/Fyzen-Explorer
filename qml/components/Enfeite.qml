import QtQuick

// Something that only decorates, as codes and stripes do. It is there from a
// place on the scale on, and makes room for itself as it comes. From 57 on they
// are codes, which belong to letters like on an instrument.
Item {
    id: e
    default property alias dentro: corpo.data
    property real de: 50
    property real presenca: (de >= 57 ? Tema.codes : Tema.place >= de) ? 1 : 0
    Behavior on presenca { enabled: Tema.paletteReady && !Tema.reduzir; NumberAnimation { duration: Tema.padrao; easing.type: Easing.OutCubic } }
    visible: presenca > 0
    opacity: presenca
    clip: presenca < 1
    implicitWidth: corpo.implicitWidth * presenca
    implicitHeight: corpo.implicitHeight
    Row { id: corpo; height: parent.height; spacing: 10 }
}

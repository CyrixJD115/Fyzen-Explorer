import QtQuick

Item {
    id: b
    property string text: ""
    property string icone: ""
    property string tipo: "secundario"
    property color cor: Tema.destaque
    property bool habilitado: true
    property int tamanho: 14
    signal clicado()

    implicitWidth: Math.max(96, linha.implicitWidth + 32)
    implicitHeight: 34
    opacity: habilitado ? 1 : 0.42
    activeFocusOnTab: habilitado

    readonly property bool _hover: area.containsMouse && habilitado
    readonly property bool _press: area.pressed && habilitado

    Keys.onPressed: (e) => {
        if (habilitado && (e.key === Qt.Key_Return || e.key === Qt.Key_Enter || e.key === Qt.Key_Space)) {
            b.clicado(); e.accepted = true
        }
    }

    scale: _press ? 0.97 : 1
    Behavior on scale { NumberAnimation { duration: Tema.press } }

    Chanfro {
        anchors.fill: parent
        corte: Tema.chanfro
        luz: b.tipo === "sutil" ? 0 : 0.35 * Tema.soft
        preenchimento: b.tipo === "primario"
            ? (b._press ? Qt.darker(b.cor, 1.25) : b._hover ? Qt.lighter(b.cor, 1.12) : b.cor)
            : (b._press ? Tema.alfa(b.cor, 0.30) : b._hover ? Tema.alfa(b.cor, 0.12) : (b.tipo === "sutil" ? "transparent" : Tema.alfa(Tema.mistura(Tema.texto, b.cor, Math.min(1, Tema.wire)), 0.04 + 0.04 * Tema.soft)))
        borda: b.tipo === "primario" ? b.cor : b._hover ? Tema.lit(b.cor, 1) : b.tipo === "sutil" ? Tema.alfa(b.cor, 0) : Tema.lit(b.cor, 0.55)
        Behavior on preenchimento { ColorAnimation { duration: Tema.micro } }
        Behavior on borda { ColorAnimation { duration: Tema.micro } }
    }
    Rectangle {
        visible: b.tipo === "sutil" && opacity > 0
        opacity: Tema.marks
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 6 }
        height: 1
        color: b._hover ? b.cor : Tema.alfa(b.cor, 0.35)
    }
    Chanfro {
        visible: b.activeFocus
        anchors.fill: parent
        anchors.margins: -3
        corte: Tema.chanfro + 1
        preenchimento: "transparent"
        borda: Tema.secundaria
        espessura: 2
    }

    Row {
        id: linha
        anchors.centerIn: parent
        spacing: 8
        Text {
            textFormat: Text.PlainText
            visible: b.icone !== ""
            text: b.icone
            font.pixelSize: b.tamanho + 1
            color: rot.color
            anchors.verticalCenter: parent.verticalCenter
        }
        Rotulo {
            id: rot
            text: b.text
            tamanho: b.tamanho + 1
            color: b.tipo === "primario" ? Tema.escuro : (b._hover ? Tema.texto : Tema.mistura(Tema.texto, b.cor, 0.25 * Math.min(1, Tema.wire)))
            anchors.verticalCenter: parent.verticalCenter
        }
    }

    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: b.habilitado ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: if (b.habilitado) b.clicado()
    }
}

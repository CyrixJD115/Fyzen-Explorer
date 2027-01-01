import QtQuick
import "../components"

Item {
    id: choices
    required property string option
    required property var values
    required property var labels
    property var swatches: []
    property int unit: 97
    readonly property int selected: Math.max(0, values.indexOf(arquivos.profile[option]))
    width: unit * labels.length; height: 32
    Rectangle { anchors.fill: parent; radius: Tema.rounded(5, 10); color: Tema.painel; border.color: Tema.linhaMarca }
    Rectangle {
        x: choices.selected * choices.unit + 2; y: 2; height: parent.height - 4; radius: Tema.rounded(4, 8)
        width: choices.unit - 4; color: Tema.selecao; border.color: Tema.lit(Tema.destaque, 1)
        Behavior on x { NumberAnimation { duration: Tema.padrao; easing.type: Easing.OutCubic } }
    }
    Row {
        Repeater {
            model: choices.labels
            Item {
                id: button
                required property int index
                required property string modelData
                width: choices.unit; height: choices.height
                readonly property bool current: choices.selected === index
                activeFocusOnTab: true
                Accessible.role: Accessible.RadioButton
                Accessible.name: modelData
                Accessible.checked: current
                function activate() { arquivos.customize(choices.option, choices.values[index]) }
                Accessible.onPressAction: activate()
                Keys.onReturnPressed: activate()
                Keys.onSpacePressed: activate()
                Rectangle {
                    anchors.fill: parent; anchors.margins: 2; radius: Tema.rounded(4, 8)
                    color: over.hovered ? Tema.hover : "transparent"
                    border.width: button.activeFocus ? 1 : 0; border.color: Tema.secundaria
                    Behavior on color { ColorAnimation { duration: Tema.micro } }
                }
                Row {
                    anchors.centerIn: parent; spacing: choices.unit < 80 ? 3 : 6
                    Rectangle {
                        visible: choices.swatches.length > 0
                        height: choices.unit < 80 ? 7 : 9; width: height; radius: Tema.rounded(2, height / 2); anchors.verticalCenter: parent.verticalCenter
                        color: choices.swatches[button.index] || Tema.destaque
                        rotation: button.current ? 45 : 0
                        Behavior on rotation { NumberAnimation { duration: Tema.padrao; easing.type: Easing.OutQuad } }
                    }
                    Text {
                        text: button.modelData; color: button.current ? Tema.destaque : Tema.texto2
                        font: Tema.nome(choices.unit < 80 ? 11 : 12)
                    }
                }
                HoverHandler { id: over; cursorShape: Qt.PointingHandCursor }
                TapHandler { onTapped: button.activate() }
            }
        }
    }
}

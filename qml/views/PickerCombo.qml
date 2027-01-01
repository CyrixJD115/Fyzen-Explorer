import QtQuick
import QtQuick.Controls.Basic as Controls
import "../components"

Controls.ComboBox {
    id: field
    height: 34
    font: Tema.nome(13)
    leftPadding: 10; rightPadding: 28
    background: Chanfro {
        corte: 5; preenchimento: Tema.entrada
        borda: field.activeFocus || field.hovered ? Tema.lit(Tema.destaque, 1) : Tema.linhaMarca
    }
    contentItem: Text {
        text: field.displayText; color: Tema.texto; textFormat: Text.PlainText
        verticalAlignment: Text.AlignVCenter; font: field.font; elide: Text.ElideRight
    }
    indicator: Text {
        x: field.width - 22; anchors.verticalCenter: parent.verticalCenter
        text: "▾"; color: Tema.destaque
    }
    delegate: Controls.ItemDelegate {
        required property int index
        width: field.width; height: 32
        highlighted: index === field.highlightedIndex
        background: Rectangle { color: parent.highlighted ? Tema.selecao : "transparent" }
        contentItem: Text {
            text: field.textAt(index); textFormat: Text.PlainText; font: field.font
            verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; color: Tema.texto
        }
    }
    popup: Controls.Popup {
        width: field.width; y: field.height
        padding: 2; margins: 10; height: Math.min(260, 4 + field.count * 32)
        background: Rectangle { radius: Tema.rounded(0, 9); color: Tema.elevado; border.color: Tema.linhaMarca }
        contentItem: ListView {
            id: drop; clip: true; model: field.popup.visible ? field.delegateModel : null
            currentIndex: field.highlightedIndex
            Rolagem { parent: drop; anchors.fill: parent; alvo: drop; passo: 96 }
        }
    }
}

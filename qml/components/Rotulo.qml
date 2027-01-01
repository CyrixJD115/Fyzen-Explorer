import QtQuick

// A small title or the words on a button.
Text {
    textFormat: Text.PlainText
    property int tamanho: 15
    font: Tema.rotulo(tamanho)
    color: Tema.texto
}

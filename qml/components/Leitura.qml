import QtQuick

// More than a line, there to be read.
Text {
    textFormat: Text.PlainText
    property int tamanho: 13
    font: Tema.leitura(tamanho)
    color: Tema.texto2
    wrapMode: Text.Wrap
    lineHeight: 1.15
}

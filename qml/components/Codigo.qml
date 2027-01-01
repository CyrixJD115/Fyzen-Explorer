import QtQuick

// A short line like on an instrument: a label, or a code and a path as `mono`.
Text {
    textFormat: Text.PlainText
    property int tamanho: 10
    property bool mono: false
    property bool forte: false
    readonly property bool lida: Tema.fNumero === Tema.sans && !mono
    font: mono ? Tema.mono(tamanho, { letterSpacing: 0.8 })
        : Tema.numero(lida ? Math.max(10, tamanho) : tamanho, { letterSpacing: lida ? 0 : 0.8, weight: !forte ? Font.Normal : lida ? Font.Medium : Font.Bold })
    color: Tema.texto3
}

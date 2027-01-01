import QtQuick
import "../components"

// Show the name above the file ID and item count.
Column {
    id: r
    property string nome: ""
    property string codigo: ""
    property bool aceso: false
    property bool titulo: false
    property real parte: 1
    readonly property alias larguraNome: nomeL.largura
    spacing: 2
    NomeLongo {
        id: nomeL
        width: r.width
        texto: (r.titulo && Tema.marks > 0.5 ? "◇ " : "") + r.nome; linhas: 2; parte: r.parte
        letra: !r.titulo ? Tema.nome(13) : Tema.fRotulo === Tema.sans ? Tema.nome(13, { weight: Font.Medium }) : Tema.rotulo(14, { letterSpacing: 1, capitalization: Font.MixedCase })
        cor: r.aceso ? Tema.destaque : Tema.texto
    }
    Text {
        width: r.width; horizontalAlignment: Text.AlignHCenter; elide: Text.ElideMiddle
        readonly property int corte: r.codigo.indexOf(" · ")
        textFormat: Text.StyledText
        text: corte < 0 || !Tema.caps ? r.codigo
            : "<font color='" + Tema.texto3 + "' size='1'>" + r.codigo.slice(0, corte) + "</font> · " + r.codigo.slice(corte + 3)
        font: Tema.numero(11, { letterSpacing: 0.5 })
        color: Tema.texto2
    }
}

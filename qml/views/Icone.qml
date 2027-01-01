import QtQuick
import QtQuick.Effects
import "../components"

// Make the theme revision part of the provider URL. Qt Quick caches by URL,
// so changing QIcon's theme alone would leave old pixmaps on visible rows.
Item {
    id: i
    property string fonte: ""
    property string path: ""
    property bool folder: fonte.includes("g=folder") || fonte.startsWith("image://icone/folder")
    readonly property string assigned: path ? (arquivos.iconOverrides[arquivos.iconKey(path, folder)] || "") : ""
    // An application that brings its own icon shows that one, in its own colours.
    readonly property bool application: !assigned && fonte.startsWith("image://miniatura/")
    readonly property real shown: art.item ? art.item.opacity : 0
    readonly property bool original: !!assigned || (folder ? arquivos.profile.folderStyle : arquivos.profile.fileStyle) === "native"
    readonly property real tint: original ? 0 : colorir
    // Manual assignments, original-colour mode and artwork previews bypass the shader.
    readonly property bool projected: Tema.desktop && Tema.efeitos && tint > 0 && img.status === Image.Ready
    readonly property string resolved: {
        if (Ds.absoluto(assigned)) return Native.iconFile(assigned) || fonte
        // What stands in until the icon was read, or if there is none.
        const stand = application ? /&i=([^&]*)&g=([^&]*)/.exec(fonte) : null
        if (stand) return "image://icone/" + stand[1] + "?g=" + stand[2] + "&v=" + arquivos.iconRevision
        const url = assigned ? "image://icone/" + encodeURIComponent(assigned) + "?g=" + (folder ? "folder" : "text-x-generic") : fonte
        return url.startsWith("image://icone/") ? url + (url.includes("?") ? "&" : "?") + "v=" + arquivos.iconRevision : url
    }
    property color cor: Tema.texto2
    property real nitidez: 1
    property real colorir: 1
    property real brilho: 0.1
    Image {
        id: img
        anchors.fill: parent
        source: i.resolved
        fillMode: Image.PreserveAspectFit
        sourceSize: Qt.size(i.width * 2, i.height * 2)
        visible: !Tema.efeitos || i.tint <= 0
        opacity: (i.tint <= 0 ? 1 : 0.7) * i.nitidez * (1 - i.shown)
    }
    MultiEffect {
        anchors.fill: parent
        source: img
        visible: !i.projected && Tema.efeitos && img.status === Image.Ready && i.tint > 0
        colorization: i.tint
        colorizationColor: i.cor
        brightness: i.brilho
        opacity: i.nitidez * (1 - i.shown)
    }
    Loader {
        id: art
        anchors.fill: parent
        active: i.application
        opacity: i.nitidez
        sourceComponent: Image {
            source: i.fonte
            asynchronous: true
            fillMode: Image.PreserveAspectFit
            mipmap: true
            sourceSize: Qt.size(i.width * 2, i.height * 2)
            // A picture of one point is the answer for an application without an icon.
            opacity: status === Image.Ready && implicitWidth > 1 ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: Tema.rapido } }
        }
    }
    Loader {
        anchors.fill: parent
        anchors.margins: -4
        active: i.visible && i.projected && i.shown < 1
        opacity: i.nitidez * (1 - i.shown)
        sourceComponent: ShaderEffect {
            property var artwork: img
            property vector2d size: Qt.vector2d(width, height)
            property vector2d face: Qt.vector2d(Math.max(1, img.paintedWidth), Math.max(1, img.paintedHeight))
            property color accent: Tema.destaque
            property color second: Tema.secundaria
            property color tint: i.cor
            property real mono: i.tint
            property real circle: 0
            property real line: Tema.frame.line
            property real glow: Tema.frame.glow * (Tema.subtle ? 0.6 : 1)
            property real grid: Tema.frame.grid && !Tema.subtle ? 1 : 0
            property real amount: Tema.light
            property real rim: Tema.frame.heavy ? 1.35 : 1
            property real lit: Math.min(1, i.brilho * 3)
            fragmentShader: "qrc:/assets/shaders/icon.frag.qsb"
        }
    }
}

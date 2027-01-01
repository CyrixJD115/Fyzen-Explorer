pragma Singleton
import QtQuick

Item {
    id: t

    property bool reduzir: false
    property bool efeitos: true

    property var paletaSistema: ({ destaque: "#F75049", secundaria: "#5EF6FF", alerta: "#FB932E", fundo: "#0E0E17" })
    property var paletaPrevia: null
    readonly property bool emPrevia: paletaPrevia !== null
    readonly property var paletaAlvo: emPrevia ? paletaPrevia : paletaSistema
    readonly property color alvo: paletaAlvo.destaque

    readonly property var den: paletaSistema.den || null
    readonly property bool desktop: den !== null
    readonly property var frame: paletaSistema.frame || ({on: false, heavy: false, grid: false,
        line: 1, glow: 1, speed: 1, fps: 60, duration: 0, style: "fade"})
    readonly property bool subtle: frame.subtle === true
    readonly property bool full: desktop && !subtle && !reduzir
    readonly property string reveal: !full ? "fade" : frame.style
    readonly property int panelTime: reduzir ? 0 : subtle ? d(140) : desktop
        ? Math.max(90, Math.min(640, Math.round(frame.duration * 0.64))) : d(240)

    property color destaque: desktop ? paletaAlvo.destaque : legivel(paletaAlvo.destaque)
    property color secundaria: desktop ? paletaAlvo.secundaria : legivel(paletaAlvo.secundaria)
    property color alerta: desktop ? paletaAlvo.alerta : legivel(paletaAlvo.alerta)
    property color fundo: paletaAlvo.fundo
    // Only interpolate changes after the initial palette has been bound.
    property bool paletteReady: false
    component PaletteChange: Behavior {
        enabled: t.paletteReady && !t.reduzir
        ColorAnimation { duration: t.d(360); easing.type: Easing.OutCubic }
    }
    PaletteChange on destaque {}
    PaletteChange on secundaria {}
    PaletteChange on alerta {}
    PaletteChange on fundo {}

    // Where the window stands from modern to futuristic. What a place looks like
    // is in assets/style.json. Nothing asks whether the hologram is on: take a
    // number, which glides to a new place, or ask for the one thing you mean.
    readonly property var look: desktop && paletaSistema.look || ({})
    component Glide: Behavior {
        enabled: t.paletteReady && !t.reduzir
        NumberAnimation { duration: t.d(300); easing.type: Easing.OutCubic }
    }
    readonly property real place: look.at ?? 100
    property real radius: look.radius ?? 0    // of a panel, px
    property real cut: look.cut ?? 14         // of its two cut corners, px
    property real beam: look.line ?? 1        // how bright the lines of panels are
    property real wire: look.wire ?? 1        // and the small ones, without the user's strength
    property real glow: look.glow ?? 1
    property real grid: look.grid ?? 1
    property real light: look.icon ?? 1       // how much of the projection there is, 0 to 1
    property real body: look.body ?? 0.94
    property real soft: look.shade ?? 0       // raised, with the light from above
    property real shadow: look.shadow ?? 0
    Glide on radius {}
    Glide on cut {}
    Glide on beam {}
    Glide on wire {}
    Glide on glow {}
    Glide on grid {}
    Glide on light {}
    Glide on body {}
    Glide on soft {}
    Glide on shadow {}
    readonly property bool ticks: look.ticks === true
    readonly property bool caps: look.caps ?? true
    readonly property bool codes: caps && place >= 57   // numbers and signs that say little, as on a console
    readonly property real track: look.track ?? 1.4
    // Bars beside what is chosen, where corners are tight enough for them.
    readonly property real marks: Math.max(0, Math.min(1, (wire - 0.3) / 0.25))
    // A chosen card is all light, or tinted where there is little of it.
    readonly property bool solid: (look.icon ?? 1) >= 0.5

    // How round something small is: `hard` at the futuristic end, `round` at the
    // modern one, and never rounder than the panel it is in.
    function rounded(hard, round) {
        const r = ticks ? 0 : radius
        return Math.max(hard, Math.min(round * Math.sqrt(r / 24), r * Math.max(1, round / 24)))
    }
    // A line or a sign of light in a colour, or a plain one.
    function lit(c, a) {
        const k = Math.min(1, wire), p = Math.min(1, a * 1.2)
        return k >= 1 ? alfa(c, a) : Qt.rgba(linha.r + (c.r - linha.r) * k, linha.g + (c.g - linha.g) * k, linha.b + (c.b - linha.b) * k, p + (a - p) * k)
    }
    function sign(c) { return wire >= 1 ? c : mistura(texto2, c, wire) }

    readonly property color base: desktop ? fundo : mistura(fundo, texto, 0.02)
    readonly property color painel: mistura(fundo, texto, 0.05)
    readonly property color elevado: mistura(fundo, texto, 0.085)
    readonly property color entrada: mistura(fundo, texto, 0.03)
    readonly property color alternado: mistura(fundo, texto, 0.04)
    readonly property color linha: desktop ? den.line : mistura(fundo, texto, 0.17)

    readonly property color texto: desktop ? den.fg : "#DCDCE4"
    readonly property color muted: desktop ? den.dim : "#76768A"
    readonly property color texto2: desktop ? mistura(muted, texto, 0.56) : "#A9A9BA"
    readonly property color texto3: desktop ? mistura(muted, texto, 0.18) : "#76768A"
    readonly property color sucesso: desktop ? den.good : "#1DED83"
    readonly property color erro: alerta
    readonly property color escuro: desktop ? den.ink : "#0E0E17"
    readonly property color escurecer: desktop ? den.ink : "#05050B"

    function alfa(c, a) { return Qt.rgba(c.r, c.g, c.b, a) }
    function luminancia(c) {
        const f = x => x <= 0.03928 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4)
        return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }
    function legivel(c) {
        c = Qt.color(c)
        for (let k = 0; k <= 1.0001; k += 0.05) {
            const m = mistura(c, Qt.color("#FFFFFF"), k)
            if (luminancia(m) >= 0.205) return m
        }
        return c
    }
    function mistura(a, b, f) {
        return Qt.rgba(a.r + (b.r - a.r) * f, a.g + (b.g - a.g) * f, a.b + (b.b - a.b) * f, 1)
    }
    readonly property color linhaMarca: lit(destaque, 0.35)
    readonly property color hover: alfa(destaque, 0.10)
    readonly property color selecao: alfa(destaque, 0.20)
    readonly property color pressionado: alfa(destaque, 0.30)

    readonly property int u: 4
    readonly property int chanfroP: 4
    readonly property int chanfro: 6
    readonly property int chanfroG: 12
    readonly property int marcador: 3

    // Fonts by use. The scale says where the one to read takes over from Fyzen's own.
    readonly property string sans: "Space Grotesk"
    function family(use, own) { const f = look.fonts; return f && f[use] !== f.mono ? f[use] : own }
    readonly property string fIdentidade: family("title", "Orbitron")
    readonly property string fTitulo: family("title", "Rajdhani")
    readonly property string fRotulo: family("label", "Rajdhani")
    readonly property string fTexto: family("main", Qt.application.font.family)     // names
    readonly property string fLeitura: family("reading", Qt.application.font.family)
    readonly property string fNumero: family("numbers", fMono)
    readonly property string fMono: "JetBrains Mono"                                // codes and paths
    // The font to read has lower letters and gets a little more. It has plain
    // capitals too, and digits of one width for whatever stands in a column.
    function px(n, f) { return f === sans && n < 20 ? n + 1 : n }
    function font(f, n, more, number) {
        const o = { family: f, pixelSize: px(n, f) }
        if (f === sans) o.features = number ? { ss04: 1, tnum: 1 } : { ss04: 1 }
        return Qt.font(more ? Object.assign(o, more) : o)
    }
    function nome(n, more) { return font(fTexto, n, more) }
    function leitura(n, more) { return font(fLeitura, n, more) }
    function numero(n, more) { return font(fNumero, n, more, true) }
    function mono(n, more) { return font(fMono, n, more) }
    // `more` is for Fyzen's own letters. Rajdhani is small for its size, the sans is not.
    function rotulo(n, more) {
        return fRotulo === sans ? font(sans, Math.max(11, Math.round(n * 0.8)), { weight: Font.Medium, letterSpacing: track })
            : font(fRotulo, n, Object.assign({ weight: Font.DemiBold, letterSpacing: 1.2, capitalization: Font.AllUppercase }, more || {}))
    }
    function titulo(n, more) {
        return fTitulo === sans ? font(sans, Math.max(12, Math.round(n * 0.8)), { weight: Font.Medium })
            : font(fTitulo, n, Object.assign({ weight: Font.Bold, letterSpacing: 1.5, capitalization: Font.AllUppercase }, more || {}))
    }
    function marca(n, spacing) {
        return fIdentidade === sans ? font(sans, n, { weight: Font.Bold }) : font(fIdentidade, n, { bold: true, letterSpacing: spacing })
    }
    // What is written like on an instrument, as words where the labels are words.
    readonly property var _dito: ({})
    function dito(s) {
        if (caps || !s || !/[A-Z]{2}/.test(s)) return s
        if (_dito[s] !== undefined) return _dito[s]
        const kept = /^(F\d+|\{.*|[KMGT]?B|HEX|ID|[^A-Z]*|[A-Z])$/, keys = /^(CTRL|ALT|SHIFT|DEL|ESC|TAB|ENTER|SPACE)\b/
        const word = w => kept.test(w) || w !== w.toUpperCase() ? w
            : keys.test(w) ? w.split("+").map(k => k.length < 2 ? k : k[0] + k.slice(1).toLowerCase()).join("+") : w.toLowerCase()
        const text = s.replace(/_/g, " ").trim().split(" · ").map(p => {
            const t = p.split(" ").map(word).join(" ")
            return t.replace(/^[^A-Za-z{]*[a-z]/, m => m.toUpperCase())
        }).join(" · ")
        return _dito[s] = text
    }

    function d(ms) { return reduzir ? 0 : Math.max(1, Math.round((subtle ? Math.min(ms, 140) : ms) / frame.speed)) }
    readonly property int press: d(60)
    readonly property int micro: d(80)
    readonly property int rapido: d(140)
    readonly property int padrao: d(220)
    readonly property int fechar: d(160)
    readonly property int modal: d(240)
    readonly property int contexto: d(320)
    function arrive(phase, rank) {
        if (phase >= 1) return 1
        const delay = Math.min(0.42, Math.max(0, rank) * 0.038)
        return 1 - Math.pow(1 - Math.max(0, (phase - delay) / (1 - delay)), 3)
    }
}

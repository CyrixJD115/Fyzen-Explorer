import QtQuick
import QtQuick.Shapes

// A small surface: cut at the corners that are named, or round, or some of
// both, as the scale says. `corte` is the cut at the futuristic end, and
// `macio` how round it is at the modern one.
Shape {
    id: s
    property real corte: Tema.chanfro
    property real macio: corte > 0 ? 3 + corte : 0
    property real luz: 0    // 0 to 1: raised, a little lighter at the top
    property bool cortaSE: true
    property bool cortaSD: false
    property bool cortaID: true
    property bool cortaIE: false
    property color preenchimento: Tema.painel
    property color borda: Tema.linha
    property real espessura: 1

    property real traco: 1
    property real superficie: 1
    property real realce: 0
    property color corTraco: Tema.secundaria

    preferredRendererType: Shape.CurveRenderer

    readonly property var pontos: {
        const w = width, h = height, m = Math.max(espessura, 1) / 2
        const c = Tema.ticks ? 0 : Math.min(corte * Tema.cut / 14, w / 2, h / 2), r = Math.min(Tema.rounded(0, macio), w / 2, h / 2) - m
        let p = []
        // Whatever takes more of the corner, the cut or the rounding.
        const round = r > 0.5, sharp = c > r * 0.586, steps = Math.max(3, Math.min(10, Math.ceil(r * 0.8)))
        function corner(x, y, from, cut, a, b) {
            if (cut && sharp || !round && cut) p.push(a, b)
            else if (!round) p.push(Qt.point(x, y))
            else {
                const cx = x + (x < w / 2 ? r : -r), cy = y + (y < h / 2 ? r : -r)
                for (let i = 0; i <= steps; i++) {
                    const t = (from + i / steps) * Math.PI / 2
                    p.push(Qt.point(cx + r * Math.cos(t), cy + r * Math.sin(t)))
                }
            }
        }
        corner(m, m, 2, cortaSE, Qt.point(m, m + c), Qt.point(m + c, m))
        corner(w - m, m, 3, cortaSD, Qt.point(w - m - c, m), Qt.point(w - m, m + c))
        corner(w - m, h - m, 0, cortaID, Qt.point(w - m, h - m - c), Qt.point(w - m - c, h - m))
        corner(m, h - m, 1, cortaIE, Qt.point(m + c, h - m), Qt.point(m, h - m - c))
        p.push(p[0])
        return p
    }

    function _trecho(pts, comprimento) {
        let r = [pts[0]], falta = comprimento
        for (let i = 1; i < pts.length && falta > 0; i++) {
            const a = pts[i - 1], b = pts[i]
            const d = Math.hypot(b.x - a.x, b.y - a.y)
            if (d <= falta) { r.push(b); falta -= d }
            else { const f = falta / d; r.push(Qt.point(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f)); falta = 0 }
        }
        return r
    }
    readonly property real _perimetro: {
        let t = 0
        for (let i = 1; i < pontos.length; i++) t += Math.hypot(pontos[i].x - pontos[i - 1].x, pontos[i].y - pontos[i - 1].y)
        return t
    }
    readonly property var _parciais: {
        if (traco >= 1 || traco <= 0) return [[], []]
        const metade = _perimetro / 2 * traco
        const ida = _trecho(pontos, metade)
        const volta = _trecho(pontos.slice().reverse(), metade)
        return [ida, volta]
    }

    property LinearGradient _luz: LinearGradient {
        y2: s.height
        GradientStop { position: 0; color: Qt.lighter(s.preenchimento, 1 + 0.5 * s.luz) }
        GradientStop { position: 1; color: s.preenchimento }
    }
    ShapePath {
        fillGradient: s.luz > 0 ? s._luz : null
        fillColor: Qt.rgba(s.preenchimento.r, s.preenchimento.g, s.preenchimento.b, s.preenchimento.a * s.superficie)
        strokeColor: s.espessura > 0 && s.traco >= 1
            ? Qt.rgba(s.borda.r + (s.corTraco.r - s.borda.r) * s.realce, s.borda.g + (s.corTraco.g - s.borda.g) * s.realce,
                      s.borda.b + (s.corTraco.b - s.borda.b) * s.realce, s.borda.a + (1 - s.borda.a) * s.realce)
            : "transparent"
        strokeWidth: s.espessura
        joinStyle: ShapePath.MiterJoin
        PathPolyline { path: s.pontos }
    }
    ShapePath {
        fillColor: "transparent"
        strokeColor: s.traco > 0 && s.traco < 1 ? s.corTraco : "transparent"
        strokeWidth: Math.max(1, s.espessura)
        joinStyle: ShapePath.MiterJoin
        capStyle: ShapePath.FlatCap
        PathMultiline { paths: s._parciais }
    }

    Repeater {
        model: s.traco > 0 && s.traco < 1 ? 2 : 0
        Rectangle {
            required property int index
            readonly property var lista: s._parciais[index]
            readonly property point ponta: lista.length ? lista[lista.length - 1] : Qt.point(0, 0)
            x: ponta.x - 2; y: ponta.y - 2
            width: 4; height: 4
            color: Tema.texto
            Rectangle { anchors.centerIn: parent; width: 12; height: 12; radius: 6; color: Tema.alfa(s.corTraco, 0.35) }
        }
    }
}

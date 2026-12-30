//! Pintura do editor de código: só as linhas (e colunas) visíveis. Fundos, seleção e
//! sublinhados saem antes do texto para caberem no mesmo lote; o cursor por cima.
use super::canvas::Layered;
use super::field::caret_on;
use crate::code::lines::{advance, char_cols};
use crate::code::TokenStyle;
use crate::color::Color;
use crate::element::DecorationKind;
use crate::geometry::{Corners, Rect};
use crate::gfx::Quad;
use crate::style::TextStyle;
use crate::tree::code::line_col;
use crate::tree::node::{CodeNode, Node};
use std::fmt::Write;
use std::ops::Range;
use std::time::Instant;

const SCROLLBAR_W: f32 = 4.0;

/// Grade já escalada e a janela visível dela. "Linha" aqui é a de tela: com quebra, um pedaço
/// da linha do texto.
struct Grid {
    /// x da coluna 0 e y do topo da linha 0 (com a rolagem).
    x0: f32,
    y0: f32,
    cw: f32,
    lh: f32,
    /// Deslocamento do texto dentro da linha.
    dy: f32,
    text_h: f32,
    /// Linhas e colunas visíveis (fim exclusivo).
    lines: Range<usize>,
    cols: Range<usize>,
}

impl Grid {
    fn line_top(&self, line: usize) -> f32 {
        self.y0 + line as f32 * self.lh
    }

    fn x(&self, col: usize) -> f32 {
        self.x0 + col as f32 * self.cw
    }
}

/// Variações da fonte base (normal, itálico, negrito, os dois), feitas uma vez por quadro.
struct Fonts([TextStyle; 4]);

impl Fonts {
    fn new(base: &TextStyle) -> Self {
        let v = |bold: bool, italic: bool| {
            let mut s = base.clone();
            if bold {
                s.font.weight = s.font.weight.max(600);
            }
            s.font.italic |= italic;
            s
        };
        Self([v(false, false), v(false, true), v(true, false), v(true, true)])
    }

    fn get(&self, s: Option<TokenStyle>) -> &TextStyle {
        let (b, i) = s.map_or((false, false), |s| (s.bold, s.italic));
        &self.0[usize::from(b) * 2 + usize::from(i)]
    }
}

/// Retângulos (linha, coluna inicial, coluna final, inclui a quebra do texto) de `r`
/// restritos às linhas visíveis.
fn spans<'a>(c: &'a CodeNode, r: Range<usize>, lines: Range<usize>) -> impl Iterator<Item = (usize, usize, usize, bool)> + 'a {
    let (l0, c0) = line_col(c, r.start);
    let (l1, c1) = line_col(c, r.end);
    let rows = c.rows();
    let tab = c.data.tab;
    (l0.max(lines.start)..(l1 + 1).min(lines.end)).map(move |line| {
        let a = if line == l0 { c0 } else { 0 };
        let b = if line == l1 { c1 } else { crate::code::lines::line_cols(rows.text(line), tab) };
        (line, a, b, line < l1 && rows.is_last(line))
    })
}

pub(super) fn paint_code<V>(out: &mut Layered<'_>, n: &Node<V>, c: &CodeNode, focused: bool, now: Instant, opacity: f32, text: &TextStyle) {
    let d = &c.data;
    let snap = &d.snap;
    let rows = c.rows();
    let k = n.paint_scale;
    let content = n.content;
    let vis = content.intersect(&n.clip);
    if vis.size.width <= 0.0 || vis.size.height <= 0.0 || c.line_h <= 0.0 {
        return;
    }
    let (cw, lh, gw, pad) = (c.cell_w * k, c.line_h * k, c.gutter_w * k, d.padding * k);
    let text_left = content.origin.x + gw;
    // Rolagem suave: no meio da animação, o que está na tela é `anim.at(now)`.
    let scroll = c.anim.map_or(c.scroll, |a| a.at(now));
    let x0 = text_left + pad - scroll.0 * k;
    let y0 = content.origin.y + pad - scroll.1 * k;
    let first = ((vis.origin.y - y0) / lh).floor().max(0.0) as usize;
    let last = (((vis.bottom() - y0) / lh).ceil().max(0.0) as usize).min(rows.len());
    let col_first = ((vis.origin.x.max(text_left) - x0) / cw).floor().max(0.0) as usize;
    let col_last = ((vis.right() - x0) / cw).ceil().max(0.0) as usize + 1;
    let g = Grid { x0, y0, cw, lh, dy: (lh - c.text_h * k) / 2.0, text_h: c.text_h * k, lines: first..last, cols: col_first..col_last };
    let fade = |col: Color| col.fade(opacity);
    let (caret_line, caret_col) = line_col(c, d.caret);
    let sel = d.caret.min(d.anchor)..d.caret.max(d.anchor);
    let area = Rect::new(text_left, vis.origin.y, (vis.right() - text_left).max(0.0), vis.size.height).intersect(&vis);

    out.push_clip(area);
    if focused && sel.is_empty() && g.lines.contains(&caret_line) && !d.colors.current_line.is_transparent() {
        let r = Rect::new(area.origin.x, g.line_top(caret_line), area.size.width, lh);
        out.quad(&Quad { rect: r, fill: fade(d.colors.current_line), ..Quad::default() });
    }
    let block = |out: &mut Layered<'_>, r: Range<usize>, color: Color, round: f32| {
        for (line, a, b, more) in spans(c, r, g.lines.clone()) {
            let w = (b - a) as f32 * cw + if more { cw * 0.6 } else { 0.0 };
            if w > 0.0 {
                let rect = Rect::new(g.x(a), g.line_top(line), w, lh);
                out.quad(&Quad { rect, fill: fade(color), radius: Corners::all(round * k), ..Quad::default() });
            }
        }
    };
    for &col in &d.rulers {
        if g.cols.contains(&col) && !d.colors.ruler.is_transparent() {
            let r = Rect::new(g.x(col), area.origin.y, k.max(1.0), area.size.height);
            out.quad(&Quad { rect: r, fill: fade(d.colors.ruler), ..Quad::default() });
        }
    }
    if d.indent_guides && !d.colors.indent_guide.is_transparent() {
        indent_guides(out, c, &g, fade(d.colors.indent_guide), k);
    }
    for dec in d.decorations.iter().filter(|x| x.kind == DecorationKind::Background) {
        block(out, dec.range.clone(), dec.color, 2.0);
    }
    if !sel.is_empty() {
        block(out, sel.clone(), d.colors.selection, 0.0);
    }
    for dec in d.decorations.iter().filter(|x| x.kind == DecorationKind::Underline) {
        for (line, a, b, _) in spans(c, dec.range.clone(), g.lines.clone()) {
            let w = ((b.max(a + 1) - a) as f32 * cw).max(cw);
            let y = g.line_top(line) + g.dy + g.text_h - 0.5 * k;
            let rect = Rect::new(g.x(a), y, w, (1.5 * k).max(1.0));
            out.quad(&Quad { rect, fill: fade(dec.color), ..Quad::default() });
        }
    }
    if d.show_whitespace && !d.colors.whitespace.is_transparent() {
        whitespace(out, c, &g, fade(d.colors.whitespace), k);
    }
    let fonts = Fonts::new(text);
    if snap.text.is_empty() {
        if !d.placeholder.is_empty() {
            let r = Rect::new(g.x(0), g.line_top(0) + g.dy, area.size.width, g.text_h);
            out.text(&d.placeholder, &fonts.0[0], r, None, fade(d.colors.placeholder));
        }
    } else {
        for line in g.lines.clone() {
            draw_line(out, c, &g, &fonts, line, opacity);
        }
    }
    // Cursor suave: `(coluna, linha)` fracionários vindos do componente; senão, a célula exata.
    let (cx_col, cy_line) = d.smooth_caret.unwrap_or((caret_col as f32, caret_line as f32));
    let caret_row = cy_line.floor().max(0.0) as usize;
    if focused && caret_on(d.epoch, now) && (g.lines.contains(&caret_line) || g.lines.contains(&caret_row)) {
        let r = Rect::new(g.x0 + cx_col * g.cw - 0.5 * k, g.y0 + cy_line * g.lh + g.dy - k, (2.0 * k).max(1.5), g.text_h + 2.0 * k);
        out.quad(&Quad { rect: r, fill: fade(d.colors.caret), ..Quad::default() });
    }
    out.pop_clip();

    if d.gutter && gw > 0.0 {
        let gutter = Rect::new(content.origin.x, vis.origin.y, gw, vis.size.height).intersect(&vis);
        out.push_clip(gutter);
        if !d.colors.gutter.is_transparent() {
            out.quad(&Quad { rect: gutter, fill: fade(d.colors.gutter), ..Quad::default() });
        }
        let marks = &d.line_markers;
        for (line, src) in g.lines.clone().map(|r| (r, rows.line_of(r))) {
            // Última marca da linha (o componente põe a mais grave por último).
            let end = marks.partition_point(|m| m.0 <= src);
            let Some(&(_, color)) = end.checked_sub(1).map(|i| &marks[i]).filter(|m| m.0 == src) else { continue };
            let h = lh * 0.7;
            let r = Rect::new(content.origin.x + cw * 0.3, g.line_top(line) + (lh - h) / 2.0, (3.0 * k).max(2.0), h);
            out.quad(&Quad { rect: r, fill: fade(color), radius: Corners::all(1.5 * k), ..Quad::default() });
        }
        let mut num = String::with_capacity(8);
        let caret_src = rows.line_of(caret_line);
        // O número só aparece no primeiro pedaço de uma linha quebrada.
        for (line, src) in g.lines.clone().filter(|r| rows.is_first(*r)).map(|r| (r, rows.line_of(r))) {
            num.clear();
            let _ = write!(num, "{}", src + 1);
            let x = content.origin.x + gw - cw - num.len() as f32 * cw;
            let r = Rect::new(x, g.line_top(line) + g.dy, num.len() as f32 * cw, g.text_h);
            let color = if src == caret_src { d.colors.line_number_active } else { d.colors.line_number };
            out.text(&num, &fonts.0[0], r, None, fade(color));
        }
        out.pop_clip();
    }

    // Barras de rolagem finas (só indicam; a roda rola).
    let bar = fade(d.colors.scrollbar);
    if c.max.1 > 0.0 {
        let h = content.size.height;
        let thumb = (h * h / (h + c.max.1 * k)).max(16.0).min(h);
        let y = content.origin.y + (h - thumb) * (scroll.1 / c.max.1);
        let r = Rect::new(content.right() - SCROLLBAR_W - 2.0, y, SCROLLBAR_W, thumb);
        out.quad(&Quad { rect: r, fill: bar, radius: Corners::all(SCROLLBAR_W / 2.0), ..Quad::default() });
    }
    if c.max.0 > 0.0 {
        let w = (content.right() - text_left).max(0.0);
        let thumb = (w * w / (w + c.max.0 * k)).max(16.0).min(w);
        let x = text_left + (w - thumb) * (scroll.0 / c.max.0);
        let r = Rect::new(x, content.bottom() - SCROLLBAR_W - 2.0, thumb, SCROLLBAR_W);
        out.quad(&Quad { rect: r, fill: bar, radius: Corners::all(SCROLLBAR_W / 2.0), ..Quad::default() });
    }
}

/// Linhas a olhar adiante para achar a indentação de uma linha em branco.
const BLANK_LOOKAHEAD: usize = 200;

/// Colunas de espaço no começo da linha; `None` se ela é toda em branco.
fn indent_of(line: &str, tab: usize) -> Option<usize> {
    let mut col = 0;
    for ch in line.chars() {
        match ch {
            ' ' | '\t' => col = advance(col, ch, tab),
            _ => return Some(col),
        }
    }
    None
}

/// Guias de indentação: uma linha fina em cada nível (`tab` colunas) do espaço inicial.
/// Linha em branco usa a indentação da próxima linha com texto.
fn indent_guides(out: &mut Layered<'_>, c: &CodeNode, g: &Grid, color: Color, k: f32) {
    let snap = &c.data.snap;
    let tab = c.data.tab.max(1);
    // (até que linha vale, indentação) da última procura adiante.
    let mut ahead: Option<(usize, usize)> = None;
    let rows = c.rows();
    // Só o primeiro pedaço de uma linha quebrada tem indentação.
    for (row, line) in g.lines.clone().filter(|r| rows.is_first(*r)).map(|r| (r, rows.line_of(r))) {
        let indent = match indent_of(snap.line(line), tab) {
            Some(n) => n,
            None => match ahead.filter(|a| a.0 > line) {
                Some(a) => a.1,
                None => {
                    let end = (line + BLANK_LOOKAHEAD).min(snap.line_count());
                    let found = (line + 1..end).find_map(|l| indent_of(snap.line(l), tab).map(|n| (l, n)));
                    let (until, n) = found.unwrap_or((end, 0));
                    ahead = Some((until, n));
                    n
                }
            },
        };
        let mut col = 0;
        while col < indent {
            if g.cols.contains(&col) {
                let r = Rect::new(g.x(col), g.line_top(row), k.max(1.0), g.lh);
                out.quad(&Quad { rect: r, fill: color, ..Quad::default() });
            }
            col += tab;
        }
    }
}

/// Espaços viram pontos e tabs, um traço com ponta, no meio da célula.
fn whitespace(out: &mut Layered<'_>, c: &CodeNode, g: &Grid, color: Color, k: f32) {
    let rows = c.rows();
    let tab = c.data.tab;
    let dot = (2.0 * k).max(1.5);
    for line in g.lines.clone() {
        let mid = g.line_top(line) + g.lh / 2.0;
        let mut col = 0;
        for ch in rows.text(line).chars() {
            if col >= g.cols.end {
                break;
            }
            let next = advance(col, ch, tab);
            if col >= g.cols.start {
                if ch == ' ' {
                    let r = Rect::new(g.x(col) + (g.cw - dot) / 2.0, mid - dot / 2.0, dot, dot);
                    out.quad(&Quad { rect: r, fill: color, radius: Corners::all(dot / 2.0), ..Quad::default() });
                } else if ch == '\t' {
                    let (x0, x1) = (g.x(col) + g.cw * 0.2, g.x(next) - g.cw * 0.2);
                    if x1 > x0 {
                        let th = k.max(1.0);
                        out.quad(&Quad { rect: Rect::new(x0, mid - th / 2.0, x1 - x0, th), fill: color, ..Quad::default() });
                        let head = (3.0 * k).max(2.0);
                        out.quad(&Quad { rect: Rect::new(x1 - th, mid - head, th, head * 2.0), fill: color, ..Quad::default() });
                    }
                }
            }
            col = next;
        }
    }
}

/// Uma linha: trechos de cada ficha (e os vãos em texto comum) na ordem, cada um
/// cortado nas colunas visíveis.
fn draw_line(out: &mut Layered<'_>, c: &CodeNode, g: &Grid, fonts: &Fonts, line: usize, opacity: f32) {
    let d = &c.data;
    let snap = &d.snap;
    let r = c.rows().range(line);
    if r.is_empty() {
        return;
    }
    let toks = snap.tokens();
    let mut ti = toks.partition_point(|t| (t.end as usize) <= r.start);
    let mut pos = r.start;
    let mut col = 0usize;
    let y = g.line_top(line) + g.dy;
    let run = |out: &mut Layered<'_>, range: Range<usize>, style: Option<TokenStyle>, col: &mut usize| {
        let color = style.map_or(d.colors.text, |s| s.color).fade(opacity);
        draw_run(out, &snap.text[range], col, d.tab, g, y, fonts.get(style), color);
    };
    while let Some(t) = toks.get(ti).filter(|t| (t.start as usize) < r.end) {
        if col > g.cols.end {
            return;
        }
        let ts = (t.start as usize).max(r.start);
        let te = (t.end as usize).min(r.end);
        if ts > pos {
            run(out, pos..ts, None, &mut col);
        }
        run(out, ts..te, d.syntax.style(t.kind), &mut col);
        pos = te;
        if (t.end as usize) > r.end {
            break;
        }
        ti += 1;
    }
    if pos < r.end && col <= g.cols.end {
        run(out, pos..r.end, None, &mut col);
    }
}

/// Desenha `s` a partir da coluna `*col` (avança-a): pedaços estreitos contíguos num
/// texto só; tab pula; caractere largo vai sozinho na sua coluna. Só o que cai nas
/// colunas visíveis é emitido.
#[allow(clippy::too_many_arguments)]
fn draw_run(out: &mut Layered<'_>, s: &str, col: &mut usize, tab: usize, g: &Grid, y: f32, style: &TextStyle, color: Color) {
    let mut piece: Option<(usize, usize)> = None; // (byte inicial, coluna inicial)
    let flush = |out: &mut Layered<'_>, from: Option<(usize, usize)>, to: usize| {
        let Some((b, c0)) = from else { return };
        emit(out, &s[b..to], c0, g, y, style, color);
    };
    for (b, ch) in s.char_indices() {
        if *col > g.cols.end {
            flush(out, piece.take(), b);
            *col = usize::MAX / 2;
            return;
        }
        let w = char_cols(ch);
        if ch == '\t' || w == 2 {
            flush(out, piece.take(), b);
            if ch != '\t' && g.cols.contains(col) {
                emit(out, &s[b..b + ch.len_utf8()], *col, g, y, style, color);
            }
        } else if piece.is_none() {
            piece = Some((b, *col));
        }
        *col = advance(*col, ch, tab);
    }
    flush(out, piece.take(), s.len());
}

/// Emite `s` (estreito, uma coluna por caractere) na coluna `c0`, cortado às colunas
/// visíveis; pedaços só de espaço não viram chamada.
fn emit(out: &mut Layered<'_>, s: &str, c0: usize, g: &Grid, y: f32, style: &TextStyle, color: Color) {
    let mut start = 0;
    let mut c = c0;
    if c0 < g.cols.start {
        for (b, ch) in s.char_indices() {
            if c >= g.cols.start {
                start = b;
                break;
            }
            c += char_cols(ch);
            start = b + ch.len_utf8();
        }
    }
    let mut end = start;
    let mut ce = c;
    for (b, ch) in s[start..].char_indices() {
        if ce >= g.cols.end {
            break;
        }
        ce += char_cols(ch);
        end = start + b + ch.len_utf8();
    }
    let piece = &s[start..end];
    if piece.trim().is_empty() {
        return;
    }
    let r = Rect::new(g.x(c), y, (ce - c) as f32 * g.cw, g.text_h);
    out.text(piece, style, r, None, color);
}

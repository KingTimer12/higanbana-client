//! Pintura do texto fluido (text area / editor rico): só os parágrafos visíveis, em
//! três passadas para caber em poucos lotes — fundos (blocos de código, citação,
//! seleção, marca-texto, caixas de tarefa), texto, e por cima sublinhados, riscos e
//! o cursor.
use super::canvas::Layered;
use super::field::caret_on;
use crate::color::Color;
use crate::geometry::{Corners, Rect};
use crate::gfx::Quad;
use crate::rich::layout::{block_style, Placed, VLine, INDENT_W};
use crate::rich::BlockKind;
use crate::style::TextStyle;
use crate::tree::node::{FlowNode, Node};
use std::time::Instant;

const SCROLLBAR_W: f32 = 4.0;
/// Lado da caixa de tarefa (layout).
const TODO_BOX: f32 = 14.0;

/// Conversão layout → janela.
struct Map {
    ox: f32,
    oy: f32,
    k: f32,
}

impl Map {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(self.ox + x * self.k, self.oy + y * self.k, w * self.k, h * self.k)
    }
}

fn scaled(s: &TextStyle, k: f32) -> TextStyle {
    if k == 1.0 { s.clone() } else { TextStyle { size: s.size * k, ..s.clone() } }
}

/// Linhas de `pl` dentro da faixa vertical `ys` (layout).
fn visible_lines<'a>(pl: &'a Placed, ys: &std::ops::Range<f32>) -> impl Iterator<Item = &'a VLine> + 'a {
    let (a, b) = (ys.start, ys.end);
    pl.layout.lines.iter().filter(move |l| pl.y + l.y + l.h >= a && pl.y + l.y <= b)
}

/// `inherited`: cor de texto do ponto da árvore, usada pelo texto só selecionável (que é um
/// `text(..)` com seleção); os editores têm a própria em `FlowColors`.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_flow<V>(out: &mut Layered<'_>, n: &Node<V>, f: &FlowNode, focused: bool, now: Instant, opacity: f32, base: &TextStyle, inherited: Color) {
    let d = &f.data;
    let selectable = d.selectable.is_some();
    let plain = if selectable { inherited } else { d.colors.text };
    let Some(l) = f.layout.as_ref() else { return };
    let k = n.paint_scale;
    let content = n.content;
    let vis = content.intersect(&n.clip);
    if vis.size.width <= 0.0 || vis.size.height <= 0.0 {
        return;
    }
    // `base` chega escalado; o layout trabalha no tamanho lógico.
    let logical = TextStyle { size: base.size / k.max(1e-6), ..base.clone() };
    let (px, py) = d.padding;
    let m = Map { ox: content.origin.x + px * k, oy: content.origin.y + (py - f.scroll) * k, k };
    let ys = ((vis.origin.y - m.oy) / k)..((vis.bottom() - m.oy) / k);
    let fade = |c: Color| c.fade(opacity);
    let c = &d.colors;
    let rich = d.settings.rich;
    let text = &d.doc.text;
    let first = l.first_visible(ys.start);
    let paras = || l.paras[first..].iter().enumerate().map(move |(i, pl)| (first + i, pl)).take_while(|(_, pl)| pl.box_y <= ys.end);
    let kind_of = |p: usize| l.paras.get(p).map(|x| x.block.kind);

    out.push_clip(vis);

    // 1) Fundos.
    if rich {
        for (p, pl) in paras() {
            let indent = pl.block.indent as f32 * INDENT_W;
            match pl.block.kind {
                BlockKind::CodeBlock => {
                    let top = p == 0 || kind_of(p - 1) != Some(BlockKind::CodeBlock);
                    let bottom = kind_of(p + 1) != Some(BlockKind::CodeBlock);
                    let r = 6.0 * k;
                    let radius = Corners { top_left: if top { r } else { 0.0 }, top_right: if top { r } else { 0.0 }, bottom_left: if bottom { r } else { 0.0 }, bottom_right: if bottom { r } else { 0.0 } };
                    let rect = m.rect(indent, pl.box_y, l.width - indent, pl.box_h);
                    out.quad(&Quad { rect, fill: fade(c.code_block_bg), radius, ..Quad::default() });
                }
                BlockKind::Quote => {
                    let next_quote = kind_of(p + 1) == Some(BlockKind::Quote);
                    let h = if next_quote { l.paras[p + 1].box_y - pl.box_y } else { pl.box_h };
                    let rect = m.rect(indent + 2.0, pl.box_y, 3.0, h);
                    out.quad(&Quad { rect, fill: fade(c.quote_bar), radius: Corners::all(1.5 * k), ..Quad::default() });
                }
                BlockKind::Todo(done) => {
                    let line = &pl.layout.lines[0];
                    let y = pl.y + line.y + (line.h - TODO_BOX) / 2.0;
                    let rect = m.rect(pl.x - INDENT_W + 3.0, y, TODO_BOX, TODO_BOX);
                    let (fill, border) = if done { (c.checked, c.checked) } else { (Color::TRANSPARENT, c.checkbox) };
                    out.quad(&Quad { rect, fill: fade(fill), border: fade(border), border_width: 1.5 * k, radius: Corners::all(3.0 * k), ..Quad::default() });
                }
                _ => {}
            }
        }
    }
    let sel = d.caret.min(d.anchor)..d.caret.max(d.anchor);
    // Sem o foco, a seleção de um texto solto some (como no navegador); a de um editor fica.
    if !sel.is_empty() && (focused || !selectable) {
        let mut rects = Vec::new();
        l.selection_rects(text, sel.clone(), ys.clone(), &mut rects);
        for (x, y, w, h) in rects {
            out.quad(&Quad { rect: m.rect(x, y, w, h), fill: fade(c.selection), ..Quad::default() });
        }
    }
    if rich {
        for (_, pl) in paras() {
            for line in visible_lines(pl, &ys) {
                for pc in &line.pieces {
                    let bg = pc.attrs.background.or(pc.attrs.code.then_some(c.code_bg)).filter(|_| pl.block.kind != BlockKind::CodeBlock);
                    if let Some(bg) = bg {
                        let pad = if pc.attrs.code { 2.0 } else { 0.0 };
                        let ty = pl.y + line.y + (line.h - pc.text_h) / 2.0;
                        let rect = m.rect(pl.x + line.dx + pc.x - pad, ty - 1.0, pc.w + 2.0 * pad, pc.text_h + 2.0);
                        out.quad(&Quad { rect, fill: fade(bg), radius: Corners::all(3.0 * k), ..Quad::default() });
                    }
                }
            }
        }
    }

    // 2) Texto.
    if text.is_empty() {
        if !d.placeholder.is_empty() {
            let pl = &l.paras[0];
            let line = &pl.layout.lines[0];
            let st = block_style(&logical, pl.block.kind, &d.settings);
            let th = pl.layout.text_h;
            let r = m.rect(pl.x, pl.y + (line.h - th) / 2.0, l.width - pl.x, th);
            out.text(&d.placeholder, &scaled(&st, k), r, Some(r.size.width), fade(c.placeholder));
        }
    } else {
        for (p, pl) in paras() {
            let done = matches!(pl.block.kind, BlockKind::Todo(true));
            let base_color = match pl.block.kind {
                _ if !rich => plain,
                BlockKind::Quote => c.quote_text,
                BlockKind::Todo(true) => c.done_text,
                _ => c.text,
            };
            if rich {
                let first_line = &pl.layout.lines[0];
                let bst = block_style(&logical, pl.block.kind, &d.settings);
                let ty = pl.y + first_line.y + (first_line.h - pl.layout.text_h) / 2.0;
                if let Some(mk) = &pl.marker {
                    let r = m.rect(pl.x - INDENT_W + 4.0, ty, INDENT_W - 4.0, pl.layout.text_h);
                    out.text(mk, &scaled(&bst, k), r, None, fade(c.marker));
                }
                if done {
                    let r = m.rect(pl.x - INDENT_W + 5.0, pl.y + first_line.y + (first_line.h - TODO_BOX) / 2.0 - 1.0, TODO_BOX, TODO_BOX);
                    let st = TextStyle { size: 11.0 * k, ..scaled(&bst, k) };
                    out.text("✓", &st, r, None, fade(Color::WHITE));
                }
            }
            let _ = p;
            for line in visible_lines(pl, &ys) {
                for pc in &line.pieces {
                    let s = &text[pl.start + pc.range.start..pl.start + pc.range.end];
                    if s.trim().is_empty() {
                        continue;
                    }
                    let color = match (&pc.attrs.color, &pc.attrs.link) {
                        (Some(col), _) if rich => *col,
                        (_, Some(_)) if rich => c.link,
                        _ => base_color,
                    };
                    let ty = pl.y + line.y + (line.h - pc.text_h) / 2.0;
                    let r = m.rect(pl.x + line.dx + pc.x, ty, pc.w + 1.0, pc.text_h);
                    out.text(s, &scaled(&pc.style, k), r, None, fade(color));
                }
            }
        }
    }

    // 3) Sublinhado, riscado e cursor por cima.
    if rich {
        for (_, pl) in paras() {
            let done = matches!(pl.block.kind, BlockKind::Todo(true));
            for line in visible_lines(pl, &ys) {
                for pc in &line.pieces {
                    let a = &pc.attrs;
                    let s = &text[pl.start + pc.range.start..pl.start + pc.range.end];
                    let w = if s.ends_with(' ') && pc.range.end == line.range.end { pc.w - 4.0 } else { pc.w };
                    let ty = pl.y + line.y + (line.h - pc.text_h) / 2.0;
                    let color = a.color.or(a.link.as_ref().map(|_| c.link)).unwrap_or(if done { c.done_text } else { c.text });
                    let x = pl.x + line.dx + pc.x;
                    if a.underline || a.link.is_some() {
                        let rect = m.rect(x, ty + pc.text_h * 0.92, w.max(0.0), 1.0);
                        out.quad(&Quad { rect, fill: fade(color), ..Quad::default() });
                    }
                    if a.strike || done {
                        let rect = m.rect(x, ty + pc.text_h * 0.55, w.max(0.0), 1.0);
                        out.quad(&Quad { rect, fill: fade(color), ..Quad::default() });
                    }
                }
            }
        }
    }
    if focused && !selectable && sel.is_empty() && caret_on(d.epoch, now) {
        let (x, y, h) = l.caret(text, d.caret.min(text.len()));
        let (p, _) = l.locate(d.caret.min(text.len()));
        let th = l.paras[p].layout.text_h.min(h);
        let rect = m.rect(x - 0.5, y + (h - th) / 2.0 - 1.0, 1.5_f32.max(1.5 / k), th + 2.0);
        out.quad(&Quad { rect, fill: fade(c.caret), ..Quad::default() });
    }
    out.pop_clip();

    if f.max > 0.0 {
        let h = content.size.height;
        let thumb = (h * h / (h + f.max * k)).max(16.0).min(h);
        let y = content.origin.y + (h - thumb) * (f.scroll / f.max);
        let r = Rect::new(content.right() - SCROLLBAR_W - 2.0, y, SCROLLBAR_W, thumb);
        out.quad(&Quad { rect: r, fill: fade(c.scrollbar), radius: Corners::all(SCROLLBAR_W / 2.0), ..Quad::default() });
    }
}

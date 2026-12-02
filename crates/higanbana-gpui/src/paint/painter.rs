//! Percorre a árvore posicionada e emite primitivas no `Canvas`.
use super::canvas::{Canvas, Layered};
use crate::color::{rgb, rgba, Color};
use crate::geometry::{Corners, Rect};
use crate::gfx::{Quad, ShaderFill};
use crate::layout::padding_box;
use crate::style::{Display, ObjectFit, Overflow, Style, TextStyle};
use crate::tree::node::{children, NodeKind};
use crate::tree::Tree;
use std::time::Instant;

/// Cor da barra de rolagem (neutra, funciona nos dois temas).
const SCROLLBAR: Color = rgba(0x8080_8080);
const SCROLLBAR_W: f32 = 4.0;
/// Shader que não compilou aparece assim, para não sumir sem aviso.
const SHADER_ERROR: Color = rgb(0xff00ff);

impl<V> Tree<V> {
    /// Pinta a árvore toda. Devolve quantas camadas extras foram abertas.
    pub fn paint(&self, canvas: &mut dyn Canvas) -> u32 {
        self.paint_at(canvas, Instant::now())
    }

    /// Pinta com o relógio dado (piscar do cursor). Overlays vão em camadas por cima.
    pub fn paint_at(&self, canvas: &mut dyn Canvas, now: Instant) -> u32 {
        let mut out = Layered::new(canvas);
        if !self.nodes.is_empty() {
            self.paint_node(&mut out, 0, 1.0, None, now);
        }
        for o in &self.overlays {
            out.new_layer();
            if let Some(c) = o.spec.backdrop {
                let rect = Rect::new(0.0, 0.0, self.viewport.width, self.viewport.height);
                out.quad(&Quad { rect, fill: c, ..Quad::default() });
            }
            self.paint_node(&mut out, o.root as usize, 1.0, None, now);
        }
        out.layers
    }

    /// Estilo de estado (desabilitado, foco, hover) aplicado sobre o base, se houver.
    fn state_style(&self, i: usize) -> Option<Style> {
        let n = &self.nodes[i];
        let x = n.interact.as_deref();
        if n.disabled {
            return x.and_then(|x| x.disabled_style.as_ref()).map(|f| f(n.style.clone()));
        }
        let mut s: Option<Style> = None;
        if let Some(f) = x.and_then(|x| x.focus_style.as_ref()).filter(|_| n.id.is_some() && n.id == self.focused) {
            s = Some(f(n.style.clone()));
        }
        if let Some(f) = n.hover.as_ref().filter(|_| self.is_hovered(i)) {
            s = Some(f(s.unwrap_or_else(|| n.style.clone())));
        }
        s
    }

    fn paint_node(&self, out: &mut Layered<'_>, i: usize, opacity: f32, text_color: Option<Color>, now: Instant) {
        let n = &self.nodes[i];
        if n.style.display == Display::None {
            return;
        }
        let state = self.state_style(i);
        let style: &Style = state.as_ref().unwrap_or(&n.style);
        let opacity = opacity * style.opacity;
        if opacity <= 0.0 {
            return;
        }
        // Cor de texto vinda de um ancestral em hover sobrepõe a herdada.
        // Um elemento que define a própria cor zera a sobreposição (já está em `n.text`).
        let text_color = match (state.is_some(), style.text.color, n.style.text.color) {
            (true, Some(c), _) => Some(c),
            (_, _, Some(_)) => None,
            _ => text_color,
        };
        let visible = n.clip.intersects(&n.rect);
        let k = n.paint_scale;
        if let Some(fill) = style.shader.as_deref() {
            if visible {
                paint_shader_box(out, style, fill, n.rect, opacity, k);
            }
        } else if visible && style.has_box() {
            let q = box_quad(style, n.rect, opacity);
            paint_box(out, style, q, n.rect, k);
        }
        if let Some(g) = style.gradient.as_ref().filter(|_| visible && style.shader.is_none()) {
            out.image(&super::gradient::ramp(g), n.rect, style.radius.map(|r| r * k), Color::WHITE.fade(opacity));
        }
        let scaled_text;
        let text_style = if k == 1.0 {
            &n.text
        } else {
            scaled_text = TextStyle { size: n.text.size * k, ..n.text.clone() };
            &scaled_text
        };
        if visible {
            match &n.kind {
                NodeKind::Image(src) => {
                    let cover = style.object_fit == ObjectFit::Cover;
                    if cover && (style.zoom.is_some() || style.radius != Corners::default()) {
                        // Recorte por uv: os cantos arredondados ficam na própria caixa.
                        let uv = super::shape::cover_uv((n.content.size.width, n.content.size.height), src.size(), style.zoom.unwrap_or(1.0));
                        out.image_uv(src, n.content, uv, style.radius.map(|r| r * k), Color::WHITE.fade(opacity));
                        return;
                    }
                    let dest = fit_rect(n.content, src.size(), style.object_fit);
                    if cover {
                        out.push_clip(n.content.intersect(&n.clip));
                    }
                    out.image(src, dest, style.radius.map(|r| r * k), Color::WHITE.fade(opacity));
                    if cover {
                        out.pop_clip();
                    }
                }
                NodeKind::Text(s) => {
                    let color = text_color.unwrap_or(n.text.color).fade(opacity);
                    let max_width = n.text.wrap.then_some(n.content.size.width + 0.5);
                    out.text(n.shown.as_deref().unwrap_or(s), text_style, n.content, max_width, color);
                }
                NodeKind::TextField(f) => {
                    let color = text_color.unwrap_or(n.text.color).fade(opacity);
                    let focused = n.id.is_some() && n.id == self.focused;
                    super::field::paint_field(out, n, f, focused, now, color, opacity, text_style);
                }
                NodeKind::Flow(f) => {
                    let focused = n.id.is_some() && n.id == self.focused;
                    super::flow::paint_flow(out, n, f, focused, now, opacity, text_style);
                }
                NodeKind::Code(c) => {
                    let focused = n.id.is_some() && n.id == self.focused;
                    super::code::paint_code(out, n, c, focused, now, opacity, text_style);
                }
                NodeKind::Icon(_, Some(src)) => {
                    let color = text_color.unwrap_or(n.text.color).fade(opacity);
                    out.image(src, n.content, Corners::default(), color);
                }
                NodeKind::Polygon(_, color, Some(src)) => out.image(src, n.content, Corners::default(), color.fade(opacity)),
                NodeKind::Icon(_, None) | NodeKind::Polygon(_, _, None) | NodeKind::Div => {}
            }
        }
        if n.end as usize == i + 1 {
            return;
        }
        let clips = style.overflow != Overflow::Visible;
        if clips {
            out.push_clip(padding_box(n));
        }
        for c in children(&self.nodes, i) {
            self.paint_node(out, c, opacity, text_color, now);
        }
        if clips {
            out.pop_clip();
        }
        if n.style.overflow.is_scroll() && n.scroll_max > 0.0 {
            let horizontal = n.style.overflow == Overflow::ScrollX;
            out.quad(&scrollbar(n.rect, n.scroll_max, self.scroll_offset_of(i), opacity, horizontal));
        }
    }

    fn scroll_offset_of(&self, i: usize) -> f32 {
        self.nodes[i].id.and_then(|id| self.offsets.get(&id).copied()).unwrap_or(0.0)
    }
}

/// Quad da caixa (com a borda tracejada em quads à parte, se for o caso).
fn paint_box(out: &mut Layered<'_>, style: &Style, mut q: Quad, rect: Rect, k: f32) {
    if style.border_dashed && q.border_width > 0.0 {
        for d in dash_quads(rect, q.border_width, q.border) {
            out.quad(&scaled(d, k));
        }
        q.border_width = 0.0;
    }
    out.quad(&scaled(q, k));
}

/// Caixa com shader no lugar do fundo: sombra (entra no backdrop) → shader → borda.
/// Shader com erro vira um quad magenta com os mesmos cantos.
fn paint_shader_box(out: &mut Layered<'_>, style: &Style, fill: &ShaderFill, rect: Rect, opacity: f32, k: f32) {
    let q = box_quad(style, rect, opacity);
    if style.shadow.is_some_and(|s| !s.color.is_transparent()) {
        let shadow = Quad { fill: Color::TRANSPARENT, border: Color::TRANSPARENT, border_width: 0.0, ..q };
        out.quad(&scaled(shadow, k));
    }
    let radius = style.radius.map(|r| r * k);
    if fill.shader.has_error() {
        out.quad(&Quad { rect, fill: SHADER_ERROR.fade(opacity), radius, ..Quad::default() });
    } else {
        out.shader(rect, radius, fill, opacity);
    }
    if q.border_width > 0.0 && !q.border.is_transparent() {
        let border = Quad { fill: Color::TRANSPARENT, shadow: Color::TRANSPARENT, shadow_blur: 0.0, ..q };
        paint_box(out, style, border, rect, k);
    }
}

fn box_quad(s: &Style, rect: Rect, opacity: f32) -> Quad {
    let shadow = s.shadow.unwrap_or_default();
    Quad {
        rect,
        fill: s.background.unwrap_or(Color::TRANSPARENT).fade(opacity),
        border: s.border_color.fade(opacity),
        border_width: s.border_width,
        radius: s.radius,
        shadow: shadow.color.fade(opacity),
        shadow_blur: shadow.blur,
    }
}

/// Polegar proporcional à fração visível, na borda direita do contêiner.
/// Retângulo da imagem `(w, h)` dentro de `content` segundo o encaixe.
fn fit_rect(content: Rect, (w, h): (u32, u32), fit: ObjectFit) -> Rect {
    if fit == ObjectFit::Fill || w == 0 || h == 0 {
        return content;
    }
    let (cw, ch) = (content.size.width, content.size.height);
    let (sx, sy) = (cw / w as f32, ch / h as f32);
    let s = if fit == ObjectFit::Contain { sx.min(sy) } else { sx.max(sy) };
    let (iw, ih) = (w as f32 * s, h as f32 * s);
    Rect::new(content.origin.x + (cw - iw) / 2.0, content.origin.y + (ch - ih) / 2.0, iw, ih)
}

/// Raio, borda e sombra acompanham a escala do transform.
fn scaled(mut q: Quad, k: f32) -> Quad {
    if k != 1.0 {
        q.radius = q.radius.map(|r| r * k);
        q.border_width *= k;
        q.shadow_blur *= k;
    }
    q
}

fn scrollbar(rect: Rect, max: f32, offset: f32, opacity: f32, horizontal: bool) -> Quad {
    let len = if horizontal { rect.size.width } else { rect.size.height };
    let thumb = (len * len / (len + max)).max(16.0).min(len);
    let at = (len - thumb) * (offset / max);
    let r = if horizontal {
        Rect::new(rect.origin.x + at, rect.bottom() - SCROLLBAR_W - 2.0, thumb, SCROLLBAR_W)
    } else {
        Rect::new(rect.right() - SCROLLBAR_W - 2.0, rect.origin.y + at, SCROLLBAR_W, thumb)
    };
    Quad {
        rect: r,
        fill: SCROLLBAR.fade(opacity),
        radius: Corners::all(SCROLLBAR_W / 2.0),
        ..Quad::default()
    }
}

const DASH: f32 = 4.0;

/// Traços `(início, comprimento)` ao longo de `len`: 4 px cheios, 4 px vazios.
pub(crate) fn dash_segments(len: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut at = 0.0;
    while at < len {
        out.push((at, DASH.min(len - at)));
        at += DASH * 2.0;
    }
    out
}

/// Quads dos traços nos quatro lados de `rect` (borda de largura `w`).
pub(crate) fn dash_quads(rect: Rect, w: f32, color: Color) -> Vec<Quad> {
    let (x, y, rw, rh) = (rect.origin.x, rect.origin.y, rect.size.width, rect.size.height);
    let q = |r: Rect| Quad { rect: r, fill: color, ..Quad::default() };
    let mut out = Vec::new();
    for (a, l) in dash_segments(rw) {
        out.push(q(Rect::new(x + a, y, l, w)));
        out.push(q(Rect::new(x + a, y + rh - w, l, w)));
    }
    for (a, l) in dash_segments(rh) {
        out.push(q(Rect::new(x, y + a, w, l)));
        out.push(q(Rect::new(x + rw - w, y + a, w, l)));
    }
    out
}

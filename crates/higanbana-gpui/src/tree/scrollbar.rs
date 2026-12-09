//! Barras de rolagem: geometria (a mesma para pintar e para o hit test), arraste do
//! polegar e clique na trilha (pula uma página). Só contêineres que de fato transbordam
//! têm barra; o hit test só roda no `mouse_down`, subindo do nó sob o mouse.
use super::Tree;
use crate::element::ElementId;
use crate::geometry::{Point, Rect};
use crate::style::Overflow;

/// Espessura pintada, folga até a borda e faixa sensível ao mouse.
pub(crate) const BAR_W: f32 = 4.0;
const BAR_PAD: f32 = 2.0;
const HIT_W: f32 = 10.0;
const MIN_THUMB: f32 = 16.0;

/// Barra de um eixo: polegar pintado e trilha (faixa de hit) no eixo `horizontal`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bar {
    /// Faixa sensível ao clique ao longo da borda.
    pub track: Rect,
    /// Polegar pintado.
    pub thumb: Rect,
    /// Início e comprimento da trilha, e comprimento do polegar, no eixo da barra.
    pub start: f32,
    pub len: f32,
    pub thumb_len: f32,
    pub horizontal: bool,
}

impl Bar {
    /// Deslocamento para o polegar começar em `pos − grab` (arraste), preso em `[0, max]`.
    pub fn offset_at(&self, pos: f32, grab: f32, max: f32) -> f32 {
        let room = self.len - self.thumb_len;
        if room <= 0.0 {
            return 0.0;
        }
        ((pos - grab - self.start) / room).clamp(0.0, 1.0) * max
    }

    /// Início do polegar no eixo.
    pub fn thumb_start(&self) -> f32 {
        if self.horizontal { self.thumb.origin.x } else { self.thumb.origin.y }
    }
}

/// Geometria da barra de `rect` com rolagem `offset` de `max`. `corner` encurta a trilha
/// (canto ocupado pela outra barra num `ScrollXY`).
pub(crate) fn bar(rect: Rect, max: f32, offset: f32, horizontal: bool, corner: f32) -> Bar {
    let (start, full) = if horizontal { (rect.origin.x, rect.size.width) } else { (rect.origin.y, rect.size.height) };
    let len = (full - corner).max(0.0);
    let thumb_len = (len * full / (full + max)).max(MIN_THUMB).min(len);
    let at = if max > 0.0 { (len - thumb_len) * (offset / max).clamp(0.0, 1.0) } else { 0.0 };
    let (thumb, track) = if horizontal {
        let y = rect.bottom() - BAR_W - BAR_PAD;
        (Rect::new(start + at, y, thumb_len, BAR_W), Rect::new(start, rect.bottom() - HIT_W, len, HIT_W))
    } else {
        let x = rect.right() - BAR_W - BAR_PAD;
        (Rect::new(x, start + at, BAR_W, thumb_len), Rect::new(rect.right() - HIT_W, start, HIT_W, len))
    };
    Bar { track, thumb, start, len, thumb_len, horizontal }
}

/// Arraste em curso: contêiner (índice com o id para revalidar após reconstrução),
/// eixo e onde o polegar foi pego.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Drag {
    pub node: u32,
    pub id: ElementId,
    pub horizontal: bool,
    pub grab: f32,
}

impl<V> Tree<V> {
    /// Barras do contêiner `i` que transbordam: `(vertical, horizontal)`.
    pub(crate) fn bars(&self, i: usize) -> (Option<Bar>, Option<Bar>) {
        let n = &self.nodes[i];
        let (vmax, hmax) = match n.style.overflow {
            Overflow::Scroll => (n.scroll_max, 0.0),
            Overflow::ScrollX => (0.0, n.scroll_max),
            Overflow::ScrollXY => (n.scroll_max, n.scroll_max_x),
            _ => return (None, None),
        };
        let corner = if vmax > 0.0 && hmax > 0.0 { BAR_W + BAR_PAD } else { 0.0 };
        let v = (vmax > 0.0).then(|| bar(n.rect, vmax, self.axis_offset(i, false), false, corner));
        let h = (hmax > 0.0).then(|| bar(n.rect, hmax, self.axis_offset(i, true), true, corner));
        (v, h)
    }

    /// Rolagem máxima do nó `i` no eixo dado (0 se ele não rola nesse eixo).
    pub(crate) fn axis_max(&self, i: usize, horizontal: bool) -> f32 {
        let n = &self.nodes[i];
        match (n.style.overflow, horizontal) {
            (Overflow::Scroll, false) | (Overflow::ScrollX, true) | (Overflow::ScrollXY, false) => n.scroll_max,
            (Overflow::ScrollXY, true) => n.scroll_max_x,
            _ => 0.0,
        }
    }

    /// Deslocamento atual do nó `i` no eixo dado.
    pub(crate) fn axis_offset(&self, i: usize, horizontal: bool) -> f32 {
        let n = &self.nodes[i];
        let map = if horizontal && n.style.overflow == Overflow::ScrollXY { &self.offsets_x } else { &self.offsets };
        n.id.and_then(|id| map.get(&id).copied()).unwrap_or(0.0)
    }

    /// Grava o deslocamento do nó `i` num eixo, preso ao máximo, sem reposicionar.
    /// `true` se mudou (e marca `scroll_rerender` se o contêiner pede).
    pub(crate) fn set_axis_offset(&mut self, i: usize, horizontal: bool, value: f32) -> bool {
        let max = self.axis_max(i, horizontal);
        let n = &self.nodes[i];
        let Some(id) = n.id else { return false };
        let map = if horizontal && n.style.overflow == Overflow::ScrollXY { &mut self.offsets_x } else { &mut self.offsets };
        let new = value.clamp(0.0, max);
        let old = map.insert(id, new).unwrap_or(0.0);
        if old == new {
            return false;
        }
        self.scroll_rerender |= self.nodes[i].style.rerender_on_scroll;
        true
    }

    /// Botão esquerdo em `p` sobre uma barra de algum contêiner acima de `hit`:
    /// no polegar começa o arraste; na trilha pula uma página. `true` se consumiu o clique.
    pub(crate) fn scrollbar_press(&mut self, hit: usize, p: Point) -> bool {
        let mut cur = hit as u32;
        while cur != super::node::NO_PARENT {
            let i = cur as usize;
            cur = self.nodes[i].parent;
            if !self.nodes[i].style.overflow.is_scroll() || self.nodes[i].id.is_none() {
                continue;
            }
            let (v, h) = self.bars(i);
            for b in [v, h].into_iter().flatten() {
                if !b.track.contains(p) {
                    continue;
                }
                let pos = if b.horizontal { p.x } else { p.y };
                let at = b.thumb_start();
                let id = self.nodes[i].id.expect("filtrado acima");
                if pos >= at && pos <= at + b.thumb_len {
                    self.scrollbar_drag = Some(Drag { node: i as u32, id, horizontal: b.horizontal, grab: pos - at });
                    return true;
                }
                // Trilha: uma página (o tamanho visível) na direção do clique.
                let page = if b.horizontal { self.nodes[i].rect.size.width } else { self.nodes[i].rect.size.height };
                let off = self.axis_offset(i, b.horizontal);
                let target = if pos < at { off - page } else { off + page };
                if self.set_axis_offset(i, b.horizontal, target) {
                    self.reposition();
                }
                return true;
            }
        }
        false
    }

    /// Mouse movido durante o arraste do polegar. `true` se a rolagem mudou.
    pub(crate) fn scrollbar_move(&mut self, p: Point) -> bool {
        let Some(d) = self.scrollbar_drag else { return false };
        let i = if self.nodes.get(d.node as usize).is_some_and(|n| n.id == Some(d.id)) {
            d.node as usize
        } else {
            match self.find(d.id) {
                Some(i) => {
                    self.scrollbar_drag = Some(Drag { node: i as u32, ..d });
                    i
                }
                None => {
                    self.scrollbar_drag = None;
                    return false;
                }
            }
        };
        let (v, h) = self.bars(i);
        let Some(b) = (if d.horizontal { h } else { v }) else { return false };
        let pos = if d.horizontal { p.x } else { p.y };
        let target = b.offset_at(pos, d.grab, self.axis_max(i, d.horizontal));
        if self.set_axis_offset(i, d.horizontal, target) {
            self.reposition();
            return true;
        }
        false
    }

    /// Há um polegar sendo arrastado?
    pub fn is_dragging_scrollbar(&self) -> bool {
        self.scrollbar_drag.is_some()
    }
}

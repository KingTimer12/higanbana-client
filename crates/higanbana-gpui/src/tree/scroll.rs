//! Rolagem programática: posicionar, consultar o máximo e trazer um filho à vista.
use super::Tree;
use crate::cx::ScrollRequest;
use crate::element::ElementId;
use crate::geometry::{point, Point, Size};
use crate::style::Overflow;

impl<V> Tree<V> {
    /// Executa um pedido de `EventCx`. `true` se a rolagem mudou.
    pub fn apply_scroll(&mut self, r: ScrollRequest) -> bool {
        match r {
            ScrollRequest::To(id, off) => self.scroll_to(id, off),
            ScrollRequest::ToXY(id, p) => self.scroll_to_xy(id, p),
            ScrollRequest::IntoView(c, k) => self.scroll_into_view(c, k),
        }
    }

    /// `(id, deslocamento, máximo)` de cada contêiner de rolagem com id (para o `RenderCx`).
    pub fn scroll_states(&self) -> Vec<(ElementId, f32, f32)> {
        self.nodes
            .iter()
            .filter(|n| n.style.overflow.is_scroll())
            .filter_map(|n| n.id.map(|id| (id, self.offsets.get(&id).copied().unwrap_or(0.0), n.scroll_max)))
            .collect()
    }

    /// `(id, comprimento visível no eixo que rola, tamanho visível)` de cada contêiner de
    /// rolagem com id (largura em `ScrollX`, altura em `Scroll` e `ScrollXY`).
    pub fn scroll_views(&self) -> Vec<(ElementId, f32, Size)> {
        self.scroll_info().1
    }

    /// Estado de rolagem para o `RenderCx` numa passada só: `(scroll_states, scroll_views,
    /// (id, deslocamento, máximo) em x e y dos contêineres ScrollXY)`.
    pub(crate) fn scroll_info(&self) -> ScrollInfo {
        let (mut states, mut views, mut xy) = (Vec::new(), Vec::new(), Vec::new());
        for n in &self.nodes {
            if !n.style.overflow.is_scroll() {
                continue;
            }
            let Some(id) = n.id else { continue };
            let off = self.offsets.get(&id).copied().unwrap_or(0.0);
            states.push((id, off, n.scroll_max));
            let size = n.content.size;
            let len = if n.style.overflow == Overflow::ScrollX { size.width } else { size.height };
            views.push((id, len, size));
            if n.style.overflow == Overflow::ScrollXY {
                let x = self.offsets_x.get(&id).copied().unwrap_or(0.0);
                xy.push((id, point(x, off), point(n.scroll_max_x, n.scroll_max)));
            }
        }
        (states, views, xy)
    }

    /// `(id, caixa)` dos elementos com `track_bounds`.
    pub fn tracked_bounds(&self) -> Vec<(ElementId, crate::geometry::Rect)> {
        self.nodes.iter().filter(|n| n.style.track_bounds).filter_map(|n| n.id.map(|id| (id, n.rect))).collect()
    }

    /// Uma rolagem mexeu num contêiner `rerender_on_scroll` desde a última chamada.
    pub fn take_scroll_rerender(&mut self) -> bool {
        std::mem::take(&mut self.scroll_rerender)
    }

    /// Rolagem máxima do contêiner `id` (0 se não rola ou não existe).
    pub fn scroll_max(&self, id: impl Into<ElementId>) -> f32 {
        self.find(id).map_or(0.0, |i| self.nodes[i].scroll_max)
    }

    /// Fixa o deslocamento do contêiner `id`, preso em `[0, máximo]`. `true` se mudou.
    /// Num `ScrollXY` mexe só no y.
    pub fn scroll_to(&mut self, id: impl Into<ElementId>, offset: f32) -> bool {
        let Some(i) = self.find(id) else { return false };
        let horizontal = self.nodes[i].style.overflow == Overflow::ScrollX;
        if !self.set_axis_offset(i, horizontal, offset) {
            return false;
        }
        self.reposition();
        true
    }

    /// Fixa os dois deslocamentos (cada um preso ao seu máximo). Num contêiner de um eixo
    /// usa só a coordenada desse eixo. `true` se mudou.
    pub fn scroll_to_xy(&mut self, id: impl Into<ElementId>, offset: Point) -> bool {
        let Some(i) = self.find(id) else { return false };
        let changed = match self.nodes[i].style.overflow {
            Overflow::Scroll => self.set_axis_offset(i, false, offset.y),
            Overflow::ScrollX => self.set_axis_offset(i, true, offset.x),
            Overflow::ScrollXY => self.set_axis_offset(i, true, offset.x) | self.set_axis_offset(i, false, offset.y),
            _ => false,
        };
        if changed {
            self.reposition();
        }
        changed
    }

    /// Deslocamento `(x, y)` do contêiner `id` (de um eixo: o outro fica 0).
    pub fn scroll_offset_xy(&self, id: impl Into<ElementId>) -> Point {
        self.find(id).map_or(Point::default(), |i| point(self.axis_offset_or_zero(i, true), self.axis_offset_or_zero(i, false)))
    }

    /// Rolagem máxima `(x, y)` do contêiner `id`.
    pub fn scroll_max_xy(&self, id: impl Into<ElementId>) -> Point {
        self.find(id).map_or(Point::default(), |i| point(self.axis_max(i, true), self.axis_max(i, false)))
    }

    fn axis_offset_or_zero(&self, i: usize, horizontal: bool) -> f32 {
        let o = self.nodes[i].style.overflow;
        let rolls = if horizontal { matches!(o, Overflow::ScrollX | Overflow::ScrollXY) } else { matches!(o, Overflow::Scroll | Overflow::ScrollXY) };
        if rolls { self.axis_offset(i, horizontal) } else { 0.0 }
    }

    /// Rola o mínimo para o filho `child` (descendente de `container`) ficar inteiro à vista.
    pub fn scroll_into_view(&mut self, container: impl Into<ElementId>, child: impl Into<ElementId>) -> bool {
        let id = container.into();
        let (Some(c), Some(k)) = (self.find(id), self.find(child)) else { return false };
        let (cn, kn) = (&self.nodes[c], &self.nodes[k]);
        let b = cn.style.border_width;
        let overflow = cn.style.overflow;
        // Alvo mínimo num eixo: `(início, comprimento, visível, deslocamento)`.
        let reveal = |start: f32, len: f32, view: f32, off: f32| {
            if start < off {
                start
            } else if start + len > off + view {
                start + len - view
            } else {
                off
            }
        };
        let ox = self.axis_offset_or_zero(c, true);
        let oy = self.axis_offset_or_zero(c, false);
        let tx = reveal(kn.rect.origin.x - cn.rect.origin.x - b + ox, kn.rect.size.width, cn.rect.size.width - 2.0 * b, ox);
        let ty = reveal(kn.rect.origin.y - cn.rect.origin.y - b + oy, kn.rect.size.height, cn.rect.size.height - 2.0 * b, oy);
        match overflow {
            Overflow::ScrollX if tx != ox => self.scroll_to(id, tx),
            Overflow::Scroll if ty != oy => self.scroll_to(id, ty),
            Overflow::ScrollXY if tx != ox || ty != oy => self.scroll_to_xy(id, point(tx, ty)),
            _ => false,
        }
    }
}

/// `(estados, vistas, estados xy)` entregues ao `RenderCx`.
pub(crate) type ScrollInfo = (Vec<(ElementId, f32, f32)>, Vec<(ElementId, f32, Size)>, Vec<(ElementId, Point, Point)>);

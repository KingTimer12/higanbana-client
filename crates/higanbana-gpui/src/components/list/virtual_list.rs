//! `VirtualList`: contêiner de rolagem com altura total fixa e só a faixa visível construída.
use crate::cx::RenderCx;
use crate::element::{div, scroll, Element, ElementId};
use super::Axis1D;
use crate::style::Styled;
use std::sync::Arc;

/// Faixa de itens a construir.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub start: usize,
    /// Fim exclusivo.
    pub end: usize,
    /// y do primeiro item construído.
    pub top: f32,
    /// Altura de tudo (itens + espaços).
    pub total: f32,
}

/// y do item `index` (preso ao fim da lista).
pub fn item_offset(heights: &[f32], gap: f32, index: usize) -> f32 {
    let n = index.min(heights.len());
    heights[..n].iter().sum::<f32>() + gap * n as f32
}

/// Itens que cruzam `[offset - view, offset + 2·view]` (uma tela de folga para cada lado).
pub fn visible_range(heights: &[f32], gap: f32, offset: f32, view: f32) -> Range {
    let total = heights.iter().sum::<f32>() + gap * heights.len().saturating_sub(1) as f32;
    let (lo, hi) = (offset - view, offset + 2.0 * view);
    let (mut y, mut start, mut top) = (0.0, heights.len(), 0.0);
    let mut end = heights.len();
    for (i, h) in heights.iter().enumerate() {
        let bottom = y + h;
        if start == heights.len() && bottom > lo {
            start = i;
            top = y;
        }
        if y >= hi {
            end = i;
            break;
        }
        y = bottom + gap;
    }
    if start == heights.len() {
        return Range { start: 0, end: 0, top: 0.0, total };
    }
    Range { start, end: end.max(start), top, total }
}

/// De onde vêm as alturas.
enum Items {
    /// Legado: varredura linear a cada render (O(n)). Prefira `uniform` ou `axis`.
    Heights(Arc<[f32]>),
    Uniform(usize, f32),
    Axis(Axis1D),
}

pub struct VirtualList {
    id: ElementId,
    items: Items,
    gap: f32,
    overscan: f32,
}

impl VirtualList {
    /// `heights`: altura de cada item (compartilhada, sem cópia por frame).
    /// Varre as alturas a cada render (O(n)); para listas grandes use `uniform` ou `axis`.
    pub fn new(id: impl Into<ElementId>, heights: Arc<[f32]>) -> Self {
        Self::with(id, Items::Heights(heights))
    }

    /// `count` itens de altura `height`: faixa visível em O(1), sem alocar.
    pub fn uniform(id: impl Into<ElementId>, count: usize, height: f32) -> Self {
        Self::with(id, Items::Uniform(count, height))
    }

    /// Alturas variáveis já somadas (`Axis1D::from_sizes`, montado uma vez e guardado):
    /// faixa visível em O(log n). O espaço entre itens vem do eixo (`gap` é ignorado).
    pub fn axis(id: impl Into<ElementId>, axis: Axis1D) -> Self {
        Self::with(id, Items::Axis(axis))
    }

    fn with(id: impl Into<ElementId>, items: Items) -> Self {
        Self { id: id.into(), items, gap: 0.0, overscan: 1.0 }
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// Telas de folga construídas de cada lado da visível (padrão 1).
    pub fn overscan(mut self, screens: f32) -> Self {
        self.overscan = screens.max(0.0);
        self
    }

    /// Monta a lista chamando `item` só para os índices da faixa visível.
    /// Para ir a um item: `cx.scroll_to(id, axis.offset(i))` (ou `item_offset` no modo legado).
    pub fn render<V: 'static>(self, cx: &mut RenderCx<'_, V>, mut item: impl FnMut(usize, &mut RenderCx<'_, V>) -> Element<V>) -> Element<V> {
        let offset = cx.scroll_offset(self.id);
        let view = cx.scroll_view(self.id).unwrap_or(cx.viewport().height);
        let (r, gap) = match &self.items {
            Items::Heights(h) if self.overscan == 1.0 => (visible_range(h, self.gap, offset, view), self.gap),
            Items::Heights(h) => (Axis1D::from_sizes(h, self.gap).visible_range(offset, view, self.overscan), self.gap),
            Items::Uniform(n, h) => (Axis1D::uniform(*n, *h, self.gap).visible_range(offset, view, self.overscan), self.gap),
            Items::Axis(a) => (a.visible_range(offset, view, self.overscan), a.gap()),
        };
        let mut col = div().flex_col().flex_shrink_0().gap(gap).absolute().top(r.top).left(0.0).right(0.0);
        for i in r.start..r.end {
            // Cada item ocupa exatamente a altura declarada. Se o conteúdo medisse outra coisa,
            // a faixa (posicionada pelas alturas declaradas) pularia ao trocar o primeiro item.
            let h = match &self.items {
                Items::Heights(hs) => hs[i],
                Items::Uniform(_, h) => *h,
                Items::Axis(a) => a.size(i),
            };
            col = col.child(div().flex_col().flex_shrink_0().h(h).child(item(i, cx).flex_shrink_0()));
        }
        let body = div().flex_shrink_0().w_full().h(r.total).child(col);
        scroll(self.id).rerender_on_scroll().size_full().child(body)
    }
}

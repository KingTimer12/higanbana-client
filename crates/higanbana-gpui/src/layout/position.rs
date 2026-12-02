//! Converte o layout relativo do taffy em retângulos absolutos, com rolagem e clips.
use super::engine::LayoutEngine;
use crate::element::ElementId;
use crate::geometry::{Point, Rect, Size};
use crate::style::Overflow;
use crate::tree::node::{children, Node, NO_PARENT};
use std::collections::HashMap;
use std::ops::Range;

/// Deslocamentos de rolagem por id de elemento (sobrevivem às reconstruções).
pub(crate) type ScrollOffsets = HashMap<ElementId, f32>;

/// Preenche `rect`, `content`, `clip` e `scroll_max` dos nós em `range` (uma raiz e
/// sua subárvore). A raiz fica em `origin`. Também prende os deslocamentos guardados.
/// `offsets` tem o eixo único (y em `Scroll`/`ScrollXY`, x em `ScrollX`); `offsets_x`
/// só o x dos contêineres `ScrollXY`.
pub(crate) fn position<V>(
    engine: &LayoutEngine,
    nodes: &mut [Node<V>],
    range: Range<usize>,
    origin: Point,
    viewport: Size,
    offsets: &mut ScrollOffsets,
    offsets_x: &mut ScrollOffsets,
) {
    for i in range {
        let l = engine.layout(i);
        let parent = nodes[i].parent;
        let (origin_x, origin_y, clip, sx, sy) = if parent == NO_PARENT {
            (origin.x, origin.y, Rect::new(0.0, 0.0, viewport.width, viewport.height), 0.0, 0.0)
        } else {
            let p = &nodes[parent as usize];
            let off = |m: &ScrollOffsets, max: f32| if max > 0.0 { p.id.and_then(|id| m.get(&id).copied()).unwrap_or(0.0) } else { 0.0 };
            let (sx, sy) = match p.style.overflow {
                Overflow::Scroll => (0.0, off(offsets, p.scroll_max)),
                Overflow::ScrollX => (off(offsets, p.scroll_max), 0.0),
                Overflow::ScrollXY => (off(offsets_x, p.scroll_max_x), off(offsets, p.scroll_max)),
                _ => (0.0, 0.0),
            };
            let clip = if p.style.overflow == Overflow::Visible { p.clip } else { p.clip.intersect(&padding_box(p)) };
            (p.rect.origin.x, p.rect.origin.y, clip, sx, sy)
        };
        let rect = Rect::new(origin_x + l.location.x - sx, origin_y + l.location.y - sy, l.size.width, l.size.height);
        let inset_l = l.border.left + l.padding.left;
        let inset_t = l.border.top + l.padding.top;
        let content = Rect::new(
            rect.origin.x + inset_l,
            rect.origin.y + inset_t,
            (rect.size.width - inset_l - l.border.right - l.padding.right).max(0.0),
            (rect.size.height - inset_t - l.border.bottom - l.padding.bottom).max(0.0),
        );
        let n = &mut nodes[i];
        n.rect = rect;
        n.content = content;
        n.clip = clip;
        let overflow = n.style.overflow;
        if overflow.is_scroll() {
            let xy = overflow == Overflow::ScrollXY;
            let mut max = scroll_extent(engine, nodes, i, overflow == Overflow::ScrollX);
            if xy {
                max = max.max(content_overflow(engine, i).1);
            }
            nodes[i].scroll_max = max;
            if let Some(id) = nodes[i].id
                && let Some(off) = offsets.get_mut(&id) {
                    *off = off.clamp(0.0, max);
                }
            if xy {
                let max_x = scroll_extent(engine, nodes, i, true).max(content_overflow(engine, i).0);
                nodes[i].scroll_max_x = max_x;
                if let Some(id) = nodes[i].id
                    && let Some(off) = offsets_x.get_mut(&id) {
                        *off = off.clamp(0.0, max_x);
                    }
            }
        }
    }
}

/// Caixa de padding (o que um contêiner recortado mostra).
pub(crate) fn padding_box<V>(n: &Node<V>) -> Rect {
    let b = n.style.border_width;
    Rect::new(
        n.rect.origin.x + b,
        n.rect.origin.y + b,
        (n.rect.size.width - 2.0 * b).max(0.0),
        (n.rect.size.height - 2.0 * b).max(0.0),
    )
}

/// Transbordo `(x, y)` medido pelo taffy (inclui netos que passam dos filhos; ex.: as
/// células de uma linha esticada à largura do contêiner). Só para `ScrollXY`.
fn content_overflow(engine: &LayoutEngine, i: usize) -> (f32, f32) {
    let l = engine.layout(i);
    (l.scroll_width(), l.scroll_height())
}

/// Quanto o conteúdo passa do tamanho visível do contêiner `i` no eixo dado.
fn scroll_extent<V>(engine: &LayoutEngine, nodes: &[Node<V>], i: usize, horizontal: bool) -> f32 {
    let l = engine.layout(i);
    if horizontal {
        let right = children(nodes, i)
            .map(|c| {
                let cl = engine.layout(c);
                cl.location.x + cl.size.width + cl.margin.right
            })
            .fold(0.0f32, f32::max);
        return (right + l.padding.right + l.border.right - l.size.width).max(0.0);
    }
    let bottom = children(nodes, i)
        .map(|c| {
            let cl = engine.layout(c);
            cl.location.y + cl.size.height + cl.margin.bottom
        })
        .fold(0.0f32, f32::max);
    (bottom + l.padding.bottom + l.border.bottom - l.size.height).max(0.0)
}

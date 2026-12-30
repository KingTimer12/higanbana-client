//! Texto fluido na árvore (text area / editor rico): layout na largura final, rolagem
//! vertical própria (roda e seguir o cursor), ponto → byte e caixa de um caractere.
use super::node::{FlowNode, Node, NodeKind};
use super::Tree;
use crate::element::ElementId;
use crate::geometry::{point, Point, Rect};
use crate::input::SCROLL_STEP;
use crate::layout::TextMeasurer;
use crate::rich::layout::layout_flow;

/// Folga acima/abaixo do cursor ao rolar até ele.
const REVEAL: f32 = 4.0;

/// Byte sob o ponto `p` (janela).
pub(crate) fn flow_index<V>(n: &Node<V>, f: &FlowNode, p: Point) -> Option<usize> {
    let l = f.layout.as_ref()?;
    let k = n.paint_scale.max(1e-6);
    let (px, py) = f.data.padding;
    let x = (p.x - n.content.origin.x) / k - px;
    let y = (p.y - n.content.origin.y) / k - py + f.scroll;
    Some(l.index_at(&f.data.doc.text, x, y))
}

/// Caixa (janela) do caractere em `index`, já com a rolagem.
pub(crate) fn flow_char_rect<V>(n: &Node<V>, f: &FlowNode, index: usize) -> Rect {
    let Some(l) = f.layout.as_ref() else { return n.rect };
    let k = n.paint_scale;
    let (px, py) = f.data.padding;
    let (x, y, h) = l.caret(&f.data.doc.text, index.min(f.data.doc.text.len()));
    Rect::new(n.content.origin.x + k * (px + x), n.content.origin.y + k * (py + y - f.scroll), k * 8.0, k * h)
}

impl<V> Tree<V> {
    /// Estados dos `SelectableText`, antes de trocar os nós.
    pub(crate) fn take_selections(&self) -> Vec<(ElementId, crate::element::SelectableState)> {
        let state = |n: &Node<V>| match &n.kind {
            NodeKind::Flow(f) => n.id.zip(f.data.selectable.clone()),
            _ => None,
        };
        self.nodes.iter().filter_map(state).collect()
    }

    /// Devolve cada estado ao nó novo de mesmo id.
    pub(crate) fn restore_selections(&mut self, old: Vec<(ElementId, crate::element::SelectableState)>) {
        if old.is_empty() {
            return;
        }
        for n in &mut self.nodes {
            if let (Some(id), NodeKind::Flow(f)) = (n.id, &mut n.kind)
                && let Some((_, s)) = old.iter().find(|(o, _)| *o == id) {
                    f.data.adopt(s);
                }
        }
    }

    /// Monta o texto de cada `flow_view` na largura que o layout deu.
    pub(crate) fn layout_flows(&mut self, measurer: &mut dyn TextMeasurer) {
        for i in 0..self.nodes.len() {
            if !matches!(self.nodes[i].kind, NodeKind::Flow(_)) {
                continue;
            }
            let l = self.engine.layout(i);
            let inner = l.size.width - l.padding.left - l.padding.right - l.border.left - l.border.right;
            let n = &mut self.nodes[i];
            let NodeKind::Flow(f) = &mut n.kind else { continue };
            let width = (inner - 2.0 * f.data.padding.0).max(8.0);
            let fresh = f.layout.as_ref().is_none_or(|x| x.version != f.data.doc.version || x.width != width);
            if fresh {
                let built = layout_flow(&mut self.engine.cache, measurer, &f.data.doc, width, &n.text, &f.data.settings);
                f.layout = Some(std::rc::Rc::new(built));
            }
        }
    }

    /// Limita a rolagem e, quando o cursor mudou, rola o mínimo para ele aparecer.
    /// Publica o layout para as teclas (↑/↓ pelas linhas visuais) e o mouse.
    pub(crate) fn scroll_flows(&mut self, range: std::ops::Range<usize>) {
        for n in &mut self.nodes[range] {
            let NodeKind::Flow(f) = &mut n.kind else { continue };
            let Some(l) = f.layout.clone() else { continue };
            let k = n.paint_scale.max(1e-6);
            let (px, py) = f.data.padding;
            let view_h = (n.content.size.height / k - 2.0 * py).max(0.0);
            f.max = (l.height() - view_h).max(0.0);
            let saved = n.id.and_then(|id| self.code_scroll.get(&id).copied());
            let mut sy = saved.map_or(0.0, |s| s.1);
            if saved.is_none_or(|s| s.2 != f.data.epoch) {
                let (_, top, h) = l.caret(&f.data.doc.text, f.data.caret);
                let m = REVEAL.min(((view_h - h) / 2.0).max(0.0));
                if top - m < sy {
                    sy = top - m;
                } else if top + h + m > sy + view_h {
                    sy = top + h + m - view_h;
                }
            }
            f.scroll = sy.clamp(0.0, f.max);
            if let Some(id) = n.id {
                self.code_scroll.insert(id, (0.0, f.scroll, f.data.epoch));
            }
            let mut v = f.data.view.borrow_mut();
            v.layout = Some(l);
            v.origin = point(n.content.origin.x + px * k, n.content.origin.y + py * k);
            v.scale = k;
            v.scroll = f.scroll;
            v.view_h = view_h;
        }
    }

    /// Roda sobre o texto `t` (entalhes; positivo = para cima). `true` se rolou.
    pub(crate) fn scroll_flow_by(&mut self, t: usize, dy: f32) -> bool {
        let n = &mut self.nodes[t];
        let NodeKind::Flow(f) = &mut n.kind else { return false };
        let new = (f.scroll - dy * SCROLL_STEP).clamp(0.0, f.max);
        if new == f.scroll {
            return false;
        }
        f.scroll = new;
        if let Some(id) = n.id {
            self.code_scroll.insert(id, (0.0, new, f.data.epoch));
        }
        self.reposition();
        true
    }

    /// Caixa do caractere `index` num editor (código ou texto fluido) `id`.
    pub(crate) fn text_char_rect(&self, id: crate::element::ElementId, index: usize) -> Option<Rect> {
        let i = self.find(id)?;
        let n = &self.nodes[i];
        match &n.kind {
            NodeKind::Flow(f) => Some(flow_char_rect(n, f, index)),
            _ => self.code_char_rect(id, index),
        }
    }
}

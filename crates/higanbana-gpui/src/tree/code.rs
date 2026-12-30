//! Editores de código na árvore: medidas da grade, rolagem própria (roda e seguir o
//! cursor), posição → byte para o mouse e a caixa de um caractere (âncora de popups).
use super::node::{CodeNode, Node, NodeKind};
use super::Tree;
use crate::code::ScrollAnim;
use crate::geometry::{Point, Rect};
use std::time::Instant;
use crate::input::SCROLL_STEP;
use crate::layout::{code_content_size, code_metrics, code_wrap_cols, CodeMetrics, TextMeasurer};

/// Linhas de folga acima/abaixo do cursor ao rolar até ele.
const REVEAL_LINES: f32 = 1.0;
/// Colunas de folga à esquerda/direita.
const REVEAL_COLS: f32 = 4.0;

fn metrics(c: &CodeNode) -> CodeMetrics {
    CodeMetrics { cell_w: c.cell_w, line_h: c.line_h, text_h: c.text_h, gutter_w: c.gutter_w }
}

/// Linha de tela e coluna visual do byte `index`.
pub(crate) fn line_col(c: &CodeNode, index: usize) -> (usize, usize) {
    c.rows().cell_of(index)
}

/// Byte sob o ponto `p` (janela), preso ao texto: acima da primeira linha vai para
/// ela, abaixo da última também.
pub(crate) fn code_index<V>(n: &Node<V>, c: &CodeNode, p: Point) -> usize {
    let k = n.paint_scale.max(1e-6);
    let pad = c.data.padding;
    let x = (p.x - n.content.origin.x) / k - c.gutter_w - pad + c.scroll.0;
    let y = (p.y - n.content.origin.y) / k - pad + c.scroll.1;
    let rows = c.rows();
    let row = ((y / c.line_h).floor().max(0.0) as usize).min(rows.len() - 1);
    rows.index_at(row, x / c.cell_w)
}

/// Caixa (janela) da célula do byte `index`, já com a rolagem.
pub(crate) fn char_rect<V>(n: &Node<V>, c: &CodeNode, index: usize) -> Rect {
    let k = n.paint_scale;
    let (line, col) = line_col(c, index);
    let pad = c.data.padding;
    let x = n.content.origin.x + k * (c.gutter_w + pad + col as f32 * c.cell_w - c.scroll.0);
    let y = n.content.origin.y + k * (pad + line as f32 * c.line_h - c.scroll.1);
    Rect::new(x, y, k * c.cell_w, k * c.line_h)
}

/// Rolagem que deixa no topo o mesmo texto quando a quebra passa de `from` para `to` colunas.
fn keep_top(c: &CodeNode, from: usize, to: usize, y: f32) -> f32 {
    let map = |cols: usize| (cols > 0).then(|| c.data.snap.wrap(cols));
    let y = y - c.data.padding;
    if y <= 0.0 {
        return y + c.data.padding;
    }
    let old = map(from);
    let old = c.data.snap.rows(old.as_deref());
    let row = ((y / c.line_h) as usize).min(old.len() - 1);
    let top = old.range(row).start;
    let new = map(to);
    let at = c.data.snap.rows(new.as_deref()).row_of(top);
    c.data.padding + at as f32 * c.line_h + y % c.line_h
}

impl<V> Tree<V> {
    /// Mede a grade de cada editor (fonte e tamanho já herdados) e quebra as linhas na largura
    /// que o layout deu.
    pub(crate) fn measure_code(&mut self, measurer: &mut dyn TextMeasurer) {
        for i in 0..self.nodes.len() {
            if !matches!(self.nodes[i].kind, NodeKind::Code(_)) {
                continue;
            }
            let l = self.engine.layout(i);
            let inner = l.size.width - l.padding.left - l.padding.right - l.border.left - l.border.right;
            let n = &mut self.nodes[i];
            let NodeKind::Code(c) = &mut n.kind else { continue };
            let k = code_metrics(&mut self.engine.cache, measurer, &c.data, &n.text);
            (c.cell_w, c.line_h, c.text_h, c.gutter_w) = (k.cell_w, k.line_h, k.text_h, k.gutter_w);
            let cols = code_wrap_cols(&c.data, &k, inner);
            let before = c.data.wrap_cols.replace(cols);
            if before != cols {
                // A célula animada é da quebra anterior.
                c.data.smooth_caret = None;
                if let Some((id, s)) = n.id.and_then(|id| Some((id, self.code_scroll.get_mut(&id)?))) {
                    s.1 = keep_top(c, before, cols, s.1);
                    self.code_anim.remove(&id);
                }
            }
            c.map = (cols > 0).then(|| c.data.snap.wrap(cols));
        }
    }

    /// Limita a rolagem de cada editor e, quando o cursor mudou (texto, teclas, clique),
    /// rola o mínimo para ele ficar à vista. A rolagem persiste pelo id.
    pub(crate) fn scroll_code(&mut self, range: std::ops::Range<usize>) {
        for n in &mut self.nodes[range] {
            let NodeKind::Code(c) = &mut n.kind else { continue };
            let k = n.paint_scale.max(1e-6);
            let edge = if c.gutter_w > 0.0 { n.content.origin.x + k * c.gutter_w } else { f32::NEG_INFINITY };
            c.data.gutter_edge.set(edge);
            let view_w = (n.content.size.width / k - c.gutter_w).max(0.0);
            let view_h = n.content.size.height / k;
            let (w, _) = code_content_size(&c.data, &metrics(c), None);
            let h = c.rows().len() as f32 * c.line_h + 2.0 * c.data.padding;
            // Com quebra nada passa da largura.
            let max_x = if c.map.is_some() { 0.0 } else { (w - c.gutter_w - view_w).max(0.0) };
            c.max = (max_x, (h - view_h).max(0.0));
            let saved = n.id.and_then(|id| self.code_scroll.get(&id).copied());
            let (mut sx, mut sy) = saved.map_or((0.0, 0.0), |s| (s.0, s.1));
            let prev = (sx, sy);
            let revealed = saved.is_none_or(|s| s.2 != c.data.epoch);
            if revealed {
                let (line, col) = line_col(c, c.data.caret);
                let pad = c.data.padding;
                let top = pad + line as f32 * c.line_h;
                let my = (REVEAL_LINES * c.line_h).min(((view_h - c.line_h) / 2.0).max(0.0));
                if top - my < sy {
                    sy = top - my;
                } else if top + c.line_h + my > sy + view_h {
                    sy = top + c.line_h + my - view_h;
                }
                let x = pad + col as f32 * c.cell_w;
                let mx = (REVEAL_COLS * c.cell_w).min(view_w / 2.0);
                if x - mx < sx {
                    sx = x - mx;
                } else if x + mx > sx + view_w {
                    sx = x + mx - view_w;
                }
            }
            c.scroll = (sx.clamp(0.0, c.max.0), sy.clamp(0.0, c.max.1));
            c.anim = None;
            if let Some(id) = n.id {
                if c.data.smooth && saved.is_some() {
                    let now = Instant::now();
                    let visual = self.code_anim.get(&id).map_or(prev, |a| a.at(now));
                    let anim = match self.code_anim.get(&id).copied() {
                        Some(a) if a.to == c.scroll && !a.done(now) => Some(a),
                        _ if revealed => ScrollAnim::start(visual, c.scroll, now),
                        _ => None,
                    };
                    match anim {
                        Some(a) => {
                            self.code_anim.insert(id, a);
                        }
                        None => {
                            self.code_anim.remove(&id);
                        }
                    }
                    c.anim = anim;
                } else {
                    self.code_anim.remove(&id);
                }
                self.code_scroll.insert(id, (c.scroll.0, c.scroll.1, c.data.epoch));
            }
        }
    }

    /// Roda sobre o editor `t` (entalhes; positivo = para cima/esquerda). `true` se rolou.
    pub(crate) fn scroll_code_by(&mut self, t: usize, dx: f32, dy: f32) -> bool {
        let n = &mut self.nodes[t];
        let NodeKind::Code(c) = &mut n.kind else { return false };
        let new = ((c.scroll.0 - dx * SCROLL_STEP).clamp(0.0, c.max.0), (c.scroll.1 - dy * SCROLL_STEP).clamp(0.0, c.max.1));
        if new == c.scroll {
            return false;
        }
        c.scroll = new;
        c.anim = None;
        if let Some(id) = n.id {
            self.code_anim.remove(&id);
            self.code_scroll.insert(id, (new.0, new.1, c.data.epoch));
        }
        self.reposition();
        true
    }

    /// Caixa do caractere `index` no editor `id`, se ele existe e o caractere está à vista.
    pub(crate) fn code_char_rect(&self, id: crate::element::ElementId, index: usize) -> Option<Rect> {
        let i = self.find(id)?;
        let n = &self.nodes[i];
        let NodeKind::Code(c) = &n.kind else { return Some(n.rect) };
        Some(char_rect(n, c, index))
    }
}

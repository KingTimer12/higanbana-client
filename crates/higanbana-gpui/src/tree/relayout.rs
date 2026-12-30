//! Layout da árvore principal e dos overlays, medidas e rolagem dos campos de texto.
use super::node::NodeKind;
use super::overlay::place_overlay;
use super::Tree;
use crate::element::Anchor;
use crate::geometry::{point, Size};
use crate::layout::{position, TextMeasurer};

/// Folga entre o cursor e a borda do campo ao rolar horizontalmente.
const FIELD_MARGIN: f32 = 2.0;

impl<V> Tree<V> {
    /// Refaz o layout dos mesmos nós (ex.: redimensionamento).
    pub fn relayout(&mut self, viewport: Size, measurer: &mut dyn TextMeasurer) {
        self.relayout_only(viewport, None, measurer);
    }

    /// Como `relayout`, sabendo que só os nós `only` mudaram desde o último.
    pub(crate) fn relayout_only(&mut self, viewport: Size, only: Option<&[u32]>, measurer: &mut dyn TextMeasurer) {
        self.viewport = viewport;
        let kept = std::mem::take(&mut self.kept);
        self.engine.compute(&self.nodes, viewport, &kept, only, measurer);
        self.measure_fields(measurer);
        self.measure_code(measurer);
        self.layout_flows(measurer);
        let end = self.main_end();
        position(&self.engine, &mut self.nodes, 0..end, point(0.0, 0.0), viewport, &mut self.offsets, &mut self.offsets_x);
        self.apply_transforms(0..end);
        self.scroll_editors(0..end);
        for k in 0..self.overlays.len() {
            let root = self.overlays[k].root as usize;
            let min_width = if self.overlays[k].spec.match_width { self.anchor_rect(k).map(|r| r.size.width) } else { None };
            self.engine.compute_overlay(&self.nodes, root, viewport, min_width, measurer);
            self.place(k);
        }
        self.clamp_texts(measurer);
        self.after_position();
    }

    /// Corta os textos com `line_clamp` na largura final.
    fn clamp_texts(&mut self, measurer: &mut dyn TextMeasurer) {
        for i in 0..self.nodes.len() {
            let n = &self.nodes[i];
            let (NodeKind::Text(s), Some(lines), true) = (&n.kind, n.text.max_lines, n.text.wrap) else { continue };
            let w = self.engine.layout(i).size.width + 0.5;
            if w == n.shown_w {
                continue;
            }
            let shown = crate::layout::clamp_text(&mut self.engine.cache, measurer, s, &n.text, w, lines);
            self.nodes[i].shown = shown;
            self.nodes[i].shown_w = w;
        }
    }

    /// Só reposiciona (mudou a rolagem): não chama o taffy.
    pub(crate) fn reposition(&mut self) {
        let end = self.main_end();
        position(&self.engine, &mut self.nodes, 0..end, point(0.0, 0.0), self.viewport, &mut self.offsets, &mut self.offsets_x);
        self.apply_transforms(0..end);
        self.scroll_editors(0..end);
        for k in 0..self.overlays.len() {
            self.place(k);
        }
        self.after_position();
    }

    fn after_position(&mut self) {
        self.scroll_fields();
        self.hovered = self.mouse.and_then(|p| self.hit_test(p)).map(|i| i as u32);
    }

    /// Rolagem dos editores já posicionados em `range`. Roda antes de colocar os overlays
    /// seguintes, que podem estar presos a um caractere deles (`Anchor::Text`).
    fn scroll_editors(&mut self, range: std::ops::Range<usize>) {
        self.scroll_code(range.clone());
        self.scroll_flows(range);
    }

    /// Caixa do elemento âncora do overlay `k`, se houver.
    pub(crate) fn anchor_rect(&self, k: usize) -> Option<crate::geometry::Rect> {
        match self.overlays[k].spec.anchor {
            Anchor::Element { id, .. } => self.find(id).map(|i| self.nodes[i].rect),
            Anchor::Text { id, index, .. } => self.text_char_rect(id, index),
            _ => None,
        }
    }

    /// Posiciona a subárvore do overlay `k` (raiz já calculada pelo taffy).
    fn place(&mut self, k: usize) {
        let root = self.overlays[k].root as usize;
        let end = self.nodes[root].end as usize;
        let l = self.engine.layout(root);
        let size = Size { width: l.size.width, height: l.size.height };
        let spec = &self.overlays[k].spec;
        let base = place_overlay(&spec.anchor, spec.gap, size, self.anchor_rect(k), self.viewport);
        let (dx, dy) = spec.offset;
        let vp = self.viewport;
        let origin = crate::geometry::point(
            (base.x + dx).min(vp.width - size.width).max(0.0),
            (base.y + dy).min(vp.height - size.height).max(0.0),
        );
        position(&self.engine, &mut self.nodes, root..end, origin, self.viewport, &mut self.offsets, &mut self.offsets_x);
        self.apply_transforms(root..end);
        self.scroll_editors(root..end);
        // Âncora rolada para fora do recorte: o overlay some (sem pintura nem clique).
        if self.anchor_clipped(k) {
            for n in &mut self.nodes[root..end] {
                n.clip = crate::geometry::Rect::new(0.0, 0.0, 0.0, 0.0);
            }
        }
    }

    /// A âncora do overlay `k` existe mas está fora da área visível dos ancestrais.
    fn anchor_clipped(&self, k: usize) -> bool {
        match self.overlays[k].spec.anchor {
            Anchor::Element { id, .. } => self.find(id).is_some_and(|i| !self.nodes[i].clip.intersects(&self.nodes[i].rect)),
            // Caractere rolado para fora da caixa visível do editor.
            Anchor::Text { id, index, .. } => self.find(id).is_some_and(|i| {
                let n = &self.nodes[i];
                let visible = n.clip.intersect(&n.content);
                self.text_char_rect(id, index).is_some_and(|r| !visible.intersects(&r))
            }),
            _ => false,
        }
    }

    /// x das fronteiras de caractere de cada campo de texto.
    fn measure_fields(&mut self, measurer: &mut dyn TextMeasurer) {
        for n in self.nodes.iter_mut() {
            if let NodeKind::TextField(f) = &mut n.kind {
                measurer.caret_positions(&f.data.text, &n.text, &mut f.carets);
                f.line_h = self.engine.cache.measure(measurer, " ", &n.text, None).height;
            }
        }
    }

    /// Mantém o cursor visível: rola o campo o mínimo necessário (persistido por id).
    fn scroll_fields(&mut self) {
        for n in &mut self.nodes {
            let NodeKind::TextField(f) = &mut n.kind else { continue };
            // Carets estão no espaço do layout; `content` já pode estar escalado.
            let width = n.content.size.width / n.paint_scale.max(1e-6);
            let caret_char = f.data.text[..f.data.caret].chars().count();
            let caret_x = f.carets.get(caret_char).copied().unwrap_or(0.0);
            let text_w = f.carets.last().copied().unwrap_or(0.0);
            let mut s = n.id.and_then(|id| self.field_scroll.get(&id).copied()).unwrap_or(0.0);
            if caret_x - s > width - FIELD_MARGIN {
                s = caret_x - width + FIELD_MARGIN;
            }
            if caret_x - s < 0.0 {
                s = caret_x;
            }
            s = s.clamp(0.0, (text_w + FIELD_MARGIN - width).max(0.0));
            f.scroll = s;
            if let Some(id) = n.id {
                self.field_scroll.insert(id, s);
            }
        }
    }
}

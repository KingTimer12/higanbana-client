//! Leva os nós achatados à árvore de layout (`FlatTree`) e calcula.
//!
//! Incremental: quando a forma da árvore (pais, fins de subárvore e tipo de cada nó) é a
//! mesma do frame anterior, só os nós que mudaram de estilo ou de conteúdo medido ficam sujos.
//! Forma diferente recria tudo, menos as subárvores de `cx.memo`.
use super::measure::{MeasureCache, TextMeasurer};
use super::style_map::to_taffy;
use crate::geometry::Size;
use crate::hash::{key_hasher, KeyHasher};
use crate::tree::memo::Kept;
use super::flat_tree::{FlatTree, Pass};
use crate::tree::node::{Node, NodeKind, NO_PARENT};
use std::hash::{Hash, Hasher};
use taffy::AvailableSpace;

/// O que define a forma de um nó na árvore taffy: pai, fim da subárvore e se é contêiner.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape {
    parent: u32,
    end: u32,
    div: bool,
}

impl Shape {
    fn of<V>(n: &Node<V>) -> Self {
        Shape { parent: n.parent, end: n.end, div: matches!(n.kind, NodeKind::Div) }
    }
}

/// Percorre os trechos reaproveitados junto com os índices novos (em qualquer sentido).
struct Skip {
    ranges: Vec<Kept>,
    at: usize,
}

impl Skip {
    fn new<'k>(kept: impl Iterator<Item = &'k Kept>) -> Self {
        let mut ranges: Vec<Kept> = kept.copied().collect();
        ranges.sort_unstable_by_key(|k| k.new);
        Skip { ranges, at: 0 }
    }

    fn find(&mut self, i: usize) -> Option<Kept> {
        let holds = |k: &Kept| (k.new as usize..(k.new + k.len) as usize).contains(&i);
        if let Some(k) = self.ranges.get(self.at).filter(|k| holds(k)) {
            return Some(*k);
        }
        self.at = self.ranges.partition_point(|k| (k.new + k.len) as usize <= i);
        self.ranges.get(self.at).filter(|k| holds(k)).copied()
    }

    /// `i` está dentro de um trecho, sem contar a raiz dele?
    fn contains(&mut self, i: usize) -> bool {
        self.find(i).is_some_and(|k| k.new as usize != i)
    }
}

/// Dono da árvore de layout: a alocação e as respostas dos nós passam de um frame para o outro.
#[derive(Default)]
pub struct LayoutEngine {
    tree: FlatTree,
    pub(crate) cache: MeasureCache,
    shapes: Vec<Shape>,
    /// Próximo `compute` recria tudo (medidas mudaram: DPI, fontes).
    stale: bool,
}

/// Estilo taffy do nó `i`: a raiz preenche a viewport; raízes de overlay medem o conteúdo.
fn node_style<V>(nodes: &[Node<V>], i: usize, viewport: Size) -> taffy::Style {
    let mut style = to_taffy(&nodes[i].style);
    if i == 0 {
        fill_viewport(&mut style, viewport);
    } else if nodes[i].parent == NO_PARENT {
        // Overlay: tamanho do conteúdo, no máximo a janela.
        style.position = taffy::Position::Relative;
        style.max_size = taffy::Size {
            width: taffy::LengthPercentageAuto::length(viewport.width),
            height: taffy::LengthPercentageAuto::length(viewport.height),
        };
    }
    style
}

/// Chave do que `measure_leaf` lê do nó: se não mudou, a medida também não.
fn leaf_key<V>(node: &Node<V>) -> u64 {
    let mut h = key_hasher();
    let text = |h: &mut KeyHasher| {
        node.text.font.hash(h);
        node.text.size.to_bits().hash(h);
        node.text.wrap.hash(h);
        node.text.max_lines.hash(h);
    };
    match &node.kind {
        NodeKind::Text(s) => {
            1u8.hash(&mut h);
            s.hash(&mut h);
            text(&mut h);
        }
        NodeKind::TextField(f) => {
            2u8.hash(&mut h);
            f.data.text.hash(&mut h);
            f.data.placeholder.hash(&mut h);
            text(&mut h);
        }
        NodeKind::Image(src) => {
            3u8.hash(&mut h);
            src.size().hash(&mut h);
        }
        NodeKind::Code(c) => {
            // O retrato muda a cada edição: ponteiro + versão bastam, sem hash do texto.
            4u8.hash(&mut h);
            (std::rc::Rc::as_ptr(&c.data.snap) as usize).hash(&mut h);
            c.data.snap.version().hash(&mut h);
            c.data.gutter.hash(&mut h);
            c.data.wrap.hash(&mut h);
            c.data.line_height.to_bits().hash(&mut h);
            c.data.padding.to_bits().hash(&mut h);
            text(&mut h);
        }
        NodeKind::Flow(f) => {
            5u8.hash(&mut h);
            (std::rc::Rc::as_ptr(&f.data.doc) as usize).hash(&mut h);
            f.data.doc.version.hash(&mut h);
            f.data.selectable.is_some().hash(&mut h);
            f.data.settings.rich.hash(&mut h);
            f.data.settings.line_height.to_bits().hash(&mut h);
            f.data.settings.para_gap.to_bits().hash(&mut h);
            f.data.settings.mono.hash(&mut h);
            (f.data.padding.0.to_bits(), f.data.padding.1.to_bits()).hash(&mut h);
            (f.data.min_lines, f.data.max_lines).hash(&mut h);
            f.data.placeholder.hash(&mut h);
            text(&mut h);
        }
        NodeKind::Div | NodeKind::Icon(..) | NodeKind::Polygon(..) => 0u8.hash(&mut h),
    }
    h.finish()
}

impl LayoutEngine {
    /// Esquece medidas e força recriar a árvore taffy (mudou DPI ou fonte).
    pub(crate) fn invalidate(&mut self) {
        self.cache.clear();
        self.stale = true;
    }

    /// Atualiza a árvore de layout (incremental quando a forma não mudou) e calcula a raiz
    /// principal na viewport. Raízes de overlay ficam prontas para `compute_overlay`.
    /// `only` = os únicos nós que mudaram desde o último cálculo, quando se sabe quais são.
    pub(crate) fn compute<V>(&mut self, nodes: &[Node<V>], viewport: Size, kept: &[Kept], only: Option<&[u32]>, measurer: &mut dyn TextMeasurer) {
        self.tree.computed = 0;
        if nodes.is_empty() {
            self.tree.clear();
            self.shapes.clear();
            return;
        }
        let same_shape = !self.stale
            && self.shapes.len() == nodes.len()
            && (only.is_some() || nodes.iter().zip(&self.shapes).all(|(n, s)| *s == Shape::of(n)));
        match only {
            Some(only) if same_shape => only.iter().for_each(|&i| self.refresh(nodes, i as usize, viewport)),
            _ if same_shape => {
                let mut skip = Skip::new(kept.iter().filter(|k| k.new == k.old));
                (0..nodes.len()).filter(|&i| !skip.contains(i)).for_each(|i| self.refresh(nodes, i, viewport));
            }
            _ => self.rebuild(nodes, viewport, kept),
        }
        let space = taffy::Size {
            width: AvailableSpace::Definite(viewport.width),
            height: AvailableSpace::Definite(viewport.height),
        };
        let mut pass = Pass { tree: &mut self.tree, nodes, cache: &mut self.cache, measurer };
        pass.settle();
        pass.run(0, space);
    }

    /// Mesma forma: só estilo ou conteúdo diferente suja o nó.
    fn refresh<V>(&mut self, nodes: &[Node<V>], i: usize, viewport: Size) {
        let style = node_style(nodes, i, viewport);
        if style != *self.tree.style(i) {
            let parent = nodes[i].parent;
            self.tree.set_style(i, style, (parent != NO_PARENT).then_some(parent as usize));
        }
        if !matches!(nodes[i].kind, NodeKind::Div) {
            self.tree.set_content(i, leaf_key(&nodes[i]));
        }
    }

    /// Forma nova: recria tudo, menos as subárvores reaproveitadas (`kept`), que ficam com o
    /// layout em cache.
    fn rebuild<V>(&mut self, nodes: &[Node<V>], viewport: Size, kept: &[Kept]) {
        let kept = if self.stale { &[] } else { kept };
        self.stale = false;
        self.tree.reshape(nodes, kept);
        self.shapes.clear();
        self.shapes.extend(nodes.iter().map(Shape::of));
        // A raiz de um trecho entra na conta: o estilo dela pode depender do lugar (overlay).
        let mut skip = Skip::new(kept.iter());
        (0..nodes.len()).filter(|&i| !skip.contains(i)).for_each(|i| self.refresh(nodes, i, viewport));
    }

    /// Calcula a raiz de overlay `root` pelo conteúdo; `min_width` = largura da âncora.
    pub(crate) fn compute_overlay<V>(&mut self, nodes: &[Node<V>], root: usize, viewport: Size, min_width: Option<f32>, measurer: &mut dyn TextMeasurer) {
        let mut style = node_style(nodes, root, viewport);
        if let Some(w) = min_width {
            style.min_size.width = taffy::LengthPercentageAuto::length(w);
        }
        if style != *self.tree.style(root) {
            self.tree.set_style(root, style, None);
        }
        let space = taffy::Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent };
        Pass { tree: &mut self.tree, nodes, cache: &mut self.cache, measurer }.run(root, space);
    }

    pub(crate) fn layout(&self, i: usize) -> &taffy::Layout {
        self.tree.layout(i)
    }

    /// Quantos cálculos de nó o último `compute` fez.
    #[cfg(test)]
    pub(crate) fn computed(&self) -> u32 {
        self.tree.computed
    }

    /// O maior número de medidas guardadas num nó.
    #[cfg(test)]
    pub(crate) fn most_answers(&self) -> usize {
        self.tree.most_answers()
    }
}

/// A raiz sem tamanho explícito ocupa a viewport inteira.
fn fill_viewport(style: &mut taffy::Style, viewport: Size) {
    if style.size.width == taffy::Dimension::auto() {
        style.size.width = taffy::Dimension::length(viewport.width);
    }
    if style.size.height == taffy::Dimension::auto() {
        style.size.height = taffy::Dimension::length(viewport.height);
    }
}

/// Largura de um texto fluido sem largura conhecida (mínimo/máximo de conteúdo).
const DEFAULT_FLOW_W: f32 = 240.0;

pub(super) fn measure_leaf<V>(
    node: &Node<V>,
    known: taffy::Size<Option<f32>>,
    avail: taffy::Size<AvailableSpace>,
    cache: &mut MeasureCache,
    measurer: &mut dyn TextMeasurer,
) -> taffy::Size<f32> {
    if let taffy::Size { width: Some(width), height: Some(height) } = known {
        return taffy::Size { width, height };
    }
    match &node.kind {
        NodeKind::Text(s) => {
            let max_width = if !node.text.wrap {
                None
            } else {
                known.width.or(match avail.width {
                    AvailableSpace::Definite(w) => Some(w),
                    // Mínimo de conteúdo: quebra em toda palavra.
                    AvailableSpace::MinContent => Some(1.0),
                    AvailableSpace::MaxContent => None,
                })
            };
            let m = cache.measure(measurer, s, &node.text, max_width);
            let mut h = m.height;
            if let (Some(n), Some(_)) = (node.text.max_lines, max_width) {
                h = h.min(super::measure::line_height(cache, measurer, &node.text) * n as f32);
            }
            taffy::Size { width: known.width.unwrap_or(m.width), height: known.height.unwrap_or(h) }
        }
        NodeKind::Image(src) => {
            let (w, h) = src.size();
            let (w, h) = (w as f32, h as f32);
            match (known.width, known.height) {
                (Some(kw), None) if w > 0.0 => taffy::Size { width: kw, height: kw * h / w },
                (None, Some(kh)) if h > 0.0 => taffy::Size { width: kh * w / h, height: kh },
                _ => taffy::Size { width: w, height: h },
            }
        }
        NodeKind::TextField(f) => {
            // Uma linha: altura do texto (ou do placeholder); largura natural do conteúdo.
            let shown = if !f.data.text.is_empty() { f.data.text.as_str() } else if !f.data.placeholder.is_empty() { &f.data.placeholder } else { " " };
            let m = cache.measure(measurer, shown, &node.text, None);
            taffy::Size { width: known.width.unwrap_or(m.width + 2.0), height: known.height.unwrap_or(m.height) }
        }
        NodeKind::Code(c) => {
            let k = super::code_metrics(cache, measurer, &c.data, &node.text);
            let width = known.width.or(match avail.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            let (w, h) = super::code_content_size(&c.data, &k, width);
            // Com quebra o editor cabe no espaço que houver.
            let w = width.filter(|_| c.data.wrap).map_or(w, |max| w.min(max));
            taffy::Size { width: known.width.unwrap_or(w), height: known.height.unwrap_or(h) }
        }
        NodeKind::Flow(f) if f.data.selectable.is_some() => {
            // Como `text(..)`: a largura é a do texto, limitada pelo espaço.
            let s = &f.data.doc.text;
            let w = known.width.unwrap_or_else(|| {
                let natural = s.lines().map(|l| cache.measure(measurer, l, &node.text, None).width).fold(0.0, f32::max).ceil() + 1.0;
                match avail.width {
                    AvailableSpace::Definite(w) => natural.min(w),
                    AvailableSpace::MinContent => natural.min(cache.measure(measurer, s, &node.text, Some(1.0)).width.ceil() + 1.0),
                    AvailableSpace::MaxContent => natural,
                }
            });
            let (h, _) = crate::rich::layout::flow_height(cache, measurer, &f.data, w, &node.text);
            taffy::Size { width: w, height: known.height.unwrap_or(h.ceil()) }
        }
        NodeKind::Flow(f) => {
            let w = known.width.or(match avail.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            let (px, py) = f.data.padding;
            let inner = w.map_or(DEFAULT_FLOW_W, |w| w - 2.0 * px);
            let (h, line) = crate::rich::layout::flow_height(cache, measurer, &f.data, inner, &node.text);
            let mut h = h + 2.0 * py;
            if let Some(n) = f.data.min_lines {
                h = h.max(line * n as f32 + 2.0 * py);
            }
            if let Some(n) = f.data.max_lines {
                h = h.min(line * n as f32 + 2.0 * py);
            }
            taffy::Size { width: known.width.unwrap_or(inner + 2.0 * px), height: known.height.unwrap_or(h.ceil()) }
        }
        NodeKind::Div | NodeKind::Polygon(..) => taffy::Size::ZERO,
        NodeKind::Icon(..) => taffy::Size {
            width: known.width.unwrap_or(crate::icon::DEFAULT_SIZE),
            height: known.height.unwrap_or(crate::icon::DEFAULT_SIZE),
        },
    }
}

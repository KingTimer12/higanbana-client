//! Monta a árvore taffy a partir dos nós achatados e calcula o layout.
//!
//! Incremental: quando a forma da árvore (pais, fins de subárvore e tipo de cada nó) é a
//! mesma do frame anterior, os nós taffy são mantidos e só os que mudaram de estilo ou de
//! conteúdo medido ficam sujos; o cache do taffy poupa o resto. Forma diferente recria tudo.
use super::measure::{Fnv, MeasureCache, TextMeasurer};
use super::style_map::to_taffy;
use crate::geometry::Size;
use crate::tree::memo::Kept;
use crate::tree::node::{children, Node, NodeKind};
use std::hash::{Hash, Hasher};
use taffy::{AvailableSpace, NodeId, TaffyTree};

/// O que define a forma de um nó na árvore taffy: pai, fim da subárvore e se é contêiner.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape {
    parent: u32,
    end: u32,
    div: bool,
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

    /// Índice antigo de `i`, dentro de um trecho mas sem contar a raiz dele.
    fn source(&mut self, i: usize) -> Option<usize> {
        self.find(i).filter(|k| k.new as usize != i).map(|k| i - k.new as usize + k.old as usize)
    }

    fn root(&mut self, i: usize) -> Option<usize> {
        self.find(i).filter(|k| k.new as usize == i).map(|k| k.old as usize)
    }

    fn contains(&mut self, i: usize) -> bool {
        self.source(i).is_some()
    }
}

/// Dono do `TaffyTree`: a alocação é reaproveitada entre frames.
pub struct LayoutEngine {
    pub(crate) taffy: TaffyTree<u32>,
    pub(crate) ids: Vec<NodeId>,
    buf: Vec<NodeId>,
    pub(crate) cache: MeasureCache,
    /// Estilos taffy entregues no último `compute` (sem o `min_width` dos overlays).
    styles: Vec<taffy::Style>,
    shapes: Vec<Shape>,
    /// Chave do que a medição de cada folha usa (texto, fonte, tamanho...).
    leaves: Vec<u64>,
    /// Próximo `compute` recria tudo (medidas mudaram: DPI, fontes).
    stale: bool,
}

impl Default for LayoutEngine {
    fn default() -> Self {
        let mut taffy = TaffyTree::new();
        // Sem arredondamento: o texto é desenhado na mesma largura em que foi medido.
        taffy.disable_rounding();
        Self {
            taffy,
            ids: Vec::new(),
            buf: Vec::new(),
            cache: MeasureCache::default(),
            styles: Vec::new(),
            shapes: Vec::new(),
            leaves: Vec::new(),
            stale: true,
        }
    }
}

/// Estilo taffy do nó `i`: a raiz preenche a viewport; raízes de overlay medem o conteúdo.
fn node_style<V>(nodes: &[Node<V>], i: usize, viewport: Size) -> taffy::Style {
    let mut style = to_taffy(&nodes[i].style);
    if i == 0 {
        fill_viewport(&mut style, viewport);
    } else if nodes[i].parent == crate::tree::node::NO_PARENT {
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
    let mut h = Fnv::default();
    let text = |h: &mut Fnv| {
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
            c.data.line_height.to_bits().hash(&mut h);
            c.data.padding.to_bits().hash(&mut h);
            text(&mut h);
        }
        NodeKind::Flow(f) => {
            5u8.hash(&mut h);
            (std::rc::Rc::as_ptr(&f.data.doc) as usize).hash(&mut h);
            f.data.doc.version.hash(&mut h);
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

    /// Atualiza a árvore taffy (incremental quando a forma não mudou) e calcula a raiz
    /// principal na viewport. Raízes de overlay ficam montadas para `compute_overlay`.
    pub(crate) fn compute<V>(&mut self, nodes: &[Node<V>], viewport: Size, kept: &[Kept], measurer: &mut dyn TextMeasurer) {
        if nodes.is_empty() {
            self.taffy.clear();
            self.ids.clear();
            self.styles.clear();
            self.shapes.clear();
            self.leaves.clear();
            return;
        }
        let same_shape = !self.stale
            && self.shapes.len() == nodes.len()
            && nodes.iter().zip(&self.shapes).all(|(n, s)| *s == Shape { parent: n.parent, end: n.end, div: matches!(n.kind, NodeKind::Div) });
        if same_shape {
            self.update(nodes, viewport, kept);
        } else {
            self.rebuild(nodes, viewport, kept);
        }
        let space = taffy::Size {
            width: AvailableSpace::Definite(viewport.width),
            height: AvailableSpace::Definite(viewport.height),
        };
        self.run(nodes, 0, space, measurer);
    }

    /// Mesma forma: só os nós com estilo ou conteúdo diferente ficam sujos no taffy.
    fn update<V>(&mut self, nodes: &[Node<V>], viewport: Size, kept: &[Kept]) {
        let mut skip = Skip::new(kept.iter().filter(|k| k.new == k.old));
        for (i, node) in nodes.iter().enumerate() {
            if skip.contains(i) {
                continue;
            }
            let style = node_style(nodes, i, viewport);
            if style != self.styles[i] {
                self.taffy.set_style(self.ids[i], style.clone()).expect("taffy: estilo");
                self.styles[i] = style;
            }
            if !matches!(node.kind, NodeKind::Div) {
                let key = leaf_key(node);
                if key != self.leaves[i] {
                    self.taffy.mark_dirty(self.ids[i]).expect("taffy: nó");
                    self.leaves[i] = key;
                }
            }
        }
    }

    /// Forma nova: recria os nós taffy (filhos antes dos pais), menos os das subárvores
    /// reaproveitadas (`kept`), que ficam com o layout em cache.
    fn rebuild<V>(&mut self, nodes: &[Node<V>], viewport: Size, kept: &[Kept]) {
        let kept = if self.stale { &[] } else { kept };
        let old = std::mem::take(&mut self.ids);
        self.ids.resize(nodes.len(), NodeId::from(0u64));
        let mut old_styles = std::mem::take(&mut self.styles);
        if kept.is_empty() {
            self.taffy.clear();
        } else {
            self.carry(&old, kept, nodes);
        }
        self.styles.reserve(nodes.len());
        self.shapes.clear();
        self.leaves.clear();
        self.stale = false;
        let mut skip = Skip::new(kept.iter());
        for i in (0..nodes.len()).rev() {
            if let Some(from) = skip.source(i) {
                self.styles.push(std::mem::take(&mut old_styles[from]));
                continue;
            }
            let style = node_style(nodes, i, viewport);
            if let Some(from) = skip.root(i) {
                // Raiz do trecho: o estilo pode depender do lugar (raiz de overlay).
                if style != old_styles[from] {
                    self.taffy.set_style(self.ids[i], style.clone()).expect("taffy: estilo");
                }
                self.styles.push(style);
                continue;
            }
            let id = match nodes[i].kind {
                NodeKind::Div => {
                    self.buf.clear();
                    self.buf.extend(children(nodes, i).map(|c| self.ids[c]));
                    self.taffy.new_with_children(style.clone(), &self.buf)
                }
                _ => self.taffy.new_leaf_with_context(style.clone(), i as u32),
            };
            self.ids[i] = id.expect("taffy: falha ao criar nó");
            self.styles.push(style);
        }
        // Montados de trás para frente: volta à ordem dos nós.
        self.styles.reverse();
        self.shapes.extend(nodes.iter().map(|n| Shape { parent: n.parent, end: n.end, div: matches!(n.kind, NodeKind::Div) }));
        self.leaves.extend(nodes.iter().map(|n| if matches!(n.kind, NodeKind::Div) { 0 } else { leaf_key(n) }));
    }

    /// Passa os ids das subárvores de `kept` para o lugar novo e remove os outros nós.
    fn carry<V>(&mut self, old: &[NodeId], kept: &[Kept], nodes: &[Node<V>]) {
        let mut stay = vec![false; old.len()];
        for k in kept {
            for j in 0..k.len as usize {
                let (from, to) = (k.old as usize + j, k.new as usize + j);
                stay[from] = true;
                self.ids[to] = old[from];
                if from != to && !matches!(nodes[to].kind, NodeKind::Div) {
                    // Sem `set_node_context`, que sujaria o nó: só o índice mudou.
                    if let Some(ix) = self.taffy.get_node_context_mut(old[from]) {
                        *ix = to as u32;
                    }
                }
            }
        }
        // Pais antes dos filhos: remover um filho não percorre a lista do pai.
        for (id, _) in old.iter().zip(&stay).filter(|(_, s)| !**s) {
            self.taffy.remove(*id).expect("taffy: nó");
        }
    }

    /// Calcula a raiz de overlay `root` pelo conteúdo; `min_width` = largura da âncora.
    pub(crate) fn compute_overlay<V>(&mut self, nodes: &[Node<V>], root: usize, min_width: Option<f32>, measurer: &mut dyn TextMeasurer) {
        // O estilo guardado não tem o `min_width`: aplica (ou tira) sem sujar à toa.
        let id = self.ids[root];
        let mut style = self.styles[root].clone();
        if let Some(w) = min_width {
            style.min_size.width = taffy::LengthPercentageAuto::length(w);
        }
        if *self.taffy.style(id).expect("taffy: nó sem estilo") != style {
            self.taffy.set_style(id, style).expect("taffy: estilo");
        }
        let space = taffy::Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent };
        self.run(nodes, root, space, measurer);
    }

    fn run<V>(&mut self, nodes: &[Node<V>], root: usize, space: taffy::Size<AvailableSpace>, measurer: &mut dyn TextMeasurer) {
        let cache = &mut self.cache;
        let result = self.taffy.compute_layout_with_measure(self.ids[root], space, |input, _, ctx, style| {
            taffy::compute_leaf_layout(input, style, |_, _| 0.0, |known, avail| match ctx {
                Some(i) => measure_leaf(&nodes[*i as usize], known, avail, cache, measurer),
                None => taffy::Size::ZERO,
            })
        });
        result.expect("taffy: falha no layout");
    }

    pub(crate) fn layout(&self, i: usize) -> &taffy::Layout {
        self.taffy.layout(self.ids[i]).expect("taffy: nó sem layout")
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

fn measure_leaf<V>(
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
            let (w, h) = super::code_content_size(&c.data, &k);
            taffy::Size { width: known.width.unwrap_or(w), height: known.height.unwrap_or(h) }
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

//! Monta a árvore taffy a partir dos nós achatados e calcula o layout.
//!
//! Incremental: quando a forma da árvore (pais, fins de subárvore e tipo de cada nó) é a
//! mesma do frame anterior, os nós taffy são mantidos e só os que mudaram de estilo ou de
//! conteúdo medido ficam sujos; o cache do taffy poupa o resto. Forma diferente recria tudo.
use super::measure::{Fnv, MeasureCache, TextMeasurer};
use super::style_map::to_taffy;
use crate::geometry::Size;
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
    pub(crate) fn compute<V>(&mut self, nodes: &[Node<V>], viewport: Size, measurer: &mut dyn TextMeasurer) {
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
            self.update(nodes, viewport);
        } else {
            self.rebuild(nodes, viewport);
        }
        let space = taffy::Size {
            width: AvailableSpace::Definite(viewport.width),
            height: AvailableSpace::Definite(viewport.height),
        };
        self.run(nodes, 0, space, measurer);
    }

    /// Mesma forma: só os nós com estilo ou conteúdo diferente ficam sujos no taffy.
    fn update<V>(&mut self, nodes: &[Node<V>], viewport: Size) {
        for (i, node) in nodes.iter().enumerate() {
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

    /// Recria os nós taffy (filhos antes dos pais).
    fn rebuild<V>(&mut self, nodes: &[Node<V>], viewport: Size) {
        self.taffy.clear();
        self.ids.clear();
        self.styles.clear();
        self.shapes.clear();
        self.leaves.clear();
        self.stale = false;
        self.ids.resize(nodes.len(), NodeId::from(0u64));
        for i in (0..nodes.len()).rev() {
            let style = node_style(nodes, i, viewport);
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
        NodeKind::Div | NodeKind::Polygon(..) => taffy::Size::ZERO,
        NodeKind::Icon(..) => taffy::Size {
            width: known.width.unwrap_or(crate::icon::DEFAULT_SIZE),
            height: known.height.unwrap_or(crate::icon::DEFAULT_SIZE),
        },
    }
}

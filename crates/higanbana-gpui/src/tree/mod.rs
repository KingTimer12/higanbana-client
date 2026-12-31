//! Árvore viva entre frames: nós achatados, layout, rolagem, foco, overlays e entrada.
pub(crate) mod node;
pub(crate) mod code;
pub(crate) mod flow;
mod overlay;
mod exit;
mod focus_stack;
pub(crate) mod memo;
mod relayout;
#[cfg(test)]
mod tests_transform;
#[cfg(test)]
mod tests_memo;
#[cfg(test)]
mod tests_hit_regions;
mod hit_regions;
#[cfg(test)]
mod tests_scroll;
mod icons;
pub(crate) mod motion;
mod scroll;
pub(crate) mod scrollbar;
mod visible;
mod transform;

use crate::element::{Element, ElementId};
use crate::geometry::{Point, Rect, Size};
use crate::layout::{LayoutEngine, ScrollOffsets, TextMeasurer};
use crate::style::TextStyle;
use node::{Node, OverlayRoot};
use crate::hash::FastMap;

pub use overlay::place_overlay;

/// Identidade de um nó que sobrevive à reconstrução quando ele tem `id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeKey {
    Id(ElementId),
    Index(u32),
}

/// Quem recebeu o `mouse_down`, para comparar com quem recebe o `mouse_up` depois de uma
/// reconstrução que pode ter mudado a ordem dos irmãos: o ancestral mais próximo com `id` (ou o
/// próprio nó) e a posição dentro da subárvore dele. Só se compara; nunca se procura por ela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PressKey {
    scope: Option<ElementId>,
    offset: u32,
}

/// Estado de UI que a `App` mantém; usável sem GPU (testes).
pub struct Tree<V> {
    pub(crate) nodes: Vec<Node<V>>,
    pub(crate) overlays: Vec<OverlayRoot<V>>,
    pub(crate) engine: LayoutEngine,
    pub(crate) offsets: ScrollOffsets,
    /// Deslocamento em x dos contêineres `ScrollXY` (o y fica em `offsets`).
    pub(crate) offsets_x: ScrollOffsets,
    /// Arraste do polegar de uma barra de rolagem em curso.
    pub(crate) scrollbar_drag: Option<scrollbar::Drag>,
    /// Rolagem horizontal dos campos de texto, por id.
    pub(crate) field_scroll: FastMap<ElementId, f32>,
    /// Rolagem (x, y) dos editores de código e o `epoch` do cursor já revelado.
    pub(crate) code_scroll: FastMap<ElementId, (f32, f32, std::time::Instant)>,
    /// Rolagem suave dos editores de código (continua entre reconstruções).
    pub(crate) code_anim: FastMap<ElementId, crate::code::ScrollAnim>,
    pub(crate) viewport: Size,
    /// Última posição do mouse (lógica), se dentro da janela.
    pub(crate) mouse: Option<Point>,
    /// Nó mais profundo sob o mouse.
    pub(crate) hovered: Option<u32>,
    /// Elemento clicável que recebeu o botão pressionado.
    pub(crate) pressed: Option<PressKey>,
    /// Nó que capturou o ponteiro (arraste) até o botão subir.
    pub(crate) captured: Option<NodeKey>,
    /// Arraste de elemento armado ou em curso (`draggable`/`drop_target`).
    pub(crate) drag: Option<crate::input::DragSession>,
    /// Arrasto de arquivos do SO sobre a janela: caminhos e última posição.
    pub(crate) file_drag: Option<(Vec<std::path::PathBuf>, Point)>,
    /// Atalhos da janela (`App::bind`, `cx.bind`).
    pub keymap: crate::input::Keymap<V>,
    /// Botão esquerdo está segurado.
    pub(crate) button_down: bool,
    /// Último clique (elemento, posição, hora) para reconhecer o duplo clique.
    pub(crate) last_click: Option<(PressKey, Point, std::time::Instant)>,
    /// Rolagem num contêiner `rerender_on_scroll` pede reconstrução.
    pub(crate) scroll_rerender: bool,
    /// Elementos com `on_hover` atualmente sob o mouse.
    pub(crate) hover_owners: Vec<NodeKey>,
    pub(crate) focused: Option<ElementId>,
    pub(crate) focus_visible: bool,
    /// Primeiro nó que recebe entrada (raiz do overlay modal do topo, ou 0).
    pub(crate) barrier: usize,
    /// Overlays ativos (modais ou com autofocus) e o foco a devolver ao fecharem.
    pub(crate) overlay_focus: Vec<focus_stack::Entry>,
    /// A reconstrução mudou o foco: o app renderiza de novo para mostrar.
    pub(crate) focus_moved: bool,
    /// Tweens de movimento dos elementos (fora do `Animator` da view: não reconstroem).
    pub(crate) motion: crate::anim::Animator,
    /// Subárvores que podem ser reaproveitadas na próxima reconstrução.
    pub(crate) memos: std::rc::Rc<memo::MemoTable>,
    /// Trechos iguais aos da árvore anterior (consumido pelo próximo layout).
    pub(crate) kept: Vec<memo::Kept>,
    /// Nós que a última reconstrução trouxe prontos (`cx.memo`).
    pub(crate) reused: u32,
    /// Memória dos nós da árvore anterior.
    spare: Vec<Node<V>>,
    /// Nós com movimento, em pré-ordem.
    pub(crate) movers: Vec<u32>,
    /// Memória da lista de nós que um passo de movimento redimensionou.
    resized: Vec<u32>,
}

impl<V> Default for Tree<V> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            overlays: Vec::new(),
            engine: LayoutEngine::default(),
            offsets: ScrollOffsets::default(),
            offsets_x: ScrollOffsets::default(),
            scrollbar_drag: None,
            field_scroll: FastMap::default(),
            code_scroll: FastMap::default(),
            code_anim: FastMap::default(),
            viewport: Size::default(),
            mouse: None,
            hovered: None,
            pressed: None,
            captured: None,
            drag: None,
            file_drag: None,
            keymap: crate::input::Keymap::default(),
            button_down: false,
            last_click: None,
            hover_owners: Vec::new(),
            focused: None,
            focus_visible: false,
            barrier: 0,
            overlay_focus: Vec::new(),
            focus_moved: false,
            scroll_rerender: false,
            motion: Default::default(),
            memos: Default::default(),
            kept: Vec::new(),
            reused: 0,
            spare: Vec::new(),
            movers: Vec::new(),
            resized: Vec::new(),
        }
    }
}

impl<V> Tree<V> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Troca a árvore de elementos e refaz o layout inteiro.
    pub fn rebuild(&mut self, root: Element<V>, base: &TextStyle, viewport: Size, measurer: &mut dyn TextMeasurer) {
        let selections = self.take_selections();
        let mut pass = memo::MemoPass::new(std::mem::replace(&mut self.nodes, std::mem::take(&mut self.spare)), std::mem::take(&mut self.memos));
        pass.panels = exit::panels(&self.overlays, &pass.old);
        node::flatten(root, base, &mut self.nodes, &mut self.overlays, &mut pass);
        let memo::MemoPass { old, table, kept, .. } = pass;
        self.spare = old.finish();
        self.memos = std::rc::Rc::new(table);
        self.reused = kept.iter().map(|k| k.len).sum();
        self.kept = kept;
        self.restore_selections(selections);
        self.index_motion();
        self.barrier = self.overlays.iter().rev().find(|o| o.spec.modal).map_or(0, |o| o.root as usize);
        self.sync_overlay_focus();
        self.relayout(viewport, measurer);
    }

    /// Esquece medidas de texto (mudou DPI ou fonte).
    pub fn clear_measure_cache(&mut self) {
        self.engine.invalidate();
        for n in &mut self.nodes {
            n.shown_w = f32::NAN;
        }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Caixa absoluta do nó `i` (pré-ordem; overlays depois da árvore principal).
    pub fn rect(&self, i: usize) -> Rect {
        self.nodes[i].rect
    }

    /// Índice do primeiro nó com o `id` dado.
    /// Texto que será pintado no nó `i` (já cortado pelo `line_clamp`).
    #[cfg(test)]
    pub(crate) fn text_shown(&self, i: usize) -> &str {
        match &self.nodes[i].kind {
            node::NodeKind::Text(s) => self.nodes[i].shown.as_deref().unwrap_or(s),
            _ => "",
        }
    }

    pub fn find(&self, id: impl Into<ElementId>) -> Option<usize> {
        let id = Some(id.into());
        self.nodes.iter().position(|n| n.id == id)
    }

    /// Deslocamento de rolagem atual do contêiner `id`.
    pub fn scroll_offset(&self, id: impl Into<ElementId>) -> f32 {
        self.offsets.get(&id.into()).copied().unwrap_or(0.0)
    }

    /// Quantos overlays a última reconstrução produziu.
    pub fn overlay_count(&self) -> usize {
        self.overlays.len()
    }

    /// Fim (exclusivo) da árvore principal; overlays começam aqui.
    pub(crate) fn main_end(&self) -> usize {
        self.overlays.first().map_or(self.nodes.len(), |o| o.root as usize)
    }

    pub(crate) fn key_of(&self, i: usize) -> NodeKey {
        self.nodes[i].id.map_or(NodeKey::Index(i as u32), NodeKey::Id)
    }

    pub(crate) fn press_key(&self, i: usize) -> PressKey {
        let mut at = i;
        loop {
            let n = &self.nodes[at];
            if n.id.is_some() || n.parent == node::NO_PARENT {
                // Sem `id` até a raiz: o índice na árvore inteira.
                let start = if n.id.is_some() { at } else { 0 };
                return PressKey { scope: n.id, offset: (i - start) as u32 };
            }
            at = n.parent as usize;
        }
    }

    pub(crate) fn resolve(&self, key: NodeKey) -> Option<usize> {
        match key {
            NodeKey::Id(id) => self.find(id),
            NodeKey::Index(i) => ((i as usize) < self.nodes.len()).then_some(i as usize),
        }
    }
}

//! Nós achatados em pré-ordem: a subárvore de `i` ocupa `i..end`.
//! Overlays viram raízes extras depois da árvore principal (por cima dela).
use crate::element::{ClickHandler, CodeData, Element, ElementId, FieldData, FlowData, HoverStyle, ImageSource, Interactivity, Kind, OverlaySpec};
use crate::geometry::Rect;
use super::memo::{inherit, MemoPass, MemoSpec, Plan};
use crate::style::{Style, TextStyle};
use std::borrow::Cow;

pub(crate) const NO_PARENT: u32 = u32::MAX;

/// Campo de texto já medido: x de cada fronteira de caractere e rolagem horizontal.
pub(crate) struct FieldNode {
    pub data: FieldData,
    pub carets: Vec<f32>,
    pub scroll: f32,
    /// Altura de uma linha (texto centralizado verticalmente no campo).
    pub line_h: f32,
}

/// Editor de código já medido: grade (largura da célula, altura da linha), gutter
/// e rolagem própria.
pub(crate) struct CodeNode {
    pub data: CodeData,
    pub cell_w: f32,
    pub line_h: f32,
    /// Altura do texto dentro da linha (para centralizar).
    pub text_h: f32,
    pub gutter_w: f32,
    /// Rolagem (x, y) e o máximo de cada eixo, em pixels do layout.
    pub scroll: (f32, f32),
    pub max: (f32, f32),
    /// Rolagem suave em curso (`smooth`): o pintor usa `anim.at(now)` no lugar de `scroll`.
    pub anim: Option<crate::code::ScrollAnim>,
    /// Linhas de tela, com a quebra de linha ligada.
    pub map: Option<std::rc::Rc<crate::code::wrap::WrapMap>>,
}

impl CodeNode {
    pub fn rows(&self) -> crate::code::wrap::Rows<'_> {
        self.data.snap.rows(self.map.as_deref())
    }
}

/// Texto fluido (text area / editor rico) já montado: layout e rolagem vertical.
pub(crate) struct FlowNode {
    pub data: FlowData,
    pub layout: Option<std::rc::Rc<crate::rich::FlowLayout>>,
    pub scroll: f32,
    pub max: f32,
}

pub(crate) enum NodeKind {
    Div,
    Text(Cow<'static, str>),
    Image(ImageSource),
    /// Ícone e a rasterização para a escala atual (`Tree::resolve_icons`).
    Icon(&'static str, Option<ImageSource>),
    TextField(Box<FieldNode>),
    Code(Box<CodeNode>),
    Flow(Box<FlowNode>),
    /// Polígono, cor e a máscara rasterizada (`Tree::resolve_icons`).
    Polygon(std::rc::Rc<[(f32, f32)]>, crate::color::Color, Option<ImageSource>),
}

pub(crate) struct Node<V> {
    pub kind: NodeKind,
    pub style: Style,
    /// Estilo de texto já herdado (usado por nós de texto).
    pub text: TextStyle,
    pub id: Option<ElementId>,
    pub hover: Option<HoverStyle>,
    pub on_click: Option<ClickHandler<V>>,
    pub interact: Option<Box<Interactivity<V>>>,
    /// Movimento resolvido na pintura (hover com transição, entrada, laço, sinais).
    pub motion: Option<Box<crate::live::Motion>>,
    /// Um descendente acende com o hover deste nó (`hover_group`).
    pub hover_group: bool,
    /// Este nó ou um ancestral está desabilitado.
    pub disabled: bool,
    pub parent: u32,
    /// Fim (exclusivo) da subárvore.
    pub end: u32,
    /// Caixa de borda absoluta, já com a rolagem aplicada.
    pub rect: Rect,
    /// Caixa de conteúdo (sem borda/padding), absoluta.
    pub content: Rect,
    /// Região visível herdada dos ancestrais que recortam (para hit test).
    pub clip: Rect,
    /// Rolagem máxima (só contêineres de rolagem).
    pub scroll_max: f32,
    /// Rolagem máxima em x (só `ScrollXY`; nos de um eixo fica 0).
    pub scroll_max_x: f32,
    /// Escala acumulada dos transforms deste nó e dos ancestrais (texto, raios, bordas).
    pub paint_scale: f32,
    /// Texto cortado pelo `line_clamp` (pintado no lugar do original).
    pub shown: Option<Box<str>>,
    /// Largura para a qual `shown` foi calculado (`NaN` = refazer).
    pub shown_w: f32,
}

/// Raiz de overlay: índice do nó e a configuração.
pub(crate) struct OverlayRoot<V> {
    pub root: u32,
    pub spec: Box<OverlaySpec<V>>,
}

type Deferred<V> = Vec<Option<(Box<OverlaySpec<V>>, Element<V>, TextStyle)>>;

/// Achata `root` em `out` e os overlays encontrados (em qualquer profundidade) em
/// raízes extras. Reaproveita a capacidade dos Vecs entre frames.
pub(crate) fn flatten<V>(root: Element<V>, base: &TextStyle, out: &mut Vec<Node<V>>, overlays: &mut Vec<OverlayRoot<V>>, memo: &mut MemoPass<V>) {
    out.clear();
    overlays.clear();
    let mut deferred = Deferred::new();
    push(root, NO_PARENT, base, false, out, &mut deferred, memo);
    let mut k = 0;
    // Overlays aninhados em overlays entram no fim da fila: ficam por cima.
    while k < deferred.len() {
        let (spec, content, text) = deferred[k].take().expect("cada overlay é visitado uma vez");
        let (root, mark) = (out.len(), memo.mark());
        let leaving = spec.exit.filter(|x| x.leaving);
        overlays.push(OverlayRoot { root: root as u32, spec });
        // Antes do conteúdo novo: um `cx.memo` dele levaria embora um pedaço do antigo.
        let before = leaving.and_then(|x| memo.take_panel(x.key));
        push(content, NO_PARENT, &text, false, out, &mut deferred, memo);
        if out.len() == root {
            // O conteúdo era só um memo que saiu junto com outro overlay.
            push(crate::element::div(), NO_PARENT, &text, false, out, &mut deferred, memo);
        }
        if let Some(x) = leaving {
            memo.forget(mark, root);
            super::exit::leave(out, root, x.key, before);
        }
        k += 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn push_memo<V>(spec: MemoSpec, content: Option<Element<V>>, parent: u32, inherited: &TextStyle, disabled: bool, out: &mut Vec<Node<V>>, deferred: &mut Deferred<V>, memo: &mut MemoPass<V>) {
    let Some(content) = content else {
        let range = memo.reuse(spec.id, parent, out);
        debug_assert!(range.is_some() || memo.left, "cx.memo: subárvore guardada sumiu");
        // Texto herdado novo muda medidas: o layout confere o trecho todo.
        if range.is_some_and(|r| inherit(out, r, inherited, disabled)) {
            memo.kept.pop();
        }
        return;
    };
    let (start, overlays, mark) = (out.len(), deferred.len(), memo.mark());
    push(content, parent, inherited, disabled, out, deferred, memo);
    // Overlay mora fora da subárvore: enquanto houver um aberto, monta de novo.
    if let Plan::Keep(reads) = &spec.plan
        && deferred.len() == overlays
        && out.len() > start
    {
        memo.keep(&spec, reads.clone(), start, out.len(), mark);
    }
}

fn push<V>(e: Element<V>, parent: u32, inherited: &TextStyle, disabled: bool, out: &mut Vec<Node<V>>, deferred: &mut Deferred<V>, memo: &mut MemoPass<V>) {
    let kind = match e.kind {
        Kind::Overlay(spec) => {
            if let Some(content) = e.children.into_iter().next() {
                deferred.push(Some((spec, content, inherited.clone())));
            }
            return;
        }
        Kind::Memo(spec) => {
            debug_assert!(e.style == Style::default() && e.children.len() <= 1 && e.id.is_none(), "cx.memo: envolva o resultado num div() para dar estilo ou filhos");
            return push_memo(*spec, e.children.into_iter().next(), parent, inherited, disabled, out, deferred, memo);
        }
        Kind::Div => NodeKind::Div,
        Kind::Text(s) => NodeKind::Text(s),
        Kind::Image(src) => NodeKind::Image(src),
        Kind::Icon(name) => NodeKind::Icon(name, None),
        Kind::Polygon(points, color) => NodeKind::Polygon(points, color, None),
        Kind::TextField(data) => NodeKind::TextField(Box::new(FieldNode { data: *data, carets: Vec::new(), scroll: 0.0, line_h: 0.0 })),
        Kind::Flow(data) => NodeKind::Flow(Box::new(FlowNode { data: *data, layout: None, scroll: 0.0, max: 0.0 })),
        Kind::Code(data) => NodeKind::Code(Box::new(CodeNode { data: *data, cell_w: 0.0, line_h: 0.0, text_h: 0.0, gutter_w: 0.0, scroll: (0.0, 0.0), max: (0.0, 0.0), anim: None, map: None })),
    };
    let index = out.len() as u32;
    let text = inherited.refined(&e.style.text);
    let disabled = disabled || e.interact.as_ref().is_some_and(|i| i.disabled);
    out.push(Node {
        kind,
        style: e.style,
        text,
        id: e.id,
        hover: e.hover,
        on_click: e.on_click,
        interact: e.interact,
        motion: e.motion,
        hover_group: false,
        disabled,
        parent,
        end: index + 1,
        rect: Rect::default(),
        content: Rect::default(),
        clip: Rect::default(),
        scroll_max: 0.0,
        scroll_max_x: 0.0,
        paint_scale: 1.0,
        shown: None,
        shown_w: f32::NAN,
    });
    if !e.children.is_empty() {
        // Clona o estilo herdado só uma vez por pai com filhos.
        let inherited = out[index as usize].text.clone();
        for child in e.children {
            push(child, index, &inherited, disabled, out, deferred, memo);
        }
    }
    out[index as usize].end = out.len() as u32;
}

/// Itera os filhos diretos de `i`.
pub(crate) fn children<V>(nodes: &[Node<V>], i: usize) -> impl Iterator<Item = usize> + '_ {
    let end = nodes[i].end as usize;
    let mut next = i + 1;
    std::iter::from_fn(move || {
        if next >= end {
            return None;
        }
        let c = next;
        next = nodes[c].end as usize;
        Some(c)
    })
}

/// `a` é `b` ou ancestral de `b`?
pub(crate) fn contains<V>(nodes: &[Node<V>], a: usize, b: usize) -> bool {
    a <= b && b < nodes[a].end as usize
}

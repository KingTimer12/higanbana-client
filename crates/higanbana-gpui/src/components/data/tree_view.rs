//! `TreeView`: árvore virtualizada (100 mil nós visíveis) sobre `VirtualList::uniform`.
//!
//! A árvore é do app (raízes, `Children` e rótulo por `NodeId`); o estado
//! (`TreeState`) guarda abertos, seleção, foco, filtro e o achatamento em cache, que só
//! é refeito quando os abertos, o filtro ou a `generation` do app mudam. Só as linhas
//! visíveis são construídas.
//!
//! Animações (todas pelo animator, então `reduce_motion` vale): chevron girando, filhos
//! entrando por opacidade e deslocamento (sem animar altura, que deslocaria a lista
//! uniforme inteira), ponto de status pulsando enquanto conecta e mola até a cor final,
//! e o pulso do `Skeleton` na linha "Carregando". Em repouso nada pede quadros.
use crate::labels::labels;
use super::selection::Mode;
use super::tree_state::{index_of, match_span, ChildState, Children, DropPosition, FlatRow, FlattenOpts, NodeId, RowKind, TreeKey, TreeState};
use crate::anim::Transition;
use crate::color::Color;
use crate::components::basic::{Component, Skeleton};
use crate::components::list::VirtualList;
use crate::components::overlay::{ContextMenu, MenuItem, MenuState};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, overlay, text, Anchor, AnchorAlign, Element, ElementId};
use crate::geometry::Point;
use crate::gfx::MouseButton;
use crate::icon::icon;
use crate::style::{pct, Styled};
use crate::theme::Theme;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Altura das linhas.
pub const TREE_ROW_H: f32 = 26.0;
/// Recuo por nível (padrão de `TreeView::indent`).
const INDENT: f32 = 16.0;
const CHEVRON_TURN: Transition = Transition::ms(150);
/// Entrada dos filhos de um nó recém-aberto.
const ENTER: Transition = Transition::ms(150);
/// Deslocamento inicial (px) dos filhos entrando.
const ENTER_DY: f32 = -6.0;
const STATUS_SPRING: Transition = Transition::spring(220.0, 20.0);
const PULSE: Transition = Transition::ms(700).yoyo();
/// Espera, entrada e largura máxima da dica.
const TIP_DELAY: Duration = Duration::from_millis(500);
const TIP_FADE: Transition = Transition::ms(150);
const TIP_MAX_W: f32 = 360.0;

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut TreeState>;
type MenuLens<V> = Rc<dyn Fn(&mut V) -> &mut MenuState>;
type OnNode<V> = Rc<dyn Fn(&mut V, NodeId, &mut EventCx)>;
type OnToggle<V> = Rc<dyn Fn(&mut V, NodeId, bool, &mut EventCx)>;
type OnMenu<V> = Rc<dyn Fn(&mut V, NodeId, Point, &mut EventCx)>;
type OnSelect<V> = Rc<dyn Fn(&mut V, &BTreeSet<NodeId>, &mut EventCx)>;
type OnDrop<V> = Rc<dyn Fn(&mut V, &[NodeId], NodeId, DropPosition, &mut EventCx)>;

/// Status de um nó (ponto colorido antes do rótulo, ex.: conexão).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeStatus {
    Idle,
    /// Pulsa enquanto dura.
    Connecting,
    Connected,
    Error,
}

/// Cor do ponto de status.
pub fn status_color(s: NodeStatus, t: &Theme) -> Color {
    match s {
        NodeStatus::Idle => t.muted_foreground,
        NodeStatus::Connecting => t.warning,
        NodeStatus::Connected => t.success,
        NodeStatus::Error => t.destructive,
    }
}

/// Menu de contexto da árvore: estado, lente e itens por nó.
struct NodeMenu<'a, V> {
    state: &'a MenuState,
    lens: MenuLens<V>,
    items: Box<dyn Fn(NodeId) -> Vec<MenuItem<V>> + 'a>,
}

/// Payload do arraste de nós: a árvore de origem e os nós (a seleção, se o arrastado
/// estava nela).
#[derive(Clone, Debug)]
pub struct TreeDrag {
    pub tree: ElementId,
    pub ids: Rc<[NodeId]>,
}

fn sub(id: ElementId, part: &str) -> ElementId {
    ElementId(id.0.rotate_left(17) ^ ElementId::from(part).0)
}

/// Id estável por nó (sobrevive à rolagem e ao achatamento).
fn node_key(id: ElementId, part: &str, node: NodeId) -> ElementId {
    ElementId(sub(id, part).0 ^ node.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29))
}

/// Árvore virtualizada.
///
/// ```ignore
/// TreeView::new("db", &self.tree, |v: &mut App| &mut v.tree, &self.roots, |id| v.children(id), |id| v.name(id).into())
///     .generation(self.gen)
///     .on_toggle(|v, id, open, _| if open { v.load(id) })
///     .render(cx)
/// ```
pub struct TreeView<'a, V> {
    id: ElementId,
    state: &'a TreeState,
    lens: Lens<V>,
    roots: &'a [NodeId],
    children: Box<dyn Fn(NodeId) -> Children<'a> + 'a>,
    label: Box<dyn Fn(NodeId) -> Cow<'a, str> + 'a>,
    generation: u64,
    icon: Option<Box<dyn Fn(NodeId) -> Option<&'static str> + 'a>>,
    status: Option<Box<dyn Fn(NodeId) -> Option<NodeStatus> + 'a>>,
    detail: Option<Box<dyn Fn(NodeId) -> Option<Cow<'a, str>> + 'a>>,
    icon_color: Option<Box<dyn Fn(NodeId) -> Option<Color> + 'a>>,
    label_weight: Option<Box<dyn Fn(NodeId) -> Option<u16> + 'a>>,
    detail_right: bool,
    detail_font: Option<Cow<'a, str>>,
    indent: f32,
    row_inset: (f32, f32),
    child_state: Option<Box<dyn Fn(NodeId) -> Option<ChildState<'a>> + 'a>>,
    filter_by: Option<Box<dyn Fn(NodeId, &str) -> bool + 'a>>,
    toggle_on_click: Option<Box<dyn Fn(NodeId) -> bool + 'a>>,
    detail_color: Option<Box<dyn Fn(NodeId) -> Option<Color> + 'a>>,
    status_color: Option<Box<dyn Fn(NodeId) -> Option<Color> + 'a>>,
    tooltip: Option<Box<dyn Fn(NodeId) -> Option<Cow<'a, str>> + 'a>>,
    menu: Option<NodeMenu<'a, V>>,
    draggable: Option<Box<dyn Fn(NodeId) -> bool + 'a>>,
    empty: Option<Element<V>>,
    on_toggle: Option<OnToggle<V>>,
    on_click: Option<OnNode<V>>,
    on_activate: Option<OnNode<V>>,
    on_select: Option<OnSelect<V>>,
    on_context_menu: Option<OnMenu<V>>,
    on_retry: Option<OnNode<V>>,
    on_load_more: Option<OnNode<V>>,
    on_drop: Option<OnDrop<V>>,
}

impl<'a, V: 'static> TreeView<'a, V> {
    /// `roots` e, por nó, `children` e `label` (só chamados no achatamento e nas linhas
    /// visíveis).
    pub fn new(
        id: impl Into<ElementId>,
        state: &'a TreeState,
        lens: impl Fn(&mut V) -> &mut TreeState + 'static,
        roots: &'a [NodeId],
        children: impl Fn(NodeId) -> Children<'a> + 'a,
        label: impl Fn(NodeId) -> Cow<'a, str> + 'a,
    ) -> Self {
        TreeView {
            id: id.into(),
            state,
            lens: Rc::new(lens),
            roots,
            children: Box::new(children),
            label: Box::new(label),
            generation: 0,
            icon: None,
            status: None,
            detail: None,
            icon_color: None,
            label_weight: None,
            detail_right: false,
            detail_font: None,
            indent: INDENT,
            row_inset: (0.0, 0.0),
            child_state: None,
            filter_by: None,
            toggle_on_click: None,
            detail_color: None,
            status_color: None,
            tooltip: None,
            menu: None,
            draggable: None,
            empty: None,
            on_toggle: None,
            on_click: None,
            on_activate: None,
            on_select: None,
            on_context_menu: None,
            on_retry: None,
            on_load_more: None,
            on_drop: None,
        }
    }

    /// Versão da árvore do app: suba quando os filhos ou rótulos mudarem (refaz o
    /// achatamento em cache).
    pub fn generation(mut self, g: u64) -> Self {
        self.generation = g;
        self
    }

    /// Ícone Lucide por nó.
    pub fn icon(mut self, f: impl Fn(NodeId) -> Option<&'static str> + 'a) -> Self {
        self.icon = Some(Box::new(f));
        self
    }

    /// Ponto de status por nó.
    pub fn status(mut self, f: impl Fn(NodeId) -> Option<NodeStatus> + 'a) -> Self {
        self.status = Some(Box::new(f));
        self
    }

    /// Texto secundário depois do rótulo (o banco da conexão, uma contagem), esmaecido. Sem
    /// espaço, ele é cortado antes do rótulo.
    pub fn detail(mut self, f: impl Fn(NodeId) -> Option<Cow<'a, str>> + 'a) -> Self {
        self.detail = Some(Box::new(f));
        self
    }

    /// Cor do ícone por nó (a etiqueta da conexão, `primary` no escolhido); `None` fica esmaecido.
    pub fn icon_color(mut self, f: impl Fn(NodeId) -> Option<Color> + 'a) -> Self {
        self.icon_color = Some(Box::new(f));
        self
    }

    /// Peso do rótulo por nó (500 ou 600 para destacar as raízes); `None` herda.
    pub fn label_weight(mut self, f: impl Fn(NodeId) -> Option<u16> + 'a) -> Self {
        self.label_weight = Some(Box::new(f));
        self
    }

    /// Detalhe encostado à direita da linha, com até 40% dela; sem espaço, o rótulo é cortado
    /// antes. Padrão: logo depois do rótulo.
    pub fn detail_right(mut self, on: bool) -> Self {
        self.detail_right = on;
        self
    }

    /// Fonte do detalhe (`CODE_FONT` para mono). Padrão: a do rótulo.
    pub fn detail_font(mut self, family: impl Into<Cow<'a, str>>) -> Self {
        self.detail_font = Some(family.into());
        self
    }

    /// Recuo por nível, em px (padrão 16).
    pub fn indent(mut self, px: f32) -> Self {
        self.indent = px.max(0.0);
        self
    }

    /// Afasta o fundo da linha (seleção, mouse em cima) das laterais e das vizinhas, em px. A
    /// altura continua `TREE_ROW_H` e a linha inteira segue clicável. Padrão: `(0, 0)`.
    pub fn row_inset(mut self, x: f32, y: f32) -> Self {
        self.row_inset = (x.max(0.0), y.clamp(0.0, TREE_ROW_H / 4.0));
        self
    }

    /// Linha de carregando ou de erro junto dos filhos de um nó aberto, acima deles. Para um
    /// nó que não tem filhos a mostrar, bastam `Children::Loading` e `Children::Error`. Suba
    /// `generation` quando mudar.
    pub fn child_state(mut self, f: impl Fn(NodeId) -> Option<ChildState<'a>> + 'a) -> Self {
        self.child_state = Some(Box::new(f));
        self
    }

    /// Decide se um nó casa o texto de `TreeState::set_filter` (em minúsculas), no lugar do
    /// rótulo: buscar também no detalhe, no schema, por prefixo... `matches_filter` ajuda. O
    /// destaque continua sendo só no rótulo.
    pub fn filter_by(mut self, f: impl Fn(NodeId, &str) -> bool + 'a) -> Self {
        self.filter_by = Some(Box::new(f));
        self
    }

    /// Clique simples num nó expansível também abre ou fecha (padrão: só o chevron, o duplo
    /// clique e as setas). O duplo clique então alterna uma vez só e chama `on_activate`;
    /// arrastar e clicar com ⌘/Ctrl ou Shift não alternam.
    pub fn toggle_on_click(self, on: bool) -> Self {
        self.toggle_on_click_if(move |_| on)
    }

    /// `toggle_on_click` só nos nós que `f` escolher: pastas abrem com o clique, e uma tabela, só
    /// pelo chevron (com `on_click` para abrir os dados dela).
    pub fn toggle_on_click_if(mut self, f: impl Fn(NodeId) -> bool + 'a) -> Self {
        self.toggle_on_click = Some(Box::new(f));
        self
    }

    /// Cor do detalhe por nó; `None` fica esmaecido.
    pub fn detail_color(mut self, f: impl Fn(NodeId) -> Option<Color> + 'a) -> Self {
        self.detail_color = Some(Box::new(f));
        self
    }

    /// Cor do ponto de `status` por nó, no lugar de `status_color(status, tema)`; `None` mantém a
    /// do status. A transparência da cor vale. O ponto continua pulsando em `Connecting`.
    pub fn status_color(mut self, f: impl Fn(NodeId) -> Option<Color> + 'a) -> Self {
        self.status_color = Some(Box::new(f));
        self
    }

    /// Dica por nó (o comentário da tabela, o erro da conexão), abaixo da linha depois de meio
    /// segundo com o mouse parado nela. Um clique a esconde. O estado fica no `TreeState`.
    pub fn tooltip(mut self, f: impl Fn(NodeId) -> Option<Cow<'a, str>> + 'a) -> Self {
        self.tooltip = Some(Box::new(f));
        self
    }

    /// Menu do botão direito com itens por nó, montados só enquanto ele está aberto. A
    /// árvore abre, guarda o nó e desenha; sem itens, nada aparece. Para agir sobre a seleção
    /// toda, leia `TreeState::selected`.
    ///
    /// ```ignore
    /// .context_menu(&self.menu, |v: &mut App| &mut v.menu, |node| self.itens(node))
    /// ```
    pub fn context_menu(mut self, state: &'a MenuState, lens: impl Fn(&mut V) -> &mut MenuState + 'static, items: impl Fn(NodeId) -> Vec<MenuItem<V>> + 'a) -> Self {
        self.menu = Some(NodeMenu { state, lens: Rc::new(lens), items: Box::new(items) });
        self
    }

    /// Quais nós podem ser arrastados (arrastar um nó escolhido leva a seleção toda).
    pub fn draggable(mut self, f: impl Fn(NodeId) -> bool + 'a) -> Self {
        self.draggable = Some(Box::new(f));
        self
    }

    /// Conteúdo sem linhas (padrão: "Vazio", ou "Nada encontrado" com filtro).
    pub fn empty(mut self, e: impl Into<Element<V>>) -> Self {
        self.empty = Some(e.into());
        self
    }

    /// Nó aberto (`true`) ou fechado pelo usuário. Ao abrir, comece a carregar os filhos.
    pub fn on_toggle(mut self, f: impl Fn(&mut V, NodeId, bool, &mut EventCx) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }

    /// Clique simples na linha, fora do chevron, já com o nó escolhido (e aberto ou fechado, com
    /// `toggle_on_click`). Não vale para arraste nem para ⌘/Ctrl ou Shift, e um duplo clique chama
    /// uma vez só, antes de `on_activate`. Com ele, o duplo clique não abre nem fecha o nó.
    pub fn on_click(mut self, f: impl Fn(&mut V, NodeId, &mut EventCx) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// Enter ou duplo clique num nó.
    pub fn on_activate(mut self, f: impl Fn(&mut V, NodeId, &mut EventCx) + 'static) -> Self {
        self.on_activate = Some(Rc::new(f));
        self
    }

    /// A seleção mudou.
    pub fn on_select(mut self, f: impl Fn(&mut V, &BTreeSet<NodeId>, &mut EventCx) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Botão direito num nó (escolhido antes se estava fora da seleção) e o ponto. Para um
    /// menu, `context_menu` já faz tudo.
    pub fn on_context_menu(mut self, f: impl Fn(&mut V, NodeId, Point, &mut EventCx) + 'static) -> Self {
        self.on_context_menu = Some(Rc::new(f));
        self
    }

    /// "Tentar de novo" na linha de erro dos filhos de um nó.
    pub fn on_retry(mut self, f: impl Fn(&mut V, NodeId, &mut EventCx) + 'static) -> Self {
        self.on_retry = Some(Rc::new(f));
        self
    }

    /// "Carregar mais" nos filhos de um nó.
    pub fn on_load_more(mut self, f: impl Fn(&mut V, NodeId, &mut EventCx) + 'static) -> Self {
        self.on_load_more = Some(Rc::new(f));
        self
    }

    /// Nós soltos sobre `target`, antes, dentro ou depois (terços da linha). Esc cancela
    /// o arraste.
    pub fn on_drop(mut self, f: impl Fn(&mut V, &[NodeId], NodeId, DropPosition, &mut EventCx) + 'static) -> Self {
        self.on_drop = Some(Rc::new(f));
        self
    }

    /// Id do contêiner de rolagem (para `cx.scroll_to`).
    pub fn list_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "list")
    }

    /// Id do menu de `context_menu` (para `ContextMenu::item_id`).
    pub fn menu_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "menu")
    }
}

/// Tudo o que as linhas compartilham num render.
struct Ctx<V> {
    id: ElementId,
    rows: Rc<[FlatRow]>,
    lens: Lens<V>,
    filter: String,
    /// Linhas `start..end` entrando com progresso `p`.
    enter: Option<(usize, usize, f32)>,
    /// Seleção para o payload do arraste (só com `draggable`).
    drag_sel: Option<Rc<[NodeId]>>,
    /// Alvo do arraste em curso desta árvore e a posição.
    drop_over: Option<(ElementId, DropPosition)>,
    on_toggle: Option<OnToggle<V>>,
    on_activate: Option<OnNode<V>>,
    on_select: Option<OnSelect<V>>,
    on_menu: Option<OnMenu<V>>,
    menu: Option<MenuLens<V>>,
    on_retry: Option<OnNode<V>>,
    on_load_more: Option<OnNode<V>>,
    on_drop: Option<OnDrop<V>>,
}

fn notify_select<V>(v: &mut V, lens: &Lens<V>, f: &Option<OnSelect<V>>, cx: &mut EventCx) {
    if let Some(f) = f {
        let sel = lens(v).selected.clone();
        f(v, &sel, cx);
    }
}

impl<V: 'static> Component<V> for TreeView<'_, V> {
    fn render(mut self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let (id, st) = (self.id, self.state);
        let list_id = sub(id, "list");
        let opts = FlattenOpts { child_state: self.child_state.as_deref(), matches: self.filter_by.as_deref() };
        let rows = st.rows_with(self.generation, self.roots, &self.children, |n| (self.label)(n), opts);
        let n = rows.len();
        let off = cx.scroll_offset(list_id);
        let view = cx.scroll_view(list_id).unwrap_or(cx.viewport().height);
        let page = ((view / TREE_ROW_H).floor() as usize).max(1);

        // Filhos do último nó aberto entrando (consulta barata depois que termina).
        let enter = st.entering.and_then(|e| {
            let p = cx.presence(node_key(id, "enter", e.serial), true, ENTER)?;
            if p >= 1.0 {
                return None;
            }
            let pi = index_of(&rows, e.parent)?;
            let d = rows[pi].depth;
            let end = (pi + 1..n).find(|&k| rows[k].depth <= d).unwrap_or(n);
            Some((pi + 1, end, p))
        });

        let drop_over = cx.drag().and_then(|d| {
            d.payload::<TreeDrag>().filter(|p| p.tree == id)?;
            Some((d.over?, DropPosition::from_fraction(d.fraction()?.y)))
        });
        let drag_sel = self.draggable.is_some().then(|| st.selected.iter().copied().collect::<Rc<[NodeId]>>());

        let c = Ctx {
            id,
            rows: rows.clone(),
            lens: self.lens.clone(),
            filter: st.filter().to_owned(),
            enter,
            drag_sel,
            drop_over,
            on_toggle: self.on_toggle.clone(),
            on_activate: self.on_activate.clone(),
            on_select: self.on_select.clone(),
            on_menu: self.on_context_menu.clone(),
            menu: self.menu.as_ref().map(|m| m.lens.clone()),
            on_retry: self.on_retry.clone(),
            on_load_more: self.on_load_more.clone(),
            on_drop: self.on_drop.clone(),
        };

        let body = if n == 0 {
            let msg = self.empty.take().unwrap_or_else(|| text(if st.filter().is_empty() { labels().empty } else { labels().no_matches }).text_color(t.muted_foreground));
            div().size_full().items_center().justify_center().child(msg)
        } else {
            VirtualList::uniform(list_id, n, TREE_ROW_H).overscan(0.25).render(cx, |i, cx| self.row(cx, &c, i))
        };

        let menu = self.menu.take().map(|m| {
            let l = m.lens;
            ContextMenu::new(sub(id, "menu"), m.state, move |v: &mut V| l(v)).items_for(|at| at.key.map_or_else(Vec::new, |n| (m.items)(n))).render(cx)
        });

        // ---- teclado ----
        let (lk, rk) = (self.lens.clone(), rows.clone());
        let (on_toggle, on_activate, on_select) = (self.on_toggle.clone(), self.on_activate.clone(), self.on_select.clone());
        let tree = div()
            .track_focus(id)
            .size_full()
            .flex_col()
            .overflow_hidden()
            .text_size(t.typography.sm)
            .on_key_down(move |v: &mut V, ev, cx| {
                match lk(v).key(ev, &rk, page) {
                    TreeKey::Ignored => return,
                    TreeKey::Moved(i) => {
                        if let Some(to) = scroll_target(i, off, view) {
                            cx.scroll_to(list_id, to);
                        }
                        notify_select(v, &lk, &on_select, cx);
                    }
                    TreeKey::SelectAll => notify_select(v, &lk, &on_select, cx),
                    TreeKey::Expanded(n) | TreeKey::Collapsed(n) => {
                        if let Some(f) = &on_toggle {
                            let open = lk(v).is_expanded(n);
                            f(v, n, open, cx);
                        }
                    }
                    TreeKey::Activate(n) => {
                        if let Some(f) = &on_activate {
                            f(v, n, cx);
                        }
                    }
                }
                cx.stop_propagation();
                cx.notify();
            })
            .child(body);
        match menu {
            // Irmão da árvore: as teclas que o menu não usa não podem subir até o teclado dela.
            Some(m) => div().size_full().flex_col().child(tree).child(m),
            None => tree,
        }
    }
}

/// Rolagem que deixa a linha `i` inteira à vista, ou `None` se já está.
pub fn scroll_target(i: usize, off: f32, view: f32) -> Option<f32> {
    let (y0, y1) = (i as f32 * TREE_ROW_H, (i + 1) as f32 * TREE_ROW_H);
    if y0 < off {
        Some(y0)
    } else if y1 > off + view {
        Some((y1 - view).max(0.0))
    } else {
        None
    }
}

/// Rótulo com o trecho do filtro destacado.
fn label_el<V>(label: &str, filter: &str, t: &Theme) -> Element<V> {
    match match_span(label, filter) {
        None => text(label.to_owned()).line_clamp(1).min_w(0.0),
        Some(r) => div()
            .flex_row()
            .min_w(0.0)
            .overflow_hidden()
            .child(text(label[..r.start].to_owned()))
            .child(text(label[r.clone()].to_owned()).font_weight(600).text_color(t.foreground).bg(t.warning.alpha(0.28)).rounded(2.0))
            .child(text(label[r.end..].to_owned()).line_clamp(1).min_w(0.0)),
    }
}

impl<V: 'static> TreeView<'_, V> {
    fn row(&self, cx: &mut RenderCx<'_, V>, c: &Ctx<V>, i: usize) -> Element<V> {
        let t = cx.theme();
        let row = c.rows[i];
        let pad = self.pad_of(row);
        let mut el = div().relative().h(TREE_ROW_H - 2.0 * self.row_inset.1).w_full().flex_row().items_center().gap(6.0).pl(pad).pr(8.0).rounded(t.radius - 2.0).overflow_hidden();
        if let Some((s, e, p)) = c.enter
            && (s..e).contains(&i)
        {
            el = el.opacity(p).translate_y(ENTER_DY * (1.0 - p));
        }
        let el = match row.kind {
            RowKind::Node { expandable, expanded, .. } => return self.node_row(cx, c, el, row, expandable, expanded),
            RowKind::Loading => {
                let sk = Skeleton::new(node_key(c.id, "loading", row.id)).w(120.0).h(10.0).render(cx);
                el.pl(pad + 22.0).child(sk).child(text(labels().loading).text_size(t.typography.xs).text_color(t.muted_foreground))
            }
            RowKind::Error => {
                let msg = match ((self.children)(row.id), self.child_state.as_ref().and_then(|f| f(row.id))) {
                    (Children::Error(m), _) | (_, Some(ChildState::Error(m))) if !m.is_empty() => m.to_owned(),
                    _ => labels().load_failed.to_owned(),
                };
                let (f, node) = (c.on_retry.clone(), row.id);
                let retry = text(labels().retry).text_color(t.link).cursor_pointer().on_click(move |v: &mut V, _, cx| {
                    if let Some(f) = &f {
                        f(v, node, cx);
                        cx.notify();
                    }
                });
                el.pl(pad + 22.0)
                    .child(icon("circle-alert").size(14.0).text_color(t.destructive))
                    .child(text(msg).text_color(t.destructive).line_clamp(1).min_w(0.0))
                    .child(retry)
            }
            RowKind::LoadMore(more) => {
                let (f, node) = (c.on_load_more.clone(), row.id);
                el.pl(pad + 22.0).cursor_pointer().text_color(t.link).hover({
                    let h = t.list_hover;
                    move |s| s.bg(h)
                })
                .on_click(move |v: &mut V, _, cx| {
                    if let Some(f) = &f {
                        f(v, node, cx);
                        cx.notify();
                    }
                })
                .child(icon("ellipsis").size(14.0))
                .child(text((labels().load_more)(more)))
            }
        };
        self.inset(el)
    }

    /// A linha dentro da faixa dela na lista (`row_inset`).
    fn inset(&self, el: Element<V>) -> Element<V> {
        match self.row_inset {
            (0.0, 0.0) => el,
            (x, y) => div().h(TREE_ROW_H).w_full().px(x).py(y).child(el),
        }
    }

    /// Dica da linha: aparece depois de `TIP_DELAY` com o mouse nela.
    fn with_tip(&self, cx: &mut RenderCx<'_, V>, el: Element<V>, node: NodeId, rid: ElementId, tip: Cow<'_, str>) -> Element<V> {
        // Uma linha que saiu da tela pela rolagem não avisa a saída do mouse.
        let shown = self.state.tip == Some(node) && cx.is_hovered(rid) && cx.drag().is_none();
        let p = cx.presence(node_key(self.id, "tip", node), shown, TIP_FADE).unwrap_or(0.0);
        let lens = self.lens.clone();
        let el = el.on_hover(move |v: &mut V, on, cx| {
            if lens(v).hide_tip((!on).then_some(node), cx) {
                cx.notify();
            }
            if on {
                let l = lens.clone();
                let timer = cx.spawn_timer(TIP_DELAY, move |v: &mut V, cx| {
                    let s = l(v);
                    (s.tip, s.tip_timer) = (Some(node), None);
                    cx.notify();
                });
                lens(v).tip_timer = Some((node, timer));
            }
        });
        if p <= 0.001 {
            return el;
        }
        let t = cx.theme();
        let bubble = div()
            .max_w(TIP_MAX_W)
            .px(8.0)
            .py(4.0)
            .rounded(t.radius)
            .bg(t.popover)
            .text_color(t.popover_foreground)
            .text_size(t.typography.xs)
            .border(1.0, t.border)
            .shadow(Color::BLACK.alpha(0.15), 8.0)
            .opacity(p)
            .child(text(tip.into_owned()));
        el.child(overlay(Anchor::below(rid).align(AnchorAlign::Start), bubble).gap(4.0))
    }

    fn pad_of(&self, row: FlatRow) -> f32 {
        6.0 + row.depth as f32 * self.indent
    }

    fn node_row(&self, cx: &mut RenderCx<'_, V>, c: &Ctx<V>, el: Element<V>, row: FlatRow, expandable: bool, expanded: bool) -> Element<V> {
        let t = cx.theme();
        let (id, node) = (c.id, row.id);
        let rid = node_key(id, "row", node);
        let selected = self.state.is_selected(node);
        let focused = self.state.focus == Some(node) && cx.is_focused(id);
        let mut el = if selected {
            el.bg(if focused { t.list_active } else { t.list_active.alpha(0.6) })
        } else {
            let h = t.list_hover;
            el.hover(move |s| s.bg(h))
        };
        if focused && cx.focus().visible {
            el = el.border(1.0, t.ring);
        }

        // Chevron girando 90°.
        let chev = if expandable {
            let turns = cx.animate(node_key(id, "chev", node), if expanded { 0.25 } else { 0.0 }, CHEVRON_TURN);
            let (l, f) = (c.lens.clone(), c.on_toggle.clone());
            div().w(16.0).h(16.0).flex_shrink_0().items_center().justify_center().text_color(t.muted_foreground).child(icon("chevron-right").size(14.0).rotate(turns)).on_mouse_down(move |v: &mut V, ev, cx| {
                if ev.button != MouseButton::Left {
                    return;
                }
                let open = l(v).toggle(node);
                if let Some(f) = &f {
                    f(v, node, open, cx);
                }
                cx.stop_propagation();
                cx.notify();
            })
            // Só para o clique ser dele: senão a linha também o receberia ao soltar.
            .on_click(|_: &mut V, _, _| {})
        } else {
            div().w(16.0).h(16.0).flex_shrink_0()
        };
        el = el.child(chev);

        // Ponto de status: pulsa enquanto conecta e vai à cor final por mola.
        if let Some(s) = self.status.as_ref().and_then(|f| f(node)) {
            let color = self.status_color.as_ref().and_then(|f| f(node)).unwrap_or_else(|| status_color(s, t));
            let color = cx.animate_value(node_key(id, "dot", node), color, STATUS_SPRING);
            let alpha = if s == NodeStatus::Connecting { 0.35 + 0.65 * cx.animate_loop(node_key(id, "pulse", node), PULSE) } else { 1.0 };
            el = el.child(div().w(8.0).h(8.0).flex_shrink_0().rounded(4.0).bg(color.alpha(color.a * alpha)));
        }
        if let Some(name) = self.icon.as_ref().and_then(|f| f(node)) {
            let color = self.icon_color.as_ref().and_then(|f| f(node)).unwrap_or(t.muted_foreground);
            el = el.child(icon(name).size(14.0).text_color(color).flex_shrink_0());
        }
        let label = (self.label)(node);
        let weight = self.label_weight.as_ref().and_then(|f| f(node));
        el = el.child(label_el(&label, &c.filter, t).when_some(weight, |e, w| e.font_weight(w)).when(self.detail_right, |e| e.flex_1()));
        if let Some(d) = self.detail.as_ref().and_then(|f| f(node)) {
            let color = self.detail_color.as_ref().and_then(|f| f(node)).unwrap_or(t.muted_foreground);
            let d = text(d.into_owned()).text_size(t.typography.xs).text_color(color).line_clamp(1).min_w(0.0).when_some(self.detail_font.as_deref(), |e, f| e.font_family(f));
            // Depois do rótulo, encolhe muito antes dele; à direita, é o rótulo que cede.
            el = el.child(if self.detail_right { d.flex_shrink_0().max_w(pct(40.0)) } else { d.with(|s| s.flex_shrink = 1000.0) });
        }

        // Indicador de soltura.
        if let Some((over, pos)) = c.drop_over
            && over == rid
        {
            el = match pos {
                DropPosition::Inside => el.bg(t.primary.alpha(0.18)).border(1.0, t.primary),
                DropPosition::Before => el.child(div().absolute().left(self.pad_of(row)).right(0.0).top(0.0).h(2.0).bg(t.primary)),
                DropPosition::After => el.child(div().absolute().left(self.pad_of(row)).right(0.0).bottom(0.0).h(2.0).bg(t.primary)),
            };
        }

        // Os eventos são da faixa inteira; o fundo, da linha.
        let mut el = self.inset(el).id(rid).cursor_pointer();
        if let Some(tip) = self.tooltip.as_ref().and_then(|f| f(node)).filter(|s| !s.is_empty()) {
            el = self.with_tip(cx, el, node, rid, tip);
        }

        // ---- ponteiro ----
        let (l1, l2) = (c.lens.clone(), c.lens.clone());
        let (rows, on_select, on_menu, menu) = (c.rows.clone(), c.on_select.clone(), c.on_menu.clone(), c.menu.clone());
        el = el.on_mouse_down(move |v: &mut V, ev, cx| {
            cx.focus(id);
            let s = l1(v);
            s.hide_tip(None, cx);
            match ev.button {
                MouseButton::Right => {
                    if !s.is_selected(node) {
                        s.click(node, Mode::Replace, &rows);
                        notify_select(v, &l1, &on_select, cx);
                    }
                    if let Some(m) = &menu {
                        m(v).open_for(ev.position, node);
                    }
                    if let Some(f) = &on_menu {
                        f(v, node, ev.position, cx);
                    }
                }
                MouseButton::Left => {
                    // Clique simples num nó já escolhido não desfaz a seleção (pode ser o
                    // começo de um arraste dela).
                    let mode = Mode::from_modifiers(ev.mods);
                    if mode == Mode::Replace && s.is_selected(node) && s.selected.len() > 1 {
                        s.focus = Some(node);
                    } else {
                        s.click(node, mode, &rows);
                        notify_select(v, &l1, &on_select, cx);
                    }
                }
                _ => return,
            }
            cx.notify();
        });
        let by_click = expandable && self.toggle_on_click.as_ref().is_some_and(|f| f(node));
        let clicked = self.on_click.clone();
        let by_double = expandable && !by_click && clicked.is_none();
        if by_click || clicked.is_some() {
            // Ao soltar: um arraste não chega aqui.
            let (l, f) = (c.lens.clone(), c.on_toggle.clone());
            el = el.on_click(move |v: &mut V, ev, cx| {
                if Mode::from_modifiers(ev.mods) != Mode::Replace || !l(v).single_click(node, Instant::now()) {
                    return;
                }
                if by_click {
                    let open = l(v).toggle(node);
                    if let Some(f) = &f {
                        f(v, node, open, cx);
                    }
                }
                if let Some(f) = &clicked {
                    f(v, node, cx);
                }
                cx.notify();
            });
        }
        let (ft, fa) = (c.on_toggle.clone(), c.on_activate.clone());
        el = el.on_double_click(move |v: &mut V, _, cx| {
            if by_double {
                let open = l2(v).toggle(node);
                if let Some(f) = &ft {
                    f(v, node, open, cx);
                }
            }
            if let Some(f) = &fa {
                f(v, node, cx);
            }
            cx.notify();
        });

        // ---- arrastar e soltar ----
        if self.draggable.as_ref().is_some_and(|f| f(node)) {
            let ids: Rc<[NodeId]> = match &c.drag_sel {
                Some(sel) if self.state.is_selected(node) => sel.clone(),
                _ => Rc::from([node]),
            };
            el = el.draggable(move |_: &V| TreeDrag { tree: id, ids: ids.clone() });
        }
        if let Some(f) = c.on_drop.clone() {
            el = el.on_drop::<TreeDrag>(move |v: &mut V, d, ev, cx| {
                if d.tree != id || d.ids.contains(&node) {
                    return;
                }
                f(v, &d.ids, node, DropPosition::from_fraction(ev.fraction().y), cx);
                cx.notify();
            });
        }
        el
    }
}

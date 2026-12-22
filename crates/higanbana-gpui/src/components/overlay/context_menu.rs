//! Menu de contexto (shadcn `ContextMenu`): abre no botão direito, no ponto do cursor
//! (vira se não couber), com itens de ação, ✓, ●, submenus, separadores, atalhos
//! (`Kbd`), desabilitados e destrutivos. Teclado: ↑↓ (pula separador e desabilitado),
//! → abre submenu, ← fecha, Enter escolhe, Esc fecha tudo e type-ahead. Submenu abre
//! no hover depois de 150 ms e o triângulo de tolerância segura ele aberto no caminho
//! diagonal. Todos os painéis formam um grupo de overlay: clique fora fecha em cascata.
//!
//! A entrada anima escala 0,96 → 1 com fade de 120 ms pelo animator (respeita
//! `reduce_motion`). A escala parte do centro do painel: o transform do runtime ainda
//! não aceita origem.
use super::common::{panel, sub, sub_i, Lens};
use super::menu_state::{HoverOutcome, MenuItem, MenuKind, MenuOutcome, MenuState, MenuTarget, SAFE_ZONE_TIMEOUT, SUBMENU_DELAY};
use crate::anim::Transition;
use crate::components::basic::{Component, Kbd};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, on_visible, overlay, scroll, text, Anchor, Element, ElementId};
use crate::gfx::MouseButton;
use crate::icon::icon;
use crate::style::Styled;
use std::rc::Rc;
use std::time::Instant;

/// Entrada do menu (escala + fade).
const OPEN: Transition = Transition::ms(120);
/// Altura de cada item.
const ROW_H: f32 = 28.0;

/// `ContextMenu::new("arquivos", &v.menu, |v| &mut v.menu).target(lista).item(MenuItem::action("Abrir", abrir))`.
pub struct ContextMenu<V> {
    id: ElementId,
    state: MenuState,
    lens: Lens<V, MenuState>,
    target: Option<Element<V>>,
    items: Vec<MenuItem<V>>,
    /// `items_for` rodou e não deu nenhum item: não há o que mostrar.
    nothing: bool,
    opts: MenuOpts,
}

/// Medidas do painel compartilhadas com o `DropdownMenu`.
#[derive(Clone, Copy)]
pub(super) struct MenuOpts {
    pub min_width: f32,
    pub max_height: Option<f32>,
}

impl Default for MenuOpts {
    fn default() -> Self {
        MenuOpts { min_width: 160.0, max_height: None }
    }
}

impl<V: 'static> ContextMenu<V> {
    /// `state` é uma cópia do estado atual; `lens` aponta para ele na view.
    pub fn new(id: impl Into<ElementId>, state: &MenuState, lens: impl Fn(&mut V) -> &mut MenuState + 'static) -> Self {
        ContextMenu { id: id.into(), state: state.clone(), lens: Rc::new(lens), target: None, items: Vec::new(), nothing: false, opts: MenuOpts::default() }
    }

    /// Área que abre o menu com o botão direito (sem ela, abra com `MenuState::open_at`).
    pub fn target(mut self, e: impl Into<Element<V>>) -> Self {
        self.target = Some(e.into());
        self
    }

    pub fn item(mut self, item: MenuItem<V>) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem<V>>) -> Self {
        self.items.extend(items);
        self
    }

    /// Itens conforme o alvo, montados só enquanto o menu está aberto (`f` nem roda com ele
    /// fechado). O alvo traz o ponto do clique e a chave de `MenuState::open_for`. Entram
    /// depois dos já dados com `.item`/`.items`; se no fim não houver nenhum, o menu fecha
    /// sem desenhar um painel vazio.
    ///
    /// ```ignore
    /// // no evento: v.menu.open_for(ev.position, linha as u64)
    /// ContextMenu::new("linhas", &self.menu, |v: &mut App| &mut v.menu)
    ///     .items_for(|t| t.key.map_or_else(Vec::new, |linha| self.itens_da_linha(linha)))
    /// ```
    pub fn items_for(mut self, f: impl FnOnce(MenuTarget) -> Vec<MenuItem<V>>) -> Self {
        if self.state.is_open() {
            self.items.extend(f(self.state.target()));
            self.nothing = self.items.is_empty();
        }
        self
    }

    /// Largura mínima dos painéis (padrão 160).
    pub fn min_width(mut self, w: f32) -> Self {
        self.opts.min_width = w;
        self
    }

    /// Rola o painel raiz acima desta altura.
    pub fn max_height(mut self, h: f32) -> Self {
        self.opts.max_height = Some(h);
        self
    }

    /// Id do item `i` no nível `level` (0 = raiz, 1 = primeiro submenu...).
    pub fn item_id(id: impl Into<ElementId>, level: usize, i: usize) -> ElementId {
        sub_i(sub_i(id.into(), "nivel", level), "item", i)
    }

    /// Id da marca (✓ ou ●) do item `i` no nível `level`, presente só quando marcado.
    pub fn mark_id(id: impl Into<ElementId>, level: usize, i: usize) -> ElementId {
        sub(Self::item_id(id, level, i), "marca")
    }

    /// Id do painel do nível `level` (o da raiz recebe o foco).
    pub fn panel_id(id: impl Into<ElementId>, level: usize) -> ElementId {
        sub_i(id.into(), "painel", level)
    }
}

impl<V: 'static> Component<V> for ContextMenu<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let (id, lens) = (self.id, self.lens.clone());
        let mut root = div().id(id).on_mouse_down(move |v: &mut V, ev, cx| {
            if ev.button == MouseButton::Right {
                lens(v).open_at(ev.position);
                cx.notify();
                cx.stop_propagation();
            }
        });
        if let Some(t) = self.target {
            root = root.child(t);
        }
        if self.nothing {
            // Fecha o estado no próximo evento, senão o menu surgiria sozinho quando
            // houvesse itens. A margem enorme faz valer onde quer que a raiz (vazia) esteja.
            let l = self.lens.clone();
            return root.child(on_visible(1e6, move |v: &mut V, cx| {
                l(v).close();
                cx.notify();
            }));
        }
        root.children(layers(cx, id, &self.state, &self.lens, self.items.into(), self.opts))
    }
}

/// Os painéis abertos (raiz + um por submenu), como overlays do grupo `id`.
pub(super) fn layers<V: 'static>(cx: &mut RenderCx<'_, V>, id: ElementId, st: &MenuState, lens: &Lens<V, MenuState>, items: Rc<[MenuItem<V>]>, opts: MenuOpts) -> Vec<Element<V>> {
    let p = cx.presence(sub(id, "presenca"), st.is_open(), OPEN);
    let (Some(anchor), Some(p)) = (st.open, p) else { return Vec::new() };
    let mut out = Vec::with_capacity(st.path.len() + 1);
    for level in 0..=st.path.len() {
        let submenu = (level < st.path.len()).then(|| cx.bounds(ContextMenu::<V>::panel_id(id, level + 1))).flatten();
        let mut body = level_panel(cx, id, st, lens, &items, level, submenu, opts);
        let anchor = if level == 0 { anchor } else { Anchor::right_of(ContextMenu::<V>::item_id(id, level - 1, st.path[level - 1])) };
        if level == 0 {
            body = body.opacity(p).scale(0.96 + 0.04 * p);
        }
        let close = lens.clone();
        let mut layer = overlay(anchor, body).group(id).on_dismiss(move |v: &mut V, cx| {
            close(v).close();
            cx.notify();
        });
        layer = if level == 0 { layer.autofocus(ContextMenu::<V>::panel_id(id, 0)) } else { layer.gap(4.0).offset(0.0, -5.0) };
        out.push(layer.into());
    }
    out
}

/// Um painel com os itens de `level`. O da raiz tem o foco e trata o teclado de todos.
#[allow(clippy::too_many_arguments)]
fn level_panel<V: 'static>(
    cx: &mut RenderCx<'_, V>,
    id: ElementId,
    st: &MenuState,
    lens: &Lens<V, MenuState>,
    items: &Rc<[MenuItem<V>]>,
    level: usize,
    submenu: Option<crate::geometry::Rect>,
    opts: MenuOpts,
) -> Element<V> {
    let theme = cx.theme().clone();
    let list = st.level(items, level);
    let indicator = list.iter().any(|it| matches!(it.kind, MenuKind::Check(_) | MenuKind::Radio(_)));
    let has_icon = list.iter().any(|it| it.icon.is_some());
    let active = if level < st.path.len() { Some(st.path[level]) } else { st.highlighted };
    let list_id = sub(id, "lista");
    let mut rows = match (level, opts.max_height) {
        (0, Some(h)) => scroll(list_id).max_h(h).flex_col(),
        _ => div().flex_col(),
    };
    for (i, it) in list.iter().enumerate() {
        rows = rows.child(row(cx, id, &theme, lens, items, level, i, it, active == Some(i), indicator, has_icon, submenu));
    }
    let mut body = panel(&theme).id(ContextMenu::<V>::panel_id(id, level)).track_bounds().p(4.0).min_w(opts.min_width).child(rows);
    if level == 0 {
        let (lk, lc) = (lens.clone(), lens.clone());
        let (ik, ic) = (items.clone(), items.clone());
        let scrolls = opts.max_height.is_some();
        body = body
            .track_focus(ContextMenu::<V>::panel_id(id, 0))
            .on_key_down(move |v: &mut V, ev, cx| {
                let st = lk(v);
                match st.key(ev.key, &ik) {
                    MenuOutcome::Ignored => return,
                    MenuOutcome::Activate(path) => {
                        if let Some(f) = MenuState::item_at(&ik, &path).and_then(|it| it.on_select.clone()) {
                            f(v, cx);
                        }
                    }
                    MenuOutcome::Changed => {
                        if let (true, true, Some(h)) = (scrolls, st.path.is_empty(), st.highlighted) {
                            cx.scroll_into_view(list_id, ContextMenu::<V>::item_id(id, 0, h));
                        }
                    }
                    MenuOutcome::Closed => {}
                }
                cx.notify();
                cx.stop_propagation();
            })
            .on_char(move |v: &mut V, c, cx| {
                if lc(v).type_ahead(c, &ic) {
                    cx.notify();
                    cx.stop_propagation();
                }
            });
    }
    body
}

/// Linha de um item (ou separador).
#[allow(clippy::too_many_arguments)]
fn row<V: 'static>(
    cx: &mut RenderCx<'_, V>,
    id: ElementId,
    t: &crate::theme::Theme,
    lens: &Lens<V, MenuState>,
    items: &Rc<[MenuItem<V>]>,
    level: usize,
    i: usize,
    it: &MenuItem<V>,
    active: bool,
    indicator: bool,
    has_icon: bool,
    submenu: Option<crate::geometry::Rect>,
) -> Element<V> {
    let (lm, im) = (lens.clone(), items.clone());
    let base = div().id(ContextMenu::<V>::item_id(id, level, i)).on_mouse_move_passive(move |v: &mut V, ev, cx| {
        let out = lm(v).pointer(level, i, ev.position, Instant::now(), submenu, &im);
        hovered(v, out, &lm, &im, cx);
    });
    if matches!(it.kind, MenuKind::Separator) {
        return base.py(4.0).child(div().h(1.0).w_full().bg(t.border));
    }
    let fg = match (it.destructive, active) {
        (true, _) => t.destructive,
        (false, true) => t.accent_foreground,
        (false, false) => t.popover_foreground,
    };
    let mut left = div().items_center().gap(8.0);
    if indicator {
        let mark = div().w(16.0).h(16.0).flex_shrink_0().items_center().justify_center();
        left = left.child(match it.kind {
            MenuKind::Check(true) => mark.id(ContextMenu::<V>::mark_id(id, level, i)).child(icon("check").size(14.0)),
            MenuKind::Radio(true) => mark.id(ContextMenu::<V>::mark_id(id, level, i)).child(div().size(6.0).rounded_full().bg(fg)),
            _ => mark,
        });
    }
    if has_icon {
        let slot = div().w(16.0).h(16.0).flex_shrink_0().items_center().justify_center();
        left = left.child(match it.icon {
            Some(name) => slot.child(icon(name).size(14.0)),
            None => slot,
        });
    }
    left = left.child(text(it.label.clone()).whitespace_nowrap());
    let right = match (&it.kind, &it.shortcut) {
        (MenuKind::Submenu(_), _) => Some(icon("chevron-right").size(14.0)),
        (_, Some(s)) => {
            let mut k = Kbd::new(String::new());
            k.label = Some(s.clone());
            Some(k.render(cx))
        }
        _ => None,
    };
    let mut e = base
        .h(ROW_H)
        .px(8.0)
        .gap(16.0)
        .items_center()
        .justify_between()
        .rounded(t.radius - 2.0)
        .text_color(fg)
        .child(left)
        .when_some(right, |e, r| e.child(r));
    if active {
        e = e.bg(if it.destructive { t.destructive.alpha(0.12) } else { t.accent });
    }
    if it.disabled {
        return e.opacity(0.5).disabled(true);
    }
    let (lc, ic) = (lens.clone(), items.clone());
    let leaf = it.children().is_none();
    e.cursor_pointer().on_click(move |v: &mut V, _, cx| {
        let st = lc(v);
        if !leaf {
            st.path.truncate(level);
            st.highlighted = Some(i);
            st.open_submenu(level, i);
            cx.request_animation_frame();
        } else {
            let mut path = st.path[..level.min(st.path.len())].to_vec();
            path.push(i);
            st.close();
            if let Some(f) = MenuState::item_at(&ic, &path).and_then(|it| it.on_select.clone()) {
                f(v, cx);
            }
        }
        cx.notify();
    })
}

/// Aplica o resultado do hover: rebuild, atraso do submenu ou expiração do triângulo.
fn hovered<V: 'static>(v: &mut V, out: HoverOutcome, lens: &Lens<V, MenuState>, items: &Rc<[MenuItem<V>]>, cx: &mut EventCx) {
    let st = lens(v);
    match out {
        HoverOutcome::Unchanged => {}
        HoverOutcome::Deferred => {
            if st.timer.is_none() {
                let (l, it) = (lens.clone(), items.clone());
                st.timer = Some(cx.spawn_timer(SAFE_ZONE_TIMEOUT, move |v: &mut V, cx| {
                    let st = l(v);
                    st.timer = None;
                    if let Some(out) = st.expire(&it) {
                        hovered(v, out, &l, &it, cx);
                    }
                }));
            }
        }
        HoverOutcome::Changed | HoverOutcome::OpenLater(..) => {
            if let Some(old) = st.timer.take() {
                cx.cancel_timer(old);
            }
            if let HoverOutcome::OpenLater(level, i) = out {
                let l = lens.clone();
                st.timer = Some(cx.spawn_timer(SUBMENU_DELAY, move |v: &mut V, cx| {
                    let st = l(v);
                    st.timer = None;
                    if st.open_submenu(level, i) {
                        cx.notify();
                        // Mais um quadro: o triângulo precisa da caixa do submenu já posicionado.
                        cx.request_animation_frame();
                    }
                }));
            }
            cx.notify();
        }
    }
}

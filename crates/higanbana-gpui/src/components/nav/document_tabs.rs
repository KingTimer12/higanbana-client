//! DocumentTabs: abas de documento de editor (estilo VS Code). Cada aba tem ícone ou
//! spinner, título, ponto de "não salvo" e botão de fechar (na ativa e no hover).
//!
//! - clique ativa; clique do meio fecha; duplo clique renomeia (Enter confirma, Esc
//!   cancela, clicar fora ou Tab confirmam);
//! - menu de contexto: fechar, fechar outras, fechar à direita, fixar/desafixar, renomear;
//! - reordena arrastando: as vizinhas abrem espaço com mola em `x`, presas ao grupo
//!   (fixadas ou não);
//! - transborda num `scroll_x` com setas e o botão "todas as abas", que abre um
//!   `Combobox` com busca;
//! - aba nova nasce com largura 0 e cresce; a fechada colapsa até 0; o indicador da ativa
//!   desliza num `Rect` animado; a ativa é rolada para a vista.
//!
//! Tudo anima pelo `Animator` (respeita `reduce_motion`); em repouso não há frames.
//! O fechar passa por `on_close`, que pode vetar (ex.: documento não salvo); os lotes do menu
//! ("Fechar outras", "Fechar à direita"), por `on_close_many`, se houver.
use crate::labels::labels;
use super::doc_tabs_state::{drag_shift, DocTabsState, TabId};
use crate::anim::Transition;
use crate::color::Color;
use crate::components::basic::{Component, Spinner};
use crate::components::form::Input;
use crate::components::overlay::common::{sub, sub_i};
use crate::components::overlay::{ComboItem, Combobox, ContextMenu, MenuItem};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, overlay, text, Anchor, Element, ElementId};
use crate::geometry::{point, Rect};
use crate::gfx::MouseButton;
use crate::icon::icon;
use crate::input::Key;
use crate::style::{px, Styled};
use crate::text_input::TextInputState;
use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut DocTabsState>;
type TabFn<V> = Rc<dyn Fn(&mut V, TabId, &mut EventCx)>;
type CloseFn<V> = Rc<dyn Fn(&mut V, TabId, &mut EventCx) -> bool>;
type CloseManyFn<V> = Rc<dyn Fn(&mut V, &[TabId], &mut EventCx) -> bool>;
type ReorderFn<V> = Rc<dyn Fn(&mut V, TabId, usize, &mut EventCx)>;
type RenameFn<V> = Rc<dyn Fn(&mut V, TabId, String, &mut EventCx)>;
type PinFn<V> = Rc<dyn Fn(&mut V, TabId, bool, &mut EventCx)>;

/// Altura da barra.
pub const DOC_TAB_HEIGHT: f32 = 36.0;
/// Largura máxima do título antes de cortar.
const TITLE_MAX: f32 = 180.0;
/// Largura do campo de renomear.
const RENAME_W: f32 = 180.0;
/// Mola do deslize das vizinhas e do indicador.
pub const DOC_TAB_SPRING: Transition = Transition::spring(420.0, 34.0);
/// Nascer e colapsar da largura.
const GROW: Transition = Transition::ms(160);
/// Passo das setas de rolagem.
const ARROW_STEP: f32 = 200.0;
/// Quantas abas fechadas podem estar colapsando ao mesmo tempo.
const MAX_GHOSTS: usize = 16;

/// Uma aba: `DocTab::new(id, "main.rs").icon("code").unsaved(true)`.
#[derive(Clone)]
pub struct DocTab {
    pub id: TabId,
    pub title: Cow<'static, str>,
    pub icon: Option<&'static str>,
    /// Etiqueta da aba (ver [`DocTab::color`]).
    pub color: Option<Color>,
    pub unsaved: bool,
    pub loading: bool,
}

impl DocTab {
    pub fn new(id: TabId, title: impl Into<Cow<'static, str>>) -> Self {
        DocTab { id, title: title.into(), icon: None, color: None, unsaved: false, loading: false }
    }

    /// Ícone Lucide antes do título.
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// Etiqueta de cor (ex.: a da conexão), ativa ou não: tinge o ícone ou o spinner; sem ícone,
    /// é um ponto antes do título.
    pub fn color(mut self, c: impl Into<Option<Color>>) -> Self {
        self.color = c.into();
        self
    }

    /// Há algo antes do título (ícone, spinner ou ponto da etiqueta)?
    fn has_lead(&self) -> bool {
        self.icon.is_some() || self.loading || self.color.is_some()
    }

    /// Ponto de "não salvo" no lugar do fechar (o fechar volta no hover).
    pub fn unsaved(mut self, on: bool) -> Self {
        self.unsaved = on;
        self
    }

    /// Spinner no lugar do ícone.
    pub fn loading(mut self, on: bool) -> Self {
        self.loading = on;
        self
    }
}

/// Payload do arraste de uma aba.
struct TabDrag {
    bar: ElementId,
    tab: TabId,
}

/// Lente e callbacks, compartilhados pelos handlers.
struct Hooks<V> {
    id: ElementId,
    lens: Lens<V>,
    on_select: Option<TabFn<V>>,
    on_close: Option<CloseFn<V>>,
    on_close_many: Option<CloseManyFn<V>>,
    on_reorder: Option<ReorderFn<V>>,
    on_rename: Option<RenameFn<V>>,
    on_pin: Option<PinFn<V>>,
}

impl<V> Clone for Hooks<V> {
    fn clone(&self) -> Self {
        Hooks {
            id: self.id,
            lens: self.lens.clone(),
            on_select: self.on_select.clone(),
            on_close: self.on_close.clone(),
            on_close_many: self.on_close_many.clone(),
            on_reorder: self.on_reorder.clone(),
            on_rename: self.on_rename.clone(),
            on_pin: self.on_pin.clone(),
        }
    }
}

impl<V: 'static> Hooks<V> {
    fn select(&self, v: &mut V, t: TabId, cx: &mut EventCx) {
        if (self.lens)(v).select(t)
            && let Some(f) = &self.on_select
        {
            f(v, t, cx);
        }
        cx.scroll_into_view(DocumentTabs::<V>::scroll_id(self.id), DocumentTabs::<V>::tab_id(self.id, t));
        cx.notify();
    }

    /// Pede para fechar `t`; `on_close` pode vetar. Avisa a nova ativa.
    fn close(&self, v: &mut V, t: TabId, cx: &mut EventCx) {
        if let Some(f) = &self.on_close
            && !f(v, t, cx)
        {
            cx.notify();
            return;
        }
        let s = (self.lens)(v);
        let before = s.active;
        s.close(t);
        let after = s.active;
        if after != before
            && let (Some(a), Some(f)) = (after, &self.on_select)
        {
            f(v, a, cx);
        }
        cx.notify();
    }

    /// Fecha um lote e deixa `keep` ativa. Com `on_close_many`, uma pergunta só para todas e um
    /// só aviso de nova ativa; sem ele, cada aba passa por `on_close`.
    fn close_many(&self, v: &mut V, ids: Vec<TabId>, keep: TabId, cx: &mut EventCx) {
        if let Some(f) = &self.on_close_many {
            let before = (self.lens)(v).active;
            if f(v, &ids, cx) {
                let s = (self.lens)(v);
                for t in ids {
                    s.close(t);
                }
                if s.index_of(keep).is_some() {
                    s.active = Some(keep);
                }
                if let (Some(a), Some(f)) = (s.active.filter(|_| s.active != before), &self.on_select) {
                    f(v, a, cx);
                }
            }
            cx.notify();
            return;
        }
        for t in ids {
            self.close(v, t, cx);
        }
        self.select(v, keep, cx);
    }

    fn pin(&self, v: &mut V, t: TabId, pin: bool, cx: &mut EventCx) {
        if (self.lens)(v).set_pinned(t, pin)
            && let Some(f) = &self.on_pin
        {
            f(v, t, pin, cx);
        }
        cx.notify();
    }

    fn commit_rename(&self, v: &mut V, cx: &mut EventCx) {
        if let Some((t, name)) = (self.lens)(v).commit_rename()
            && let Some(f) = &self.on_rename
        {
            f(v, t, name, cx);
        }
        cx.notify();
    }

    fn reorder(&self, v: &mut V, from: usize, to: usize, cx: &mut EventCx) {
        let s = (self.lens)(v);
        let t = s.order[from];
        if let Some(at) = s.move_tab(from, to)
            && let Some(f) = &self.on_reorder
        {
            f(v, t, at, cx);
        }
        cx.notify();
    }
}

/// `DocumentTabs::new("docs", &v.tabs, |v: &mut App| &mut v.tabs).tab(DocTab::new(1, "a.rs")).on_close(..)`.
pub struct DocumentTabs<'a, V> {
    state: &'a DocTabsState,
    tabs: Vec<DocTab>,
    empty: Option<Cow<'static, str>>,
    menu_items: Vec<MenuItem<V>>,
    hooks: Hooks<V>,
}

impl<'a, V: 'static> DocumentTabs<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a DocTabsState, lens: impl Fn(&mut V) -> &mut DocTabsState + 'static) -> Self {
        DocumentTabs {
            state,
            tabs: Vec::new(),
            empty: None,
            menu_items: Vec::new(),
            hooks: Hooks { id: id.into(), lens: Rc::new(lens), on_select: None, on_close: None, on_close_many: None, on_reorder: None, on_rename: None, on_pin: None },
        }
    }

    /// Dados de uma aba; a ordem vem do estado (`order`), não da ordem destas chamadas.
    pub fn tab(mut self, t: DocTab) -> Self {
        self.tabs.push(t);
        self
    }

    pub fn tabs(mut self, ts: impl IntoIterator<Item = DocTab>) -> Self {
        self.tabs.extend(ts);
        self
    }

    /// Texto mostrado sem abas.
    pub fn empty(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.empty = Some(t.into());
        self
    }

    /// Itens do app no menu de contexto da aba, depois dos padrões e de um separador (salvar,
    /// histórico, copiar caminho). `f` só roda com o menu aberto, para a aba dele.
    pub fn menu_items(mut self, f: impl FnOnce(TabId) -> Vec<MenuItem<V>>) -> Self {
        if let Some(t) = self.state.menu_tab.filter(|_| self.state.menu.is_open()) {
            self.menu_items = f(t);
        }
        self
    }

    /// Uma aba virou a ativa (clique, fechar a ativa, lista de todas as abas).
    pub fn on_select(mut self, f: impl Fn(&mut V, TabId, &mut EventCx) + 'static) -> Self {
        self.hooks.on_select = Some(Rc::new(f));
        self
    }

    /// Pedido de fechar: devolva `false` para vetar (ex.: perguntar antes de descartar).
    /// Sem ele, fecha sempre.
    pub fn on_close(mut self, f: impl Fn(&mut V, TabId, &mut EventCx) -> bool + 'static) -> Self {
        self.hooks.on_close = Some(Rc::new(f));
        self
    }

    /// "Fechar outras" e "Fechar à direita" pedem o lote de uma vez, no lugar de um `on_close`
    /// por aba. Roda antes de o estado fechar: devolva `true` para fechar todas ou `false`
    /// para nenhuma (ex.: perguntar uma vez pelas não salvas e depois chamar
    /// `DocTabsState::close` nas confirmadas). As fixadas nunca vêm em `ids`.
    pub fn on_close_many(mut self, f: impl Fn(&mut V, &[TabId], &mut EventCx) -> bool + 'static) -> Self {
        self.hooks.on_close_many = Some(Rc::new(f));
        self
    }

    /// Aba movida arrastando, com a posição final em `order`. Um app que guarda os documentos
    /// num `Vec` na mesma ordem repete o movimento, sem ressincronizar a cada render:
    /// `let i = posição do id; let d = docs.remove(i); docs.insert(to, d)`. Fixar também muda a
    /// posição, mas avisa por `on_pin`; aí use `DocTabsState::sort_items`.
    pub fn on_reorder(mut self, f: impl Fn(&mut V, TabId, usize, &mut EventCx) + 'static) -> Self {
        self.hooks.on_reorder = Some(Rc::new(f));
        self
    }

    /// Nome novo confirmado (aparado e não vazio); o título é do app, que deve aplicá-lo.
    pub fn on_rename(mut self, f: impl Fn(&mut V, TabId, String, &mut EventCx) + 'static) -> Self {
        self.hooks.on_rename = Some(Rc::new(f));
        self
    }

    /// Aba fixada (`true`) ou solta.
    pub fn on_pin(mut self, f: impl Fn(&mut V, TabId, bool, &mut EventCx) + 'static) -> Self {
        self.hooks.on_pin = Some(Rc::new(f));
        self
    }

    /// Id da aba `t`.
    pub fn tab_id(id: impl Into<ElementId>, t: TabId) -> ElementId {
        sub_i(id.into(), "aba", t as usize)
    }

    /// Id do botão de fechar da aba `t` (presente na ativa e no hover).
    pub fn close_id(id: impl Into<ElementId>, t: TabId) -> ElementId {
        sub_i(id.into(), "fechar", t as usize)
    }

    /// Id do ponto de "não salvo" da aba `t`.
    pub fn dot_id(id: impl Into<ElementId>, t: TabId) -> ElementId {
        sub_i(id.into(), "nao-salvo", t as usize)
    }

    /// Id do campo de renomear.
    pub fn rename_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "renomear")
    }

    /// Id do contêiner `scroll_x` das abas.
    pub fn scroll_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "rolagem")
    }

    /// Id da fileira de abas (dentro da rolagem).
    pub fn row_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "fileira")
    }

    /// Id do indicador da ativa.
    pub fn indicator_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "indicador")
    }

    /// Ids das setas de rolagem (`right = false` é a da esquerda); só existem com transbordo.
    pub fn arrow_id(id: impl Into<ElementId>, right: bool) -> ElementId {
        sub(id.into(), if right { "seta-dir" } else { "seta-esq" })
    }

    /// Id do botão "todas as abas" (o gatilho do `Combobox`).
    pub fn all_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "todas")
    }

    /// Id do menu de contexto (para `ContextMenu::item_id`).
    pub fn menu_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "menu")
    }

    /// Atalhos opcionais da janela: Ctrl+Tab / Ctrl+Shift+Tab (próxima e anterior),
    /// Cmd+1..8 (posição), Cmd+9 (última) e Cmd+W (`close` decide; ex.: chama
    /// `DocTabsState::close` depois de confirmar). `select` é avisado da nova ativa.
    pub fn bind_keys(
        cx: &mut EventCx,
        lens: impl Fn(&mut V) -> &mut DocTabsState + Clone + 'static,
        select: impl Fn(&mut V, TabId, &mut EventCx) + Clone + 'static,
        close: impl Fn(&mut V, TabId, &mut EventCx) + 'static,
    ) {
        let step = |fwd: bool| {
            let (l, s) = (lens.clone(), select.clone());
            move |v: &mut V, cx: &mut EventCx| {
                let t = if fwd { l(v).next() } else { l(v).prev() };
                if let Some(t) = t {
                    s(v, t, cx);
                }
                cx.notify();
            }
        };
        cx.bind("ctrl-tab", step(true));
        cx.bind("ctrl-shift-tab", step(false));
        for n in 1..=9usize {
            let (l, s) = (lens.clone(), select.clone());
            cx.bind(&format!("cmd-{n}"), move |v: &mut V, cx: &mut EventCx| {
                let t = if n == 9 { l(v).select_last() } else { l(v).select_index(n - 1) };
                if let Some(t) = t {
                    s(v, t, cx);
                }
                cx.notify();
            });
        }
        let l = lens.clone();
        cx.bind("cmd-w", move |v: &mut V, cx: &mut EventCx| {
            if let Some(t) = l(v).active {
                close(v, t, cx);
            }
            cx.notify();
        });
    }
}

/// Largura natural de uma aba (sem animação).
fn natural_width<V>(cx: &RenderCx<'_, V>, t: &DocTab, renaming: bool) -> f32 {
    let sm = cx.theme().typography.sm;
    let title = if renaming { RENAME_W } else { cx.measure_text(&t.title, sm, None).width.min(TITLE_MAX) };
    let lead = if t.has_lead() { 14.0 + 6.0 } else { 0.0 };
    12.0 + lead + title.ceil() + 6.0 + 16.0 + 8.0
}

/// Deslocamento de rolagem que mostra `tab` inteira dentro de `view` (caixas na janela).
pub(crate) fn reveal_offset(off: f32, view: Rect, tab: Rect) -> f32 {
    let (vl, vr) = (view.origin.x, view.origin.x + view.size.width);
    let (tl, tr) = (tab.origin.x, tab.origin.x + tab.size.width);
    if tl < vl {
        off - (vl - tl)
    } else if tr > vr {
        off + (tr - vr).min(tl - vl)
    } else {
        off
    }
}

impl<V: 'static> Component<V> for DocumentTabs<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let h = self.hooks.clone();
        let id = h.id;
        let (scroll_id, row_id) = (DocumentTabs::<V>::scroll_id(id), DocumentTabs::<V>::row_id(id));
        let data: HashMap<TabId, DocTab> = self.tabs.into_iter().map(|d| (d.id, d)).collect();
        let titles: Rc<HashMap<TabId, Cow<'static, str>>> = Rc::new(data.iter().map(|(k, d)| (*k, d.title.clone())).collect());
        let first = !st.rendered.get();

        // Arraste em curso sobre esta barra: de onde, para onde e a largura da arrastada.
        let drag = cx.drag().and_then(|d| {
            let p = d.payload.downcast_ref::<TabDrag>().filter(|p| p.bar == id)?;
            let from = st.index_of(p.tab)?;
            let over = d.over?;
            let oi = st.order.iter().position(|&o| DocumentTabs::<V>::tab_id(id, o) == over)?;
            Some((from, st.drop_index(from, oi, d.fraction()?.x > 0.5)))
        });

        let mut row = div().id(row_id).track_bounds().relative().h(DOC_TAB_HEIGHT).flex_shrink_0().items_center();
        let mut items: Vec<Element<V>> = Vec::with_capacity(st.order.len());
        let mut widths = st.widths.borrow_mut();
        let mut active_settled = true;
        for (i, &tid) in st.order.iter().enumerate() {
            let Some(d) = data.get(&tid) else { continue };
            let renaming = st.renaming_id() == Some(tid);
            let natural = natural_width(cx, d, renaming);
            widths.insert(tid, natural);
            let gk = sub_i(id, "larg", tid as usize);
            let grow = if first || st.seen.borrow().contains(&tid) { cx.animate(gk, 1.0, GROW) } else { cx.animate_from(gk, 0.0, 1.0, GROW) };
            let active = st.active == Some(tid);
            if active && grow < 1.0 {
                active_settled = false;
            }
            let shift_target = drag.map_or(0.0, |(from, to)| drag_shift(i, from, to, widths.get(&st.order[from]).copied().unwrap_or(0.0)));
            let shift = cx.animate(sub_i(id, "x", tid as usize), shift_target, DOC_TAB_SPRING);
            items.push(self::tab(cx, &h, st, d, natural * grow, shift, renaming, drag.is_some_and(|(f, _)| f == i)));
        }
        // Abas fechadas colapsando, na posição onde estavam.
        let mut ghosts = st.ghosts.borrow_mut();
        ghosts.retain(|g| st.index_of(g.id).is_none());
        let excess = ghosts.len().saturating_sub(MAX_GHOSTS);
        ghosts.drain(..excess);
        let mut inserts: Vec<(usize, Element<V>)> = Vec::new();
        ghosts.retain(|g| {
            let q = cx.animate_from(sub_i(id, "fantasma", g.id as usize), 1.0, 0.0, GROW);
            if q <= 0.001 || first {
                return false;
            }
            let w = widths.get(&g.id).copied().unwrap_or(120.0) * q;
            inserts.push((g.index, div().h(DOC_TAB_HEIGHT).w(w).flex_shrink_0()));
            true
        });
        drop(ghosts);
        drop(widths);
        inserts.sort_by_key(|(i, _)| *i);
        for (k, (i, e)) in inserts.into_iter().enumerate() {
            items.insert((i + k).min(items.len()), e);
        }
        row = row.children(items);
        *st.seen.borrow_mut() = st.order.clone();
        st.rendered.set(true);

        // Indicador da ativa: caixa da aba relativa à fileira, com mola.
        if let Some(a) = st.active {
            match cx.bounds(row_id).zip(cx.bounds(DocumentTabs::<V>::tab_id(id, a))) {
                Some((rb, tb)) => {
                    let target = Rect::new(tb.origin.x - rb.origin.x, 0.0, tb.size.width, 2.0);
                    let r = cx.animate_value(DocumentTabs::<V>::indicator_id(id), target, DOC_TAB_SPRING);
                    row = row.child(div().id(DocumentTabs::<V>::indicator_id(id)).absolute().left(r.origin.x).bottom(0.0).w(r.size.width).h(2.0).bg(t.primary));
                    // Rola a ativa para a vista quando ela muda (e enquanto cresce).
                    if st.revealed.get() != Some(a)
                        && let Some(vb) = cx.bounds(scroll_id)
                    {
                        let off = cx.scroll_offset(scroll_id);
                        let to = reveal_offset(off, vb, tb);
                        if to != off {
                            cx.scroll_to(scroll_id, to);
                        }
                        if active_settled {
                            st.revealed.set(Some(a));
                        }
                    }
                }
                None => cx.request_animation_frame(),
            }
        }

        let mut bar = div().id(id).w_full().h(DOC_TAB_HEIGHT).items_center().relative().text_size(t.typography.sm).bg(t.muted.alpha(0.4));
        bar = bar.child(div().absolute().left(0.0).right(0.0).bottom(0.0).h(1.0).bg(t.border));
        if st.order.is_empty() {
            if let Some(e) = self.empty {
                bar = bar.child(div().flex_1().h_full().items_center().justify_center().text_color(t.muted_foreground).child(text(e)));
            }
            return bar;
        }
        let scroller = crate::element::scroll_x(scroll_id).track_bounds().flex_1().min_w(0.0).h_full().child(row);
        let max = cx.scroll_max(scroll_id);
        let off = cx.scroll_offset(scroll_id);
        let arrow = |right: bool, enabled: bool| {
            let (fg, hover) = (t.muted_foreground, t.accent);
            div()
                .id(DocumentTabs::<V>::arrow_id(id, right))
                .w(24.0)
                .h_full()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .text_color(fg)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .when(!enabled, |e| e.opacity(0.4))
                .child(icon(if right { "chevron-right" } else { "chevron-left" }).size(14.0))
                .on_click(move |_: &mut V, _, cx| {
                    let to = if right { off + ARROW_STEP } else { (off - ARROW_STEP).max(0.0) };
                    cx.scroll_to(scroll_id, to);
                    cx.notify();
                })
        };
        if max > 0.0 {
            bar = bar.child(arrow(false, off > 0.0));
        }
        bar = bar.child(scroller);
        if max > 0.0 {
            bar = bar.child(arrow(true, off < max));
        }
        bar = bar.child(all_tabs(cx, &h, st, &data));
        bar.child(menu(cx, &h, st, &titles, self.menu_items))
    }
}

/// Uma aba: ícone/spinner, título (ou espaço do campo de renomear) e fechar/ponto.
#[allow(clippy::too_many_arguments)]
fn tab<V: 'static>(
    cx: &mut RenderCx<'_, V>,
    h: &Hooks<V>,
    st: &DocTabsState,
    d: &DocTab,
    width: f32,
    shift: f32,
    renaming: bool,
    dragging: bool,
) -> Element<V> {
    let t = cx.theme();
    let (id, tid) = (h.id, d.id);
    let tab_id = DocumentTabs::<V>::tab_id(id, tid);
    let active = st.active == Some(tid);
    let hovered = cx.is_hovered(tab_id);
    let fg = if active { t.foreground } else { t.muted_foreground };
    let mut inner = div().w_full().h_full().pl(12.0).pr(8.0).gap(6.0).items_center();
    let tint = d.color.unwrap_or(fg);
    if d.loading {
        inner = inner.child(Spinner::new(sub_i(id, "spinner", tid as usize)).size(14.0).color(tint).render(cx));
    } else if let Some(name) = d.icon {
        inner = inner.child(icon(name).size(14.0).text_color(tint));
    } else if let Some(c) = d.color {
        inner = inner.child(div().size(14.0).flex_shrink_0().items_center().justify_center().child(div().size(8.0).rounded_full().bg(c)));
    }
    if renaming {
        inner = inner.child(div().w(RENAME_W).h(24.0).flex_shrink_0());
    } else {
        inner = inner.child(div().flex_1().min_w(0.0).max_w(TITLE_MAX).overflow_hidden().whitespace_nowrap().child(text(d.title.clone())));
        if st.is_pinned(tid) {
            inner = inner.child(icon("pin").size(12.0).text_color(t.muted_foreground));
        }
    }
    // Fechar (ativa ou hover) ou ponto de "não salvo"; o lugar existe sempre (largura estável).
    let slot = div().size(16.0).flex_shrink_0().items_center().justify_center();
    let slot = if (active || hovered) && !renaming {
        let (hc, hk) = (h.clone(), t.accent);
        slot.id(DocumentTabs::<V>::close_id(id, tid))
            .rounded(4.0)
            .cursor_pointer()
            .hover(move |s| s.bg(hk))
            .child(icon("x").size(12.0).text_color(fg))
            .on_click(move |v: &mut V, _, cx| {
                cx.stop_propagation();
                hc.close(v, tid, cx);
            })
    } else if d.unsaved {
        slot.child(div().id(DocumentTabs::<V>::dot_id(id, tid)).size(8.0).rounded_full().bg(fg))
    } else {
        slot
    };
    inner = inner.child(slot);

    let (hs, hm, hd, hr) = (h.clone(), h.clone(), h.clone(), h.clone());
    let title = d.title.to_string();
    let hover_bg = t.accent.alpha(0.5);
    let mut el = div()
        .id(tab_id)
        .track_bounds()
        .relative()
        .h_full()
        .w(width)
        .flex_shrink_0()
        .overflow_hidden()
        .translate_x(shift)
        .text_color(fg)
        .cursor_pointer()
        .when(active, |e| e.bg(t.background))
        .when(!active, |e| e.hover(move |s| s.bg(hover_bg)))
        .when(dragging, |e| e.opacity(0.5))
        .on_hover(|_: &mut V, _, cx| cx.notify())
        .on_click(move |v: &mut V, _, cx| hs.select(v, tid, cx))
        .on_double_click(move |v: &mut V, _, cx| {
            (hr.lens)(v).start_rename(tid, &title);
            cx.notify();
        })
        .on_mouse_down(move |v: &mut V, ev, cx| match ev.button {
            MouseButton::Middle => {
                cx.stop_propagation();
                hm.close(v, tid, cx);
            }
            MouseButton::Right => {
                let s = (hm.lens)(v);
                s.menu_tab = Some(tid);
                s.menu.open_at(ev.position);
                cx.stop_propagation();
                cx.notify();
            }
            MouseButton::Left => (hm.lens)(v).drag = Some(tid),
            _ => {}
        })
        .on_drag_end(move |v: &mut V, _, cx| {
            (hd.lens)(v).drag = None;
            cx.notify();
        })
        .draggable(move |_: &V| TabDrag { bar: id, tab: tid });
    let hdrop = h.clone();
    el = el.on_drop::<TabDrag>(move |v: &mut V, p, ev, cx| {
        if p.bar != id || p.tab == tid {
            return;
        }
        let s = (hdrop.lens)(v);
        let (Some(from), Some(over)) = (s.index_of(p.tab), s.index_of(tid)) else { return };
        let to = s.drop_index(from, over, ev.fraction().x > 0.5);
        s.drag = None;
        hdrop.reorder(v, from, to, cx);
    });
    el = el.child(inner);
    if renaming && let Some(r) = rename_field(cx, h, st, d.has_lead()) {
        el = el.child(r);
    }
    el
}

/// Campo de renomear em overlay sobre o título: Enter confirma, Esc cancela, Tab ou
/// clique fora confirmam.
fn rename_field<V: 'static>(cx: &mut RenderCx<'_, V>, h: &Hooks<V>, st: &DocTabsState, has_icon: bool) -> Option<Element<V>> {
    let (tid, field) = st.renaming.as_ref()?;
    let id = h.id;
    let tb = cx.bounds(DocumentTabs::<V>::tab_id(id, *tid));
    let Some(tb) = tb else {
        cx.request_animation_frame();
        return None;
    };
    let input_id = DocumentTabs::<V>::rename_id(id);
    let l = h.lens.clone();
    let fl = field_lens(move |v: &mut V| -> &mut TextInputState {
        let s = l(v);
        match s.renaming.as_mut() {
            Some(r) => &mut r.1,
            // Renomeação já terminou neste evento: o campo edita um rascunho descartável.
            None => &mut s.spare,
        }
    });
    let (hs, hk, hd) = (h.clone(), h.clone(), h.clone());
    let keys: crate::components::form::input_keys::KeyFn<V> = Rc::new(move |v: &mut V, ev: &crate::input::KeyEvent, cx: &mut EventCx| match ev.key {
        Key::Escape => {
            (hk.lens)(v).cancel_rename();
            cx.stop_propagation();
            cx.notify();
        }
        Key::Tab => {
            cx.stop_propagation();
            hk.commit_rename(v, cx);
        }
        _ => {}
    });
    let wrap = Input::new(input_id, field, fl)
        .width(px(RENAME_W))
        .height(24.0)
        .on_key_hook(keys)
        .on_submit(move |v, _, cx| hs.commit_rename(v, cx))
        .render(cx);
    let lead: f32 = if has_icon { 12.0 + 20.0 } else { 12.0 };
    let at = point(tb.origin.x + lead.min(tb.size.width), tb.origin.y + (tb.size.height - 24.0) / 2.0);
    let ov = overlay(Anchor::at(at), wrap).gap(0.0).autofocus(input_id).on_dismiss(move |v: &mut V, cx| hd.commit_rename(v, cx));
    Some(ov.into())
}

/// Fixa a assinatura de ordem superior da lente do campo.
fn field_lens<V, F: Fn(&mut V) -> &mut TextInputState + Clone>(f: F) -> F {
    f
}

/// Botão "todas as abas": `Combobox` com busca pelo título.
fn all_tabs<V: 'static>(cx: &mut RenderCx<'_, V>, h: &Hooks<V>, st: &DocTabsState, data: &HashMap<TabId, DocTab>) -> Element<V> {
    let t = cx.theme();
    let q = st.all_query.as_str();
    let items = st.order.iter().enumerate().filter_map(|(i, tid)| {
        let d = data.get(tid)?;
        if !q.is_empty() && !d.title.to_lowercase().contains(q) {
            return None;
        }
        let it = ComboItem::new(i, d.title.clone());
        Some(match d.icon {
            Some(n) => it.icon(n),
            None => it,
        })
    });
    let trigger = div().w(28.0).h(28.0).items_center().justify_center().text_color(t.muted_foreground).child(icon("chevron-down").size(14.0));
    let (lq, hs) = (h.lens.clone(), h.clone());
    let l = h.lens.clone();
    let combo = Combobox::new(DocumentTabs::<V>::all_id(h.id), &st.all, move |v: &mut V| &mut l(v).all)
        .trigger(trigger)
        .items(items)
        .search_placeholder(labels().tabs_search)
        .empty(labels().tabs_none)
        .panel_width(260.0)
        .on_query(move |v: &mut V, q: &str, cx| {
            lq(v).all_query = q.trim().to_lowercase();
            cx.notify();
        })
        .on_change(move |v: &mut V, i, cx| {
            let s = (hs.lens)(v);
            s.all.set_selected(None, "");
            if let Some(&tid) = s.order.get(i) {
                hs.select(v, tid, cx);
            }
        })
        .render(cx);
    div().px(4.0).flex_shrink_0().items_center().child(combo)
}

/// Menu de contexto da aba em que o botão direito desceu.
fn menu<V: 'static>(cx: &mut RenderCx<'_, V>, h: &Hooks<V>, st: &DocTabsState, titles: &Rc<HashMap<TabId, Cow<'static, str>>>, extra: Vec<MenuItem<V>>) -> Element<V> {
    let l = h.lens.clone();
    let mut m = ContextMenu::new(DocumentTabs::<V>::menu_id(h.id), &st.menu, move |v: &mut V| &mut l(v).menu).min_width(200.0);
    if let Some(tid) = st.menu_tab.filter(|&t| st.index_of(t).is_some()) {
        let (h1, h2, h3, h4, h5) = (h.clone(), h.clone(), h.clone(), h.clone(), h.clone());
        let pinned = st.is_pinned(tid);
        let title = titles.get(&tid).map(|t| t.to_string()).unwrap_or_default();
        m = m
            .item(MenuItem::action(labels().tab_close, move |v: &mut V, cx| h1.close(v, tid, cx)).icon("x"))
            .item(
                MenuItem::action(labels().tab_close_others, move |v: &mut V, cx| {
                    let ids = (h2.lens)(v).others_of(tid);
                    h2.close_many(v, ids, tid, cx);
                })
                .disabled(st.others_of(tid).is_empty()),
            )
            .item(
                MenuItem::action(labels().tab_close_right, move |v: &mut V, cx| {
                    let s = (h3.lens)(v);
                    let ids = s.right_of(tid);
                    let keep = if s.active.is_some_and(|a| ids.contains(&a)) { tid } else { s.active.unwrap_or(tid) };
                    h3.close_many(v, ids, keep, cx);
                })
                .disabled(st.right_of(tid).is_empty()),
            )
            .item(MenuItem::separator())
            .item(MenuItem::action(if pinned { labels().tab_unpin } else { labels().tab_pin }, move |v: &mut V, cx| h4.pin(v, tid, !pinned, cx)).icon("pin"))
            .item(MenuItem::action(labels().tab_rename, move |v: &mut V, cx| {
                (h5.lens)(v).start_rename(tid, &title);
                cx.notify();
            }));
        if !extra.is_empty() {
            m = m.item(MenuItem::separator()).items(extra);
        }
    }
    m.render(cx)
}

//! Combobox: `Select` com campo de busca no topo do painel. Não filtra sozinho: o app
//! recebe a busca (`on_query`, como no `Command`) e manda só os itens que casam.
//! Itens têm valor, ícone e descrição; `.create(|q| rótulo)` oferece criar o que foi digitado.
//! Serve também como seletor genérico (ex.: "todas as abas" das `DocumentTabs`) via `.trigger`.
use crate::labels::labels;
use super::combobox_state::{show_create, ComboboxState};
use super::common::{panel, ring, sub, sub_i};
use crate::components::basic::Component;
use crate::components::form::input_keys::{attach, Callbacks};
use crate::components::form::password::patch_field;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, overlay, scroll, text, text_field, Anchor, Element, ElementId};
use crate::icon::icon;
use crate::input::Key;
use crate::style::Styled;
use crate::text_input::TextInputState;
use std::borrow::Cow;
use std::rc::Rc;

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut ComboboxState>;
type TextFn<V> = Rc<dyn Fn(&mut V, &str, &mut EventCx)>;
type ValueFn<V> = Rc<dyn Fn(&mut V, usize, &mut EventCx)>;
type LabelFn = Rc<dyn Fn(&str) -> String>;

/// Item da lista: `value` identifica o item no app (sobrevive ao filtro).
#[derive(Debug, Clone)]
pub struct ComboItem {
    pub value: usize,
    pub label: Cow<'static, str>,
    pub icon: Option<&'static str>,
    pub description: Option<Cow<'static, str>>,
}

impl ComboItem {
    pub fn new(value: usize, label: impl Into<Cow<'static, str>>) -> Self {
        Self { value, label: label.into(), icon: None, description: None }
    }

    /// Ícone Lucide à esquerda.
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// Linha secundária (muted, menor).
    pub fn description(mut self, d: impl Into<Cow<'static, str>>) -> Self {
        self.description = Some(d.into());
        self
    }
}

/// Rótulo simples, para as opções de `Combobox::by_value` (que ignoram `value`).
impl<S: Into<Cow<'static, str>>> From<S> for ComboItem {
    fn from(label: S) -> Self {
        ComboItem::new(0, label)
    }
}

/// `Combobox::new("lang", &v.lang, |v: &mut App| &mut v.lang).items(v.filtrados()).on_query(..).on_change(..)`.
pub struct Combobox<'a, V> {
    id: ElementId,
    state: &'a ComboboxState,
    lens: Lens<V>,
    items: Vec<ComboItem>,
    placeholder: Cow<'static, str>,
    search_placeholder: Cow<'static, str>,
    empty: Cow<'static, str>,
    width: f32,
    panel_width: Option<f32>,
    max_height: f32,
    disabled: bool,
    trigger: Option<Element<V>>,
    create: Option<LabelFn>,
    on_create: Option<TextFn<V>>,
    on_query: Option<TextFn<V>>,
    on_change: Option<ValueFn<V>>,
    /// `by_value`: quem manda na escolha é o app (o rótulo dela, com o `value` na lista) e a
    /// lista completa é filtrada aqui.
    chosen: Option<Option<(usize, Cow<'static, str>)>>,
}

fn search_lens<V>(l: Lens<V>) -> impl Fn(&mut V) -> &mut TextInputState + Clone {
    move |v| &mut l(v).search
}

/// O que uma linha faz ao ser escolhida.
#[derive(Clone)]
enum Pick {
    Item(usize, Cow<'static, str>),
    Create,
}

/// Callbacks e ids compartilhados pelos handlers.
struct Shared<V> {
    id: ElementId,
    lens: Lens<V>,
    picks: Rc<[Pick]>,
    on_change: Option<ValueFn<V>>,
    on_create: Option<TextFn<V>>,
    on_query: Option<TextFn<V>>,
}

impl<V> Clone for Shared<V> {
    fn clone(&self) -> Self {
        Self { id: self.id, lens: self.lens.clone(), picks: self.picks.clone(), on_change: self.on_change.clone(), on_create: self.on_create.clone(), on_query: self.on_query.clone() }
    }
}

impl<V: 'static> Shared<V> {
    /// Escolhe a linha `pos`: item => `on_change`; criar => `on_create` com a busca. Fecha e
    /// devolve o foco ao gatilho.
    fn pick(&self, v: &mut V, pos: usize, cx: &mut EventCx) {
        let Some(p) = self.picks.get(pos).cloned() else { return };
        let st = (self.lens)(v);
        let query = st.query().trim().to_owned();
        match p {
            Pick::Item(value, label) => {
                st.choose(value, &label);
                if let Some(f) = &self.on_change {
                    f(v, value, cx);
                }
            }
            Pick::Create => {
                st.close();
                if let Some(f) = &self.on_create {
                    f(v, &query, cx);
                }
            }
        }
        cx.focus(self.id);
        cx.notify();
    }

    fn open(&self, v: &mut V, cx: &mut EventCx) {
        (self.lens)(v).open();
        if let Some(f) = &self.on_query {
            f(v, "", cx);
        }
        cx.notify();
    }
}

impl<'a, V: 'static> Combobox<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a ComboboxState, lens: impl Fn(&mut V) -> &mut ComboboxState + 'static) -> Self {
        Self {
            id: id.into(),
            state,
            lens: Rc::new(lens),
            items: Vec::new(),
            placeholder: Cow::Borrowed(labels().select),
            search_placeholder: Cow::Borrowed(labels().search),
            empty: Cow::Borrowed(labels().nothing_found),
            width: 220.0,
            panel_width: None,
            max_height: 260.0,
            disabled: false,
            trigger: None,
            create: None,
            on_create: None,
            on_query: None,
            on_change: None,
            chosen: None,
        }
    }

    /// Por valor em vez de índice: o app guarda a escolha (`current`) e recebe o valor escolhido;
    /// `state` fica só com a lista aberta e a busca. Cada opção é `(valor, rótulo)`, ou
    /// `(valor, ComboItem::new(0, rótulo).icon(..))`. Passe a lista inteira: ela é filtrada aqui
    /// pelo texto da busca, sem precisar de `on_query`. Um item fixo no topo é só uma opção a
    /// mais, com `T = Option<_>`:
    ///
    /// ```ignore
    /// let opcoes = std::iter::once((None, "(raiz)".to_owned())).chain(pastas.iter().map(|p| (Some(p.id), p.nome.clone())));
    /// Combobox::by_value("pasta", &self.combo, |v: &mut App| &mut v.combo, &self.pasta, opcoes, |v, pasta, _| v.pasta = pasta)
    /// ```
    pub fn by_value<T: Clone + PartialEq + 'static, I: Into<ComboItem>>(
        id: impl Into<ElementId>,
        state: &'a ComboboxState,
        lens: impl Fn(&mut V) -> &mut ComboboxState + 'static,
        current: &T,
        options: impl IntoIterator<Item = (T, I)>,
        on_change: impl Fn(&mut V, T, &mut EventCx) + 'static,
    ) -> Self {
        let (mut values, mut items) = (Vec::new(), Vec::new());
        for (i, (value, item)) in options.into_iter().enumerate() {
            values.push(value);
            items.push(ComboItem { value: i, ..item.into() });
        }
        let chosen = values.iter().position(|v| v == current).map(|i| (i, items[i].label.clone()));
        let query = state.query().trim().to_lowercase();
        if state.is_open() && !query.is_empty() {
            items.retain(|i| i.label.to_lowercase().contains(&query));
        }
        let mut c = Self::new(id, state, lens).items(items).on_change(move |v, i, cx| on_change(v, values[i].clone(), cx));
        c.chosen = Some(chosen);
        c
    }

    pub fn item(mut self, it: ComboItem) -> Self {
        self.items.push(it);
        self
    }

    /// Itens já filtrados pelo app, na ordem de exibição.
    pub fn items(mut self, items: impl IntoIterator<Item = ComboItem>) -> Self {
        self.items.extend(items);
        self
    }

    /// Texto do gatilho sem escolha.
    pub fn placeholder(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = p.into();
        self
    }

    pub fn search_placeholder(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.search_placeholder = p.into();
        self
    }

    /// Texto da lista vazia (padrão "Nenhum resultado").
    pub fn empty(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.empty = t.into();
        self
    }

    /// Largura do gatilho (o painel acompanha, salvo `panel_width`).
    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }

    /// Largura própria do painel (ex.: gatilho só com ícone).
    pub fn panel_width(mut self, w: f32) -> Self {
        self.panel_width = Some(w);
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.max_height = h;
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    /// Conteúdo próprio do gatilho no lugar de rótulo + chevron (ex.: um ícone).
    /// O gatilho continua focável, com clique e teclado.
    pub fn trigger(mut self, e: impl Into<Element<V>>) -> Self {
        self.trigger = Some(e.into());
        self
    }

    /// Oferece uma linha "criar" com o rótulo `f(busca)` quando nenhum item tem o
    /// rótulo digitado. Escolhê-la chama `on_create`.
    pub fn create(mut self, f: impl Fn(&str) -> String + 'static) -> Self {
        self.create = Some(Rc::new(f));
        self
    }

    /// Linha "criar" escolhida, com a busca (sem espaços nas pontas).
    pub fn on_create(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.on_create = Some(Rc::new(f));
        self
    }

    /// Busca mudou (e `""` ao abrir): o app filtra e manda os itens no próximo render.
    pub fn on_query(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.on_query = Some(Rc::new(f));
        self
    }

    /// Item escolhido, com o `value` dele.
    pub fn on_change(mut self, f: impl Fn(&mut V, usize, &mut EventCx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Id do campo de busca (recebe o foco ao abrir).
    pub fn search_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "busca")
    }

    /// Id da linha visível `pos` (a linha "criar" vem depois dos itens).
    pub fn row_id(id: impl Into<ElementId>, pos: usize) -> ElementId {
        sub_i(id.into(), "linha", pos)
    }

    fn list_id(id: ElementId) -> ElementId {
        sub(id, "lista")
    }
}

impl<V: 'static> Component<V> for Combobox<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let (id, st) = (self.id, self.state);
        let query = st.query().to_owned();
        let create_label = self
            .create
            .as_ref()
            .filter(|_| show_create(&query, self.items.iter().map(|i| i.label.as_ref())))
            .map(|f| f(query.trim()));
        let mut picks: Vec<Pick> = self.items.iter().map(|i| Pick::Item(i.value, i.label.clone())).collect();
        if create_label.is_some() {
            picks.push(Pick::Create);
        }
        let n = picks.len();
        let sh = Shared { id, lens: self.lens.clone(), picks: picks.into(), on_change: self.on_change.clone(), on_create: self.on_create.clone(), on_query: self.on_query.clone() };

        // ---- gatilho ----
        let (s1, s2) = (sh.clone(), sh.clone());
        let selected = match &self.chosen {
            Some(c) => c.clone(),
            None => st.selected().map(|v| (v, Cow::Owned(st.selected_label().to_owned()))),
        };
        let chosen_value = selected.as_ref().map(|s| s.0);
        let custom = self.trigger.is_some();
        let content: Element<V> = match self.trigger {
            Some(e) => e,
            None => div()
                .w_full()
                .h_full()
                .items_center()
                .justify_between()
                .gap(8.0)
                .child(match selected {
                    Some((_, label)) => text(label),
                    None => text(self.placeholder.clone()).text_color(t.muted_foreground),
                })
                .child(icon("chevron-down").size(14.0).text_color(t.muted_foreground)),
        };
        let mut trigger = div()
            .track_focus(id)
            .items_center()
            .rounded(t.radius - 2.0)
            .text_size(t.typography.sm)
            .cursor_pointer()
            .on_click(move |v: &mut V, _, cx| {
                if (s1.lens)(v).is_open() {
                    (s1.lens)(v).close();
                    cx.notify();
                } else {
                    s1.open(v, cx);
                }
            })
            .on_key_down(move |v: &mut V, ev, cx| {
                if !(s2.lens)(v).is_open() && matches!(ev.key, Key::Down | Key::Up | Key::Enter | Key::Space) {
                    s2.open(v, cx);
                    cx.stop_propagation();
                }
            })
            .child(content);
        if !custom {
            trigger = trigger.w(self.width).h(36.0).px(12.0).border(1.0, t.input);
        }
        let mut trigger = ring(trigger, t, cx.focus().visible && cx.is_focused(id));
        if self.disabled {
            trigger = trigger.disabled(true).disabled_style(|s| s.opacity(0.5));
        }
        if !st.is_open() || self.disabled {
            return trigger;
        }

        // ---- busca ----
        let (muted, sm) = (t.muted_foreground, t.typography.sm);
        let lens = search_lens(self.lens.clone());
        let mut field = text_field(Self::search_id(id), &st.search, lens.clone())
            .flex_1()
            .h(36.0)
            .text_size(sm)
            .text_color(t.popover_foreground)
            .placeholder_color(muted)
            .selection_color(t.primary.alpha(0.35))
            .caret_color(t.foreground);
        patch_field(&mut field, &st.search, false, Some(self.search_placeholder.clone()));
        let sq = sh.clone();
        let change: TextFn<V> = Rc::new(move |v: &mut V, q: &str, cx: &mut EventCx| {
            (sq.lens)(v).select.highlighted = 0;
            if let Some(f) = &sq.on_query {
                f(v, q, cx);
            }
        });
        let mut field = attach(field, lens, false, Callbacks { change: Some(change), submit: None, key: None });
        let edit = field.interact().on_key_down.take();
        let sk = sh.clone();
        let list_id = Self::list_id(id);
        field = field.on_key_down(move |v, ev, cx| {
            let delta = match ev.key {
                Key::Down => 1,
                Key::Up => -1,
                Key::PageDown => 8,
                Key::PageUp => -8,
                _ => 0,
            };
            if delta != 0 {
                let s = (sk.lens)(v);
                s.move_highlight(delta, n);
                let h = s.select.highlighted;
                cx.scroll_into_view(list_id, Combobox::<V>::row_id(id, h));
                cx.stop_propagation();
                cx.notify();
                return;
            }
            match ev.key {
                Key::Enter => {
                    let h = (sk.lens)(v).select.highlighted;
                    sk.pick(v, h, cx);
                    cx.stop_propagation();
                }
                Key::Escape => {
                    (sk.lens)(v).close();
                    cx.focus(id);
                    cx.stop_propagation();
                    cx.notify();
                }
                Key::Tab => {
                    (sk.lens)(v).close();
                    cx.notify();
                }
                _ => {
                    if let Some(h) = &edit {
                        h(v, ev, cx);
                    }
                }
            }
        });
        let bar = div().flex_shrink_0().items_center().gap(8.0).px(10.0).child(icon("search").size(14.0).text_color(muted)).child(field);

        // ---- lista ----
        let hl = st.select.highlighted.min(n.saturating_sub(1));
        let mut list = scroll(list_id).flex_col().max_h(self.max_height).p(4.0);
        let rows = self.items.into_iter().map(Some).chain(create_label.iter().map(|_| None));
        for (pos, item) in rows.enumerate() {
            let (sc, sh2) = (sh.clone(), sh.clone());
            let active = pos == hl;
            let mut row = div()
                .id(Self::row_id(id, pos))
                .w_full()
                .min_h(32.0)
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .items_center()
                .rounded(t.radius - 4.0)
                .cursor_pointer()
                .on_click(move |v: &mut V, _, cx| sc.pick(v, pos, cx))
                .on_hover(move |v: &mut V, on, cx| {
                    let s = (sh2.lens)(v);
                    if on && s.select.highlighted != pos {
                        s.select.highlighted = pos;
                        cx.notify();
                    }
                });
            let fg_muted = if active { t.accent_foreground.alpha(0.7) } else { muted };
            match item {
                Some(it) => {
                    if let Some(name) = it.icon {
                        row = row.child(icon(name).size(16.0).text_color(fg_muted));
                    }
                    let chosen = chosen_value == Some(it.value);
                    let body = div()
                        .flex_col()
                        .flex_1()
                        .min_w(0.0)
                        .child(text(it.label).whitespace_nowrap())
                        .children(it.description.map(|d| text(d).text_size(t.typography.xs).text_color(fg_muted)));
                    row = row.child(body).when(chosen, |e| e.child(icon("check").size(14.0)));
                }
                None => {
                    let label = create_label.clone().unwrap_or_default();
                    row = row.child(icon("plus").size(16.0).text_color(fg_muted)).child(text(label));
                }
            }
            if active {
                row = row.bg(t.accent).text_color(t.accent_foreground);
            }
            list = list.child(row);
        }
        let body = if n == 0 {
            div().w_full().justify_center().py(20.0).text_size(sm).text_color(muted).child(text(self.empty))
        } else {
            list
        };
        let mut content = panel(t).id(sub(id, "painel")).overflow_hidden().child(bar).child(div().h(1.0).w_full().flex_shrink_0().bg(t.border)).child(body);
        if let Some(w) = self.panel_width {
            content = content.w(w);
        }
        let lens = self.lens.clone();
        let mut menu = overlay(Anchor::below(id), content).autofocus(Self::search_id(id)).on_dismiss(move |v: &mut V, cx| {
            lens(v).close();
            cx.notify();
        });
        if self.panel_width.is_none() {
            menu = menu.match_width();
        }
        trigger.child(menu)
    }
}

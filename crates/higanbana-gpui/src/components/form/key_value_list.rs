//! KeyValueList: linhas de chave e valor com adicionar, remover e reordenar arrastando
//! pela alça (F0.7). Cada linha tem id estável, então foco e arraste sobrevivem à troca de ordem.
use crate::labels::labels;
use super::input::Input;
use super::key_value_state::{reorder_index, KeyValueState};
use super::style::disabled_look;
use crate::components::basic::{Button, Component};
use crate::components::overlay::common::{sub, sub_i};
use crate::components::{ComponentSize, Variant};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, text, Element, ElementId};
use crate::style::Styled;
use crate::text_input::TextInputState;
use std::borrow::Cow;
use std::rc::Rc;

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut KeyValueState>;
type ChangeFn<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;

/// Payload do arraste de uma linha.
struct KvDrag {
    list: ElementId,
    row: u64,
}

fn field_lens<V>(l: Lens<V>, row: u64, value: bool) -> impl Fn(&mut V) -> &mut TextInputState + Clone {
    move |v| l(v).field_mut(row, value)
}

/// `KeyValueList::new("env", &v.env, |v: &mut App| &mut v.env).on_change(|v, cx| v.salvar())`.
pub struct KeyValueList<'a, V> {
    id: ElementId,
    state: &'a KeyValueState,
    lens: Lens<V>,
    key_placeholder: Cow<'static, str>,
    value_placeholder: Cow<'static, str>,
    add_label: Cow<'static, str>,
    empty: Option<Cow<'static, str>>,
    disabled: bool,
    on_change: Option<ChangeFn<V>>,
}

impl<'a, V: 'static> KeyValueList<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a KeyValueState, lens: impl Fn(&mut V) -> &mut KeyValueState + 'static) -> Self {
        Self {
            id: id.into(),
            state,
            lens: Rc::new(lens),
            key_placeholder: Cow::Borrowed(labels().key),
            value_placeholder: Cow::Borrowed(labels().value),
            add_label: Cow::Borrowed(labels().add),
            empty: None,
            disabled: false,
            on_change: None,
        }
    }

    pub fn key_placeholder(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.key_placeholder = p.into();
        self
    }

    pub fn value_placeholder(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.value_placeholder = p.into();
        self
    }

    /// Rótulo do botão de adicionar (padrão "Adicionar").
    pub fn add_label(mut self, l: impl Into<Cow<'static, str>>) -> Self {
        self.add_label = l.into();
        self
    }

    /// Texto mostrado sem linhas.
    pub fn empty(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.empty = Some(t.into());
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    /// Qualquer mudança: edição, linha nova, removida ou movida.
    pub fn on_change(mut self, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Id da linha de id `row`.
    pub fn row_id(id: impl Into<ElementId>, row: u64) -> ElementId {
        sub_i(id.into(), "linha", row as usize)
    }

    /// Id do campo da chave (`value = false`) ou do valor da linha `row`.
    pub fn field_id(id: impl Into<ElementId>, row: u64, value: bool) -> ElementId {
        sub_i(id.into(), if value { "valor" } else { "chave" }, row as usize)
    }

    /// Id do botão de remover da linha `row`.
    pub fn remove_id(id: impl Into<ElementId>, row: u64) -> ElementId {
        sub_i(id.into(), "remover", row as usize)
    }

    /// Id da alça de arraste da linha `row`.
    pub fn handle_id(id: impl Into<ElementId>, row: u64) -> ElementId {
        sub_i(id.into(), "alca", row as usize)
    }

    /// Id do botão de adicionar.
    pub fn add_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "adicionar")
    }
}

fn changed<V>(v: &mut V, f: &Option<ChangeFn<V>>, cx: &mut EventCx) {
    cx.notify();
    if let Some(f) = f {
        f(v, cx);
    }
}

impl<V: 'static> Component<V> for KeyValueList<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let id = self.id;
        // Linha sob o arraste e se a soltura cai depois dela.
        let over = cx.drag().and_then(|d| {
            d.payload.downcast_ref::<KvDrag>().filter(|p| p.list == id)?;
            Some((d.over?, d.fraction()?.y > 0.5))
        });
        let mut list = div().flex_col().gap(6.0).w_full();
        for row in self.state.rows() {
            let rid = row.id();
            let row_el_id = Self::row_id(id, rid);
            let input = |value: bool, cx: &mut RenderCx<'_, V>| {
                let (st, ph) = if value { (&row.value, &self.value_placeholder) } else { (&row.key, &self.key_placeholder) };
                let ch = self.on_change.clone();
                let e = Input::new(Self::field_id(id, rid, value), st, field_lens(self.lens.clone(), rid, value))
                    .placeholder(ph.clone())
                    .disabled(self.disabled)
                    .on_change(move |v, _, cx| changed(v, &ch, cx))
                    .render(cx);
                div().flex_1().min_w(0.0).child(e)
            };
            let (k, val) = (input(false, cx), input(true, cx));
            let muted = t.muted_foreground;
            let handle = div()
                .id(Self::handle_id(id, rid))
                .w(16.0)
                .h(36.0)
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .cursor(crate::gfx::CursorStyle::Move)
                .child(crate::icon::icon("grip-vertical").size(14.0).text_color(muted))
                .draggable(move |_: &V| KvDrag { list: id, row: rid });
            let (l, ch) = (self.lens.clone(), self.on_change.clone());
            let (hover, fg) = (t.accent, t.foreground);
            let remove = div()
                .id(Self::remove_id(id, rid))
                .size(28.0)
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(t.radius - 2.0)
                .cursor_pointer()
                .text_color(muted)
                .hover(move |s| s.bg(hover).text_color(fg))
                .child(crate::icon::icon("x").size(14.0))
                .on_click(move |v: &mut V, _, cx| {
                    let s = l(v);
                    if let Some(i) = s.index_of(rid) {
                        s.remove(i);
                        changed(v, &ch, cx);
                    }
                });
            let (l, ch) = (self.lens.clone(), self.on_change.clone());
            let mut el = div()
                .id(row_el_id)
                .relative()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(handle)
                .child(k)
                .child(val)
                .child(remove)
                .on_drop::<KvDrag>(move |v: &mut V, d, ev, cx| {
                    if d.list != id || d.row == rid {
                        return;
                    }
                    let s = l(v);
                    let (Some(from), Some(to)) = (s.index_of(d.row), s.index_of(rid)) else { return };
                    s.move_row(from, reorder_index(from, to, ev.fraction().y > 0.5));
                    changed(v, &ch, cx);
                });
            // Linha de inserção onde a soltura vai cair.
            if let Some((_, after)) = over.filter(|(o, _)| *o == row_el_id) {
                let bar = div().absolute().left(0.0).right(0.0).h(2.0).rounded(1.0).bg(t.primary);
                el = el.child(if after { bar.bottom(-4.0) } else { bar.top(-4.0) });
            }
            list = list.child(el);
        }
        if self.state.is_empty() && let Some(e) = self.empty {
            list = list.child(div().w_full().py(12.0).justify_center().text_size(t.typography.sm).text_color(t.muted_foreground).child(text(e)));
        }
        let (l, ch) = (self.lens.clone(), self.on_change.clone());
        let add = Button::new(Self::add_id(id), self.add_label)
            .variant(Variant::Outline)
            .size(ComponentSize::Sm)
            .icon(crate::icon::icon("plus").size(14.0))
            .disabled(self.disabled)
            .on_click(move |v: &mut V, _, cx| {
                let row = l(v).push("", "");
                cx.focus(Self::field_id(id, row, false));
                changed(v, &ch, cx);
            })
            .render(cx);
        let root = div().id(id).flex_col().gap(8.0).w_full().child(list).child(div().child(add));
        disabled_look(root, self.disabled)
    }
}

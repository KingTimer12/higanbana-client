//! Edição inline: um `Input` em overlay sobre o retângulo da célula. Enter confirma,
//! Esc cancela, Tab/Shift+Tab confirmam e reabrem a edição na célula vizinha; clicar
//! fora confirma.
use super::grid_state::DataGridState;
use super::data_grid::{select, OnSelection};
use super::row_order::RowOrder;
use super::selection::{CellPos, Mode};
use crate::components::basic::Component;
use crate::components::form::Input;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, overlay, Anchor, Element, ElementId};
use crate::geometry::Point;
use crate::input::Key;
use crate::style::{px, Styled};
use std::rc::Rc;

pub(crate) type Lens<V> = Rc<dyn Fn(&mut V) -> &mut DataGridState>;
pub(crate) type CellText<V> = Rc<dyn Fn(&V, CellPos) -> Option<String>>;
pub(crate) type Editable<V> = Rc<dyn Fn(&V, CellPos) -> bool>;
pub(crate) type OnEdit<V> = Rc<dyn Fn(&mut V, CellPos, String, &mut EventCx)>;

/// O que a edição precisa dos callbacks da grade. As células aqui são da tela; `order` as leva
/// à origem na hora de falar com o app.
pub(crate) struct EditHooks<V> {
    pub lens: Lens<V>,
    pub text: Option<CellText<V>>,
    pub editable: Option<Editable<V>>,
    pub on_edit: Option<OnEdit<V>>,
    pub on_select: Option<OnSelection<V>>,
    pub order: RowOrder,
    pub grid: ElementId,
    pub rows: usize,
    pub cols: usize,
}

impl<V> Clone for EditHooks<V> {
    fn clone(&self) -> Self {
        EditHooks { lens: self.lens.clone(), text: self.text.clone(), editable: self.editable.clone(), on_edit: self.on_edit.clone(), on_select: self.on_select.clone(), order: self.order.clone(), grid: self.grid, rows: self.rows, cols: self.cols }
    }
}

impl<V: 'static> EditHooks<V> {
    /// Abre a edição em `cell` se ela for editável. Devolve se abriu.
    pub fn open(&self, v: &mut V, cell: CellPos, cx: &mut EventCx) -> bool {
        let source = self.order.cell(cell);
        let ok = self.editable.as_ref().is_some_and(|f| f(v, source));
        if !ok {
            return false;
        }
        let text = self.text.as_ref().and_then(|f| f(v, source)).unwrap_or_default();
        select(v, &self.lens, &self.on_select, cx, |s| s.selection.click(cell, Mode::Replace));
        (self.lens)(v).begin_edit(cell, text);
        true
    }

    /// Confirma: chama `on_edit` e fecha.
    pub fn commit(&self, v: &mut V, cx: &mut EventCx) -> Option<CellPos> {
        let (cell, text) = (self.lens)(v).end_edit()?;
        if let Some(f) = &self.on_edit {
            f(v, self.order.cell(cell), text, cx);
        }
        Some(cell)
    }

    /// Próxima célula editável depois (ou antes) de `from`, em ordem de leitura.
    fn neighbor(&self, v: &V, from: CellPos, back: bool) -> Option<CellPos> {
        let (n, total) = (self.cols, self.rows * self.cols);
        let mut i = from.0 * n + from.1;
        // Procura no máximo uma linha inteira e um pouco: o bastante para pular colunas
        // só leitura sem varrer a grade toda.
        for _ in 0..(2 * n).min(total) {
            i = if back { i.checked_sub(1)? } else { i + 1 };
            if i >= total {
                return None;
            }
            let c = (i / n, i % n);
            if self.editable.as_ref().is_some_and(|f| f(v, self.order.cell(c))) {
                return Some(c);
            }
        }
        None
    }
}

/// Overlay do campo de edição em `at` (canto da célula na janela), `w` × `h`.
pub(crate) fn editor<V: 'static>(cx: &mut RenderCx<'_, V>, state: &DataGridState, hooks: &EditHooks<V>, at: Point, w: f32, h: f32) -> Option<Element<V>> {
    let edit = state.editing()?;
    let input_id = super::data_grid::sub(hooks.grid, "edit-input");
    let lens = hooks.lens.clone();
    let fl = field(move |v: &mut V| &mut lens(v).edit.as_mut().expect("edição aberta").input);
    let h_submit = hooks.clone();
    let input = Input::new(input_id, &edit.input, fl.clone()).width(px(w)).height(h).on_submit(move |v, _, cx| {
        h_submit.commit(v, cx);
        cx.focus(h_submit.grid);
        cx.notify();
    });
    let input = input.render(cx);
    let (hk, hd) = (hooks.clone(), hooks.clone());
    let wrap = div()
        .w(w)
        .h(h)
        .on_key_down(move |v: &mut V, ev, cx| match ev.key {
            Key::Escape => {
                (hk.lens)(v).end_edit();
                cx.focus(hk.grid);
                cx.stop_propagation();
                cx.notify();
            }
            Key::Tab => {
                cx.stop_propagation();
                if let Some(cell) = hk.commit(v, cx) {
                    match hk.neighbor(v, cell, ev.mods.shift) {
                        Some(next) => {
                            hk.open(v, next, cx);
                        }
                        None => cx.focus(hk.grid),
                    }
                }
                cx.notify();
            }
            _ => {}
        })
        .child(input);
    let ov = overlay(Anchor::at(at), wrap).gap(0.0).autofocus(input_id).on_dismiss(move |v: &mut V, cx| {
        hd.commit(v, cx);
        cx.notify();
    });
    Some(ov.into())
}

/// Fixa a assinatura de ordem superior da lente do campo.
fn field<V, F: Fn(&mut V) -> &mut crate::text_input::TextInputState + Clone>(f: F) -> F {
    f
}

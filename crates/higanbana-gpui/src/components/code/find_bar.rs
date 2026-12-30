//! Barra de busca/substituição do CodeEditor (Ctrl+F / Ctrl+H).
use crate::labels::labels;
use super::handlers::Shared;
use crate::code::CodeEditorState;
use crate::components::basic::{Button, Component};
use crate::components::form::Input;
use crate::components::shared::{ComponentSize, Variant};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, text, Element, ElementId};
use crate::input::{Key, KeyEvent};
use crate::style::Styled;
use std::cell::Cell;
use std::rc::Rc;

/// Botão que fica destacado quando ligado.
fn toggle<V: 'static>(id: ElementId, label: &'static str, on: bool) -> Button<V> {
    Button::new(id, label).size(ComponentSize::Compact).variant(if on { Variant::Secondary } else { Variant::Ghost })
}

pub(crate) fn find_bar<V: 'static, L>(cx: &mut RenderCx<'_, V>, st: &CodeEditorState, sh: &Rc<Shared<V, L>>) -> Element<V>
where
    L: Fn(&mut V) -> &mut CodeEditorState + Clone + 'static,
{
    let t = cx.theme();
    let f = st.find();
    let n = st.find_matches().len();
    let key = |s: &str| ElementId::from((s, sh.id.0 as usize));
    let found = match (n, f.current()) {
        _ if f.query.is_empty() => String::new(),
        (0, _) => labels().no_results.into(),
        (n, Some(c)) => (labels().found_at)(c + 1, n),
        (n, None) => (labels().found)(n),
    };
    let lens = sh.lens.clone();
    // Shift+Enter busca para trás: o gancho vê a tecla logo antes do `on_submit`.
    let back = Rc::new(Cell::new(false));
    let shift = back.clone();
    let (l1, l2, l3, l4, l5, l6, l7, l8, l9) =
        (lens.clone(), lens.clone(), lens.clone(), lens.clone(), lens.clone(), lens.clone(), lens.clone(), lens.clone(), lens.clone());
    let query = Input::new(sh.find_id, &f.query, move |v: &mut V| &mut l1(v).find_mut().query)
        .placeholder(labels().find)
        .width(220.0)
        .height(28.0)
        .on_change(move |v, _, _| l2(v).find_changed())
        .on_key_hook(Rc::new(move |_: &mut V, ev: &KeyEvent, _: &mut EventCx| shift.set(ev.mods.shift)))
        .on_submit(move |v, _, cx| {
            l3(v).find_step(if back.get() { -1 } else { 1 });
            cx.notify();
        })
        .render(cx);
    let case = toggle(key("code-find-case"), "Aa", f.case_sensitive).on_click(move |v, _, cx| {
        let s = l4(v);
        s.find_mut().case_sensitive ^= true;
        s.find_changed();
        cx.notify();
    });
    let word = toggle(key("code-find-word"), "ab|", f.whole_word).on_click(move |v, _, cx| {
        let s = l5(v);
        s.find_mut().whole_word ^= true;
        s.find_changed();
        cx.notify();
    });
    let prev = Button::new(key("code-find-prev"), "").icon(crate::icon::icon("chevron-up").size(14.0)).size(ComponentSize::Compact).variant(Variant::Ghost).on_click(move |v, _, cx| {
        l6(v).find_step(-1);
        cx.notify();
    });
    let next = Button::new(key("code-find-next"), "").icon(crate::icon::icon("chevron-down").size(14.0)).size(ComponentSize::Compact).variant(Variant::Ghost).on_click(move |v, _, cx| {
        l7(v).find_step(1);
        cx.notify();
    });
    let replacing = f.is_replacing();
    let more = toggle(key("code-find-more"), labels().replace, replacing).on_click(move |v, _, cx| {
        let s = l8(v);
        let on = !s.find().is_replacing();
        s.set_replacing(on);
        cx.notify();
    });
    let editor = sh.id;
    let close = Button::new(key("code-find-close"), "").icon(crate::icon::icon("x").size(14.0)).size(ComponentSize::Compact).variant(Variant::Ghost).on_click(move |v, _, cx| {
        l9(v).close_find();
        cx.focus(editor);
        cx.notify();
    });
    let row1 = div()
        .flex_row()
        .items_center()
        .gap(4.0)
        .child(query)
        .child(case.render(cx))
        .child(word.render(cx))
        .child(div().min_w(96.0).px(4.0).text_size(t.typography.xs).text_color(t.muted_foreground).whitespace_nowrap().child(text(found)))
        .child(prev.render(cx))
        .child(next.render(cx))
        .child(more.render(cx))
        .child(div().flex_1())
        .child(close.render(cx));
    let mut bar = div().flex_col().gap(6.0).px(8.0).py(6.0).bg(t.muted.alpha(0.4)).flex_shrink_0().child(row1);
    if replacing {
        let (r1, r2, r3, r4) = (lens.clone(), lens.clone(), lens.clone(), lens.clone());
        let input = Input::new(key("code-replace"), &f.replacement, move |v: &mut V| &mut r1(v).find_mut().replacement)
            .placeholder(labels().replace_with)
            .width(220.0)
            .height(28.0)
            .on_submit(move |v, _, cx| {
                r2(v).replace_current();
                cx.notify();
            })
            .render(cx);
        let one = Button::new(key("code-replace-one"), labels().replace).size(ComponentSize::Compact).variant(Variant::Outline).disabled(n == 0).on_click(move |v, _, cx| {
            r3(v).replace_current();
            cx.notify();
        });
        let all = Button::new(key("code-replace-all"), labels().replace_all).size(ComponentSize::Compact).variant(Variant::Outline).disabled(n == 0).on_click(move |v, _, cx| {
            r4(v).replace_all();
            cx.notify();
        });
        bar = bar.child(div().flex_row().items_center().gap(4.0).child(input).child(one.render(cx)).child(all.render(cx)));
    }
    // Esc fecha e devolve o foco ao editor; F3/Shift+F3 navegam, como Enter/Shift+Enter no campo.
    let (k1, k2) = (lens.clone(), lens);
    bar.on_key_down(move |v, ev, cx| {
        if ev.key == Key::Escape {
            k1(v).close_find();
            cx.focus(editor);
        } else if ev.key == Key::F(3) {
            k2(v).find_step(if ev.mods.shift { -1 } else { 1 });
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    })
}

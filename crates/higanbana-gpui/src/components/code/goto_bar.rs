//! Barra "ir para linha" do CodeEditor (Ctrl+G): `linha` ou `linha:coluna`.
use crate::labels::labels;
use super::handlers::Shared;
use crate::code::CodeEditorState;
use crate::components::basic::Component;
use crate::components::form::Input;
use crate::cx::RenderCx;
use crate::element::{div, text, Element};
use crate::input::Key;
use crate::style::Styled;
use std::rc::Rc;

pub(crate) fn goto_bar<V: 'static, L>(cx: &mut RenderCx<'_, V>, st: &CodeEditorState, sh: &Rc<Shared<V, L>>) -> Element<V>
where
    L: Fn(&mut V) -> &mut CodeEditorState + Clone + 'static,
{
    let t = cx.theme();
    let lines = st.snapshot().line_count();
    let editor = sh.id;
    let (l1, l2, l3) = (sh.lens.clone(), sh.lens.clone(), sh.lens.clone());
    let input = Input::new(sh.goto_id, &st.extras.goto_query, move |v: &mut V| &mut l1(v).extras.goto_query)
        .placeholder(labels().goto_placeholder)
        .width(160.0)
        .height(28.0)
        .on_submit(move |v, _, cx| {
            if l2(v).submit_goto() {
                cx.focus(editor);
            }
            cx.notify();
        })
        .render(cx);
    div()
        .flex_row()
        .items_center()
        .gap(8.0)
        .px(8.0)
        .py(6.0)
        .bg(t.muted.alpha(0.4))
        .flex_shrink_0()
        .text_size(t.typography.xs)
        .text_color(t.muted_foreground)
        .child(text(labels().goto_line))
        .child(input)
        .child(text((labels().line_range)(lines)))
        .on_key_down(move |v, ev, cx| {
            if ev.key != Key::Escape {
                return;
            }
            l3(v).close_goto();
            cx.focus(editor);
            cx.stop_propagation();
            cx.notify();
        })
}

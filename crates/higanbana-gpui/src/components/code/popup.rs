//! Camadas do CodeEditor: lista de autocompletar (ancorada no começo da palavra),
//! dica do mouse e assinatura (acima do cursor).
use crate::labels::labels;
use super::handlers::Shared;
use super::{CodeEditorColors, KindStyleFn};
use crate::code::{CodeEditorState, CompletionKind};
use crate::color::Color;
use crate::cx::RenderCx;
use crate::element::{div, overlay, scroll, text, Anchor, Element, ElementId, CODE_FONT};
use crate::style::Styled;
use std::rc::Rc;

/// Altura de um item e quantos aparecem sem rolar.
pub(crate) const ROW_H: f32 = 26.0;
pub(crate) const VISIBLE_ROWS: usize = 9;

/// Letra e cor padrão de cada tipo de item.
pub fn default_kind_style(kind: CompletionKind, c: &CodeEditorColors) -> (&'static str, Color) {
    let s = &c.kinds;
    match kind {
        CompletionKind::Keyword => ("K", s.keyword),
        CompletionKind::Function => ("ƒ", s.function),
        CompletionKind::Type => ("T", s.ty),
        CompletionKind::Table => ("▦", s.table),
        CompletionKind::View => ("V", s.table),
        CompletionKind::Column => ("C", s.column),
        CompletionKind::Schema => ("S", s.schema),
        CompletionKind::Variable => ("x", s.variable),
        CompletionKind::Constant => ("π", s.constant),
        CompletionKind::Snippet => ("{}", s.snippet),
        CompletionKind::Key => ("⚿", s.table),
        CompletionKind::Text => ("≡", s.text),
    }
}

/// Lista de autocompletar.
pub(crate) fn completion_list<V: 'static, L>(
    cx: &mut RenderCx<'_, V>,
    st: &CodeEditorState,
    sh: &Rc<Shared<V, L>>,
    colors: &CodeEditorColors,
    kind_style: &Option<KindStyleFn>,
    width: f32,
) -> Option<Element<V>>
where
    L: Fn(&mut V) -> &mut CodeEditorState + Clone + 'static,
{
    let anchor = st.completion_anchor()?;
    if !st.completion_open() {
        return None;
    }
    let t = cx.theme();
    let list_id = ElementId::from(("code-completion", sh.id.0 as usize));
    let count = st.completion_items().count();
    // Mantém o escolhido à vista (rolagem aplicada depois do layout).
    if let Some(sel) = st.completion_selected() {
        let view = ROW_H * count.min(VISIBLE_ROWS) as f32;
        let off = cx.scroll_offset(list_id);
        let top = sel as f32 * ROW_H;
        if top < off {
            cx.scroll_to(list_id, top);
        } else if top + ROW_H > off + view {
            cx.scroll_to(list_id, top + ROW_H - view);
        }
    }
    let mut rows = scroll(list_id).max_h(ROW_H * VISIBLE_ROWS as f32).w_full();
    for (k, (item, matched, selected)) in st.completion_items().enumerate() {
        let (badge, tint) = match kind_style {
            Some(f) => f(item.kind),
            None => default_kind_style(item.kind, colors),
        };
        let tint = item.color.unwrap_or(tint);
        let icon_el: Element<V> = match item.icon {
            Some(name) => crate::icon::icon(name).size(13.0).text_color(tint),
            None => div().w(16.0).justify_center().text_color(tint).font_weight(700).text_size(11.0).child(text(badge)),
        };
        let m = matched.min(item.label.len());
        let m = (0..=m).rev().find(|i| item.label.is_char_boundary(*i)).unwrap_or(0);
        let (head, tail) = (item.label[..m].to_owned(), item.label[m..].to_owned());
        let sh2 = sh.clone();
        let hover_bg = colors.popup_hover;
        let row = div()
            .flex_row()
            .items_center()
            .gap(8.0)
            .h(ROW_H)
            .px(6.0)
            .flex_shrink_0()
            .rounded(4.0)
            .cursor_pointer()
            .when(selected, |e| e.bg(colors.popup_selected))
            .when(!selected, |e| e.hover(move |s| s.bg(hover_bg)))
            .child(div().w(16.0).items_center().justify_center().flex_shrink_0().child(icon_el))
            .child(
                div()
                    .flex_row()
                    .flex_1()
                    .min_w(0.0)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .font_family(CODE_FONT)
                    .text_size(12.5)
                    .text_color(if selected { t.popover_foreground } else { t.popover_foreground.alpha(0.85) })
                    .when(!head.is_empty(), |e| e.child(div().text_color(colors.match_prefix).font_weight(700).child(text(head))))
                    .child(text(tail)),
            )
            .when(!item.detail.is_empty(), |e| {
                e.child(div().flex_shrink_0().max_w(width * 0.45).overflow_hidden().whitespace_nowrap().text_size(11.0).text_color(t.muted_foreground).child(text(item.detail.clone())))
            })
            .on_click(move |v, _, cx| sh2.click_item(v, k, cx));
        rows = rows.child(row);
    }
    let footer = div()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(8.0)
        .px(6.0)
        .pt(4.0)
        .text_size(10.5)
        .text_color(t.muted_foreground)
        .whitespace_nowrap()
        .child(if st.completion_loading() { text(labels().loading) } else { text("") })
        .child(text(labels().completion_hint));
    let card = div()
        // Clicar na lista não tira o foco do editor (ela fecha sem ele).
        .keep_focus()
        .w(width)
        .flex_col()
        .p(4.0)
        .bg(t.popover)
        .border(1.0, t.border)
        .rounded(t.radius)
        .shadow(Color::BLACK.alpha(0.25), 12.0)
        .when(count > 0, |e| e.child(rows))
        .child(footer);
    Some(overlay(Anchor::text(sh.id, anchor), card).gap(2.0).offset(-6.0, 0.0).into())
}

/// Cartão do mouse: problemas do ponto e, abaixo, a dica do app.
pub(crate) fn hover_card<V: 'static>(cx: &RenderCx<'_, V>, st: &CodeEditorState, id: ElementId) -> Option<Element<V>> {
    let h = st.hover.as_ref()?;
    let t = cx.theme();
    let mut card = div()
        .max_w(440.0)
        .flex_col()
        .gap(4.0)
        .px(10.0)
        .py(6.0)
        .bg(t.popover)
        .border(1.0, t.border)
        .rounded(t.radius)
        .shadow(Color::BLACK.alpha(0.2), 10.0);
    let parts = h.problems.iter().map(|d| (&d.message, &d.detail)).chain(h.info.iter().map(|i| (&i.title, &i.detail)));
    for (k, (title, detail)) in parts.enumerate() {
        card = card
            .when(k > 0, |e| e.child(div().h(1.0).w_full().flex_shrink_0().bg(t.border)))
            .child(div().font_family(CODE_FONT).text_size(12.5).text_color(t.popover_foreground).child(text(title.clone())))
            .when(!detail.is_empty(), |e| e.child(div().text_size(t.typography.xs).text_color(t.muted_foreground).child(text(detail.clone()))));
    }
    Some(overlay(Anchor::text_above(id, h.range.start), card).gap(2.0).into())
}

/// Assinatura do comando/função sob o cursor, o parâmetro atual destacado.
pub(crate) fn signature_card<V: 'static>(cx: &RenderCx<'_, V>, st: &CodeEditorState, id: ElementId, colors: &CodeEditorColors) -> Option<Element<V>> {
    let sig = st.signature.as_ref()?;
    let t = cx.theme();
    let label = &sig.label;
    let mut line = div().flex_row().whitespace_nowrap().font_family(CODE_FONT).text_size(12.0).text_color(t.muted_foreground);
    match sig.active.clone().filter(|r| r.end <= label.len() && label.is_char_boundary(r.start) && label.is_char_boundary(r.end)) {
        Some(r) => {
            line = line
                .child(text(label[..r.start].to_owned()))
                .child(div().text_color(colors.match_prefix).font_weight(700).child(text(label[r.clone()].to_owned())))
                .child(text(label[r.end..].to_owned()));
        }
        None => line = line.child(text(label.clone())),
    }
    let card = div().px(8.0).py(4.0).bg(t.popover).border(1.0, t.border).rounded(t.radius - 2.0).shadow(Color::BLACK.alpha(0.2), 8.0).child(line);
    Some(overlay(Anchor::text_above(id, st.caret()), card).gap(2.0).offset(-6.0, 0.0).into())
}

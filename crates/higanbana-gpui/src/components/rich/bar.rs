//! Barra de ferramentas do RichEditor: botões de ícone (ligados quando o estilo vale
//! no cursor) e paletas de cor do texto / marca-texto.
use crate::labels::labels;
use super::{ChangeFn, ToolbarItems};
use crate::color::Color;
use crate::components::basic::{Button, Component};
use crate::components::shared::{ComponentSize, Variant};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, overlay, text, Anchor, Element, ElementId};
use crate::rich::{Align, BlockKind, Mark, RichTextState};
use crate::style::Styled;

struct Ctx<'a, V, L> {
    id: ElementId,
    lens: &'a L,
    change: &'a Option<ChangeFn<V>>,
}

impl<V: 'static, L> Ctx<'_, V, L>
where
    L: Fn(&mut V) -> &mut RichTextState + Clone + 'static,
{
    fn key(&self, name: &str) -> ElementId {
        ElementId::from((name, self.id.0 as usize))
    }

    /// Botão de ícone que aplica `f` ao estado, devolve o foco ao editor e avisa mudança.
    fn tool(&self, cx: &mut RenderCx<'_, V>, name: &'static str, icon: &'static str, active: bool, enabled: bool, f: impl Fn(&mut RichTextState) -> bool + 'static) -> Element<V> {
        let (lens, change, id) = (self.lens.clone(), self.change.clone(), self.id);
        Button::new(self.key(name), "")
            .icon(crate::icon::icon(icon).size(15.0))
            .size(ComponentSize::Compact)
            .variant(if active { Variant::Secondary } else { Variant::Ghost })
            .disabled(!enabled)
            .on_click(move |v, _, cx| {
                let s = lens(v);
                let before = s.version();
                s.palette = None;
                f(s);
                let after = lens(v).version();
                cx.focus(id);
                cx.notify();
                if before != after
                    && let Some(c) = &change {
                        c(v, cx);
                    }
            })
            .render(cx)
    }
}

fn sep<V: 'static>(c: Color) -> Element<V> {
    div().w(1.0).h(18.0).mx(4.0).bg(c).flex_shrink_0()
}

pub(super) fn toolbar<V: 'static, L>(
    cx: &mut RenderCx<'_, V>,
    st: &RichTextState,
    id: ElementId,
    lens: L,
    items: ToolbarItems,
    palette: &[Color],
    change: Option<ChangeFn<V>>,
) -> Element<V>
where
    L: Fn(&mut V) -> &mut RichTextState + Clone + 'static,
{
    let t = cx.theme();
    let c = Ctx { id, lens: &lens, change: &change };
    let a = st.current_attrs();
    let b = st.block();
    let ro = st.is_read_only();
    let w = !ro;
    let mut groups: Vec<Vec<Element<V>>> = Vec::new();
    if items.history {
        groups.push(vec![
            c.tool(cx, "rich-undo", "undo-2", false, st.can_undo() && w, |s| s.undo()),
            c.tool(cx, "rich-redo", "redo-2", false, st.can_redo() && w, |s| s.redo()),
        ]);
    }
    if items.headings {
        let h = |n| b.kind == BlockKind::Heading(n);
        groups.push(vec![
            c.tool(cx, "rich-h1", "heading-1", h(1), w, |s| s.toggle_block(BlockKind::Heading(1))),
            c.tool(cx, "rich-h2", "heading-2", h(2), w, |s| s.toggle_block(BlockKind::Heading(2))),
            c.tool(cx, "rich-h3", "heading-3", h(3), w, |s| s.toggle_block(BlockKind::Heading(3))),
            c.tool(cx, "rich-p", "pilcrow", b.kind == BlockKind::Paragraph, w, |s| s.set_block_kind(BlockKind::Paragraph)),
        ]);
    }
    if items.marks {
        groups.push(vec![
            c.tool(cx, "rich-b", "bold", a.bold, w, |s| s.toggle_mark(Mark::Bold)),
            c.tool(cx, "rich-i", "italic", a.italic, w, |s| s.toggle_mark(Mark::Italic)),
            c.tool(cx, "rich-u", "underline", a.underline, w, |s| s.toggle_mark(Mark::Underline)),
            c.tool(cx, "rich-s", "strikethrough", a.strike, w, |s| s.toggle_mark(Mark::Strike)),
            c.tool(cx, "rich-code", "code", a.code, w, |s| s.toggle_mark(Mark::Code)),
        ]);
    }
    if items.lists {
        groups.push(vec![
            c.tool(cx, "rich-ul", "list", b.kind == BlockKind::Bullet, w, |s| s.toggle_block(BlockKind::Bullet)),
            c.tool(cx, "rich-ol", "list-ordered", b.kind == BlockKind::Numbered, w, |s| s.toggle_block(BlockKind::Numbered)),
            c.tool(cx, "rich-todo", "list-todo", matches!(b.kind, BlockKind::Todo(_)), w, |s| s.toggle_block(BlockKind::Todo(false))),
        ]);
    }
    if items.blocks {
        groups.push(vec![
            c.tool(cx, "rich-quote", "text-quote", b.kind == BlockKind::Quote, w, |s| s.toggle_block(BlockKind::Quote)),
            c.tool(cx, "rich-codeblock", "square-code", b.kind == BlockKind::CodeBlock, w, |s| s.toggle_block(BlockKind::CodeBlock)),
        ]);
    }
    if items.align {
        groups.push(vec![
            c.tool(cx, "rich-left", "align-left", b.align == Align::Left, w, |s| s.set_align(Align::Left)),
            c.tool(cx, "rich-center", "align-center", b.align == Align::Center, w, |s| s.set_align(Align::Center)),
            c.tool(cx, "rich-right", "align-right", b.align == Align::Right, w, |s| s.set_align(Align::Right)),
        ]);
    }
    let mut tail = Vec::new();
    if items.colors {
        tail.push(palette_button(cx, &c, st, false, "rich-color", "palette", a.color, palette));
        tail.push(palette_button(cx, &c, st, true, "rich-mark", "highlighter", a.background, palette));
    }
    if items.link {
        let (l, edid) = (lens.clone(), id);
        let link = Button::new(c.key("rich-link"), "")
            .icon(crate::icon::icon("link").size(15.0))
            .size(ComponentSize::Compact)
            .variant(if a.link.is_some() { Variant::Secondary } else { Variant::Ghost })
            .disabled(ro)
            .on_click(move |v, _, cx| {
                l(v).open_link_editor();
                cx.focus(super::link_input_id(edid));
                cx.notify();
            })
            .render(cx);
        tail.push(link);
    }
    if items.clear {
        tail.push(c.tool(cx, "rich-clear", "remove-formatting", false, w, |s| s.clear_formatting()));
    }
    if !tail.is_empty() {
        groups.push(tail);
    }
    let mut row = div().flex_row().flex_wrap().items_center().gap(2.0).px(6.0).py(4.0).flex_shrink_0();
    for (k, g) in groups.into_iter().enumerate() {
        if k > 0 {
            row = row.child(sep(t.border));
        }
        for e in g {
            row = row.child(e);
        }
    }
    div().flex_col().flex_shrink_0().child(row).child(div().h(1.0).bg(t.border))
}

/// Botão com a cor atual embaixo do ícone e a paleta que abre ao clicar.
#[allow(clippy::too_many_arguments)]
fn palette_button<V: 'static, L>(
    cx: &mut RenderCx<'_, V>,
    c: &Ctx<'_, V, L>,
    st: &RichTextState,
    highlight: bool,
    name: &'static str,
    icon: &'static str,
    current: Option<Color>,
    palette: &[Color],
) -> Element<V>
where
    L: Fn(&mut V) -> &mut RichTextState + Clone + 'static,
{
    let t = cx.theme();
    let bid = c.key(name);
    let open = st.palette == Some(highlight);
    let l = c.lens.clone();
    let btn = Button::new(bid, "")
        .icon(crate::icon::icon(icon).size(15.0))
        .size(ComponentSize::Compact)
        .variant(if open || current.is_some() { Variant::Secondary } else { Variant::Ghost })
        .disabled(st.is_read_only())
        .on_click(move |v, _, cx| {
            let s = l(v);
            s.palette = if s.palette == Some(highlight) { None } else { Some(highlight) };
            cx.notify();
        })
        .render(cx);
    let swatch_line = div().absolute().left(6.0).right(6.0).bottom(2.0).h(3.0).rounded(1.5).bg(current.unwrap_or(Color::TRANSPARENT));
    let mut wrap = div().relative().flex_shrink_0().child(btn).child(swatch_line);
    if !open {
        return wrap;
    }
    let mut grid = div().flex_row().flex_wrap().gap(4.0).w(7.0 * 26.0);
    let colors: Vec<Color> = if highlight { palette.iter().map(|x| x.alpha(0.35)).collect() } else { palette.to_vec() };
    for (k, col) in colors.into_iter().enumerate() {
        let (l, ch, id) = (c.lens.clone(), c.change.clone(), c.id);
        let selected = current == Some(col);
        grid = grid.child(
            div()
                .id(ElementId::from((name, k + 1000 * (id.0 as usize % 1000))))
                .w(22.0)
                .h(22.0)
                .rounded(4.0)
                .bg(col)
                .border(if selected { 2.0 } else { 1.0 }, if selected { t.ring } else { t.border })
                .cursor_pointer()
                .on_click(move |v, _, cx| apply(v, cx, &l, &ch, id, highlight, Some(col))),
        );
    }
    let (l, ch, id) = (c.lens.clone(), c.change.clone(), c.id);
    let accent = t.accent;
    let none = div()
        .flex_row()
        .items_center()
        .gap(6.0)
        .px(6.0)
        .py(4.0)
        .rounded(4.0)
        .cursor_pointer()
        .text_size(t.typography.xs)
        .hover(move |s| s.bg(accent))
        .child(text(if highlight { labels().no_highlight } else { labels().default_color }))
        .on_click(move |v, _, cx| apply(v, cx, &l, &ch, id, highlight, None));
    let card = div().flex_col().gap(6.0).p(8.0).bg(t.popover).border(1.0, t.border).rounded(t.radius).shadow(Color::BLACK.alpha(0.25), 12.0).child(grid).child(none);
    let l = c.lens.clone();
    let pop = overlay(Anchor::below(bid), card).gap(4.0).on_dismiss(move |v, cx| {
        l(v).palette = None;
        cx.notify();
    });
    wrap = wrap.child(pop);
    wrap
}

fn apply<V, L>(v: &mut V, cx: &mut EventCx, l: &L, change: &Option<ChangeFn<V>>, id: ElementId, highlight: bool, col: Option<Color>)
where
    L: Fn(&mut V) -> &mut RichTextState,
{
    let s = l(v);
    let before = s.version();
    if highlight {
        s.set_background(col);
    } else {
        s.set_color(col);
    }
    s.palette = None;
    let after = l(v).version();
    cx.focus(id);
    cx.notify();
    if before != after
        && let Some(f) = change {
            f(v, cx);
        }
}

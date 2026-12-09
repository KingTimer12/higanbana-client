//! RichEditor: editor de texto rico com barra de ferramentas (títulos, negrito,
//! itálico, sublinhado, riscado, código, listas, tarefas, citação, bloco de código,
//! alinhamento, cor, marca-texto, link, desfazer), atalhos de teclado e de markdown,
//! cartão do link sob o cursor e contagem de palavras.
mod bar;
#[cfg(test)]
mod tests;

use crate::color::Color;
use crate::components::basic::Component;
use crate::components::form::Input;
use crate::components::shared::{ComponentSize, Variant};
use crate::cx::{EventCx, RenderCx};
use crate::element::{attach_flow, div, flow_view, overlay, text, Anchor, Element, ElementId, FlowColors, FlowHooks, Kind};
use crate::input::{Key, KeyEvent};
use crate::rich::RichTextState;
use crate::style::Styled;
use std::borrow::Cow;
use std::rc::Rc;

pub(crate) type ChangeFn<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;
type KeyFn<V> = Rc<dyn Fn(&mut V, &KeyEvent, &mut EventCx) -> bool>;
type LinkFn<V> = Rc<dyn Fn(&mut V, &str, &mut EventCx)>;

/// O que aparece na barra de ferramentas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolbarItems {
    pub history: bool,
    pub headings: bool,
    pub marks: bool,
    pub lists: bool,
    pub blocks: bool,
    pub align: bool,
    pub colors: bool,
    pub link: bool,
    pub clear: bool,
}

impl Default for ToolbarItems {
    fn default() -> Self {
        Self { history: true, headings: true, marks: true, lists: true, blocks: true, align: true, colors: true, link: true, clear: true }
    }
}

impl ToolbarItems {
    /// Só o básico: negrito/itálico/sublinhado/riscado, listas e link.
    pub fn minimal() -> Self {
        Self { history: false, headings: false, marks: true, lists: true, blocks: false, align: false, colors: false, link: true, clear: false }
    }
}

/// Editor de texto rico. O `RichTextState` mora na view; `lens` diz onde.
///
/// ```ignore
/// RichEditor::new("nota", &self.nota, |v: &mut App| &mut v.nota)
///     .placeholder("Escreva… (markdown funciona: # título, - lista, **negrito**)")
///     .on_change(|v, cx| v.salvar())
///     .on_link(|v, url, cx| abrir(url))
///     .render(cx)
/// ```
pub struct RichEditor<'a, V, L> {
    id: ElementId,
    state: &'a RichTextState,
    lens: L,
    placeholder: Option<Cow<'static, str>>,
    toolbar: bool,
    items: ToolbarItems,
    bordered: bool,
    status: bool,
    min_lines: u32,
    max_lines: Option<u32>,
    colors: Option<FlowColors>,
    palette: Option<Vec<Color>>,
    change: Option<ChangeFn<V>>,
    key: Option<KeyFn<V>>,
    link: Option<LinkFn<V>>,
}

impl<'a, V: 'static, L> RichEditor<'a, V, L>
where
    L: Fn(&mut V) -> &mut RichTextState + Clone + 'static,
{
    pub fn new(id: impl Into<ElementId>, state: &'a RichTextState, lens: L) -> Self {
        Self {
            id: id.into(),
            state,
            lens,
            placeholder: None,
            toolbar: true,
            items: ToolbarItems::default(),
            bordered: true,
            status: false,
            min_lines: 6,
            max_lines: None,
            colors: None,
            palette: None,
            change: None,
            key: None,
            link: None,
        }
    }

    pub fn placeholder(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// Mostra a barra de ferramentas (padrão: sim).
    pub fn toolbar(mut self, on: bool) -> Self {
        self.toolbar = on;
        self
    }

    /// Quais grupos de botões aparecem.
    pub fn toolbar_items(mut self, items: ToolbarItems) -> Self {
        self.items = items;
        self
    }

    /// Borda em volta (padrão: sim).
    pub fn bordered(mut self, on: bool) -> Self {
        self.bordered = on;
        self
    }

    /// Rodapé com palavras e caracteres.
    pub fn status_bar(mut self, on: bool) -> Self {
        self.status = on;
        self
    }

    /// Altura mínima do texto em linhas (padrão 6). Com altura no elemento, rola dentro.
    pub fn min_lines(mut self, n: u32) -> Self {
        self.min_lines = n.max(1);
        self
    }

    /// Cresce até `n` linhas; depois rola.
    pub fn max_lines(mut self, n: u32) -> Self {
        self.max_lines = Some(n.max(1));
        self
    }

    /// Cores do texto (blocos, links, seleção...).
    pub fn colors(mut self, c: FlowColors) -> Self {
        self.colors = Some(c);
        self
    }

    /// Cores oferecidas na paleta de cor do texto / marca-texto.
    pub fn palette(mut self, colors: Vec<Color>) -> Self {
        self.palette = Some(colors);
        self
    }

    /// Depois de cada mudança do documento (texto, formatação, blocos).
    pub fn on_change(mut self, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        self.change = Some(Rc::new(f));
        self
    }

    /// Tecla antes do padrão; devolva `true` se tratou.
    pub fn on_key(mut self, f: impl Fn(&mut V, &KeyEvent, &mut EventCx) -> bool + 'static) -> Self {
        self.key = Some(Rc::new(f));
        self
    }

    /// Ctrl+clique (Cmd no macOS) num link, ou "Abrir" no cartão do link. A URL vem do
    /// documento (pode ter sido colada/importada): valide o esquema antes de abrir.
    pub fn on_link(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.link = Some(Rc::new(f));
        self
    }
}

/// Id do campo de URL da edição de link do editor `id`.
pub(crate) fn link_input_id(id: ElementId) -> ElementId {
    ElementId::from(("rich-link-url", id.0 as usize))
}

fn count_words(s: &str) -> usize {
    s.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-').filter(|w| !w.is_empty()).count()
}

impl<V: 'static, L> Component<V> for RichEditor<'_, V, L>
where
    L: Fn(&mut V) -> &mut RichTextState + Clone + 'static,
{
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let id = self.id;
        let st = self.state;
        let focused = cx.is_focused(id);
        let lens = self.lens.clone();
        let colors = self.colors.unwrap_or_else(|| FlowColors::from_theme(t));
        let palette = self.palette.clone().unwrap_or_else(|| {
            let b = t.base;
            vec![b.red, b.yellow, b.green, b.cyan, b.blue, b.magenta, t.muted_foreground]
        });

        // Ctrl+K abre o link; Esc fecha paleta/link; depois o gancho do app.
        let (kl, user_key) = (lens.clone(), self.key.clone());
        let key: KeyFn<V> = Rc::new(move |v: &mut V, ev: &KeyEvent, cx: &mut EventCx| {
            if let Some(f) = &user_key
                && f(v, ev, cx) {
                    return true;
                }
            let s = kl(v);
            if ev.command('k') {
                s.open_link_editor();
                cx.focus(link_input_id(id));
                return true;
            }
            if ev.key == Key::Escape && (s.palette.is_some() || s.link_editor_open()) {
                s.palette = None;
                s.close_link_editor();
                return true;
            }
            false
        });
        let link_cb = self.link.clone();
        let mut view = flow_view(id, st, lens.clone(), true)
            .flex_1()
            .min_h(0.0)
            .text_size(t.typography.sm)
            .text_color(t.foreground)
            .flow_colors(colors)
            .flow_padding(16.0, 12.0)
            .flow_line_height(1.5)
            .min_lines(self.min_lines)
            .track_bounds();
        if let Some(m) = self.max_lines {
            view = view.max_lines_visible(m.max(self.min_lines));
        }
        if let (Some(p), Kind::Flow(d)) = (self.placeholder.clone(), &mut view.kind) {
            d.placeholder = p;
        }
        let view = attach_flow(view, lens.clone(), true, FlowHooks { change: self.change.clone(), key: Some(key), link: link_cb.clone(), max_chars: None });

        let mut root = div().flex_col().min_h(0.0).overflow_hidden();
        if self.bordered {
            root = root.border(1.0, if focused { t.ring } else { t.border }).rounded(t.radius).bg(if t.dark { t.input.alpha(0.15) } else { t.background });
        }
        if self.toolbar {
            root = root.child(bar::toolbar(cx, st, id, lens.clone(), self.items, &palette, self.change.clone()));
        }
        root = root.child(view);
        if self.status {
            let words = count_words(st.text());
            let chars = st.char_count();
            root = root.child(div().h(1.0).bg(t.border).flex_shrink_0()).child(
                div()
                    .flex_row()
                    .justify_end()
                    .gap(12.0)
                    .px(12.0)
                    .py(4.0)
                    .text_size(t.typography.xs)
                    .text_color(t.muted_foreground)
                    .child(text(format!("{words} {}", if words == 1 { "palavra" } else { "palavras" })))
                    .child(text(format!("{chars} caracteres"))),
            );
        }
        if let Some(card) = link_editor(cx, st, id, lens.clone(), self.change.clone()) {
            root = root.child(card);
        } else if (focused || ["rich-link-open", "rich-link-edit", "rich-link-remove"].iter().any(|k| cx.is_focused(ElementId::from((*k, id.0 as usize)))))
            && let Some(card) = link_card(cx, st, id, lens, link_cb) {
                root = root.child(card);
            }
        root
    }
}

/// Cartão para digitar a URL (Ctrl+K / botão de link).
fn link_editor<V: 'static, L>(cx: &mut RenderCx<'_, V>, st: &RichTextState, id: ElementId, lens: L, change: Option<ChangeFn<V>>) -> Option<Element<V>>
where
    L: Fn(&mut V) -> &mut RichTextState + Clone + 'static,
{
    let range = st.link_range.clone()?;
    let t = cx.theme();
    let key = |s: &str| ElementId::from((s, id.0 as usize));
    let (l1, l2, l3, l4, l5) = (lens.clone(), lens.clone(), lens.clone(), lens.clone(), lens);
    let (c1, c2) = (change.clone(), change);
    let apply = move |v: &mut V, cx: &mut EventCx, l: &L, ch: &Option<ChangeFn<V>>| {
        let changed = l(v).apply_link_editor();
        cx.focus(id);
        cx.notify();
        if let (true, Some(f)) = (changed, ch) {
            f(v, cx);
        }
    };
    let input = Input::new(link_input_id(id), &st.link_input, move |v: &mut V| &mut l1(v).link_input)
        .placeholder("https://…")
        .width(260.0)
        .height(30.0)
        .on_submit(move |v, _, cx| apply(v, cx, &l2, &c1))
        .render(cx);
    let ok = crate::components::basic::Button::new(key("rich-link-ok"), "Aplicar")
        .size(ComponentSize::Compact)
        .on_click(move |v, _, cx| {
            let changed = l3(v).apply_link_editor();
            cx.focus(id);
            cx.notify();
            if let (true, Some(f)) = (changed, &c2) {
                f(v, cx);
            }
        })
        .render(cx);
    let close = crate::components::basic::Button::new(key("rich-link-close"), "")
        .icon(crate::icon::icon("x").size(14.0))
        .size(ComponentSize::Compact)
        .variant(Variant::Ghost)
        .on_click(move |v, _, cx| {
            l4(v).close_link_editor();
            cx.focus(id);
            cx.notify();
        })
        .render(cx);
    let card = div()
        .flex_row()
        .items_center()
        .gap(6.0)
        .p(6.0)
        .bg(t.popover)
        .border(1.0, t.border)
        .rounded(t.radius)
        .shadow(Color::BLACK.alpha(0.25), 12.0)
        .child(crate::icon::icon("link").size(14.0).text_color(t.muted_foreground))
        .child(input)
        .child(ok)
        .child(close);
    let l5 = l5;
    let card = card.on_key_down(move |v, ev, cx| {
        if ev.key == Key::Escape {
            l5(v).close_link_editor();
            cx.focus(id);
            cx.stop_propagation();
            cx.notify();
        }
    });
    Some(overlay(Anchor::text(id, range.start), card).gap(4.0).into())
}

/// Cartão do link sob o cursor: URL, abrir, editar e tirar.
fn link_card<V: 'static, L>(cx: &mut RenderCx<'_, V>, st: &RichTextState, id: ElementId, lens: L, on_link: Option<LinkFn<V>>) -> Option<Element<V>>
where
    L: Fn(&mut V) -> &mut RichTextState + Clone + 'static,
{
    if st.has_selection() {
        return None;
    }
    let (range, url) = st.link_at(st.caret())?;
    if st.caret() == range.start {
        return None;
    }
    let t = cx.theme();
    let key = |s: &str| ElementId::from((s, id.0 as usize));
    let (l1, l2) = (lens.clone(), lens);
    let shown: String = if url.chars().count() > 48 { format!("{}…", url.chars().take(47).collect::<String>()) } else { url.to_string() };
    let u = url.clone();
    let mut row = div()
        .flex_row()
        .items_center()
        .gap(4.0)
        .px(8.0)
        .py(4.0)
        .bg(t.popover)
        .border(1.0, t.border)
        .rounded(t.radius)
        .shadow(Color::BLACK.alpha(0.2), 10.0)
        .text_size(t.typography.xs)
        .child(crate::icon::icon("link").size(12.0).text_color(t.muted_foreground))
        .child(div().text_color(t.link).whitespace_nowrap().pr(4.0).child(text(shown)));
    if let Some(f) = on_link {
        row = row.child(
            crate::components::basic::Button::new(key("rich-link-open"), "")
                .icon(crate::icon::icon("external-link").size(13.0))
                .size(ComponentSize::Xs)
                .variant(Variant::Ghost)
                .on_click(move |v, _, cx| f(v, &u, cx))
                .render(cx),
        );
    }
    row = row
        .child(
            crate::components::basic::Button::new(key("rich-link-edit"), "Editar")
                .size(ComponentSize::Xs)
                .variant(Variant::Ghost)
                .on_click(move |v, _, cx| {
                    l1(v).open_link_editor();
                    cx.focus(link_input_id(id));
                    cx.notify();
                })
                .render(cx),
        )
        .child(
            crate::components::basic::Button::new(key("rich-link-remove"), "")
                .icon(crate::icon::icon("unlink").size(13.0))
                .size(ComponentSize::Xs)
                .variant(Variant::Ghost)
                .on_click(move |v, _, cx| {
                    let s = l2(v);
                    if let Some((r, _)) = s.link_at(s.caret()) {
                        s.set_link(r, None);
                    }
                    cx.focus(id);
                    cx.notify();
                })
                .render(cx),
        );
    Some(overlay(Anchor::text(id, range.start), row).gap(4.0).into())
}

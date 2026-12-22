//! `LogView`: `VirtualList::uniform` em monoespaçada sobre um `LogState`.
//! Segue o fim enquanto a rolagem está no máximo (senão mostra "↓ ir ao fim"); clique
//! seleciona linha (Shift estende), Cmd/Ctrl+C copia, Cmd/Ctrl+A seleciona tudo,
//! Cmd/Ctrl+F abre a busca (Enter/F3 próxima, Shift volta, Escape fecha).
use crate::labels::labels;
use super::log_state::{follows_end, LogLevel, LogState};
use crate::components::basic::{Button, Component};
use crate::components::form::Input;
use crate::components::list::VirtualList;
use crate::components::shared::{ComponentSize, Variant};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, text, Element, ElementId, CODE_FONT};
use crate::input::Key;
use crate::style::Styled;
use crate::theme::Theme;
use crate::color::Color;
use std::borrow::Cow;
use std::rc::Rc;

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut LogState>;

/// `LogView::new("log", &self.log, |v: &mut App| &mut v.log).render(cx)`.
pub struct LogView<'a, V> {
    id: ElementId,
    state: &'a LogState,
    lens: Lens<V>,
    line_height: f32,
    font_size: f32,
    show_level: bool,
    empty: Cow<'static, str>,
}

fn level_color(t: &Theme, l: LogLevel) -> Color {
    match l {
        LogLevel::Trace => t.muted_foreground.alpha(0.7),
        LogLevel::Debug => t.muted_foreground,
        LogLevel::Info => t.foreground,
        LogLevel::Warn => t.warning,
        LogLevel::Error => t.destructive,
    }
}

/// Rola para deixar a linha `line` no meio da área visível.
fn reveal(cx: &mut EventCx, list: ElementId, line: usize, h: f32, view: f32) {
    cx.scroll_to(list, (line as f32 * h - (view - h) / 2.0).max(0.0));
}

impl<'a, V: 'static> LogView<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a LogState, lens: impl Fn(&mut V) -> &mut LogState + 'static) -> Self {
        Self { id: id.into(), state, lens: Rc::new(lens), line_height: 20.0, font_size: 12.5, show_level: true, empty: labels().no_logs.into() }
    }

    /// Altura de cada linha (padrão 20).
    pub fn line_height(mut self, h: f32) -> Self {
        self.line_height = h.max(1.0);
        self
    }

    pub fn font_size(mut self, s: f32) -> Self {
        self.font_size = s;
        self
    }

    /// Mostra a coluna `INF`/`WRN`/`ERR` (padrão sim).
    pub fn show_level(mut self, on: bool) -> Self {
        self.show_level = on;
        self
    }

    /// Texto com o log vazio.
    pub fn empty(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.empty = t.into();
        self
    }

    /// Id da lista rolável (para `cx.scroll_to`).
    pub fn list_id(id: impl Into<ElementId>) -> ElementId {
        ElementId::from(("log-list", id.into().0 as usize))
    }

    fn find_bar(&self, cx: &mut RenderCx<'_, V>, list: ElementId, view: f32) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let n = st.find_matches().len();
        let id = self.id;
        let key = |s: &str| ElementId::from((s, id.0 as usize));
        let found = match (n, st.find.current()) {
            _ if st.find.query.is_empty() => String::new(),
            (0, _) => labels().no_results.into(),
            (n, Some(c)) => format!("{} de {n}", c + 1),
            (n, None) => (labels().found)(n),
        };
        let h = self.line_height;
        let step = {
            let lens = self.lens.clone();
            Rc::new(move |v: &mut V, d: isize, cx: &mut EventCx| {
                if let Some(line) = lens(v).find_step(d) {
                    reveal(cx, list, line, h, view);
                }
                cx.notify();
            })
        };
        let (l1, l2, l3, l4) = (self.lens.clone(), self.lens.clone(), self.lens.clone(), self.lens.clone());
        let (s1, s2, s3) = (step.clone(), step.clone(), step.clone());
        let query = Input::new(key("log-find"), &st.find.query, move |v: &mut V| &mut l1(v).find.query)
            .placeholder(labels().find_in_log)
            .width(220.0)
            .height(28.0)
            .on_change(move |v, _, _| l2(v).find_changed())
            .on_submit(move |v, _, cx| s1(v, 1, cx))
            .render(cx);
        let case = Button::new(key("log-find-case"), "Aa")
            .size(ComponentSize::Compact)
            .variant(if st.find.case_sensitive { Variant::Secondary } else { Variant::Ghost })
            .on_click(move |v, _, cx| {
                let s = l3(v);
                s.find.case_sensitive ^= true;
                s.find_changed();
                cx.notify();
            });
        let icon_btn = |k: &str, name: &'static str| Button::new(key(k), "").icon(crate::icon::icon(name).size(14.0)).size(ComponentSize::Compact).variant(Variant::Ghost);
        let prev = icon_btn("log-find-prev", "chevron-up").on_click(move |v, _, cx| s2(v, -1, cx));
        let next = icon_btn("log-find-next", "chevron-down").on_click(move |v, _, cx| s3(v, 1, cx));
        let close = icon_btn("log-find-close", "x").on_click(move |v, _, cx| {
            l4(v).close_find();
            cx.focus(id);
            cx.notify();
        });
        let lens = self.lens.clone();
        div()
            .flex_row()
            .items_center()
            .gap(4.0)
            .px(8.0)
            .py(6.0)
            .flex_shrink_0()
            .bg(t.muted.alpha(0.4))
            .child(query)
            .child(case.render(cx))
            .child(div().min_w(96.0).px(4.0).text_size(t.typography.xs).text_color(t.muted_foreground).whitespace_nowrap().child(text(found)))
            .child(prev.render(cx))
            .child(next.render(cx))
            .child(div().flex_1())
            .child(close.render(cx))
            .on_key_down(move |v: &mut V, ev, cx| {
                if ev.key == Key::Escape {
                    lens(v).close_find();
                    cx.focus(id);
                } else if ev.key == Key::F(3) {
                    step(v, if ev.mods.shift { -1 } else { 1 }, cx);
                } else {
                    return;
                }
                cx.stop_propagation();
                cx.notify();
            })
    }
}

impl<V: 'static> Component<V> for LogView<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let (id, h) = (self.id, self.line_height);
        let list = Self::list_id(id);
        let (offset, max) = (cx.scroll_offset(list), cx.scroll_max(list));
        let view = cx.scroll_view(list).unwrap_or(cx.viewport().height);
        let following = follows_end(offset, max);
        if following {
            // Estava no fim no último layout: continua no fim depois de crescer.
            cx.scroll_to(list, f32::MAX);
        }

        let body: Element<V> = if st.is_empty() {
            div().flex_1().items_center().justify_center().text_size(t.typography.sm).text_color(t.muted_foreground).child(text(self.empty.clone()))
        } else {
            let matches = st.find_matches();
            let current = st.find.current();
            let (sel_bg, hit_bg, cur_bg) = (t.primary.alpha(0.18), t.warning.alpha(0.3), t.warning.alpha(0.6));
            let show_level = self.show_level;
            let lens = self.lens.clone();
            VirtualList::uniform(list, st.len(), h)
                .render(cx, |i, _| {
                    let (level, line) = st.line(i).unwrap_or_default();
                    let color = level_color(t, level);
                    let mut row = div().flex_row().items_center().h(h).px(8.0).gap(8.0).whitespace_nowrap().text_color(color);
                    if st.is_selected(i) {
                        row = row.bg(sel_bg);
                    }
                    if show_level {
                        row = row.child(div().flex_shrink_0().text_color(color.alpha(0.8)).child(text(level.tag())));
                    }
                    // Trechos achados pela busca, destacados.
                    let first = matches.partition_point(|m| m.0 < i);
                    let mut spans = div().flex_row();
                    let mut at = 0;
                    for (k, (_, r)) in matches[first..].iter().enumerate().take_while(|(_, m)| m.0 == i) {
                        if r.start > at {
                            spans = spans.child(text(line[at..r.start].to_owned()));
                        }
                        let bg = if current == Some(first + k) { cur_bg } else { hit_bg };
                        spans = spans.child(div().bg(bg).rounded(2.0).child(text(line[r.clone()].to_owned())));
                        at = r.end;
                    }
                    if at < line.len() || line.is_empty() {
                        spans = spans.child(text(line[at..].to_owned()));
                    }
                    let lens = lens.clone();
                    row.child(spans).on_click(move |v: &mut V, ev, cx| {
                        lens(v).select_line(i, ev.mods.shift);
                        cx.focus(id);
                        cx.notify();
                    })
                })
                .flex_1()
        };

        let mut area = div().relative().flex_1().min_h(0.0).flex_col().child(body);
        if !following && !st.is_empty() {
            let jump = Button::new(ElementId::from(("log-end", id.0 as usize)), "↓ ir ao fim")
                .size(ComponentSize::Compact)
                .variant(Variant::Secondary)
                .on_click(move |_: &mut V, _, cx| {
                    cx.scroll_to(list, f32::MAX);
                    cx.notify();
                });
            area = area.child(div().absolute().right(12.0).bottom(12.0).child(jump.render(cx)));
        }

        let mut root = div()
            .track_focus(id)
            .flex_col()
            .size_full()
            .min_h(0.0)
            .font_family(CODE_FONT)
            .text_size(self.font_size)
            .bg(t.background);
        if st.find.is_open() {
            let bar = self.find_bar(cx, list, view);
            root = root.child(bar);
        }
        let lens = self.lens;
        let find_input = ElementId::from(("log-find", id.0 as usize));
        root.child(area).on_key_down(move |v: &mut V, ev, cx| {
            let s = lens(v);
            if ev.command('f') {
                s.open_find();
                cx.focus(find_input);
            } else if ev.command('c') {
                let sel = s.selected_text();
                if sel.is_empty() {
                    return;
                }
                let sel = sel.to_owned();
                cx.clipboard_set_text(&sel);
            } else if ev.command('a') {
                s.select_all();
            } else if ev.key == Key::Escape && s.selection().is_some() {
                s.clear_selection();
            } else {
                return;
            }
            cx.stop_propagation();
            cx.notify();
        })
    }
}

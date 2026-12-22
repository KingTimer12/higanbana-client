//! `DiffView`: diff virtualizado num `scroll_xy` (dois eixos, F0.1) em monoespaçada.
//! Só as linhas da faixa visível são construídas; a largura vem da linha mais longa.
//! Unificado (`-`/`+`, dois números de linha) ou lado a lado; linhas mudadas com fundo e
//! as palavras que mudaram mais fortes; realce de sintaxe por linha com um `Highlighter`
//! (comentários de bloco que atravessam linhas não são vistos). Trechos iguais longos
//! viram "⋯ N linhas iguais" e expandem no clique.
use crate::labels::labels;
use super::diff_state::{segments, DiffMode, DiffRow, DiffState, RowKind};
use crate::code::{Highlighter, PlainText, SyntaxTheme, Token};
use crate::color::Color;
use crate::components::basic::{Button, Component};
use crate::components::list::Axis1D;
use crate::components::shared::{ComponentSize, Variant};
use crate::cx::RenderCx;
use crate::element::{div, scroll_xy, text, Element, ElementId, CODE_FONT};
use crate::style::Styled;
use crate::theme::Theme;
use std::borrow::Cow;
use std::ops::Range;
use std::rc::Rc;

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut DiffState>;

/// `DiffView::new("diff", &self.diff, |v: &mut App| &mut v.diff).render(cx)`.
pub struct DiffView<'a, V> {
    id: ElementId,
    state: &'a DiffState,
    lens: Lens<V>,
    highlighter: Rc<dyn Highlighter>,
    syntax: Option<Rc<SyntaxTheme>>,
    line_height: f32,
    font_size: f32,
    toolbar: bool,
    expandable: bool,
    show_identical: bool,
    empty: Cow<'static, str>,
    identical: Cow<'static, str>,
}

/// Cores de um lado mudado: fundo da linha, fundo das palavras e sinal.
struct Tint {
    line: Color,
    word: Color,
    sign: Color,
}

fn tints(t: &Theme) -> (Tint, Tint) {
    let del = Tint { line: t.destructive.alpha(0.12), word: t.destructive.alpha(0.35), sign: t.destructive };
    let ins = Tint { line: t.success.alpha(0.12), word: t.success.alpha(0.35), sign: t.success };
    (del, ins)
}

impl<'a, V: 'static> DiffView<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a DiffState, lens: impl Fn(&mut V) -> &mut DiffState + 'static) -> Self {
        Self {
            id: id.into(),
            state,
            lens: Rc::new(lens),
            highlighter: Rc::new(PlainText),
            syntax: None,
            line_height: 20.0,
            font_size: 12.5,
            toolbar: true,
            expandable: true,
            show_identical: false,
            empty: labels().diff_empty.into(),
            identical: labels().diff_identical.into(),
        }
    }

    /// Realce de sintaxe (padrão: texto puro).
    pub fn language(mut self, h: impl Highlighter + 'static) -> Self {
        self.highlighter = Rc::new(h);
        self
    }

    /// Cores das fichas (padrão: `SyntaxTheme::from_theme`).
    pub fn syntax(mut self, s: impl Into<Rc<SyntaxTheme>>) -> Self {
        self.syntax = Some(s.into());
        self
    }

    pub fn line_height(mut self, h: f32) -> Self {
        self.line_height = h.max(1.0);
        self
    }

    pub fn font_size(mut self, s: f32) -> Self {
        self.font_size = s;
        self
    }

    /// Barra com `+N −M`, modo e expandir/recolher (padrão sim). Sem ela, o app controla pelo
    /// estado: `set_mode`, `set_context`, `expand_all`, `collapse_all`.
    pub fn toolbar(mut self, on: bool) -> Self {
        self.toolbar = on;
        self
    }

    /// Clique no trecho recolhido mostra as linhas (padrão sim). Desligado, o trecho só diz
    /// quantas são e a barra perde expandir/recolher.
    pub fn expandable(mut self, on: bool) -> Self {
        self.expandable = on;
        self
    }

    /// Textos iguais mostram as linhas em vez do aviso (padrão não). Com os dois lados iguais
    /// o componente vira um leitor do texto, no mesmo visual.
    pub fn show_identical(mut self, on: bool) -> Self {
        self.show_identical = on;
        self
    }

    /// Texto com os dois lados vazios.
    pub fn empty(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.empty = t.into();
        self
    }

    /// Texto quando não há diferenças.
    pub fn identical(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.identical = t.into();
        self
    }

    /// Id do contêiner rolável (para `cx.scroll_to`).
    pub fn scroll_id(id: impl Into<ElementId>) -> ElementId {
        ElementId::from(("diff-scroll", id.into().0 as usize))
    }

    fn bar(&self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let id = self.id;
        let key = |s: &str| ElementId::from((s, id.0 as usize));
        let (added, removed) = st.stats();
        let mode_btn = |k: &str, label: &'static str, m: DiffMode, lens: Lens<V>| {
            Button::new(key(k), label)
                .size(ComponentSize::Compact)
                .variant(if st.current_mode() == m { Variant::Secondary } else { Variant::Ghost })
                .on_click(move |v: &mut V, _, cx| {
                    lens(v).set_mode(m);
                    cx.notify();
                })
        };
        let unified = mode_btn("diff-unified", labels().diff_unified, DiffMode::Unified, self.lens.clone()).render(cx);
        let split = mode_btn("diff-split", labels().diff_split, DiffMode::Split, self.lens.clone()).render(cx);
        let (le, lc) = (self.lens.clone(), self.lens.clone());
        let expand = Button::new(key("diff-expand"), labels().diff_expand).size(ComponentSize::Compact).variant(Variant::Ghost).on_click(move |v: &mut V, _, cx| {
            le(v).expand_all();
            cx.notify();
        });
        let collapse = Button::new(key("diff-collapse"), labels().diff_collapse).size(ComponentSize::Compact).variant(Variant::Ghost).on_click(move |v: &mut V, _, cx| {
            lc(v).collapse_all();
            cx.notify();
        });
        div()
            .flex_row()
            .items_center()
            .gap(4.0)
            .px(8.0)
            .py(6.0)
            .flex_shrink_0()
            .bg(t.muted.alpha(0.4))
            .text_size(t.typography.xs)
            .child(div().text_color(t.success).child(text(format!("+{added}"))))
            .child(div().px(4.0).text_color(t.destructive).child(text(format!("−{removed}"))))
            .child(div().flex_1())
            .when(self.expandable, |e| e.child(expand.render(cx)).child(collapse.render(cx)))
            .child(unified)
            .child(split)
    }
}

/// Uma linha de código com fichas e palavras mudadas.
fn code<V: 'static>(line: &str, hl: &dyn Highlighter, syn: &SyntaxTheme, changes: &[Range<usize>], word_bg: Option<Color>) -> Element<V> {
    let mut toks: Vec<Token> = Vec::new();
    hl.highlight(line, &mut toks);
    toks.sort_by_key(|t| t.start);
    let changes = if word_bg.is_some() { changes } else { &[] };
    let mut row = div().flex_row().whitespace_nowrap();
    for (r, kind, changed) in segments(line.len(), &toks, changes) {
        let mut span = div().child(text(line[r].to_owned()));
        if let Some(s) = kind.and_then(|k| syn.style(k)) {
            span = span.text_color(s.color);
            if s.italic {
                span = span.italic();
            }
            if s.bold {
                span = span.font_weight(700);
            }
        }
        if changed && let Some(bg) = word_bg {
            span = span.bg(bg).rounded(2.0);
        }
        row = row.child(span);
    }
    row
}

impl<V: 'static> Component<V> for DiffView<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let mut root = div().flex_col().size_full().min_h(0.0).font_family(CODE_FONT).text_size(self.font_size).bg(t.background);
        let message = |m: &Cow<'static, str>| div().flex_1().items_center().justify_center().text_size(t.typography.sm).text_color(t.muted_foreground).child(text(m.clone()));
        if st.is_empty() {
            return root.child(message(&self.empty));
        }
        if self.toolbar {
            let bar = self.bar(cx);
            root = root.child(bar);
        }
        if st.is_identical() && !self.show_identical {
            return root.child(message(&self.identical));
        }

        let (id, h) = (self.id, self.line_height);
        let sid = Self::scroll_id(id);
        let off = cx.scroll_offset_xy(sid);
        let view = cx.scroll_view_size(sid).unwrap_or(cx.viewport());
        let rows = st.rows();
        let range = Axis1D::uniform(rows.len(), h, 0.0).visible_range(off.y, view.height, 1.0);

        // Monoespaçada: largura por caractere estimada pelo tamanho da fonte.
        let ch = self.font_size * 0.62;
        let digits = st.old_len().max(st.new_len()).max(1).to_string().len() as f32;
        let num_w = digits * ch + 16.0;
        let sign_w = 16.0;
        let code_w = st.max_columns() as f32 * ch + 24.0;
        let split = st.current_mode() == DiffMode::Split;
        let total_w = if split { 2.0 * (num_w + sign_w + code_w) + 1.0 } else { 2.0 * num_w + sign_w + code_w };
        let row_w = total_w.max(view.width);
        let half_w = (row_w - 1.0) / 2.0;

        let syn = self.syntax.clone().unwrap_or_else(|| Rc::new(SyntaxTheme::from_theme(t)));
        let hl = self.highlighter.as_ref();
        let (del, ins) = tints(t);
        let muted = t.muted_foreground;
        let num = |n: Option<usize>| div().flex_shrink_0().w(num_w).pr(8.0).justify_end().text_color(muted.alpha(0.8)).child(text(n.map_or(String::new(), |n| (n + 1).to_string())));
        let sign = |s: &'static str, c: Color| div().flex_shrink_0().w(sign_w).justify_center().text_color(c).child(text(s));

        let mut content = div().relative().flex_shrink_0().w(total_w).h(range.total);
        for (i, row) in rows.iter().enumerate().take(range.end).skip(range.start) {
            let DiffRow { kind, old, new } = *row;
            let top = i as f32 * h;
            let base = div().absolute().left(0.0).top(top).w(row_w).h(h).flex_row().items_center();
            let el = match kind {
                RowKind::Fold { block, hidden } => {
                    let lens = self.lens.clone();
                    let label = if self.expandable { labels().equal_lines } else { labels().equal_lines_fixed };
                    base.bg(t.muted.alpha(0.5)).px(num_w).text_color(muted).child(text(format!("⋯ {}", label(hidden)))).when(self.expandable, |e| {
                        e.cursor_pointer().on_click(move |v: &mut V, _, cx| {
                            lens(v).expand(block);
                            cx.notify();
                        })
                    })
                }
                RowKind::Equal if !split => base
                    .child(num(old))
                    .child(num(new))
                    .child(sign(" ", muted))
                    .child(code(st.old_line(old.unwrap_or(0)), hl, &syn, &[], None)),
                RowKind::Delete | RowKind::Insert => {
                    let is_del = kind == RowKind::Delete;
                    let tint = if is_del { &del } else { &ins };
                    let words = match (old, new) {
                        (Some(o), Some(n)) => {
                            let (a, b) = st.word_changes(o, n);
                            if is_del { a } else { b }
                        }
                        _ => Vec::new(),
                    };
                    let line = if is_del { st.old_line(old.unwrap_or(0)) } else { st.new_line(new.unwrap_or(0)) };
                    let (no, nn) = if is_del { (old, None) } else { (None, new) };
                    base.bg(tint.line)
                        .child(num(no))
                        .child(num(nn))
                        .child(sign(if is_del { "-" } else { "+" }, tint.sign))
                        .child(code(line, hl, &syn, &words, Some(tint.word)))
                }
                // Lado a lado: Equal e Change.
                _ => {
                    let changed = kind == RowKind::Change;
                    let (wa, wb) = match (changed, old, new) {
                        (true, Some(o), Some(n)) => st.word_changes(o, n),
                        _ => (Vec::new(), Vec::new()),
                    };
                    let side = |n: Option<usize>, line: &str, words: &[Range<usize>], tint: &Tint, s: &'static str| {
                        let mut cell = div().flex_row().items_center().flex_shrink_0().w(half_w).h_full().child(num(n));
                        match (changed, n) {
                            (true, Some(_)) => cell = cell.bg(tint.line).child(sign(s, tint.sign)).child(code(line, hl, &syn, words, Some(tint.word))),
                            (true, None) => cell = cell.bg(t.muted.alpha(0.3)),
                            _ => cell = cell.child(sign(" ", muted)).child(code(line, hl, &syn, &[], None)),
                        }
                        cell
                    };
                    let left = side(old, old.map_or("", |o| st.old_line(o)), &wa, &del, "-");
                    let right = side(new, new.map_or("", |n| st.new_line(n)), &wb, &ins, "+");
                    base.child(left).child(div().flex_shrink_0().w(1.0).h_full().bg(t.border)).child(right)
                }
            };
            content = content.child(el);
        }
        let body = scroll_xy(sid).rerender_on_scroll().flex_1().min_h(0.0).w_full().child(content);
        root.child(body)
    }
}

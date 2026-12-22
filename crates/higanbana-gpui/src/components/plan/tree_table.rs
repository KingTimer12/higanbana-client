//! `TreeTable` (plano em árvore com colunas, virtualizado) e `FlameGraph` (`div`s posicionadas).
//!
//! A coluna da árvore tem a largura do rótulo mais largo medida com `cx.measure_text`
//! (amostra de até `MEASURE_SAMPLE` nós). Custo e tempo são barras que crescem da esquerda
//! na célula, na escala do maior total; a métrica ativa usa `primary`, a outra `muted`.
//! Com plano anterior, a coluna Δ mostra a variação colorida (`success` melhor,
//! `destructive` pior) da métrica ativa, ou uma coluna por medida com `.all_deltas(true)`; um passo trocado diz o que era, e os que sumiram ficam no lugar de onde
//! saíram, apagados e sem contar na escala das barras.
use crate::labels::labels;
use super::plan::{bar_fraction, flame_layout, heat_color, BadgeTone, Change, Delta, Metric, PlanBadge, PlanNode, Trend};
use super::plan_state::PlanState;
use crate::color::Color;
use crate::components::basic::{Button, Component};
use crate::components::data::{Mode, NodeId, RowKind};
use crate::components::overlay::common::sub_i;
use crate::components::shared::{ComponentSize, Variant};
use crate::cx::RenderCx;
use crate::element::{div, overlay, scroll_xy, text, Anchor, Element, ElementId};
use crate::geometry::{point, Size};
use crate::icon::icon;
use crate::style::{pct, Styled};
use crate::theme::Theme;
use std::borrow::Cow;
use std::rc::Rc;

/// Altura de uma linha do plano.
pub const PLAN_ROW_H: f32 = 26.0;
/// Altura de um nível do flame graph.
pub const FLAME_ROW_H: f32 = 22.0;
/// Altura de cada `PlanNode::detail_lines`.
pub const DETAIL_LINE_H: f32 = 17.0;
/// Valor que o banco não informou.
const ABSENT: &str = "—";
const INDENT: f32 = 16.0;
const BADGE_PAD: f32 = 6.0;
const MEASURE_SAMPLE: usize = 2000;
const BAR_W: f32 = 150.0;
const ROWS_W: f32 = 80.0;
const DELTA_W: f32 = 84.0;

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut PlanState>;

/// `TreeTable::new("plano", &self.plan, |v: &mut App| &mut v.plan).render(cx)`.
pub struct TreeTable<'a, V> {
    id: ElementId,
    state: &'a PlanState,
    lens: Lens<V>,
    toolbar: bool,
    heatmap: bool,
    all_deltas: bool,
    empty: Cow<'static, str>,
}

fn fmt_num(v: f64) -> String {
    if v >= 10_000.0 { format!("{:.0}k", v / 1000.0) } else if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.2}") }
}

fn fmt_ms(v: f64) -> String {
    if v >= 1000.0 { format!("{:.2} s", v / 1000.0) } else { format!("{v:.2} ms") }
}

fn fmt_metric(v: f64, m: Metric) -> String {
    match m {
        Metric::Cost => fmt_num(v),
        Metric::Time => fmt_ms(v),
    }
}

/// Cor de um selo.
fn tone_color(t: &Theme, tone: BadgeTone) -> Color {
    match tone {
        BadgeTone::Info => t.info,
        BadgeTone::Warning => t.warning,
        BadgeTone::Error => t.destructive,
    }
}

/// Cor de destaque de um nó pelos selos (`Info` não destaca).
fn node_tone(t: &Theme, n: &PlanNode) -> Option<Color> {
    n.tone().filter(|b| *b != BadgeTone::Info).map(|b| tone_color(t, b))
}

fn badge_el<V>(t: &Theme, b: &PlanBadge) -> Element<V> {
    let c = tone_color(t, b.tone);
    div()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .gap(6.0)
        .whitespace_nowrap()
        .text_size(t.typography.xs)
        .font_weight(400)
        .child(div().px(BADGE_PAD).rounded(8.0).bg(c.alpha(0.15)).text_color(c).child(text(b.label.clone())))
        .when(!b.hint.is_empty(), |e| e.child(text(b.hint.clone()).text_color(t.muted_foreground)))
}

/// Cor do delta.
pub(crate) fn trend_color(t: &Theme, tr: Trend) -> Color {
    match tr {
        Trend::Better => t.success,
        Trend::Worse => t.destructive,
        Trend::Same => t.muted_foreground,
    }
}

impl<'a, V: 'static> TreeTable<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a PlanState, lens: impl Fn(&mut V) -> &mut PlanState + 'static) -> Self {
        Self { id: id.into(), state, lens: Rc::new(lens), toolbar: true, heatmap: false, all_deltas: false, empty: labels().plan_empty.into() }
    }

    /// Barras da métrica ativa coloridas pela intensidade relativa (`heat_color`: barato em
    /// `success`, médio em `warning`, o mais caro em `destructive`). Padrão: desligado (`primary`).
    pub fn heatmap(mut self, on: bool) -> Self {
        self.heatmap = on;
        self
    }

    /// Com plano anterior, uma coluna Δ para cada medida que o plano informa (custo, tempo e
    /// linhas), em vez de só a da métrica ativa. A de linhas não tem cor: mais linhas não é
    /// melhor nem pior. Padrão: desligado.
    pub fn all_deltas(mut self, on: bool) -> Self {
        self.all_deltas = on;
        self
    }

    /// Barra com o total, Custo/Tempo e abrir/fechar tudo (padrão sim).
    pub fn toolbar(mut self, on: bool) -> Self {
        self.toolbar = on;
        self
    }

    /// Texto sem plano.
    pub fn empty(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.empty = t.into();
        self
    }

    /// Id do contêiner rolável (para `cx.scroll_to`).
    pub fn scroll_id(id: impl Into<ElementId>) -> ElementId {
        ElementId::from(("plan-scroll", id.into().0 as usize))
    }

    fn bar(&self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let id = self.id;
        let key = |s: &str| ElementId::from((s, id.0 as usize));
        let metric_btn = |k: &str, label: &'static str, m: Metric, lens: Lens<V>| {
            Button::new(key(k), label)
                .size(ComponentSize::Compact)
                .variant(if st.metric() == m { Variant::Secondary } else { Variant::Ghost })
                .on_click(move |v: &mut V, _, cx| {
                    lens(v).set_metric(m);
                    cx.notify();
                })
        };
        let cost = metric_btn("plan-cost", labels().cost, Metric::Cost, self.lens.clone()).render(cx);
        let time = metric_btn("plan-time", labels().time, Metric::Time, self.lens.clone()).render(cx);
        let (le, lc) = (self.lens.clone(), self.lens.clone());
        let expand = Button::new(key("plan-expand"), labels().expand_nodes).size(ComponentSize::Compact).variant(Variant::Ghost).on_click(move |v: &mut V, _, cx| {
            le(v).expand_all();
            cx.notify();
        });
        let collapse = Button::new(key("plan-collapse"), labels().collapse_nodes).size(ComponentSize::Compact).variant(Variant::Ghost).on_click(move |v: &mut V, _, cx| {
            lc(v).collapse_all();
            cx.notify();
        });
        let p = st.plan();
        let m = st.metric();
        let summary = p.total(m).map_or(String::new(), |v| match m {
            Metric::Cost => (labels().total_cost)(&fmt_num(v)),
            Metric::Time => (labels().total_time)(&fmt_ms(v)),
        });
        // Escolher a métrica só faz sentido com as duas.
        let both = p.has(Metric::Cost) && p.has(Metric::Time);
        div()
            .flex_row()
            .items_center()
            .gap(4.0)
            .px(8.0)
            .py(6.0)
            .flex_shrink_0()
            .bg(t.muted.alpha(0.4))
            .text_size(t.typography.xs)
            .child(div().text_color(t.muted_foreground).child(text(summary)))
            .child(div().flex_1())
            .child(expand.render(cx))
            .child(collapse.render(cx))
            .when(both, |e| e.child(cost).child(time))
    }
}

/// "era Seq Scan em pedidos", se o passo tomou o lugar de outro.
fn was(st: &PlanState, id: NodeId) -> Option<String> {
    let b = st.before(id).filter(|_| st.change(id) == Some(Change::Replaced))?;
    let name = if b.detail.is_empty() { b.label.clone() } else { format!("{} {}", b.label, b.detail) };
    Some((labels().plan_was)(&name))
}

/// Medida de uma coluna Δ.
#[derive(Clone, Copy, PartialEq)]
enum Measure {
    /// A métrica ativa (a coluna única).
    Active,
    Of(Metric),
    Rows,
}

impl Measure {
    fn title(self) -> Cow<'static, str> {
        let l = labels();
        match self {
            Measure::Active => "Δ".into(),
            Measure::Of(Metric::Cost) => format!("Δ {}", l.cost).into(),
            Measure::Of(Metric::Time) => format!("Δ {}", l.time).into(),
            Measure::Rows => format!("Δ {}", l.rows).into(),
        }
    }

    /// Texto e cor da variação de um passo que existe nos dois planos.
    fn show(self, t: &Theme, d: Delta) -> (String, Color) {
        // Com várias colunas, "novo" é do passo, não do valor que saiu do zero.
        let grew = |v: String| if d.ratio().is_none() && d.after > 0.0 { format!("+{v}") } else { d.label() };
        match self {
            Measure::Active => (d.label(), trend_color(t, d.trend())),
            Measure::Of(m) => (grew(fmt_metric(d.after, m)), trend_color(t, d.trend())),
            Measure::Rows => (grew(format!("{:.0}", d.after)), t.muted_foreground),
        }
    }
}

/// Célula com barra que cresce da esquerda e o valor por cima; sem valor, só "—".
fn bar_cell<V: 'static>(t: &Theme, value: Option<f64>, max: f64, m: Metric, fill: impl Fn(f32) -> Color) -> Element<V> {
    let cell = div().relative().flex_shrink_0().w(BAR_W).h(PLAN_ROW_H - 8.0).mx(4.0).rounded(3.0).overflow_hidden();
    let label = |s: String, fg: Color| div().absolute().left(6.0).top(0.0).h_full().items_center().text_color(fg).whitespace_nowrap().child(text(s));
    match value {
        None => cell.child(label(ABSENT.to_owned(), t.muted_foreground)),
        Some(v) => {
            let frac = bar_fraction(v, max);
            cell.child(div().absolute().left(0.0).top(0.0).h_full().w(BAR_W * frac).bg(fill(frac))).child(label(fmt_metric(v, m), t.foreground))
        }
    }
}

impl<V: 'static> Component<V> for TreeTable<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let size = t.typography.sm;
        let mut root = div().flex_col().size_full().min_h(0.0).text_size(size).bg(t.background);
        if st.is_empty() {
            return root.child(div().flex_1().items_center().justify_center().text_color(t.muted_foreground).child(text(self.empty.clone())));
        }
        if self.toolbar {
            let bar = self.bar(cx);
            root = root.child(bar);
        }
        let p = st.plan();
        let m = st.metric();
        let with_delta = st.has_baseline();

        // Coluna da árvore: recuo + chevron + rótulo mais largo + detalhe + selos. As linhas de
        // detalhe passam por baixo das outras colunas: só alargam o conteúdo rolável.
        let xs = t.typography.xs;
        let gone = st.removed();
        let (tree_w, lines_w) = st.widths(size, || {
            let (mut w, mut lines): (f32, f32) = (200.0, 0.0);
            let xw = |s: &str| if s.is_empty() { 0.0 } else { cx.measure_text(s, xs, None).width };
            for (id, depth) in p.ids().map(|id| (id, p.depth(id))).chain(gone.iter().copied()).take(MEASURE_SAMPLE) {
                let Some(n) = st.node(id) else { continue };
                let lw = cx.measure_text(&n.label, size, None).width;
                let dw = if n.detail.is_empty() { 0.0 } else { cx.measure_text(&n.detail, xs, None).width + 8.0 };
                let bw: f32 = n.badges.iter().map(|b| xw(&b.label) + 2.0 * BADGE_PAD + 8.0 + if b.hint.is_empty() { 0.0 } else { xw(&b.hint) + 6.0 }).sum();
                let ww = was(st, id).map_or(0.0, |s| xw(&s) + 8.0);
                let indent = depth as f32 * INDENT + 20.0;
                w = w.max(indent + lw + dw + ww + bw + 16.0);
                lines = n.detail_lines.iter().fold(lines, |a, l| a.max(indent + xw(l) + 24.0));
            }
            (w, lines)
        });
        // Coluna que nó nenhum preenche some inteira.
        let any = |f: fn(&PlanNode) -> bool| p.ids().chain(gone.iter().map(|g| g.0)).filter_map(|i| st.node(i)).any(f);
        let (has_cost, has_time, has_rows) = (any(|n| n.cost.is_some()), any(|n| n.time_ms.is_some()), any(|n| n.rows.is_some()));
        let opt = |on: bool, w: f32| if on { w } else { 0.0 };
        let mut measures = Vec::new();
        if with_delta && self.all_deltas {
            measures.extend([(has_cost, Measure::Of(Metric::Cost)), (has_time, Measure::Of(Metric::Time)), (has_rows, Measure::Rows)].into_iter().filter(|c| c.0).map(|c| c.1));
        }
        // Sem medida nenhuma (SQLite) ainda há o que dizer: "novo" e "sumiu".
        if with_delta && measures.is_empty() {
            measures.push(Measure::Active);
        }
        let cols_w = tree_w + opt(has_cost, BAR_W + 8.0) + opt(has_time, BAR_W + 8.0) + opt(has_rows, ROWS_W) + measures.len() as f32 * DELTA_W + 8.0;
        let total_w = cols_w.max(lines_w);

        let (cost_max, time_max) = (p.max_value(Metric::Cost), p.max_value(Metric::Time));
        let hot = p.hottest(m);
        let (on, off) = (t.primary.alpha(0.35), t.muted_foreground.alpha(0.18));
        let (fill_cost, fill_time) = if m == Metric::Cost { (on, off) } else { (off, on) };

        let head_cell = |w: f32, s: Cow<'static, str>| div().flex_shrink_0().w(w).px(4.0).child(text(s));
        let mut header = div()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .w(total_w)
            .h(PLAN_ROW_H)
            .text_size(t.typography.xs)
            .text_color(t.muted_foreground)
            .child(div().flex_shrink_0().w(tree_w).px(8.0).child(text(labels().operation)))
            .when(has_cost, |e| e.child(head_cell(BAR_W + 8.0, labels().cost.into())))
            .when(has_time, |e| e.child(head_cell(BAR_W + 8.0, labels().time.into())))
            .when(has_rows, |e| e.child(head_cell(ROWS_W, labels().rows.into())));
        for d in &measures {
            header = header.child(head_cell(DELTA_W, d.title()));
        }

        let sid = Self::scroll_id(self.id);
        let off_xy = cx.scroll_offset_xy(sid);
        let view = cx.scroll_view_size(sid).unwrap_or(cx.viewport());
        let rows = st.rows();
        let axis = st.axis(&rows);
        let range = axis.visible_range(off_xy.y, view.height, 1.0);
        let row_w = total_w.max(view.width);
        let hover_bg = t.list_hover;
        let id = self.id;
        let (sel, focused) = (st.selected(), cx.is_focused(id));
        let sel_bg = if focused { t.list_active } else { t.list_active.alpha(0.6) };
        let mut content = div().relative().flex_shrink_0().w(total_w).h(range.total);
        for (i, r) in rows.iter().enumerate().take(range.end).skip(range.start) {
            let RowKind::Node { expandable, expanded, .. } = r.kind else { continue };
            let node: NodeId = r.id;
            let Some(n) = st.node(node) else { continue };
            let change = st.change(node);
            let removed = change == Some(Change::Removed);
            let chev = if expandable {
                let lens = self.lens.clone();
                div().w(16.0).h(16.0).flex_shrink_0().items_center().justify_center().text_color(t.muted_foreground).cursor_pointer().child(icon(if expanded { "chevron-down" } else { "chevron-right" }).size(14.0)).on_click(move |v: &mut V, _, cx| {
                    lens(v).toggle(node);
                    cx.notify();
                })
            } else {
                div().w(16.0).flex_shrink_0()
            };
            let mut label = div().flex_row().items_center().gap(8.0).whitespace_nowrap().child(text(n.label.clone()));
            if Some(node) == hot {
                label = label.text_color(t.warning).font_weight(600);
            }
            let tone = node_tone(t, n).filter(|_| !removed);
            if let Some(c) = tone {
                label = label.text_color(c);
            }
            if removed {
                label = label.text_color(t.muted_foreground);
            }
            if !n.detail.is_empty() {
                label = label.child(div().text_size(t.typography.xs).text_color(t.muted_foreground).font_weight(400).child(text(n.detail.clone())));
            }
            if let Some(s) = was(st, node) {
                label = label.child(div().text_size(t.typography.xs).text_color(t.info).font_weight(400).child(text(s)));
            }
            for b in &n.badges {
                label = label.child(badge_el(t, b));
            }
            let tree = div().flex_row().items_center().flex_shrink_0().w(tree_w).pl(8.0 + r.depth as f32 * INDENT).gap(4.0).child(chev).child(label);
            let fill = |active: bool, base: Color| {
                let heat = self.heatmap && active;
                move |frac: f32| match tone {
                    _ if removed => off,
                    _ if heat => heat_color(t, frac),
                    Some(c) if active => c.alpha(0.35),
                    _ => base,
                }
            };
            let mut line = div()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .h(PLAN_ROW_H)
                .child(tree)
                .when(has_cost, |e| e.child(bar_cell(t, n.cost, cost_max, Metric::Cost, fill(m == Metric::Cost, fill_cost))))
                .when(has_time, |e| e.child(bar_cell(t, n.time_ms, time_max, Metric::Time, fill(m == Metric::Time, fill_time))))
                .when(has_rows, |e| {
                    let s = n.rows.map_or_else(|| ABSENT.to_owned(), |r| r.to_string());
                    e.child(div().flex_shrink_0().w(ROWS_W).px(4.0).justify_end().text_color(t.muted_foreground).child(text(s)))
                });
            for (k, &d) in measures.iter().enumerate() {
                let delta = match d {
                    Measure::Active => st.delta(node),
                    Measure::Of(m) => st.delta_in(node, m),
                    Measure::Rows => st.delta_rows(node),
                };
                // O que houve com o passo inteiro sai uma vez só, na primeira coluna.
                let mark = match delta {
                    _ if removed => (k == 0).then(|| (labels().plan_removed.to_owned(), t.muted_foreground)),
                    Some(None) => (k == 0).then(|| (labels().plan_new.to_owned(), t.info)),
                    Some(Some(v)) => Some(d.show(t, v)),
                    None => None,
                };
                let cell = div().flex_shrink_0().w(DELTA_W).px(4.0).justify_end().font_weight(600);
                line = line.child(match mark {
                    Some((s, c)) => cell.text_color(c).child(text(s)),
                    None => cell,
                });
            }
            let pick = self.lens.clone();
            let mut row = div()
                .absolute()
                .left(0.0)
                .top(axis.offset(i))
                .w(row_w)
                .h(axis.size(i))
                .flex_col()
                .child(line)
                .on_mouse_down(move |v: &mut V, _, cx| {
                    let s = pick(v);
                    let rows = s.rows();
                    s.tree.click(node, Mode::Replace, &rows);
                    cx.focus(id);
                    cx.notify();
                });
            row = if sel == Some(node) { row.bg(sel_bg) } else { row.hover(move |s| s.bg(hover_bg)) };
            for l in &n.detail_lines {
                row = row.child(
                    div()
                        .flex_shrink_0()
                        .h(DETAIL_LINE_H)
                        .items_center()
                        .pl(8.0 + r.depth as f32 * INDENT + 20.0)
                        .whitespace_nowrap()
                        .text_size(xs)
                        .text_color(t.muted_foreground)
                        .child(text(l.clone())),
                );
            }
            content = content.child(row);
        }
        let rule = div().flex_shrink_0().w(total_w).h(1.0).bg(t.border);
        let body = div().flex_col().child(header).child(rule).child(content);
        let lens = self.lens.clone();
        let page = ((view.height / PLAN_ROW_H) as usize).saturating_sub(1).max(1);
        root.track_focus(id)
            .on_key_down(move |v: &mut V, ev, cx| {
                let s = lens(v);
                let (handled, show) = s.key(ev, page);
                if !handled {
                    return;
                }
                if let Some(i) = show
                    && let Some(y) = into_view(axis.offset(i), axis.size(i), off_xy.y, view)
                {
                    cx.scroll_to_xy(sid, point(off_xy.x, y));
                }
                cx.stop_propagation();
                cx.notify();
            })
            .child(scroll_xy(sid).rerender_on_scroll().flex_1().min_h(0.0).w_full().child(body))
    }
}

/// Rolagem vertical que deixa a linha em `top` à vista, ou `None` se já está. O cabeçalho rola
/// junto com o conteúdo e ocupa o começo dele.
fn into_view(top: f32, h: f32, off: f32, view: Size) -> Option<f32> {
    let head = PLAN_ROW_H + 1.0;
    let (y0, y1) = (top + head, top + head + h);
    if y0 < off {
        // Na primeira linha volta o cabeçalho também.
        Some(if top <= 0.0 { 0.0 } else { y0 })
    } else if y1 > off + view.height {
        Some(y1 - view.height)
    } else {
        None
    }
}

/// `FlameGraph::new("flame", &self.plan).render(cx)`: raiz no topo (icicle), largura de cada
/// nó proporcional ao total na métrica do estado; cor pelo valor próprio (quente = gargalo).
/// Com plano anterior, a borda de baixo de cada nó leva a cor do delta.
pub struct FlameGraph<'a> {
    id: ElementId,
    state: &'a PlanState,
    min_w: f32,
    tooltip: bool,
    empty: Cow<'static, str>,
}

impl<'a> FlameGraph<'a> {
    pub fn new(id: impl Into<ElementId>, state: &'a PlanState) -> Self {
        Self { id: id.into(), state, min_w: 0.002, tooltip: false, empty: labels().flame_empty.into() }
    }

    /// Cartão com os dados do passo sob o mouse: rótulo, valores, linhas de detalhe e selos
    /// (padrão: não). O app não guarda estado nenhum.
    pub fn tooltip(mut self, on: bool) -> Self {
        self.tooltip = on;
        self
    }

    /// Id da barra do nó `node` (o mesmo de `cx.is_hovered`).
    pub fn node_id(id: impl Into<ElementId>, node: NodeId) -> ElementId {
        sub_i(id.into(), "flame", node as usize)
    }

    /// Fração mínima da largura para desenhar um nó (padrão 0,2%).
    pub fn min_width(mut self, f: f32) -> Self {
        self.min_w = f.max(0.0);
        self
    }

    pub fn empty(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.empty = t.into();
        self
    }
}

impl<V: 'static> Component<V> for FlameGraph<'_> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let st = self.state;
        let p = st.plan();
        if st.is_empty() {
            return div().size_full().items_center().justify_center().text_size(t.typography.sm).text_color(t.muted_foreground).child(text(self.empty.clone()));
        }
        let m = st.metric();
        let rects = flame_layout(p, m, self.min_w);
        let levels = rects.iter().map(|r| r.depth).max().unwrap_or(0) as f32 + 1.0;
        let mut area = div().id(self.id).relative().w_full().h(levels * FLAME_ROW_H).text_size(t.typography.xs);
        for r in rects {
            let n = p.node(r.id);
            let base = if r.heat > 0.5 { t.destructive } else { t.warning };
            let fill = base.alpha(0.3 + 0.55 * r.heat);
            let label = match n.metric(m) {
                Some(v) => format!("{} · {}", n.label, fmt_metric(v, m)),
                None => n.label.clone(),
            };
            let mut cell = div()
                .absolute()
                .left(pct(r.x * 100.0))
                .top(r.depth as f32 * FLAME_ROW_H)
                .w(pct(r.w * 100.0))
                .h(FLAME_ROW_H - 1.0)
                .px(4.0)
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .bg(fill)
                .border(1.0, t.background)
                .text_color(t.foreground)
                .child(text(label));
            if let Some(c) = node_tone(t, n) {
                cell = cell.child(div().absolute().left(0.0).top(0.0).w(3.0).h_full().bg(c));
            }
            if let Some(Some(d)) = st.delta(r.id) {
                cell = cell.child(div().absolute().left(0.0).top(FLAME_ROW_H - 4.0).w_full().h(3.0).bg(trend_color(t, d.trend())));
            }
            if self.tooltip {
                let cid = Self::node_id(self.id, r.id);
                // O handler só pede o quadro; quem sabe da barra sob o mouse é a árvore.
                cell = cell.id(cid).on_hover(|_: &mut V, _, cx| cx.notify());
                if cx.is_hovered(cid) {
                    cell = cell.child(overlay(Anchor::below(cid), step_card(t, n)).gap(4.0));
                }
            }
            area = area.child(cell);
        }
        area
    }
}

/// Dados de um passo (tooltip do flame graph).
fn step_card<V: 'static>(t: &Theme, n: &PlanNode) -> Element<V> {
    let muted = |s: String| div().text_size(t.typography.xs).text_color(t.muted_foreground).child(text(s));
    let l = labels();
    let figures: Vec<String> = [n.cost.map(|v| format!("{} {}", l.cost, fmt_num(v))), n.time_ms.map(|v| format!("{} {}", l.time, fmt_ms(v))), n.rows.map(|v| format!("{} {v}", l.rows))]
        .into_iter()
        .flatten()
        .collect();
    let mut card = div()
        .max_w(440.0)
        .flex_col()
        .gap(3.0)
        .px(10.0)
        .py(6.0)
        .bg(t.popover)
        .text_color(t.popover_foreground)
        .text_size(t.typography.sm)
        .border(1.0, t.border)
        .rounded(t.radius)
        .shadow(Color::BLACK.alpha(0.2), 10.0)
        .child(div().font_weight(600).child(text(n.label.clone())));
    if !n.detail.is_empty() {
        card = card.child(muted(n.detail.clone()));
    }
    if !figures.is_empty() {
        card = card.child(muted(figures.join(" · ")));
    }
    for d in &n.detail_lines {
        card = card.child(muted(d.clone()));
    }
    for b in &n.badges {
        card = card.child(badge_el(t, b));
    }
    card
}

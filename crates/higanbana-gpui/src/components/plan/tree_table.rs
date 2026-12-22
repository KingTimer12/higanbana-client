//! `TreeTable` (plano em árvore com colunas, virtualizado) e `FlameGraph` (`div`s posicionadas).
//!
//! A coluna da árvore tem a largura do rótulo mais largo medida com `cx.measure_text`
//! (amostra de até `MEASURE_SAMPLE` nós). Custo e tempo são barras que crescem da esquerda
//! na célula, na escala do maior total; a métrica ativa usa `primary`, a outra `muted`.
//! Com plano anterior, a coluna Δ mostra a variação colorida (`success` melhor,
//! `destructive` pior).
use crate::labels::labels;
use super::plan::{bar_fraction, flame_layout, heat_color, Metric, Trend};
use super::plan_state::PlanState;
use crate::color::Color;
use crate::components::basic::{Button, Component};
use crate::components::data::{NodeId, RowKind};
use crate::components::list::Axis1D;
use crate::components::shared::{ComponentSize, Variant};
use crate::cx::RenderCx;
use crate::element::{div, scroll_xy, text, Element, ElementId};
use crate::icon::icon;
use crate::style::{pct, Styled};
use crate::theme::Theme;
use std::borrow::Cow;
use std::rc::Rc;

/// Altura de uma linha do plano.
pub const PLAN_ROW_H: f32 = 26.0;
/// Altura de um nível do flame graph.
pub const FLAME_ROW_H: f32 = 22.0;
const INDENT: f32 = 16.0;
const MEASURE_SAMPLE: usize = 2000;
const BAR_W: f32 = 150.0;
const ROWS_W: f32 = 80.0;
const DELTA_W: f32 = 72.0;

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut PlanState>;

/// `TreeTable::new("plano", &self.plan, |v: &mut App| &mut v.plan).render(cx)`.
pub struct TreeTable<'a, V> {
    id: ElementId,
    state: &'a PlanState,
    lens: Lens<V>,
    toolbar: bool,
    heatmap: bool,
    empty: Cow<'static, str>,
}

fn fmt_num(v: f64) -> String {
    if v >= 10_000.0 { format!("{:.0}k", v / 1000.0) } else if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.2}") }
}

fn fmt_ms(v: f64) -> String {
    if v >= 1000.0 { format!("{:.2} s", v / 1000.0) } else { format!("{v:.2} ms") }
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
        Self { id: id.into(), state, lens: Rc::new(lens), toolbar: true, heatmap: false, empty: labels().plan_empty.into() }
    }

    /// Barra com Custo/Tempo e abrir/fechar tudo (padrão sim).
    /// Barras da métrica ativa coloridas pela intensidade relativa (`heat_color`: barato em
    /// `success`, médio em `warning`, o mais caro em `destructive`). Padrão: desligado (`primary`).
    pub fn heatmap(mut self, on: bool) -> Self {
        self.heatmap = on;
        self
    }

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
        let summary = p.roots().first().map_or(String::new(), |&r| match m {
            Metric::Cost => (labels().total_cost)(&fmt_num(p.value(r, m))),
            Metric::Time => (labels().total_time)(&fmt_ms(p.value(r, m))),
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
            .child(div().text_color(t.muted_foreground).child(text(summary)))
            .child(div().flex_1())
            .child(expand.render(cx))
            .child(collapse.render(cx))
            .child(cost)
            .child(time)
    }
}

/// Célula com barra que cresce da esquerda e o valor por cima.
fn bar_cell<V: 'static>(frac: f32, label: String, fill: Color, fg: Color) -> Element<V> {
    div()
        .relative()
        .flex_shrink_0()
        .w(BAR_W)
        .h(PLAN_ROW_H - 8.0)
        .mx(4.0)
        .rounded(3.0)
        .overflow_hidden()
        .child(div().absolute().left(0.0).top(0.0).h_full().w(BAR_W * frac).bg(fill))
        .child(div().absolute().left(6.0).top(0.0).h_full().items_center().text_color(fg).whitespace_nowrap().child(text(label)))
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

        // Coluna da árvore: recuo + chevron + rótulo mais largo + detalhe.
        let xs = t.typography.xs;
        let tree_w = st.tree_width(size, |p| {
            let mut w: f32 = 200.0;
            for id in p.ids().take(MEASURE_SAMPLE) {
                let n = p.node(id);
                let lw = cx.measure_text(&n.label, size, None).width;
                let dw = if n.detail.is_empty() { 0.0 } else { cx.measure_text(&n.detail, xs, None).width + 8.0 };
                w = w.max(p.depth(id) as f32 * INDENT + 20.0 + lw + dw + 16.0);
            }
            w
        });
        let total_w = tree_w + 2.0 * (BAR_W + 8.0) + ROWS_W + if with_delta { DELTA_W } else { 0.0 } + 8.0;

        let (cost_max, time_max) = (p.max_value(Metric::Cost), p.max_value(Metric::Time));
        let hot = p.hottest(m);
        let (on, off) = (t.primary.alpha(0.35), t.muted_foreground.alpha(0.18));
        let (fill_cost, fill_time) = if m == Metric::Cost { (on, off) } else { (off, on) };

        let head_cell = |w: f32, s: &'static str| div().flex_shrink_0().w(w).px(4.0).child(text(s));
        let mut header = div()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .w(total_w)
            .h(PLAN_ROW_H)
            .text_size(t.typography.xs)
            .text_color(t.muted_foreground)
            .child(div().flex_shrink_0().w(tree_w).px(8.0).child(text(labels().operation)))
            .child(head_cell(BAR_W + 8.0, labels().cost))
            .child(head_cell(BAR_W + 8.0, labels().time))
            .child(head_cell(ROWS_W, labels().rows));
        if with_delta {
            header = header.child(head_cell(DELTA_W, "Δ"));
        }

        let sid = Self::scroll_id(self.id);
        let off_xy = cx.scroll_offset_xy(sid);
        let view = cx.scroll_view_size(sid).unwrap_or(cx.viewport());
        let rows = st.rows();
        let range = Axis1D::uniform(rows.len(), PLAN_ROW_H, 0.0).visible_range(off_xy.y, view.height, 1.0);
        let row_w = total_w.max(view.width);
        let hover_bg = t.list_hover;
        let mut content = div().relative().flex_shrink_0().w(total_w).h(range.total);
        for (i, r) in rows.iter().enumerate().take(range.end).skip(range.start) {
            let RowKind::Node { expandable, expanded, .. } = r.kind else { continue };
            let id: NodeId = r.id;
            let n = p.node(id);
            let chev = if expandable {
                let lens = self.lens.clone();
                div().w(16.0).h(16.0).flex_shrink_0().items_center().justify_center().text_color(t.muted_foreground).cursor_pointer().child(icon(if expanded { "chevron-down" } else { "chevron-right" }).size(14.0)).on_click(move |v: &mut V, _, cx| {
                    lens(v).toggle(id);
                    cx.notify();
                })
            } else {
                div().w(16.0).flex_shrink_0()
            };
            let mut label = div().flex_row().items_center().gap(8.0).whitespace_nowrap().child(text(n.label.clone()));
            if Some(id) == hot {
                label = label.text_color(t.warning).font_weight(600);
            }
            if !n.detail.is_empty() {
                label = label.child(div().text_size(t.typography.xs).text_color(t.muted_foreground).font_weight(400).child(text(n.detail.clone())));
            }
            let tree = div().flex_row().items_center().flex_shrink_0().w(tree_w).pl(8.0 + r.depth as f32 * INDENT).gap(4.0).child(chev).child(label);
            let (cost_frac, time_frac) = (bar_fraction(n.cost, cost_max), bar_fraction(n.time_ms, time_max));
            let mut line = div()
                .absolute()
                .left(0.0)
                .top(i as f32 * PLAN_ROW_H)
                .w(row_w)
                .h(PLAN_ROW_H)
                .flex_row()
                .items_center()
                .hover(move |s| s.bg(hover_bg))
                .child(tree)
                .child(bar_cell(cost_frac, fmt_num(n.cost), if self.heatmap && m == Metric::Cost { heat_color(t, cost_frac) } else { fill_cost }, t.foreground))
                .child(bar_cell(time_frac, fmt_ms(n.time_ms), if self.heatmap && m == Metric::Time { heat_color(t, time_frac) } else { fill_time }, t.foreground))
                .child(div().flex_shrink_0().w(ROWS_W).px(4.0).justify_end().text_color(t.muted_foreground).child(text(n.rows.to_string())));
            if let Some(d) = st.delta(id) {
                let (s, c) = match d {
                    Some(d) => (d.label(), trend_color(t, d.trend())),
                    None => ("novo".to_owned(), t.info),
                };
                line = line.child(div().flex_shrink_0().w(DELTA_W).px(4.0).justify_end().font_weight(600).text_color(c).child(text(s)));
            }
            content = content.child(line);
        }
        let rule = div().flex_shrink_0().w(total_w).h(1.0).bg(t.border);
        let body = div().flex_col().child(header).child(rule).child(content);
        root.child(scroll_xy(sid).rerender_on_scroll().flex_1().min_h(0.0).w_full().child(body))
    }
}

/// `FlameGraph::new("flame", &self.plan).render(cx)`: raiz no topo (icicle), largura de cada
/// nó proporcional ao total na métrica do estado; cor pelo valor próprio (quente = gargalo).
/// Com plano anterior, a borda de baixo de cada nó leva a cor do delta.
pub struct FlameGraph<'a> {
    id: ElementId,
    state: &'a PlanState,
    min_w: f32,
    empty: Cow<'static, str>,
}

impl<'a> FlameGraph<'a> {
    pub fn new(id: impl Into<ElementId>, state: &'a PlanState) -> Self {
        Self { id: id.into(), state, min_w: 0.002, empty: labels().flame_empty.into() }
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
            let value = match m {
                Metric::Cost => fmt_num(p.value(r.id, m)),
                Metric::Time => fmt_ms(p.value(r.id, m)),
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
                .child(text(format!("{} · {value}", n.label)));
            if let Some(Some(d)) = st.delta(r.id) {
                cell = cell.relative().child(div().absolute().left(0.0).top(FLAME_ROW_H - 4.0).w_full().h(3.0).bg(trend_color(t, d.trend())));
            }
            area = area.child(cell);
        }
        area
    }
}

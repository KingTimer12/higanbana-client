//! `BarChart`: barras verticais com `div`s, eixo com ticks "redondos", negativos opcionais e hover.
//!
//! A escala vem de `nice_ticks` (passos 1, 2 ou 5 × 10^k cobrindo o domínio, sempre com o zero)
//! e cada barra é posicionada em porcentagem por `bar_span`. A altura anima com `cx.animate`
//! (só quando os dados mudam; com `reduce_motion` vai direto). Passar o mouse destaca a barra e
//! mostra o valor em cima dela.
use crate::labels::labels;
use crate::anim::Transition;
use crate::components::basic::Component;
use crate::cx::RenderCx;
use crate::element::{div, text, Element, ElementId};
use crate::style::{pct, Styled};
use std::borrow::Cow;

const GROW: Transition = Transition::ms(280);
const AXIS_W: f32 = 44.0;
const LABEL_H: f32 = 20.0;

/// Passo "redondo" (1, 2 ou 5 × 10^k) mais próximo de `raw`.
fn nice_step(raw: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 1.0;
    }
    let mag = 10f64.powf(raw.log10().floor());
    let f = raw / mag;
    let n = if f < 1.5 { 1.0 } else if f < 3.0 { 2.0 } else if f < 7.0 { 5.0 } else { 10.0 };
    n * mag
}

/// Ticks do eixo cobrindo `lo..=hi` (estendido até incluir o zero) em cerca de `count` passos
/// redondos. Domínio vazio vira `0..1`. O primeiro e o último tick são os limites da escala.
pub fn nice_ticks(lo: f64, hi: f64, count: usize) -> Vec<f64> {
    let (mut lo, mut hi) = (lo.min(0.0), hi.max(0.0));
    if !(hi - lo).is_finite() || hi - lo <= f64::EPSILON {
        lo = lo.min(0.0);
        hi = lo + 1.0;
    }
    let step = nice_step((hi - lo) / count.max(1) as f64);
    let (a, b) = ((lo / step).floor() as i64, (hi / step).ceil() as i64);
    // `+ 0.0` tira o −0.
    (a..=b).map(|k| k as f64 * step + 0.0).collect()
}

/// Topo e altura da barra de `v`, em frações (0 = topo) da escala `lo..hi`. A barra sai do zero:
/// para cima se positiva, para baixo se negativa.
pub fn bar_span(v: f64, lo: f64, hi: f64) -> (f32, f32) {
    let span = (hi - lo).max(f64::EPSILON);
    let y = |x: f64| ((hi - x.clamp(lo, hi)) / span) as f32;
    let (zero, top) = (y(0.0), y(v));
    (zero.min(top), (zero - top).abs())
}

/// Rótulo do eixo: sem casas quando inteiro, com `k`/`M` em valores grandes.
pub fn fmt_tick(v: f64) -> String {
    let a = v.abs();
    if a >= 1e6 {
        format!("{}M", trim(v / 1e6))
    } else if a >= 1e4 {
        format!("{}k", trim(v / 1e3))
    } else {
        trim(v)
    }
}

fn trim(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.replace('.', ",") }
}

/// `BarChart::new("vendas", vec![("jan".into(), 12.0), ...]).render(cx)`.
pub struct BarChart {
    id: ElementId,
    data: Vec<(Cow<'static, str>, f64)>,
    height: f32,
    negative: bool,
    ticks: usize,
    empty: Cow<'static, str>,
}

impl BarChart {
    pub fn new(id: impl Into<ElementId>, data: Vec<(Cow<'static, str>, f64)>) -> Self {
        Self { id: id.into(), data, height: 200.0, negative: false, ticks: 4, empty: labels().no_data.into() }
    }

    /// Altura total, rótulos incluídos (padrão 200).
    pub fn h(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    /// Mostra negativos abaixo do zero (padrão não: viram 0).
    pub fn negative(mut self, on: bool) -> Self {
        self.negative = on;
        self
    }

    /// Quantidade aproximada de divisões do eixo (padrão 4).
    pub fn ticks(mut self, n: usize) -> Self {
        self.ticks = n.max(1);
        self
    }

    /// Texto sem dados.
    pub fn empty(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.empty = t.into();
        self
    }

    fn key(&self, part: &str, i: usize) -> ElementId {
        ElementId::from((part, (self.id.0 as usize).rotate_left(17) ^ i))
    }
}

impl<V: 'static> Component<V> for BarChart {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let xs = t.typography.xs;
        let root = div().flex_col().w_full().h(self.height).text_size(xs).text_color(t.muted_foreground);
        if self.data.is_empty() {
            let plot = div().flex_1().items_center().justify_center().border(1.0, t.border).border_dashed().rounded(t.radius).child(text(self.empty.clone()));
            return root.child(plot);
        }
        let vals: Vec<f64> = self.data.iter().map(|(_, v)| if self.negative { *v } else { v.max(0.0) }).collect();
        let (lo, hi) = vals.iter().fold((0.0f64, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
        let ticks = nice_ticks(lo, hi, self.ticks);
        let (lo, hi) = (ticks[0], *ticks.last().unwrap_or(&1.0));
        let plot_h = self.height - LABEL_H;

        // Eixo Y e linhas de grade.
        let mut axis = div().relative().flex_shrink_0().w(AXIS_W).h_full();
        let mut plot = div().relative().flex_1().h_full();
        for &tk in &ticks {
            let f = ((hi - tk) / (hi - lo)) as f32;
            let label = div().absolute().right(6.0).top(f * plot_h - 7.0).h(14.0).items_center().child(text(fmt_tick(tk)));
            axis = axis.child(label);
            let c = if tk == 0.0 { t.muted_foreground.alpha(0.6) } else { t.border.alpha(0.6) };
            plot = plot.child(div().absolute().left(0.0).top(pct(f * 100.0)).w_full().h(1.0).bg(c));
        }

        let mut bars = div().absolute().left(0.0).top(0.0).size_full().flex_row();
        let mut labels = div().flex_row().flex_1().h(LABEL_H);
        for (i, ((name, _), &v)) in self.data.iter().zip(&vals).enumerate() {
            let slot_id = self.key("bar-slot", i);
            let hovered = cx.is_hovered(slot_id);
            let (top, height) = bar_span(v, lo, hi);
            let top = cx.animate(self.key("bar-top", i), top, GROW);
            let height = cx.animate(self.key("bar-h", i), height, GROW);
            let base = if v < 0.0 { t.destructive } else { t.primary };
            let fill = if hovered { base } else { base.alpha(base.a * 0.8) };
            let radius = 3.0f32.min(height * plot_h / 2.0);
            let bar = div().absolute().left(pct(20.0)).w(pct(60.0)).top(pct(top * 100.0)).h(pct(height * 100.0)).rounded(radius).bg(fill);
            let mut slot = div().relative().flex_1().h_full().id(slot_id).on_hover(|_, _, cx| cx.notify()).child(bar);
            if hovered {
                // Valor acima da barra positiva, abaixo da negativa.
                let y = if v < 0.0 { (top + height) * plot_h + 2.0 } else { top * plot_h - 18.0 };
                let tip = div().absolute().left(0.0).w_full().top(y).h(16.0).justify_center().items_center().text_color(t.foreground).font_weight(600).child(text(fmt_tick(v)));
                slot = slot.child(tip);
            }
            bars = bars.child(slot);
            let lc = if hovered { t.foreground } else { t.muted_foreground };
            labels = labels.child(div().flex_1().min_w(0.0).justify_center().items_center().overflow_hidden().whitespace_nowrap().text_color(lc).child(text(name.clone())));
        }
        plot = plot.child(bars);
        root.child(div().flex_row().h(plot_h).flex_shrink_0().child(axis).child(plot)).child(div().flex_row().child(div().w(AXIS_W).flex_shrink_0()).child(labels))
    }
}

//! Gráficos (F4): Sparkline, BarChart e StatTile com dados ao vivo por timer.
//! Claro/escuro: `HGUI_GALLERY_THEME=light`.
use super::{preview, row};
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

/// Estado das demos de gráficos.
pub struct ChartsDemo {
    pub live: bool,
    pub tick: u64,
    pub cpu: SparklineState,
    pub mem: SparklineState,
    pub big: SparklineState,
    pub empty: SparklineState,
    pub sales: [f64; 7],
    pub revenue: StatTileState,
    pub users: StatTileState,
    pub latency: StatTileState,
}

impl Default for ChartsDemo {
    fn default() -> Self {
        let wave = |i: u64| 50.0 + 30.0 * ((i as f32) * 0.35).sin() + 10.0 * ((i as f32) * 1.7).cos();
        Self {
            live: false,
            tick: 40,
            cpu: SparklineState::with_values(40, (0..40).map(wave)),
            mem: SparklineState::with_values(24, (0..24).map(|i| 30.0 + i as f32 * 1.5)),
            big: SparklineState::with_values(5000, (0..5000).map(|i| wave(i) + if i % 997 == 0 { 60.0 } else { 0.0 })),
            empty: SparklineState::new(32),
            revenue: StatTileState::new(128_450.0),
            users: StatTileState::new(1_204.0),
            latency: StatTileState::new(42.0),
            sales: [12.0, 18.0, 9.0, 24.0, 31.0, 17.0, 26.0],
        }
    }
}

/// Próximo valor pseudoaleatório estável (sem crate de aleatório).
fn noise(n: u64) -> f32 {
    let x = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    ((x >> 33) % 1000) as f32 / 1000.0
}

fn step(v: &mut Gallery) {
    let d = &mut v.charts;
    d.tick += 1;
    let n = d.tick;
    let cpu = d.cpu.last().unwrap_or(50.0) + (noise(n) - 0.5) * 30.0;
    d.cpu.push(cpu.clamp(0.0, 100.0));
    let mem = d.mem.last().unwrap_or(40.0) + (noise(n * 7) - 0.45) * 4.0;
    d.mem.push(mem.clamp(0.0, 100.0));
    d.revenue.set(d.revenue.value() + (noise(n * 3) as f64) * 900.0);
    d.users.set((d.users.value() + (noise(n * 5) as f64 - 0.4) * 40.0).round().max(0.0));
    d.latency.set(((d.latency.value() + (noise(n * 11) as f64 - 0.5) * 6.0) * 10.0).round() / 10.0);
    let i = (n % 7) as usize;
    d.sales[i] = (d.sales[i] + (noise(n * 13) as f64 - 0.5) * 16.0).clamp(2.0, 40.0);
}

fn tick(v: &mut Gallery, cx: &mut EventCx) {
    if !v.charts.live {
        return;
    }
    step(v);
    cx.spawn_timer(std::time::Duration::from_millis(600), tick);
    cx.notify();
}

fn live_button(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Element<Gallery> {
    let live = v.charts.live;
    Button::new("ch-live", if live { "Pausar" } else { "Ao vivo" })
        .size(ComponentSize::Compact)
        .variant(if live { Variant::Secondary } else { Variant::Outline })
        .on_click(|v: &mut Gallery, _, cx| {
            v.charts.live ^= true;
            tick(v, cx);
            cx.notify();
        })
        .render(cx)
}

pub fn sparkline(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.charts;
    let t = cx.theme();
    let live = live_button(v, cx);
    let cpu = Sparkline::new("sp-cpu", &d.cpu).w(220.0).h(48.0).render(cx);
    let mem = Sparkline::new("sp-mem", &d.mem).w(220.0).h(48.0).color(t.success).area(false).line_width(2.0).render(cx);
    let big = Sparkline::new("sp-big", &d.big).w(460.0).h(56.0).color(t.warning).render(cx);
    let empty = Sparkline::new("sp-vazio", &d.empty).w(220.0).h(48.0).render(cx);
    let label = |s: String| text(s).text_size(t.typography.sm).text_color(t.muted_foreground);
    vec![
        preview(cx, "Ao vivo (desliza a cada valor novo)", div().flex_col().gap(12.0).items_center().child(live).child(row().child(cpu).child(mem))),
        preview(cx, "5 000 pontos decimados para 64 (picos preservados)", div().flex_col().gap(8.0).items_center().child(big).child(label(format!("{} valores", d.big.len())))),
        preview(cx, "Vazio", empty),
    ]
}

const DAYS: [&str; 7] = ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"];

pub fn bar_chart(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.charts;
    let live = live_button(v, cx);
    let data = DAYS.iter().zip(d.sales).map(|(n, x)| ((*n).into(), x)).collect();
    let sales = BarChart::new("bc-vendas", data).h(220.0).render(cx);
    let delta = [("jan", 12.0), ("fev", -8.5), ("mar", 21.0), ("abr", -30.0), ("mai", 4.0), ("jun", 45.0)];
    let profit = BarChart::new("bc-lucro", delta.iter().map(|(n, x)| ((*n).into(), *x)).collect()).negative(true).h(220.0).render(cx);
    let empty = BarChart::new("bc-vazio", Vec::new()).h(160.0).empty("Nenhuma venda no período").render(cx);
    let frame = |e: Element<Gallery>| div().w(520.0).child(e);
    vec![
        preview(cx, "Ao vivo (passe o mouse para ver o valor)", div().flex_col().gap(12.0).items_center().child(live).child(frame(sales))),
        preview(cx, "Valores negativos", frame(profit)),
        preview(cx, "Vazio", frame(empty)),
    ]
}

pub fn stat_tile(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let d = &v.charts;
    let live = live_button(v, cx);
    let rev = StatTile::new("st-receita", "Receita", &d.revenue).prefix("R$ ").decimals(2).delta(12.4).caption("vs. mês passado").render(cx);
    let users = StatTile::new("st-usuarios", "Usuários ativos", &d.users).delta(-3.2).render(cx);
    let lat = StatTile::new("st-latencia", "Latência p95", &d.latency).suffix(" ms").decimals(1).delta(-8.0).down_is_good(true).render(cx);
    let flat = StatTile::new("st-estavel", "Erros", &d.users).delta(0.0).caption("estável").render(cx);
    let empty = StatTile::new("st-vazio", "Pedidos", &d.users).loading(true).caption("carregando…").render(cx);
    vec![
        preview(cx, "Ao vivo (o número rola até o valor novo)", div().flex_col().gap(12.0).items_center().child(live).child(row().child(rev).child(users).child(lat))),
        preview(cx, "Estável e sem valor", row().child(flat).child(empty)),
    ]
}

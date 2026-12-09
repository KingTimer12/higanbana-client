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

//! Quanto custa um quadro de animação conforme o caminho: reconstruir a view inteira (como era),
//! só pintar, reaproveitar com `cx.memo`, redesenhar só o que mudou.
//!
//! `cargo run -r -p higanbana-gpui --example motion_bench -- [cards] [quadros]`
//! `cargo run -r -p higanbana-gpui --example motion_bench -- app` abre um app de verdade por 3 s
//! (com `HIGANBANA_FRAMES=1` cada quadro sai no stderr) e imprime as contagens do laço.
use higanbana_gpui::anim::Animator;
use higanbana_gpui::app::GpuMeasurer;
use higanbana_gpui::paint::{GpuCanvas, ImageCache};
use higanbana_gpui::prelude::*;
use higanbana_gpui::{size, Context, DrawList, FontSpec, FrameReport, Stats, TextStyle, Tree, Window};
use std::time::{Duration, Instant};

struct V {
    last: FrameReport,
}

const WORDS: [&str; 8] = ["Frieren", "jornada", "depois", "do fim", "magia", "elfa", "memória", "neve"];

/// `lit` = brilho da borda calculado na view; `None` = hover na pintura.
fn card(i: usize, title: String, lit: Option<f32>, t: &Theme) -> Element<V> {
    let body: String = (0..14).map(|k| WORDS[(i * 7 + k) % WORDS.len()]).collect::<Vec<_>>().join(" ");
    let ring = div().absolute().inset(0.0).rounded(t.radius).border(1.0, t.ring);
    let ring = match lit {
        Some(a) => ring.opacity(a),
        None => ring.opacity(0.0).id(("anel", i)).hover(|s| s.opacity(1.0)).hover_group(("card", i)).hover_transition(Transition::ms(160)),
    };
    div()
        .id(("card", i))
        .relative()
        .flex_col()
        .w(220.0)
        .p(12.0)
        .gap(6.0)
        .rounded(t.radius)
        .bg(t.card)
        .child(div().gap(6.0).items_center().child(icon("star").size(14.0)).child(div().font_weight(600).child(text(title))))
        .child(div().flex_col().line_clamp(2).text_color(t.muted_foreground).text_size(t.typography.xs).child(text(body)))
        .child(ring)
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Reconstrói tudo e apresenta a janela inteira.
    Rebuild,
    /// Reconstrói tudo; o núcleo redesenha só o que mudou.
    RebuildDiff,
    /// Reconstrói com os cards em `cx.memo`.
    Memo,
    /// Só pinta: o hover anda na árvore.
    Paint,
    /// Repinta sem nada ter mudado.
    Same,
}

fn run(way: Way, label: &str, cards: usize, frames: usize) {
    let ctx = Context::new(BackendKind::Auto).expect("contexto");
    let win = Window::new(&ctx, &WindowOptions { title: "motion_bench".into(), size: size(1280.0, 800.0), ..Default::default() }).expect("janela");
    let (theme, scale, viewport) = (Theme::dark(), win.scale(), win.logical_size());
    let base = TextStyle { font: FontSpec::new(theme.typography.family, 400, false), size: 14.0, color: theme.foreground, wrap: true, max_lines: None };
    let (mut tree, mut anim, mut images, mut pool) = (Tree::<V>::new(), Animator::default(), ImageCache::new(&ctx), Some(DrawList::new()));
    let (mut cpu, mut area) = (Vec::new(), 0.0);
    for f in 0..frames + 12 {
        while win.poll_event().is_some() {}
        let t0 = Instant::now();
        let lit = (f % 10) as f32 / 10.0;
        if f == 0 || matches!(way, Way::Rebuild | Way::RebuildDiff | Way::Memo) {
            anim.begin();
            let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Stats::default(), &mut anim);
            cx.load_tree_state(&tree, viewport);
            let mut grid = div().flex_wrap().gap(12.0).p(16.0);
            for i in 0..cards {
                let title = format!("{} {i}", WORDS[i % WORDS.len()]);
                grid = grid.child(match way {
                    Way::Rebuild | Way::RebuildDiff => card(i, title, Some(if i == 0 { lit } else { 0.0 }), &theme),
                    Way::Memo => {
                        let a = if i == 0 { lit } else { 0.0 };
                        cx.memo(("m", i), a.to_bits(), |cx| card(i, title, Some(a), cx.theme()))
                    }
                    Way::Paint | Way::Same => card(i, title, None, &theme),
                });
            }
            drop(cx);
            anim.end();
            tree.rebuild(scroll("grade").size_full().child(grid), &base, viewport, &mut GpuMeasurer { ctx: &ctx, scale });
        } else if way == Way::Paint {
            // Entra e sai do primeiro card a cada 10 quadros.
            let x = if (f / 10) % 2 == 0 { 40.0 } else { 5.0 };
            tree.mouse_move(higanbana_gpui::point(x, 40.0));
        }
        tree.advance_motion(t0, &mut GpuMeasurer { ctx: &ctx, scale });
        tree.resolve_icons(scale);
        images.prepare(&tree);
        let mut list = pool.take().unwrap_or_default().recycle();
        tree.paint_at(&mut GpuCanvas::new(&mut list, &ctx, &images, scale), t0);
        let drawn = if way == Way::Rebuild {
            win.present(theme.background, &list, false).expect("present");
            1.0
        } else {
            win.draw(theme.background, &list, false).expect("draw")
        };
        let spent = t0.elapsed();
        pool = Some(list.recycle());
        while t0.elapsed() < Duration::from_micros(8_000) {
            std::hint::spin_loop();
        }
        if f >= 12 {
            cpu.push(spent);
            area += drawn;
        }
    }
    cpu.sort();
    println!("{label:<44} {:>7.3} ms  (p95 {:.3})  {:>5.1}% da janela", cpu[cpu.len() / 2].as_secs_f64() * 1e3, cpu[cpu.len() * 95 / 100].as_secs_f64() * 1e3, area / frames as f32 * 100.0);
}

impl View for V {
    fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> {
        self.last = cx.last_frame();
        let t = cx.theme();
        if self.last.renders == 0 {
            cx.request_redraw_in(Duration::from_secs(3));
        } else if self.last.renders + self.last.repaints > 60 {
            println!("{}", self.last.line());
            std::process::exit(0);
        }
        let cards = (0..24).map(|i| card(i, format!("card {i}"), None, t).enter(Enter::from(0.0, 14.0), Transition::ms(420).delay(i as u64 * 40)));
        div().size_full().bg(t.background).flex_wrap().gap(12.0).p(16.0).children(cards)
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let first = args.next().unwrap_or_default();
    if first == "app" {
        App::new().run(WindowOptions { title: "motion_bench".into(), ..Default::default() }, V { last: FrameReport::default() }).expect("app");
        return;
    }
    let cards = first.parse().unwrap_or(60);
    let frames = args.next().and_then(|a| a.parse().ok()).unwrap_or(300);
    println!("{cards} cards, {frames} quadros, um card mudando (CPU por quadro, mediana)");
    run(Way::Rebuild, "reconstruir e apresentar tudo (antes)", cards, frames);
    run(Way::RebuildDiff, "reconstruir, redesenhar só o que mudou", cards, frames);
    run(Way::Memo, "idem, com cx.memo nos cards", cards, frames);
    run(Way::Paint, "hover na pintura", cards, frames);
    run(Way::Same, "nada mudou", cards, frames);
}

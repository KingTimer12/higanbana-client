//! Custo de CPU de um frame, por fase: grade com muitos cards (texto quebrado, ícone, borda,
//! sombra, hover) reconstruída todo frame, como o laço do `App` faz com `Dirty::Rebuild`.
//!
//! O laço é manual (mesmas chamadas do `App`) para medir cada fase em tempo de parede: montar
//! a árvore e fazer layout, pintar a draw list e enviar ao backend (moldar texto e glyphs
//! acontecem aqui). O laço anda a 60 Hz, então sempre há drawable livre e o envio não inclui
//! espera pelo display; o resto do quadro é espera ativa, não `sleep`, para a CPU não baixar o
//! clock entre frames (com `sleep` as medidas oscilam várias vezes). Imprime a mediana de
//! cada fase.
//!
//! `cargo run -r -p higanbana-gpui --example frame_bench -- [cards] [frames] [muda]`
//! `muda` = 1: o título do primeiro card muda todo frame (um nó sujo por frame).
//!
//! `cargo run -r -p higanbana-gpui --example frame_bench -- grid=1000000x50 [frames]`
//! mede a `DataGrid` com rolagem contínua (desce 37 px e anda 3 px para o lado por
//! frame): a view é reconstruída todo frame, como na rolagem real (`rerender_on_scroll`).
use higanbana_gpui::anim::Animator;
use higanbana_gpui::app::GpuMeasurer;
use higanbana_gpui::components::{Component, CellContent, DataGrid, DataGridState, GridColumn, RowStyle};
use higanbana_gpui::paint::{GpuCanvas, ImageCache};
use higanbana_gpui::prelude::*;
use higanbana_gpui::{size, Context, Point, DrawList, FontSpec, TextStyle, Tree, Window};
use std::time::{Duration, Instant};

struct V;

const WORDS: [&str; 12] = ["Frieren", "jornada", "depois", "do fim", "magia", "elfa", "memória", "viagem", "herói", "anos", "flores", "neve"];

fn card(i: usize, tick: usize, t: &Theme) -> Element<V> {
    let title = if i == 0 && tick > 0 { format!("quadro {tick}") } else { format!("{} {}", WORDS[i % WORDS.len()], i) };
    let body: String = (0..14).map(|k| WORDS[(i * 7 + k) % WORDS.len()]).collect::<Vec<_>>().join(" ");
    let accent = t.accent;
    div()
        .w(220.0)
        .p(12.0)
        .gap(6.0)
        .rounded(t.radius)
        .bg(t.card)
        .border(1.0, t.border)
        .shadow(Color::BLACK.alpha(0.2), 6.0)
        .hover(move |s| s.bg(accent))
        .child(div().flex_row().gap(6.0).items_center().child(icon("star").size(14.0)).child(div().font_weight(600).child(title)))
        .child(div().text_color(t.muted_foreground).text_size(t.typography.xs).child(body))
}

fn view(cards: usize, tick: usize, t: &Theme) -> Element<V> {
    let mut grid = div().flex_row().flex_wrap().gap(12.0).p(16.0);
    for i in 0..cards {
        grid = grid.child(card(i, tick, t));
    }
    scroll("grade").size_full().bg(t.background).child(grid)
}

struct G {
    grid: DataGridState,
}

const GRID_WORDS: [&str; 6] = ["Frieren", "Himmel", "Fern", "Stark", "Heiter", "Eisen"];

fn grid_view(v: &G, rows: usize, cols: usize, cx: &mut RenderCx<'_, G>) -> Element<G> {
    let columns = (0..cols).map(|c| if c % 3 == 0 { GridColumn::new(format!("col_{c}")).numeric() } else { GridColumn::new(format!("col_{c}")) }).collect();
    let g = DataGrid::new("grade", &v.grid, |v: &mut G| &mut v.grid, columns, rows, |r, c| match c % 5 {
        0 => CellContent::text((r * 31 + c).to_string()),
        1 if r % 7 == 0 => CellContent::Null,
        2 => CellContent::Bool(r % 2 == 0),
        _ => CellContent::text(format!("{} {}", GRID_WORDS[(r + c) % GRID_WORDS.len()], r)),
    })
    .row_style(|r| if r % 50 == 0 { RowStyle::Inserted } else { RowStyle::Normal })
    .render(cx);
    div().size_full().child(g)
}

/// Modo `grid=RxC`: DataGrid com rolagem contínua.
fn grid_bench(rows: usize, cols: usize, frames: usize) {
    let ctx = Context::new(BackendKind::Auto).expect("contexto");
    let opts = WindowOptions { title: "frame_bench grid".into(), size: size(1280.0, 800.0), resizable: true, ..Default::default() };
    let win = Window::new(&ctx, &opts).expect("janela");
    let theme = Theme::dark();
    let base = TextStyle { font: FontSpec::new(theme.typography.family, 400, false), size: theme.typography.sm, color: theme.foreground, wrap: true, max_lines: None };
    let scale = win.scale();
    let viewport = win.logical_size();
    let mut tree: Tree<G> = Tree::new();
    let mut anim = Animator::default();
    let mut images = ImageCache::new(&ctx);
    let mut pool = Some(DrawList::new());
    let v = G { grid: DataGridState::new() };
    let body = DataGrid::<G>::body_id("grade");
    let (mut make, mut build, mut paint, mut submit, mut total, mut nodes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), 0);
    for f in 0..frames + 10 {
        while win.poll_event().is_some() {}
        tree.scroll_to_xy(body, Point { x: (f * 3) as f32, y: (f * 37) as f32 });
        let t0 = Instant::now();
        anim.begin();
        let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Default::default(), &mut anim);
        cx.load_tree_state(&tree, viewport);
        let root = grid_view(&v, rows, cols, &mut cx);
        drop(cx);
        anim.end();
        let tv = Instant::now();
        tree.rebuild(root, &base, viewport, &mut GpuMeasurer { ctx: &ctx, scale });
        tree.resolve_icons(scale);
        images.prepare(&tree);
        let t1 = Instant::now();
        let mut list = pool.take().unwrap_or_default().recycle();
        {
            let mut canvas = GpuCanvas::new(&mut list, &ctx, &images, scale);
            tree.paint_at(&mut canvas, t0);
            assert!(canvas.error.is_none(), "{:?}", canvas.error);
        }
        let t2 = Instant::now();
        win.present(theme.background, &list, false).expect("present");
        let t3 = Instant::now();
        pool = Some(list.recycle());
        while t0.elapsed() < Duration::from_micros(16_700) {
            std::hint::spin_loop();
        }
        if f >= 10 {
            make.push(tv - t0);
            build.push(t1 - tv);
            paint.push(t2 - t1);
            submit.push(t3 - t2);
            total.push(t3 - t0);
            nodes = nodes.max(tree.len());
        }
    }
    let p95 = {
        let mut t = total.clone();
        t.sort();
        t[t.len() * 95 / 100].as_secs_f64() * 1e3
    };
    println!(
        "grid {rows}x{cols}, {frames} frames rolando: total {:.3} ms (p95 {p95:.3}; elementos {:.3}, árvore+layout {:.3}, pintura {:.3}, envio {:.3}) mediana, até {nodes} nós",
        median(&mut total),
        median(&mut make),
        median(&mut build),
        median(&mut paint),
        median(&mut submit),
    );
}

fn median(v: &mut [Duration]) -> f64 {
    v.sort();
    v[v.len() / 2].as_secs_f64() * 1e3
}

fn main() {
    let first = std::env::args().nth(1).unwrap_or_default();
    if let Some((r, c)) = first.strip_prefix("grid=").and_then(|g| g.split_once('x')) {
        let frames = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(300);
        grid_bench(r.parse().expect("linhas"), c.parse().expect("colunas"), frames);
        return;
    }
    let mut args = std::env::args().skip(1).map(|a| a.parse::<usize>().ok());
    let cards = args.next().flatten().unwrap_or(400);
    let frames = args.next().flatten().unwrap_or(300);
    let vary = args.next().flatten() == Some(1);

    let ctx = Context::new(BackendKind::Auto).expect("contexto");
    let opts = WindowOptions { title: "frame_bench".into(), size: size(1280.0, 800.0), resizable: true, ..Default::default() };
    let win = Window::new(&ctx, &opts).expect("janela");
    let theme = Theme::dark();
    let base = TextStyle { font: FontSpec::new(theme.typography.family, 400, false), size: theme.typography.sm, color: theme.foreground, wrap: true, max_lines: None };
    let scale = win.scale();
    let viewport = win.logical_size();
    let mut tree = Tree::new();
    let mut images = ImageCache::new(&ctx);
    let mut pool = Some(DrawList::new());
    let (mut make, mut build, mut paint, mut submit, mut total) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());

    // 10 frames de aquecimento (glyphs, ícones, pipelines) ficam fora das medidas.
    for f in 0..frames + 10 {
        while win.poll_event().is_some() {}
        let t0 = Instant::now();
        let root = view(cards, if vary { f + 1 } else { 0 }, &theme);
        let tv = Instant::now();
        tree.rebuild(root, &base, viewport, &mut GpuMeasurer { ctx: &ctx, scale });
        tree.resolve_icons(scale);
        images.prepare(&tree);
        let t1 = Instant::now();
        let mut list = pool.take().unwrap_or_default().recycle();
        {
            let mut canvas = GpuCanvas::new(&mut list, &ctx, &images, scale);
            tree.paint_at(&mut canvas, t0);
            assert!(canvas.error.is_none(), "{:?}", canvas.error);
        }
        let t2 = Instant::now();
        win.present(theme.background, &list, false).expect("present");
        let t3 = Instant::now();
        pool = Some(list.recycle());
        while t0.elapsed() < Duration::from_micros(16_700) {
            std::hint::spin_loop();
        }
        if f >= 10 {
            make.push(tv - t0);
            build.push(t1 - tv);
            paint.push(t2 - t1);
            submit.push(t3 - t2);
            total.push(t3 - t0);
        }
    }
    println!(
        "{cards} cards, {frames} frames{}: total {:.3} ms (elementos {:.3}, árvore+layout {:.3}, pintura {:.3}, envio {:.3}) mediana",
        if vary { " (muda)" } else { "" },
        median(&mut total),
        median(&mut make),
        median(&mut build),
        median(&mut paint),
        median(&mut submit),
    );
}

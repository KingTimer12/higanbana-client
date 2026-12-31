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
//!
//! `cargo run -r -p higanbana-gpui --example frame_bench -- tree=100000 [frames]`
//! mede a `TreeView` com ~100 mil nós abertos (raízes de 1000 filhos, com ícone e ponto
//! de status) descendo 37 px por frame. O achatamento fica em cache: só o primeiro
//! frame o calcula (o tempo dele sai à parte).
//!
//! `cargo run -r -p higanbana-gpui --example frame_bench -- shaders=3000 [frames] [backend] [lado]`
//! mede o envio de N shaders (cada um é um desenho) de `lado` px (padrão 10); `backend` =
//! d3d11, d3d12, opengl, vulkan ou wgpu. Com `lado` grande eles se sobrepõem e o que pesa é a
//! área pintada na GPU, não o número de desenhos.
//!
//! Nos modos `grid` e `tree` o bench confere que o offset mudou em todo frame medido (a rolagem
//! só vale depois do primeiro layout, que cai no aquecimento).
use higanbana_gpui::anim::Animator;
use higanbana_gpui::app::GpuMeasurer;
use higanbana_gpui::components::{CellContent, Children, Component, DataGrid, DataGridState, GridColumn, NodeId, NodeStatus, RowStyle, TreeState, TreeView};
use higanbana_gpui::paint::{GpuCanvas, ImageCache};
use higanbana_gpui::prelude::*;
use higanbana_gpui::{size, Context, Point, DrawList, FontSpec, Rect, ShaderDraw, TextStyle, Tree, Window};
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
    let (mut moved, mut last) = (0usize, Point::default());
    for f in 0..frames + 10 {
        while win.poll_event().is_some() {}
        tree.scroll_to_xy(body, Point { x: (f * 3) as f32, y: (f * 37) as f32 });
        let now = tree.scroll_offset_xy(body);
        if f >= 10 && now != last {
            moved += 1;
        }
        last = now;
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
        win.draw(theme.background, &list, false).expect("draw");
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
    println!("grid: offset final {last:?}, mudou em {moved} de {frames} frames medidos");
    println!(
        "grid {rows}x{cols}, {frames} frames rolando: total {:.3} ms (p95 {p95:.3}; elementos {:.3}, árvore+layout {:.3}, pintura {:.3}, envio {:.3}) mediana, até {nodes} nós",
        median(&mut total),
        median(&mut make),
        median(&mut build),
        median(&mut paint),
        median(&mut submit),
    );
}

struct T {
    tree: TreeState,
    roots: Vec<NodeId>,
    kids: Vec<Vec<NodeId>>,
}

const FANOUT: u64 = 1000;

fn tree_view(v: &T, cx: &mut RenderCx<'_, T>) -> Element<T> {
    let r = v.roots.len() as u64;
    let t = TreeView::new("arvore", &v.tree, |v: &mut T| &mut v.tree, &v.roots, |n| if n < r { Children::Nodes(&v.kids[n as usize]) } else { Children::Leaf }, |n| {
        if n < r { format!("schema_{n}").into() } else { format!("{} {}", GRID_WORDS[(n % 6) as usize], n).into() }
    })
    .icon(|n| Some(if n < r { "folder" } else { "list" }))
    .status(|n| (n < r).then_some(NodeStatus::Connected))
    .draggable(|_| true)
    .render(cx);
    div().size_full().child(t)
}

/// Modo `tree=N`: TreeView com N nós abertos e rolagem contínua.
fn tree_bench(nodes: usize, frames: usize) {
    let ctx = Context::new(BackendKind::Auto).expect("contexto");
    let opts = WindowOptions { title: "frame_bench tree".into(), size: size(1280.0, 800.0), resizable: true, ..Default::default() };
    let win = Window::new(&ctx, &opts).expect("janela");
    let theme = Theme::dark();
    let base = TextStyle { font: FontSpec::new(theme.typography.family, 400, false), size: theme.typography.sm, color: theme.foreground, wrap: true, max_lines: None };
    let scale = win.scale();
    let viewport = win.logical_size();
    let mut tree: Tree<T> = Tree::new();
    let mut anim = Animator::default();
    let mut images = ImageCache::new(&ctx);
    let mut pool = Some(DrawList::new());
    let n_roots = (nodes as u64).div_ceil(FANOUT + 1).max(1);
    let roots: Vec<NodeId> = (0..n_roots).collect();
    let kids = (0..n_roots).map(|r| (0..FANOUT).map(|k| n_roots + r * FANOUT + k).collect()).collect();
    let mut state = TreeState::new();
    state.set_expanded(roots.iter().copied());
    let v = T { tree: state, roots, kids };
    let list = TreeView::<T>::list_id("arvore");
    let (mut make, mut build, mut paint, mut submit, mut total, mut max_nodes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), 0);
    let (mut moved, mut last, mut first) = (0usize, 0.0f32, Duration::ZERO);
    for f in 0..frames + 10 {
        while win.poll_event().is_some() {}
        tree.scroll_to(list, (f * 37) as f32);
        let now = tree.scroll_offset(list);
        if f >= 10 && now != last {
            moved += 1;
        }
        last = now;
        let t0 = Instant::now();
        anim.begin();
        let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Default::default(), &mut anim);
        cx.load_tree_state(&tree, viewport);
        let root = tree_view(&v, &mut cx);
        drop(cx);
        anim.end();
        let tv = Instant::now();
        if f == 0 {
            first = tv - t0;
        }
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
        win.draw(theme.background, &list, false).expect("draw");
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
            max_nodes = max_nodes.max(tree.len());
        }
    }
    let rows = v.tree.cached_rows().map_or(0, |r| r.len());
    let p95 = {
        let mut t = total.clone();
        t.sort();
        t[t.len() * 95 / 100].as_secs_f64() * 1e3
    };
    println!("tree: offset final {last}, mudou em {moved} de {frames} frames medidos; achatamentos {} (primeiro frame com achatamento: {:.3} ms de elementos)", v.tree.flatten_count(), first.as_secs_f64() * 1e3);
    println!(
        "tree {rows} linhas, {frames} frames rolando: total {:.3} ms (p95 {p95:.3}; elementos {:.3}, árvore+layout {:.3}, pintura {:.3}, envio {:.3}) mediana, até {max_nodes} nós",
        median(&mut total),
        median(&mut make),
        median(&mut build),
        median(&mut paint),
        median(&mut submit),
    );
}

/// Modo `shaders=N`: só a draw list e o envio, sem árvore.
fn shader_bench(count: usize, frames: usize, kind: BackendKind, side: f32) {
    let ctx = Context::new(kind).expect("contexto");
    let opts = WindowOptions { title: "frame_bench shaders".into(), size: size(1280.0, 800.0), ..Default::default() };
    let win = Window::new(&ctx, &opts).expect("janela");
    let shader = Shader::wgsl("fn shade(p: ShadeInput) -> vec4<f32> { return param(0u) * p.uv.x; }").expect("wgsl");
    let gpu = ctx.shader(&shader).expect("shader");
    let (mut submit, mut calls) = (Vec::new(), 0);
    for f in 0..frames + 10 {
        while win.poll_event().is_some() {}
        let t0 = Instant::now();
        let mut list = DrawList::new();
        for i in 0..count {
            let rect = Rect::new((i % 100) as f32 * 12.0, (i / 100) as f32 * 12.0, side, side);
            let color = [(f % 60) as f32 / 60.0, i as f32 / count as f32, 0.5, 1.0];
            list.shader(&gpu, &ShaderDraw { rect, params: higanbana_gpui::params![color], ..Default::default() }).expect("shader");
        }
        let t1 = Instant::now();
        win.draw(Color::BLACK, &list, false).expect("draw");
        let t2 = Instant::now();
        while t0.elapsed() < Duration::from_micros(16_700) {
            std::hint::spin_loop();
        }
        if f >= 10 {
            submit.push(t2 - t1);
            calls = ctx.stats().draw_calls;
        }
    }
    println!("{count} shaders de {side} px, {frames} frames, {:?}: envio {:.3} ms mediana, {calls} desenhos", ctx.backend(), median(&mut submit));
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
    if let Some(n) = first.strip_prefix("shaders=") {
        let frames = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(200);
        let kind = match std::env::args().nth(3).as_deref() {
            Some("d3d11") => BackendKind::D3D11,
            Some("d3d12") => BackendKind::D3D12,
            Some("opengl") => BackendKind::OpenGL,
            Some("vulkan") => BackendKind::Vulkan,
            Some("wgpu") => BackendKind::Wgpu,
            _ => BackendKind::Auto,
        };
        let side = std::env::args().nth(4).and_then(|a| a.parse().ok()).unwrap_or(10.0);
        shader_bench(n.parse().expect("shaders"), frames, kind, side);
        return;
    }
    if let Some(n) = first.strip_prefix("tree=") {
        let frames = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(300);
        tree_bench(n.parse().expect("nós"), frames);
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
        win.draw(theme.background, &list, false).expect("draw");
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

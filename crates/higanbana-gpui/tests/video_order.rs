//! Ordem dos quadros na tela: toca um clipe com o número do quadro gravado em 10 blocos
//! de 128 px no topo (branco = bit 1) e confere que ele nunca volta. Precisa do clipe:
//! `HG_ORDER_CLIP=clip.mkv HG_ORDER_HWDEC=auto-copy cargo test --test video_order -- --ignored --nocapture`
#![cfg(windows)]
use higanbana_gpui::app::GpuMeasurer;
use higanbana_gpui::paint::{GpuCanvas, ImageCache};
use higanbana_gpui::prelude::*;
use higanbana_gpui::video::{Player, PlayerOptions};
use higanbana_gpui::{size, Context, DrawList, FontSpec, ObjectFit, TextStyle, Tree, Waker, Window};
use std::time::{Duration, Instant};

struct V;

#[test]
#[ignore = "precisa de um clipe numerado (HG_ORDER_CLIP)"]
fn quadros_nunca_voltam() {
    let clip = std::env::var("HG_ORDER_CLIP").expect("HG_ORDER_CLIP");
    let hwdec = std::env::var("HG_ORDER_HWDEC").unwrap_or("auto-copy".into());
    let gpu = std::env::var("HG_ORDER_GPU").map_or(true, |v| v != "0");
    let secs: u64 = std::env::var("HG_ORDER_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(38);
    let ctx = Context::new(BackendKind::D3D11).unwrap();
    let opts = WindowOptions { title: "ordem".into(), size: size(960.0, 540.0), resizable: false, ..Default::default() };
    let win = Window::new(&ctx, &opts).unwrap();
    let mut cache = ImageCache::new(&ctx);
    let mut o = PlayerOptions::default().gpu(gpu).set("hwdec", hwdec.as_str()).set("hwdec-extra-frames", "2");
    for kv in std::env::var("HG_ORDER_MPV").unwrap_or_default().split(',') {
        if let Some((k, v)) = kv.split_once('=') {
            o = o.set(k, v);
        }
    }
    let mut p = Player::with_options(Waker::noop(), o).expect("libmpv");
    p.load(&clip);
    let scale = win.scale();
    let base = TextStyle { font: FontSpec::default(), size: 14.0, color: Color::WHITE, wrap: true, max_lines: None };
    // Centro de cada bloco (vídeo 1920 → 960 lógicos).
    let pts: Vec<(u32, u32)> = (0..10).map(|i| (((i * 64 + 32) as f32 * scale) as u32, (32.0 * scale) as u32)).collect();
    let end = Instant::now() + Duration::from_secs(secs);
    let (mut last, mut seen, mut back) = (0u32, 0u32, Vec::new());
    while Instant::now() < end {
        let Some(src) = p.frame().or_else(|| p.frame_source()) else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        let mut tree = Tree::<V>::new();
        tree.rebuild(img(src).w(960.0).h(540.0).object_fit(ObjectFit::Fill), &base, win.logical_size(), &mut GpuMeasurer { ctx: &ctx, scale });
        cache.prepare(&tree);
        let mut list = DrawList::new();
        tree.paint(&mut GpuCanvas::new(&mut list, &ctx, &cache, scale));
        let px = win.present_and_read(Color::BLACK, &list, &pts).expect("present");
        let n = px.iter().enumerate().fold(0, |n, (i, c)| n | (u32::from((c >> 8) & 0xff > 128) << i));
        if n < last {
            back.push((p.state().position, last, n));
        }
        seen += u32::from(n != last);
        last = n;
        std::thread::sleep(Duration::from_millis(2));
    }
    println!("{clip} hwdec={hwdec} caminho={:?} distintos={seen} ultimo={last} voltas={}", p.render_path(), back.len());
    assert!(seen > 100, "o clipe não tocou");
    assert!(back.is_empty(), "quadro voltou (posição, antes, depois): {:?}", &back[..back.len().min(12)]);
}

//! Camadas de efeito desenhadas de verdade (D3D11), com leitura de pixel.
#![cfg(windows)]
use higanbana_gpui::anim::Animator;
use higanbana_gpui::app::GpuMeasurer;
use higanbana_gpui::components::{grain, inner_shadow, BorderBeam, Component};
use higanbana_gpui::paint::{GpuCanvas, ImageCache, ShaderCache};
use higanbana_gpui::prelude::*;
use higanbana_gpui::{point, size, Context, DrawList, Stats, TextStyle, Tree, Window};
use std::time::Instant;

/// Pinta `layer` sobre um card cinza de 100x100 no canto e lê `points` (px lógicos = físicos/escala).
fn shoot(layer: impl FnOnce(&mut RenderCx<'_, ()>) -> Element<()>, points: &[(f32, f32)]) -> Vec<u32> {
    let ctx = Context::new(BackendKind::D3D11).expect("contexto");
    let win = Window::new(&ctx, &WindowOptions { title: "efeitos".into(), size: size(200.0, 200.0), ..Default::default() }).expect("janela");
    let (theme, k) = (Theme::dark(), win.scale());
    let mut anim = Animator::default();
    anim.set_reduce_motion(true);
    let mut cx = RenderCx::new(&theme, BackendKind::D3D11, &[], Stats::default(), &mut anim);
    let layer = layer(&mut cx);
    let root = div().items_start().child(div().relative().size(100.0).bg(rgb(0x808080)).child(layer));
    let mut tree = Tree::new();
    tree.rebuild(root, &TextStyle::default(), win.logical_size(), &mut GpuMeasurer { ctx: &ctx, scale: k });
    let (images, mut shaders, mut list) = (ImageCache::new(&ctx), ShaderCache::new(&ctx), DrawList::new());
    shaders.prepare(&tree);
    let mut canvas = GpuCanvas::new(&mut list, &ctx, &images, k).with_shaders(&shaders);
    tree.paint_at(&mut canvas, Instant::now());
    assert!(canvas.error.is_none() && canvas.missed.is_empty());
    let px: Vec<_> = points.iter().map(|&(x, y)| ((x * k) as u32, (y * k) as u32)).collect();
    win.present_and_read(Color::BLACK, &list, &px).expect("quadro")
}

fn luma(c: u32) -> i32 {
    (((c >> 16) & 255) + ((c >> 8) & 255) + (c & 255)) as i32 / 3
}

#[test]
fn granulado_varia_em_volta_da_cor_do_fundo() {
    let points: Vec<_> = (0..200).map(|i| (5.0 + (i % 20) as f32 * 4.0, 5.0 + (i / 20) as f32 * 8.0)).collect();
    let v: Vec<i32> = shoot(|_| grain(0.2, 0.0), &points).into_iter().map(luma).collect();
    let mean = v.iter().sum::<i32>() / v.len() as i32;
    assert!((mean - 128).abs() < 8, "média {mean}: não clareia nem escurece");
    assert!(v.iter().min().unwrap() < &120 && v.iter().max().unwrap() > &136, "varia de um pixel a outro");
}

#[test]
fn sombra_interna_escurece_so_perto_da_borda_deslocada() {
    let v = shoot(|_| inner_shadow(Color::BLACK, 12.0, point(0.0, 6.0), 0.0), &[(50.0, 1.0), (50.0, 50.0), (50.0, 98.0)]);
    let v: Vec<i32> = v.into_iter().map(luma).collect();
    assert!(v[0] < 40, "topo escuro: {v:?}");
    assert_eq!(v[1], 128, "meio intacto");
    assert!(v[2] > v[0] + 40, "embaixo bem mais claro: {v:?}");
}

#[test]
fn borda_parada_contorna_o_card_inteiro() {
    let red = rgb(0xff0000);
    let v = shoot(|cx| BorderBeam::new().colors(red, red).width(3.0).glow(0.0).render(cx), &[(1.0, 50.0), (99.0, 50.0), (50.0, 1.0), (50.0, 98.5), (50.0, 50.0)]);
    assert_eq!(v, [0xff0000, 0xff0000, 0xff0000, 0xff0000, 0x808080]);
}

//! `hg_frame_draw`: quadro igual não é desenhado; quadro parecido redesenha só o que mudou e
//! fica idêntico ao desenhado inteiro.
#![cfg(windows)]
use higanbana_gpui_sys::*;
use std::ffi::{c_void, CString};
mod common;
use common::{Fixture, OK};

const CLEAR: hg_color = hg_color { r: 0.1, g: 0.1, b: 0.12, a: 1.0 };

/// Pixels capturados entre o submit e o end.
#[derive(Default)]
struct Shot(Vec<u32>);

unsafe extern "C" fn grab(user: *mut c_void, win: *mut hg_window) {
    let shot = unsafe { &mut *(user as *mut Shot) };
    let (mut w, mut h) = (0, 0);
    unsafe { hg__window_size(win, &mut w, &mut h) };
    shot.0 = vec![0; (w * h) as usize];
    assert_eq!(unsafe { hg__window_read_all(win, shot.0.as_mut_ptr(), shot.0.len()) }, OK);
}

fn draw(f: &Fixture) -> f32 {
    let mut drawn = -1.0;
    assert_eq!(unsafe { hg_frame_draw(f.win, CLEAR, f.dl, 0, &mut drawn) }, OK);
    drawn
}

/// Desenha pelo caminho com comparação e devolve (fração, pixels).
fn shoot(f: &Fixture) -> (f32, Vec<u32>) {
    let mut shot = Shot::default();
    unsafe { hg__window_on_submit(f.win, Some(grab), (&raw mut shot).cast()) };
    let drawn = draw(f);
    unsafe { hg__window_on_submit(f.win, None, std::ptr::null_mut()) };
    (drawn, shot.0)
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> hg_rect {
    hg_rect { x, y, w, h }
}

fn quad(x: f32, y: f32, w: f32, h: f32, c: [f32; 4], blur: f32) -> hg_quad {
    let fill = hg_color { r: c[0], g: c[1], b: c[2], a: c[3] };
    let none = hg_color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    let shadow = if blur > 0.0 { hg_color { r: 1.0, g: 0.0, b: 0.5, a: 0.8 } } else { none };
    hg_quad { rect: rect(x, y, w, h), fill, border: none, radius: [3.0; 4], border_width: 0.0, shadow_blur: blur, shadow }
}

#[test]
fn quadro_igual_nao_e_desenhado() {
    let f = Fixture::new();
    unsafe { hg_draw_quad(f.dl, &quad(10.0, 10.0, 40.0, 40.0, [1.0, 0.0, 0.0, 1.0], 0.0)) };
    assert_eq!(draw(&f), 1.0, "o primeiro é inteiro");
    assert_eq!((draw(&f), draw(&f)), (0.0, 0.0));
    // A mesma cena gravada de novo também é igual.
    unsafe { hg_draw_list_reset(f.dl) };
    unsafe { hg_draw_quad(f.dl, &quad(10.0, 10.0, 40.0, 40.0, [1.0, 0.0, 0.0, 1.0], 0.0)) };
    assert_eq!(draw(&f), 0.0);
    // Quem desenha por fora (begin/submit/end) ou invalida volta ao quadro inteiro.
    f.frame();
    assert_eq!(draw(&f), 1.0);
    unsafe { hg__window_invalidate(f.win) };
    assert_eq!(draw(&f), 1.0);
    unsafe { hg__window_inject_resize(f.win, 300, 200) };
    assert_eq!(draw(&f), 1.0);
}

#[test]
fn pouca_mudanca_redesenha_pouco() {
    let f = Fixture::new();
    let scene = |x: f32| unsafe {
        hg_draw_list_reset(f.dl);
        hg_draw_quad(f.dl, &quad(100.0, 100.0, 50.0, 50.0, [0.0, 1.0, 0.0, 1.0], 0.0));
        hg_draw_quad(f.dl, &quad(x, 10.0, 10.0, 10.0, [1.0, 0.0, 0.0, 1.0], 0.0));
    };
    let mut seen = Vec::new();
    for x in [10.0, 12.0, 14.0, 16.0] {
        scene(x);
        seen.push(draw(&f));
    }
    // O segundo ainda é inteiro: o outro buffer nunca foi desenhado.
    assert_eq!(seen[..2], [1.0, 1.0]);
    assert!(seen[2] > 0.0 && seen[2] < 0.02 && seen[3] < 0.02, "{seen:?}");
}

#[test]
fn imagem_atualizada_no_lugar_conta_como_mudanca() {
    let f = Fixture::new();
    let mut img = std::ptr::null_mut();
    let px = |v: u8| [v, v, v, 255].repeat(8 * 8);
    let white = hg_color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let d = hg_image_draw { rect: rect(5.0, 5.0, 8.0, 8.0), uv: rect(0.0, 0.0, 1.0, 1.0), tint: white, radius: [0.0; 4] };
    unsafe {
        assert_eq!(hg_image_create(f.ctx, 8, 8, px(255).as_ptr(), 32, &mut img), OK);
        hg_draw_image(f.dl, img, &d);
        assert_eq!((draw(&f), draw(&f)), (1.0, 0.0));
        assert_eq!(hg_image_update(img, px(90).as_ptr(), 32), OK);
        let (drawn, pixels) = shoot(&f);
        assert!(drawn > 0.0);
        assert_eq!(pixels[8 * 320 + 8] & 0xff, 90);
        hg_draw_list_reset(f.dl);
        hg_image_destroy(img);
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32 % n
    }
    fn unit(&mut self) -> f32 {
        self.next(1000) as f32 / 1000.0
    }
}

#[derive(Clone)]
enum Item {
    Quad(hg_quad),
    Text(String, f32, f32, f32, f32),
    Clip(hg_rect),
    Unclip,
    Layer,
}

fn random_item(r: &mut Rng) -> Item {
    let (x, y) = (r.unit() * 300.0 - 10.0, r.unit() * 220.0 - 10.0);
    match r.next(10) {
        0..=4 => {
            let blur = if r.next(3) == 0 { r.unit() * 12.0 } else { 0.0 };
            // Semitransparente: desenhar duas vezes o mesmo lugar apareceria.
            Item::Quad(quad(x, y, 4.0 + r.unit() * 60.0, 4.0 + r.unit() * 40.0, [r.unit(), r.unit(), r.unit(), 0.3 + r.unit() * 0.7], blur))
        }
        5..=7 => {
            let words = ["Frieren", "Ação — ÀÉÎ", "葬送の", "wavy fijgy", "█▌"];
            Item::Text(words[r.next(5) as usize].into(), 9.0 + r.unit() * 20.0, x, y, if r.next(3) == 0 { 50.0 } else { 0.0 })
        }
        8 => Item::Clip(rect(x, y, 30.0 + r.unit() * 150.0, 20.0 + r.unit() * 100.0)),
        _ => if r.next(2) == 0 { Item::Unclip } else { Item::Layer },
    }
}

fn record(f: &Fixture, font: hg_font_id, items: &[Item]) {
    let white = hg_color { r: 1.0, g: 0.9, b: 0.8, a: 0.9 };
    let mut depth = 0;
    unsafe { hg_draw_list_reset(f.dl) };
    for i in items {
        unsafe {
            match i {
                Item::Quad(q) => assert_eq!(hg_draw_quad(f.dl, q), OK),
                Item::Text(s, px, x, y, w) => assert_eq!(hg_draw_text(f.dl, font, *px, *x, *y, *w, white, s.as_ptr().cast(), s.len()), OK),
                Item::Clip(r) if depth < 8 => {
                    depth += 1;
                    assert_eq!(hg_push_clip(f.dl, *r), OK);
                }
                Item::Unclip if depth > 0 => {
                    depth -= 1;
                    hg_pop_clip(f.dl);
                }
                Item::Layer => assert_eq!(hg_draw_list_layer(f.dl), OK),
                _ => {}
            }
        }
    }
}

/// Sequências aleatórias de mudanças: cada quadro parcial tem de sair igual, pixel a pixel, ao
/// mesmo quadro desenhado inteiro.
#[test]
fn quadro_parcial_e_identico_ao_inteiro() {
    let (f, full) = (Fixture::new(), Fixture::new());
    let family = CString::new("Segoe UI").unwrap();
    let (mut font, mut font_full) = (0, 0);
    unsafe {
        assert_eq!(hg_font_load(f.ctx, family.as_ptr(), 400.0, 0, &mut font), OK);
        assert_eq!(hg_font_load(full.ctx, family.as_ptr(), 400.0, 0, &mut font_full), OK);
    }
    let mut partial = 0;
    for seed in 0..12 {
        let mut r = Rng(seed * 7919 + 1);
        let mut items: Vec<Item> = (0..25).map(|_| random_item(&mut r)).collect();
        for step in 0..25 {
            let at = r.next(items.len() as u32) as usize;
            match r.next(5) {
                0 => items.insert(at, random_item(&mut r)),
                1 if items.len() > 5 => drop(items.remove(at)),
                2 => items.swap(at, 0),
                3 => match &mut items[at] {
                    Item::Quad(q) => q.rect.x += 3.5,
                    Item::Text(_, _, x, _, _) => *x += 2.25,
                    _ => {}
                },
                _ => items[at] = random_item(&mut r),
            }
            record(&f, font, &items);
            let (drawn, a) = shoot(&f);
            record(&full, font_full, &items);
            unsafe { hg__window_invalidate(full.win) };
            let (_, b) = shoot(&full);
            if drawn == 0.0 {
                continue;
            }
            partial += u32::from(drawn < 1.0);
            let wrong = a.iter().zip(&b).position(|(x, y)| x != y);
            assert!(wrong.is_none(), "semente {seed}, passo {step}, fração {drawn}: pixel {:?}", wrong.map(|i| (i % 320, i / 320)));
        }
    }
    assert!(partial > 60, "só {partial} quadros parciais");
}

/// Mudança só fora da janela: a tela fica como estava (já saiu tudo na cor de fundo).
#[test]
fn mudanca_fora_da_janela_nao_apaga_a_tela() {
    let f = Fixture::new();
    for i in 0..8 {
        unsafe {
            hg_draw_list_reset(f.dl);
            hg_draw_quad(f.dl, &quad(10.0, 10.0, 40.0, 40.0, [1.0, 0.0, 0.0, 1.0], 0.0));
            hg_draw_quad(f.dl, &quad(-500.0 - i as f32, 10.0, 20.0, 20.0, [0.0, 1.0, 0.0, 1.0], 0.0));
        }
        let (drawn, pixels) = shoot(&f);
        if i == 0 {
            assert_eq!(drawn, 1.0);
        } else {
            assert_eq!((drawn, pixels.len()), (0.0, 0), "quadro {i}: nada visível mudou, nem apresenta");
        }
    }
    // A lista nova foi adotada: uma mudança visível depois continua certa.
    unsafe {
        hg_draw_list_reset(f.dl);
        hg_draw_quad(f.dl, &quad(10.0, 10.0, 40.0, 40.0, [0.0, 0.0, 1.0, 1.0], 0.0));
    }
    let (_, pixels) = shoot(&f);
    assert_eq!(pixels[30 * 320 + 30] & 0x00ff_ffff, 0x0000_00ff);
}

#[test]
fn fonte_somada_depois_redesenha_o_texto() {
    let f = Fixture::new();
    let family = CString::new("Noto Sans Georgian").unwrap();
    let mut id = 0;
    let white = hg_color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    unsafe {
        assert_eq!(hg_font_load(f.ctx, family.as_ptr(), 400.0, 0, &mut id), OK);
        assert_eq!(hg_draw_text(f.dl, id, 24.0, 5.0, 5.0, 0.0, white, c"Ola mundo".as_ptr(), 9), OK);
    }
    let (_, before) = shoot(&f);
    let path = CString::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../higanbana-desktop/fonts/NotoSansGeorgian-Regular.ttf")).unwrap();
    assert_eq!(unsafe { hg_font_add_file(f.ctx, path.as_ptr()) }, OK);
    let (drawn, after) = shoot(&f);
    assert_eq!(drawn, 1.0);
    assert!(before != after, "o texto sai com a fonte nova, não com a de reserva");
}

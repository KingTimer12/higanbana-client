//! Cache de texto moldado (Windows): o mesmo texto não passa pelo DirectWrite a cada frame,
//! o desenho é idêntico ao sem cache e a memória tem teto.
#![cfg(windows)]
use higanbana_gpui_sys::*;
use std::ffi::CString;
mod common;
use common::{Fixture, OK};

const WHITE: hg_color = hg_color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

fn font(f: &Fixture) -> hg_font_id {
    let family = CString::new("Segoe UI").unwrap();
    let mut id = 0;
    assert_eq!(unsafe { hg_font_load(f.ctx, family.as_ptr(), 400.0, 0, &mut id) }, OK);
    id
}

fn draw(f: &Fixture, font: hg_font_id, size: f32, x: f32, y: f32, w: f32, text: &str) {
    assert_eq!(unsafe { hg_draw_text(f.dl, font, size, x, y, w, WHITE, text.as_ptr().cast(), text.len()) }, OK);
}

fn stats(f: &Fixture) -> hg_stats {
    let mut s = unsafe { std::mem::zeroed() };
    unsafe { hg_context_stats(f.ctx, &mut s) };
    s
}

#[test]
fn texto_repetido_nao_e_moldado_de_novo() {
    let f = Fixture::new();
    let id = font(&f);
    draw(&f, id, 16.0, 10.0, 10.0, 0.0, "Frieren");
    draw(&f, id, 16.0, 10.0, 40.0, 120.0, "Frieren e a jornada depois do fim");
    f.frame();
    assert_eq!(stats(&f).shaped_texts, 2, "primeiro frame molda os dois");
    f.frame();
    assert_eq!(stats(&f).shaped_texts, 0, "nada mudou");
    // Mudar de lugar não molda de novo; largura, tamanho ou texto diferente sim.
    unsafe { hg_draw_list_reset(f.dl) };
    draw(&f, id, 16.0, 33.0, 12.0, 0.0, "Frieren");
    draw(&f, id, 16.0, 10.0, 40.0, 90.0, "Frieren e a jornada depois do fim");
    draw(&f, id, 17.0, 10.0, 90.0, 0.0, "Frieren");
    draw(&f, id, 16.0, 10.0, 120.0, 0.0, "Frierem");
    f.frame();
    assert_eq!(stats(&f).shaped_texts, 3);
}

/// Linhas `y0..y1` do backbuffer.
fn pixels(f: &Fixture, w: u32, y0: u32, y1: u32) -> Vec<u32> {
    let clear = hg_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    let mut out = Vec::new();
    unsafe {
        assert_eq!([hg_frame_begin(f.win, clear), hg_frame_submit(f.win, f.dl)], [OK; 2]);
        for y in (y0..y1).step_by(2) {
            for x in (0..w).step_by(2) {
                let mut p = 0;
                assert_eq!(hg__window_read_pixel(f.win, x, y, &mut p), OK);
                out.push(p);
            }
        }
        hg_frame_end(f.win, 0);
    }
    out
}

#[test]
fn desenho_igual_com_e_sem_cache() {
    let f = Fixture::new();
    let id = font(&f);
    // Posições fracionárias (subpixel em x, arredondamento da linha de base em y), quebra de
    // linha, fallback CJK e texto da direita para a esquerda.
    draw(&f, id, 15.5, 2.3, 1.4, 0.0, "Wavy Tá");
    draw(&f, id, 14.0, 1.75, 20.6, 60.0, "葬送 fim שלום ab");
    unsafe { hg__text_shape_cache(f.ctx, 0) };
    let plain = pixels(&f, 64, 0, 60);
    unsafe { hg__text_shape_cache(f.ctx, 1) };
    let miss = pixels(&f, 64, 0, 60);
    let hit = pixels(&f, 64, 0, 60);
    assert_eq!(stats(&f).shaped_texts, 0, "o último saiu do cache");
    assert!(plain.iter().filter(|p| **p & 0xff > 0x40).count() > 40, "há texto na área lida");
    assert!(plain == miss && miss == hit);
}

#[test]
fn memoria_tem_teto() {
    let f = Fixture::new();
    let id = font(&f);
    let body = "palavras bastante diferentes para encher o cache de texto moldado ".repeat(6);
    for frame in 0..40 {
        unsafe { hg_draw_list_reset(f.dl) };
        for i in 0..150 {
            draw(&f, id, 12.0, 0.0, 0.0, 200.0, &format!("{frame}-{i} {body}"));
        }
        assert_eq!(f.frame(), [OK; 3]);
        let bytes = stats(&f).shape_bytes;
        assert!(bytes > 0 && bytes <= 4 * 1024 * 1024, "{bytes} bytes no frame {frame}");
    }
}

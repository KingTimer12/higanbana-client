//! Partida do `App` de verdade (janela real).
#![cfg(windows)] // macOS: janelas só na thread principal
use higanbana_gpui::prelude::*;
use higanbana_gpui::{size, FrameImage};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

struct V;

impl View for V {
    fn render(&mut self, _: &mut RenderCx<'_, Self>) -> Element<Self> {
        div()
    }
}

/// O núcleo do app manda eventos antes de a janela abrir: não podem esperar o mouse mexer.
#[test]
fn mensagem_enviada_antes_da_janela_roda_sozinha() {
    let mut app = App::new();
    let mb = app.mailbox::<V>();
    assert!(mb.send(|_, cx| cx.quit()));
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(5));
        eprintln!("a mensagem ficou parada na fila");
        std::process::exit(101);
    });
    app.run(WindowOptions { title: "app_start".into(), ..Default::default() }, V).expect("app");
}

static SEEN: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Deferred {
    started: bool,
    asked: bool,
    done: bool,
}

impl View for Deferred {
    fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> {
        if !std::mem::replace(&mut self.started, true) {
            cx.defer(|_, cx| {
                // Os eventos da abertura já passaram quando o primeiro vence.
                cx.spawn_timer(Duration::from_millis(400), |v: &mut Self, cx| {
                    v.asked = true;
                    cx.notify();
                });
                cx.spawn_timer(Duration::from_millis(800), |_: &mut Self, cx| cx.quit());
            });
        }
        if self.done {
            SEEN.store(true, Ordering::SeqCst);
        }
        if std::mem::take(&mut self.asked) {
            cx.defer(|v: &mut Self, cx| {
                v.done = true;
                cx.notify();
            });
        }
        div()
    }
}

/// Um `cx.notify()` dentro de `cx.defer` não pode esperar o próximo evento da janela.
#[test]
fn o_que_o_render_adia_aparece_sem_evento() {
    App::new().run(WindowOptions { title: "app_defer".into(), ..Default::default() }, Deferred::default()).expect("app");
    assert!(SEEN.load(Ordering::SeqCst), "a tela ficou velha até o próximo evento");
}

static SHOT: std::sync::Mutex<Option<FrameImage>> = std::sync::Mutex::new(None);

#[derive(Default)]
struct Shot {
    started: bool,
    red: bool,
}

impl View for Shot {
    fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> {
        if !std::mem::replace(&mut self.started, true) {
            cx.defer(|_, cx| {
                cx.spawn_timer(Duration::from_millis(200), |v: &mut Self, cx| {
                    v.red = true;
                    cx.notify();
                    cx.capture_frame(|_: &mut Self, img, cx| {
                        *SHOT.lock().unwrap() = Some(img.expect("pixels"));
                        cx.quit();
                    });
                });
            });
        }
        div().size_full().bg(if self.red { rgb(0xff0000) } else { rgb(0x0000ff) })
    }
}

/// A captura já traz o que o handler mudou, do tamanho da janela, e vale o quadro inteiro.
#[test]
fn captura_o_quadro_com_a_mudanca_do_handler() {
    App::new().run(WindowOptions { title: "app_shot".into(), size: size(320.0, 200.0), ..Default::default() }, Shot::default()).expect("app");
    let img = SHOT.lock().unwrap().take().expect("a captura não chegou");
    assert!(img.width() >= 320 && img.height() >= 200, "{img:?}");
    assert!(img.rgba().chunks(4).all(|p| p == [255, 0, 0, 255]));
}

static TONES: std::sync::Mutex<Vec<Color>> = std::sync::Mutex::new(Vec::new());

#[derive(Default)]
struct Themed {
    started: bool,
}

impl View for Themed {
    fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> {
        let bg = cx.theme().background;
        let mut seen = TONES.lock().unwrap();
        if seen.last() != Some(&bg) {
            seen.push(bg);
        }
        if !std::mem::replace(&mut self.started, true) {
            cx.defer(|_, cx| {
                cx.set_reduce_motion(false);
                cx.spawn_timer(Duration::from_millis(100), |_: &mut Self, cx| cx.set_theme(Theme::light()));
                cx.spawn_timer(Duration::from_millis(900), |_: &mut Self, cx| cx.quit());
            });
        }
        div().size_full().bg(bg)
    }
}

/// `cx.set_theme` passa pelas cores intermediárias, como a troca de tema do sistema.
#[test]
fn set_theme_mistura_ate_o_tema_novo() {
    App::new().theme(Theme::dark()).run(WindowOptions { title: "app_theme".into(), ..Default::default() }, Themed::default()).expect("app");
    let seen = TONES.lock().unwrap();
    assert_eq!(seen.first(), Some(&Theme::dark().background));
    assert_eq!(seen.last(), Some(&Theme::light().background), "termina exato no tema pedido");
    assert!(seen.len() > 3, "trocou na hora: {seen:?}");
}

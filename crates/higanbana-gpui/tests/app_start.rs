//! Partida do `App` de verdade (janela real).
#![cfg(windows)] // macOS: janelas só na thread principal
use higanbana_gpui::prelude::*;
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

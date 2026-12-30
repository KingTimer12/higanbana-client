//! Partida do `App` de verdade (janela real).
#![cfg(windows)] // macOS: janelas só na thread principal
use higanbana_gpui::prelude::*;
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

//! Shaders do usuário desenhados de verdade no macOS: Metal e WGPU (que usa Metal por baixo),
//! mais a troca entre os dois com backdrop na tela. Sem o harness do libtest (`harness = false`):
//! o AppKit só cria janelas na thread principal. Mesmos casos de `shader_backends`/`shader_wgpu`.
//! Rodar: `cargo test -p higanbana-gpui --test shader_macos` (filtro opcional por nome).
#[cfg(target_os = "macos")]
mod shader_harness;

#[cfg(target_os = "macos")]
fn main() {
    use higanbana_gpui::prelude::*;
    use shader_harness::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    let filter: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let wanted = |name: &str| filter.is_empty() || filter.iter().any(|f| name.contains(f.as_str()));
    // O wgpu-hal não desenha em janela oculta (devolve Occluded antes do nextDrawable) e a leitura
    // de pixel precisa de quadro: sem janela visível (terminal por cima, outro Space) o WGPU pula.
    // O Metal do core desenha offscreen nesse caso e roda sempre.
    let wgpu_ok = window_shows_up();
    if !wgpu_ok {
        println!("aviso: a janela de teste não ficou visível; casos do WGPU pulados");
    }
    let mut cases: Vec<(String, Box<dyn Fn()>)> = Vec::new();
    let backends: &[(&str, BackendKind)] =
        if wgpu_ok { &[("metal", BackendKind::Metal), ("wgpu", BackendKind::Wgpu)] } else { &[("metal", BackendKind::Metal)] };
    for &(backend, kind) in backends {
        for &(name, case) in ALL_CASES {
            cases.push((format!("{backend}::{name}"), Box::new(move || case(kind))));
        }
    }
    if wgpu_ok {
        cases.push(("troca_de_backend_com_backdrop".into(), Box::new(|| {
            use BackendKind::*;
            case_backend_switch(Metal, &[Wgpu, Metal, Wgpu]);
        })));
    }

    let (mut passed, mut failed) = (0, Vec::new());
    for (name, run) in cases.iter().filter(|(n, _)| wanted(n)) {
        match catch_unwind(AssertUnwindSafe(run)) {
            Ok(()) => { passed += 1; println!("test {name} ... ok") }
            Err(_) => { failed.push(name.clone()); println!("test {name} ... FALHOU") }
        }
    }
    println!("\n{passed} ok; {} falharam", failed.len());
    if !failed.is_empty() {
        for f in &failed { println!("  {f}") }
        std::process::exit(1);
    }
}

/// Abre uma janela e dá até 2 s para o sistema mostrá-la (o primeiro quadro não ocluído).
#[cfg(target_os = "macos")]
fn window_shows_up() -> bool {
    use higanbana_gpui::prelude::*;
    use higanbana_gpui::{size, Context, DrawList, Window};
    let Ok(ctx) = Context::new(BackendKind::Metal) else { return false };
    let opts = WindowOptions { title: "probe".into(), size: size(64.0, 64.0), resizable: false, ..Default::default() };
    let Ok(win) = Window::new(&ctx, &opts) else { return false };
    let list = DrawList::new();
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(2) {
        while win.poll_event().is_some() {}
        if win.present(Color::BLACK, &list, false).is_ok() && !win.occluded() {
            return true;
        }
        let _ = win.wait_event_timeout(std::time::Duration::from_millis(50));
    }
    false
}

#[cfg(not(target_os = "macos"))]
fn main() {}

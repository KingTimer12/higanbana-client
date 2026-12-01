//! Movimento do produto: só para explicar uma mudança (algo entrou, saiu,
//! trocou de lugar), curto e sempre com saída para "reduzir movimento".
//!
//! As transições saem daqui (`transition`): com as animações do Windows
//! desligadas elas viram instantâneas.

use std::sync::OnceLock;
use std::time::Duration;

use higanbana_gpui::{Easing, Transition};

/// Entrada de superfícies pequenas (painéis, cartões, imagens).
pub const QUICK: Duration = Duration::from_millis(160);
/// Troca de tela e barras que entram na janela.
pub const BASE: Duration = Duration::from_millis(240);
/// Entrada em cascata de uma lista de cards: cada um sobe `RISE_DISTANCE` px e
/// aparece em `RISE`, começando `STAGGER_STEP` depois do anterior. A espera para
/// de crescer em `STAGGER_CAP` itens, para o fim de uma lista longa não demorar.
pub const RISE: Duration = Duration::from_millis(420);
pub const RISE_DISTANCE: f32 = 14.;
pub const STAGGER_STEP: Duration = Duration::from_millis(40);
pub const STAGGER_CAP: usize = 12;

/// Quanto a página nova desliza ao entrar (px), no sentido da navegação.
pub const PAGE_SHIFT: f32 = 16.;

/// Desacelera no fim: o movimento chega devagar ao lugar (curva do kit).
pub fn ease_out_cubic(t: f32) -> f32 {
    Easing::EaseOut.apply(t)
}

/// Desacelera passando um pouco do lugar e volta: algo que "desabrocha".
/// Passa de 1 por volta de 5 % no meio do caminho e termina exatamente em 1.
pub fn ease_out_back(t: f32) -> f32 {
    const C1: f32 = 1.2;
    const C3: f32 = C1 + 1.;
    let u = t.clamp(0., 1.) - 1.;
    1. + C3 * u.powi(3) + C1 * u.powi(2)
}

/// Transição de entrada com a curva do produto (instantânea se o sistema pede).
pub fn transition(duration: Duration) -> Transition {
    let d = if animations_enabled() { duration } else { Duration::ZERO };
    Transition::ms(d.as_millis() as u64).easing(Easing::EaseOut)
}

/// Quanto o item `index` espera antes de começar a subir.
pub fn stagger_delay(index: usize) -> Duration {
    STAGGER_STEP * index.min(STAGGER_CAP) as u32
}

/// Progresso (já com a curva) da entrada de um item que espera `delay` e sobe
/// em `RISE`, `elapsed` depois do começo da lista.
pub fn rise_progress(elapsed: Duration, delay: Duration) -> f32 {
    ease_out_cubic(elapsed.saturating_sub(delay).as_secs_f32() / RISE.as_secs_f32())
}

/// Entrada em cascata do item `index` (0→1 em `RISE`, esperando `stagger_delay`).
/// Use como opacidade e `top(RISE_DISTANCE * (1 - t))`.
pub fn rise<V: 'static>(cx: &mut higanbana_gpui::RenderCx<'_, V>, key: impl Into<higanbana_gpui::ElementId>, index: usize) -> f32 {
    let t = transition(RISE).delay(if animations_enabled() { stagger_delay(index).as_millis() as u64 } else { 0 });
    cx.animate_from(key, 0.0, 1.0, t)
}

/// "Mostrar animações no Windows" (Acessibilidade › Efeitos visuais) ou o inverso de
/// "Reduzir movimento" no macOS, lido uma vez.
pub fn animations_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(system_animations_enabled)
}

#[cfg(windows)]
fn system_animations_enabled() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let mut on: i32 = 1;
    // SAFETY: o ponteiro aponta para um BOOL vivo durante a chamada, como a API pede.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
    ok == 0 || on != 0
}

/// macOS: "Reduzir movimento" (Acessibilidade › Tela) desliga as animações.
#[cfg(target_os = "macos")]
fn system_animations_enabled() -> bool {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // SAFETY: NSWorkspace existe em todo app AppKit (o core já linka o Cocoa); os dois
    // métodos não recebem argumentos e devolvem objeto e BOOL.
    unsafe {
        let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        if ws.is_null() {
            return true;
        }
        let reduce: bool = msg_send![ws, accessibilityDisplayShouldReduceMotion];
        !reduce
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_animations_enabled() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_valores() {
        assert_eq!(QUICK, Duration::from_millis(160));
        assert_eq!(BASE, Duration::from_millis(240));
        assert_eq!(RISE, Duration::from_millis(420));
    }

    #[test]
    fn ease_out_starts_and_ends_in_place() {
        assert_eq!(ease_out_cubic(0.), 0.);
        assert_eq!(ease_out_cubic(1.), 1.);
        assert!(ease_out_cubic(0.5) > 0.5, "desacelera: passa da metade na metade do tempo");
        assert_eq!(ease_out_cubic(2.), 1.);
        assert!((ease_out_cubic(0.5) - 0.875).abs() < 1e-6, "mesma curva cúbica do kit");
    }

    #[test]
    fn stagger_spaces_items_and_stops_growing() {
        assert_eq!(stagger_delay(0), Duration::ZERO);
        assert_eq!(stagger_delay(1), Duration::from_millis(40));
        assert_eq!(stagger_delay(3), Duration::from_millis(120));
        assert_eq!(stagger_delay(STAGGER_CAP), stagger_delay(500), "lista longa não espera mais que o teto");
        assert!(stagger_delay(500) <= Duration::from_millis(500));
    }

    #[test]
    fn rise_waits_its_turn_then_finishes() {
        let delay = stagger_delay(2);
        assert_eq!(rise_progress(Duration::ZERO, delay), 0.);
        assert_eq!(rise_progress(delay, delay), 0., "parado durante a espera");
        let mid = rise_progress(delay + RISE / 2, delay);
        assert!(mid > 0.5 && mid < 1., "desacelera: {mid}");
        assert_eq!(rise_progress(delay + RISE, delay), 1.);
        assert_eq!(rise_progress(delay + RISE * 3, delay), 1.);
    }

    #[test]
    fn ease_out_back_overshoots_then_settles() {
        assert!(ease_out_back(0.).abs() < 1e-6);
        assert!((ease_out_back(1.) - 1.).abs() < 1e-6);
        let peak = (1..100).map(|i| ease_out_back(i as f32 / 100.)).fold(0., f32::max);
        assert!(peak > 1. && peak < 1.1, "passa um pouco do lugar: {peak}");
    }
}

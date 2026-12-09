//! Movimento suave do editor: easing e interpolação da rolagem até o cursor (função pura).
//!
//! A rolagem vive na árvore (sem `Animator`), então a animação é só `ScrollAnim`: origem,
//! destino e instante de início; o pintor consulta `at(now)` a cada quadro.
use std::time::{Duration, Instant};

/// Duração da rolagem suave até o cursor.
pub const SCROLL_MS: u64 = 140;

/// Ease-out cúbico: começa rápido e assenta devagar. `t` é preso a 0..1.
pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Valor entre `from` e `to` após `elapsed_ms` de uma animação de `dur_ms`.
pub fn eased(from: f32, to: f32, elapsed_ms: f32, dur_ms: f32) -> f32 {
    if dur_ms <= 0.0 {
        return to;
    }
    from + (to - from) * ease_out_cubic(elapsed_ms / dur_ms)
}

/// Animação da rolagem (x, y) de `from` até `to`, iniciada em `start`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollAnim {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub start: Instant,
}

impl ScrollAnim {
    /// Rolagem em `now`.
    pub fn at(&self, now: Instant) -> (f32, f32) {
        let ms = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0;
        (eased(self.from.0, self.to.0, ms, SCROLL_MS as f32), eased(self.from.1, self.to.1, ms, SCROLL_MS as f32))
    }

    /// Já chegou ao destino?
    pub fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= Duration::from_millis(SCROLL_MS)
    }

    /// Começa uma animação de `current` (o que está na tela) a `to`; `None` se a diferença
    /// é menor que meio pixel (nada a animar).
    pub fn start(current: (f32, f32), to: (f32, f32), now: Instant) -> Option<Self> {
        ((current.0 - to.0).abs() >= 0.5 || (current.1 - to.1).abs() >= 0.5).then_some(Self { from: current, to, start: now })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_vai_de_zero_a_um_e_e_monotono() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_out_cubic(2.0), 1.0);
        assert!(ease_out_cubic(0.5) > 0.5, "ease-out adianta o começo");
        let mut prev = 0.0;
        for i in 1..=10 {
            let v = ease_out_cubic(i as f32 / 10.0);
            assert!(v >= prev);
            prev = v;
        }
    }

    #[test]
    fn eased_interpola_e_termina_no_alvo() {
        assert_eq!(eased(10.0, 30.0, 0.0, 100.0), 10.0);
        assert_eq!(eased(10.0, 30.0, 100.0, 100.0), 30.0);
        assert_eq!(eased(10.0, 30.0, 500.0, 100.0), 30.0);
        assert_eq!(eased(10.0, 30.0, 1.0, 0.0), 30.0);
        assert!(eased(30.0, 10.0, 50.0, 100.0) < 30.0);
    }

    #[test]
    fn anim_de_rolagem_percorre_o_trajeto() {
        let t0 = Instant::now();
        let a = ScrollAnim::start((0.0, 0.0), (0.0, 100.0), t0).unwrap();
        assert_eq!(a.at(t0), (0.0, 0.0));
        assert!(!a.done(t0));
        let fim = t0 + Duration::from_millis(SCROLL_MS);
        assert_eq!(a.at(fim), (0.0, 100.0));
        assert!(a.done(fim));
        let meio = a.at(t0 + Duration::from_millis(SCROLL_MS / 2)).1;
        assert!(meio > 0.0 && meio < 100.0);
    }

    #[test]
    fn diferenca_minuscula_nao_anima() {
        assert!(ScrollAnim::start((5.0, 5.0), (5.2, 5.1), Instant::now()).is_none());
    }
}

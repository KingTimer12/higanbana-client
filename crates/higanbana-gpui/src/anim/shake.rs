//! Tremida de erro: seno amortecido puro (`offset(t)`), sem estado nem árvore.
//!
//! Usada pelo `PasswordInput` e por qualquer campo que queira "balançar" ao errar.
//! Quem desenha consulta `Shake::offset` a cada quadro e, enquanto `active`, pede
//! outro frame; com `reduce_motion` o deslocamento é sempre 0 (`offset_motion`).
use std::time::{Duration, Instant};

/// Duração da tremida de erro.
pub const SHAKE_DURATION: Duration = Duration::from_millis(500);
/// Amplitude inicial da tremida (px).
const SHAKE_AMPLITUDE: f32 = 8.0;
/// Frequência angular (rad/s) e amortecimento (1/s) do spring da tremida.
const SHAKE_OMEGA: f32 = 2.0 * std::f32::consts::PI * 9.0;
const SHAKE_DECAY: f32 = 9.0;

/// Deslocamento x da tremida `elapsed` depois do início: seno amortecido (spring
/// subamortecido saindo do repouso com velocidade). 0 fora da janela.
pub fn shake_offset(elapsed: Duration) -> f32 {
    if elapsed >= SHAKE_DURATION {
        return 0.0;
    }
    let t = elapsed.as_secs_f32();
    SHAKE_AMPLITUDE * (-SHAKE_DECAY * t).exp() * (SHAKE_OMEGA * t).sin()
}

/// Uma tremida em andamento (ou nenhuma). Guarde na view e consulte no render.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shake {
    start: Option<Instant>,
}

impl Shake {
    /// Dispara (ou reinicia) a tremida em `now`.
    pub fn start(&mut self, now: Instant) {
        self.start = Some(now);
    }

    /// Deslocamento em `now` e se ainda está tremendo. Em repouso: `(0.0, false)`.
    pub fn at(&self, now: Instant) -> (f32, bool) {
        match self.start {
            Some(at) => {
                let e = now.saturating_duration_since(at);
                (shake_offset(e), e < SHAKE_DURATION)
            }
            None => (0.0, false),
        }
    }

    /// Como `at`, respeitando `reduce_motion`: ligado, nunca desloca nem pede frames.
    pub fn at_motion(&self, now: Instant, reduce_motion: bool) -> (f32, bool) {
        if reduce_motion {
            (0.0, false)
        } else {
            self.at(now)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_zero_nas_pontas_e_decai() {
        assert_eq!(shake_offset(Duration::ZERO), 0.0);
        assert_eq!(shake_offset(SHAKE_DURATION), 0.0);
        let pico = |a: u64, b: u64| (a..b).map(|ms| shake_offset(Duration::from_millis(ms)).abs()).fold(0.0, f32::max);
        assert!(pico(1, 100) > 2.0 && pico(400, 500) < pico(1, 100) / 4.0);
    }

    #[test]
    fn repouso_nao_pede_frames() {
        assert_eq!(Shake::default().at(Instant::now()), (0.0, false));
    }

    #[test]
    fn ativa_so_dentro_da_janela() {
        let t0 = Instant::now();
        let mut s = Shake::default();
        s.start(t0);
        let (dx, ativo) = s.at(t0 + Duration::from_millis(20));
        assert!(ativo && dx != 0.0);
        assert_eq!(s.at(t0 + SHAKE_DURATION), (0.0, false));
    }

    #[test]
    fn reduce_motion_nao_desloca() {
        let t0 = Instant::now();
        let mut s = Shake::default();
        s.start(t0);
        assert_eq!(s.at_motion(t0 + Duration::from_millis(20), true), (0.0, false));
        assert!(s.at_motion(t0 + Duration::from_millis(20), false).1);
    }
}

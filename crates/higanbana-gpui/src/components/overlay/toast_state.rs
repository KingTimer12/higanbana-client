//! Lógica pura dos toasts, testável sem árvore: prazo pausável (hover/arraste),
//! decisão de dispensa por arraste (distância ou velocidade) e posição na pilha.
use std::time::{Duration, Instant};

/// Arrastar além disso (px) dispensa o toast.
pub const DISMISS_DISTANCE: f32 = 96.0;
/// Velocidade horizontal (px/s) que dispensa um arraste curto, desde que na mesma direção.
pub const DISMISS_VELOCITY: f32 = 600.0;
/// Deslocamento mínimo (px) para a velocidade valer (evita dispensar num toque).
pub const DISMISS_MIN_DRAG: f32 = 12.0;
/// Espaço entre toasts empilhados (px).
pub const STACK_GAP: f32 = 8.0;
/// Altura presumida de um toast ainda não medido (px).
pub const FALLBACK_HEIGHT: f32 = 64.0;

/// Prazo de vencimento que pode ser congelado e retomado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Deadline {
    expires: Instant,
    /// Tempo que sobrava quando congelou; `Some` = pausado (não vence).
    frozen: Option<Duration>,
}

impl Deadline {
    pub fn new(now: Instant, duration: Duration) -> Self {
        Self { expires: now + duration, frozen: None }
    }

    /// Ainda vivo em `now`? Pausado nunca vence.
    pub fn alive(&self, now: Instant) -> bool {
        self.frozen.is_some() || self.expires > now
    }

    /// Tempo restante; `None` enquanto pausado.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        if self.frozen.is_some() {
            return None;
        }
        Some(self.expires.saturating_duration_since(now))
    }

    /// Instante de vencimento a agendar; `None` se pausado.
    pub fn wake_at(&self) -> Option<Instant> {
        if self.frozen.is_some() { None } else { Some(self.expires) }
    }

    /// Congela o prazo. `at_least` evita congelar já dentro do fade de saída:
    /// o que sobra volta a ser, no mínimo, esse valor.
    pub fn pause(&mut self, now: Instant, at_least: Duration) {
        if self.frozen.is_none() {
            self.frozen = Some(self.expires.saturating_duration_since(now).max(at_least));
        }
    }

    /// Retoma de onde parou.
    pub fn resume(&mut self, now: Instant) {
        if let Some(left) = self.frozen.take() {
            self.expires = now + left;
        }
    }

    /// Força o vencimento para `now + left` (dispensa animada) e descongela.
    pub fn expire_in(&mut self, now: Instant, left: Duration) {
        self.frozen = None;
        self.expires = now + left;
    }
}

/// Resultado de soltar um arraste.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragEnd {
    /// Dispensa para o lado `dir` (-1.0 esquerda, 1.0 direita).
    Dismiss(f32),
    /// Não passou do limiar: volta elástico ao lugar.
    SpringBack,
}

/// Decide o fim de um arraste horizontal por distância (`dx`) ou velocidade (`vx`, px/s).
pub fn drag_end(dx: f32, vx: f32) -> DragEnd {
    let dir = if dx < 0.0 { -1.0 } else { 1.0 };
    let far = dx.abs() >= DISMISS_DISTANCE;
    let fast = dx.abs() >= DISMISS_MIN_DRAG && vx.abs() >= DISMISS_VELOCITY && vx.signum() == dx.signum();
    if far || fast { DragEnd::Dismiss(dir) } else { DragEnd::SpringBack }
}

/// Opacidade durante o arraste: some conforme se afasta.
pub fn drag_opacity(dx: f32) -> f32 {
    (1.0 - dx.abs() / (DISMISS_DISTANCE * 2.5)).clamp(0.2, 1.0)
}

/// Estimador de arraste: deslocamento e velocidade suavizada.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DragTracker {
    start_x: f32,
    last_x: f32,
    last_at: Instant,
    pub dx: f32,
    pub vx: f32,
}

impl DragTracker {
    pub fn new(x: f32, now: Instant) -> Self {
        Self { start_x: x, last_x: x, last_at: now, dx: 0.0, vx: 0.0 }
    }

    /// Ponteiro em `x` no instante `now`.
    pub fn update(&mut self, x: f32, now: Instant) {
        let dt = now.saturating_duration_since(self.last_at).as_secs_f32();
        if dt > 0.0 {
            let inst = (x - self.last_x) / dt;
            self.vx = if self.vx == 0.0 { inst } else { self.vx * 0.4 + inst * 0.6 };
            self.last_x = x;
            self.last_at = now;
        }
        self.dx = x - self.start_x;
    }

    /// Solta em `now`: um ponteiro parado antes de soltar zera a velocidade.
    pub fn end(&self, now: Instant) -> DragEnd {
        let idle = now.saturating_duration_since(self.last_at) > Duration::from_millis(100);
        drag_end(self.dx, if idle { 0.0 } else { self.vx })
    }
}

/// Deslocamento vertical (px, para baixo) de um toast cuja posição animada é `anim_slot`
/// e a de repouso é `slot`: sai da posição antiga e a mola o leva a 0.
pub fn stack_offset(slot: f32, anim_slot: f32, stride: f32) -> f32 {
    (slot - anim_slot) * stride
}

/// Passo de um slot da pilha: altura do toast mais o espaço.
pub fn stack_stride(height: Option<f32>) -> f32 {
    height.filter(|h| *h > 0.0).unwrap_or(FALLBACK_HEIGHT) + STACK_GAP
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn deadline_pause_freezes_and_resume_restores_remaining() {
        let t0 = Instant::now();
        let mut d = Deadline::new(t0, ms(1000));
        d.pause(t0 + ms(400), Duration::ZERO);
        assert!(d.alive(t0 + ms(5000)), "pausado não vence");
        assert_eq!(d.wake_at(), None);
        assert_eq!(d.remaining(t0), None);
        d.resume(t0 + ms(3000));
        assert_eq!(d.remaining(t0 + ms(3000)), Some(ms(600)));
        assert!(d.alive(t0 + ms(3599)));
        assert!(!d.alive(t0 + ms(3600)));
    }

    #[test]
    fn deadline_pause_inside_fade_keeps_minimum() {
        let t0 = Instant::now();
        let mut d = Deadline::new(t0, ms(1000));
        d.pause(t0 + ms(950), ms(150));
        d.resume(t0 + ms(2000));
        assert_eq!(d.remaining(t0 + ms(2000)), Some(ms(150)));
    }

    #[test]
    fn deadline_double_pause_and_resume_are_idempotent() {
        let t0 = Instant::now();
        let mut d = Deadline::new(t0, ms(1000));
        d.resume(t0 + ms(100));
        assert_eq!(d.remaining(t0 + ms(100)), Some(ms(900)));
        d.pause(t0 + ms(200), Duration::ZERO);
        d.pause(t0 + ms(700), Duration::ZERO);
        d.resume(t0 + ms(800));
        assert_eq!(d.remaining(t0 + ms(800)), Some(ms(800)));
    }

    #[test]
    fn drag_end_by_distance_and_velocity() {
        assert_eq!(drag_end(100.0, 0.0), DragEnd::Dismiss(1.0));
        assert_eq!(drag_end(-100.0, 0.0), DragEnd::Dismiss(-1.0));
        assert_eq!(drag_end(40.0, 0.0), DragEnd::SpringBack);
        assert_eq!(drag_end(40.0, 900.0), DragEnd::Dismiss(1.0), "curto mas rápido");
        assert_eq!(drag_end(40.0, -900.0), DragEnd::SpringBack, "rápido para o lado oposto");
        assert_eq!(drag_end(4.0, 2000.0), DragEnd::SpringBack, "toque não dispensa");
    }

    #[test]
    fn tracker_measures_offset_and_velocity() {
        let t0 = Instant::now();
        let mut d = DragTracker::new(100.0, t0);
        d.update(130.0, t0 + ms(50));
        assert_eq!(d.dx, 30.0);
        assert!((d.vx - 600.0).abs() < 1.0);
        assert_eq!(d.end(t0 + ms(60)), DragEnd::Dismiss(1.0));
        assert_eq!(d.end(t0 + ms(500)), DragEnd::SpringBack, "parou antes de soltar");
    }

    #[test]
    fn drag_opacity_fades_but_stays_visible() {
        assert_eq!(drag_opacity(0.0), 1.0);
        assert!(drag_opacity(100.0) < 1.0);
        assert_eq!(drag_opacity(-10_000.0), 0.2);
    }

    #[test]
    fn stack_offset_starts_at_old_slot_and_ends_at_zero() {
        let stride = stack_stride(Some(56.0));
        assert_eq!(stride, 56.0 + STACK_GAP);
        assert_eq!(stack_offset(1.0, 0.0, stride), stride, "empurrado para cima: começa embaixo");
        assert_eq!(stack_offset(1.0, 1.0, stride), 0.0);
        assert_eq!(stack_offset(1.0, 2.0, stride), -stride, "o de cima desce quando um sai");
        assert_eq!(stack_stride(None), FALLBACK_HEIGHT + STACK_GAP);
    }
}

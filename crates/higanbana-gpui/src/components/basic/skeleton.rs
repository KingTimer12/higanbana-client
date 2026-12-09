//! Skeleton do shadcn: bloco `muted` arredondado com brilho varrendo (shader WGSL).
//!
//! O shimmer é um shader `animated(true)` (`skeleton.wgsl`, traduzido uma vez por thread). Sem a
//! feature `shaders` (ou se a tradução falhar) cai na pulsação de opacidade por tween. Com
//! `reduce_motion` fica um bloco `muted` parado, sem tween, shader nem redraw agendado.
//!
//! Custo: só pede frames enquanto é renderizado. Saiu da árvore, ninguém mais
//! consulta o tween (o `Animator` o descarta) e o app volta a dormir.
use super::Component;
use crate::anim::{Easing, Transition};
use crate::cx::RenderCx;
use crate::color::Color;
use crate::element::{div, Element, ElementId};
use crate::gfx::{Shader, ShaderParams};
use crate::style::{Length, Styled};
use std::time::Duration;

/// Meio ciclo da pulsação (1 -> 0.5 ou 0.5 -> 1), como `animate-pulse` (2 s o ciclo).
pub const PULSE_MS: u64 = 1000;
/// Quadros por segundo do pulso.
pub const PULSE_FPS: u16 = 24;

/// Período do brilho do shader (s), largura da faixa (fração do bloco) e inclinação.
pub const SHIMMER_PERIOD: f32 = 1.6;
const SHIMMER_WIDTH: f32 = 0.35;
const SHIMMER_SLANT: f32 = 0.35;

thread_local! {
    /// Traduzido uma vez por thread; `animated(true)` faz o laço repintar enquanto aparece.
    static SHIMMER: Option<Shader> = Shader::wgsl(include_str!("skeleton.wgsl")).ok().map(|s| s.animated(true));
}

/// Como o esqueleto se move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkeletonMotion {
    /// Brilho por shader.
    Shimmer,
    /// Pulsação de opacidade por tween (sem shader).
    Pulse,
    /// Parado (`reduce_motion`).
    Still,
}

/// Escolhe o movimento: parado com `reduce_motion`; senão shader, se houver, senão pulso.
pub fn motion_for(reduce_motion: bool, has_shader: bool) -> SkeletonMotion {
    if reduce_motion {
        SkeletonMotion::Still
    } else if has_shader {
        SkeletonMotion::Shimmer
    } else {
        SkeletonMotion::Pulse
    }
}

/// `params` do shader: base, brilho (alfa = intensidade) e `(período, largura, inclinação)`.
pub fn shimmer_params(base: Color, glow: Color) -> ShaderParams {
    let mut p: ShaderParams = [[0.0; 4]; 16];
    p[0] = base.into();
    p[1] = glow.into();
    p[2] = [SHIMMER_PERIOD, SHIMMER_WIDTH, SHIMMER_SLANT, 0.0];
    p
}

/// `Skeleton::new("capa").w(120.0).h(20.0)`; o `id` mantém a fase entre frames.
pub struct Skeleton {
    id: ElementId,
    width: Length,
    height: Length,
    round: bool,
    force_pulse: bool,
}

impl Skeleton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), width: Length::Auto, height: Length::Auto, round: false, force_pulse: false }
    }

    pub fn w(mut self, l: impl Into<Length>) -> Self {
        self.width = l.into();
        self
    }

    pub fn h(mut self, l: impl Into<Length>) -> Self {
        self.height = l.into();
        self
    }

    /// Força a pulsação de opacidade por tween, sem shader (o fallback sem a feature `shaders`).
    pub fn pulse(mut self) -> Self {
        self.force_pulse = true;
        self
    }

    /// Círculo (placeholder de avatar).
    pub fn rounded_full(mut self) -> Self {
        self.round = true;
        self
    }
}

/// Alvo da metade atual do ciclo, derivado do relógio (todos pulsam em fase).
fn pulse_target(now: std::time::Instant) -> f32 {
    let epoch = *EPOCH.get_or_init(std::time::Instant::now);
    let half = now.saturating_duration_since(epoch).as_millis() / PULSE_MS as u128;
    if half.is_multiple_of(2) { 0.5 } else { 1.0 }
}

static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

impl<V> Component<V> for Skeleton {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let shader = if self.force_pulse { None } else { SHIMMER.with(|s| s.clone()) };
        let motion = motion_for(cx.reduce_motion(), shader.is_some());
        let theme = cx.theme().clone();
        let radius = if self.round { 9999.0 } else { theme.radius - 2.0 };
        let block = div().w(self.width).h(self.height).rounded(radius);
        match (motion, shader) {
            (SkeletonMotion::Shimmer, Some(s)) => block.shader(&s, shimmer_params(theme.muted, theme.muted_foreground.alpha(0.18))),
            (SkeletonMotion::Pulse, _) => {
                let target = pulse_target(cx.now());
                // Pulso lento: 24 quadros/s bastam e poupam CPU (listas com vários esqueletos).
                let tr = Transition::new(Duration::from_millis(PULSE_MS), Easing::EaseInOut).fps(PULSE_FPS);
                let opacity = cx.animate_from(self.id, 1.0, target, tr);
                cx.request_redraw_in(Duration::from_millis(1000 / PULSE_FPS as u64));
                block.bg(theme.muted).opacity(opacity)
            }
            _ => block.bg(theme.muted),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movimento_respeita_reduce_motion_e_fallback() {
        assert_eq!(motion_for(true, true), SkeletonMotion::Still);
        assert_eq!(motion_for(true, false), SkeletonMotion::Still);
        assert_eq!(motion_for(false, true), SkeletonMotion::Shimmer);
        assert_eq!(motion_for(false, false), SkeletonMotion::Pulse);
    }

    #[test]
    fn params_levam_base_brilho_e_ciclo() {
        let (b, g) = (crate::rgb(0x112233), crate::rgb(0xffffff).alpha(0.2));
        let p = shimmer_params(b, g);
        assert_eq!(p[0], <[f32; 4]>::from(b));
        assert_eq!(p[1], <[f32; 4]>::from(g));
        assert_eq!(p[2][0], SHIMMER_PERIOD);
    }

    fn render_com(reduce: bool, pulse: bool) -> (crate::Element<()>, Option<std::time::Instant>, bool) {
        let mut anim = crate::anim::Animator::default();
        anim.set_reduce_motion(reduce);
        let theme = crate::Theme::dark();
        let mut cx: crate::RenderCx<'_, ()> = crate::RenderCx::new(&theme, crate::BackendKind::Auto, &[], crate::Stats::default(), &mut anim);
        let sk = Skeleton::new("s").w(10.0).h(10.0);
        let e = (if pulse { sk.pulse() } else { sk }).render(&mut cx);
        let wake = cx.wake;
        drop(cx);
        (e, wake, anim.is_active())
    }

    #[test]
    fn reduce_motion_fica_estatico_sem_tween_shader_nem_redraw() {
        for pulse in [false, true] {
            let (e, wake, active) = render_com(true, pulse);
            assert!(e.style.shader.is_none() && wake.is_none() && !active, "pulse={pulse}");
            assert_eq!(e.style.background, Some(crate::Theme::dark().muted));
            assert_eq!(e.style.opacity, 1.0);
        }
    }

    #[cfg(feature = "shaders")]
    #[test]
    fn com_shader_o_fundo_e_o_shader_animado_sem_tween() {
        let (e, wake, active) = render_com(false, false);
        let fill = e.style.shader.as_ref().expect("shader do shimmer");
        assert!(fill.shader.is_animated());
        assert!(wake.is_none() && !active, "o laço repinta por conta do shader animado");
    }

    #[cfg(feature = "shaders")]
    #[test]
    fn shader_do_skeleton_traduz_e_e_animado() {
        let s = Shader::wgsl(include_str!("skeleton.wgsl")).expect("WGSL válido");
        assert!(s.animated(true).is_animated());
    }
}

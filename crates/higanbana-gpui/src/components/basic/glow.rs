//! Brilho de um botão de execução (`Button::glow`, `IconButton::glow`): uma faixa de luz por
//! shader WGSL (`glow.wgsl`, traduzido uma vez por thread) cruzando o botão, mais uma aura de
//! sombra na cor da variante.
//!
//! Só anima enquanto o botão está habilitado e aparece. Sem a feature `shaders` (ou se a tradução
//! falhar) fica só a aura estática; com `reduce_motion` também, sem shader nem redraw.
use super::variant_style::VariantColors;
use crate::color::Color;
use crate::element::Element;
use crate::gfx::{Shader, ShaderParams};
use crate::style::Styled;
use crate::theme::Theme;

/// Período do brilho (s), largura da faixa (fração do botão), inclinação e fração em movimento.
pub const GLOW_PERIOD: f32 = 2.4;
const GLOW_WIDTH: f32 = 0.45;
const GLOW_SLANT: f32 = 0.5;
const GLOW_MOVING: f32 = 0.55;
/// Desfoque da aura de sombra.
const AURA_BLUR: f32 = 10.0;

thread_local! {
    static GLOW: Option<Shader> = Shader::wgsl(include_str!("glow.wgsl")).ok().map(|s| s.animated(true));
}

/// O que o botão com `.glow(true)` mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlowMode {
    /// Sem brilho (desligado ou botão desabilitado).
    Off,
    /// Faixa de luz animada por shader, mais a aura.
    Shine,
    /// Só a aura estática (`reduce_motion` ou sem shader).
    Aura,
}

/// Escolhe o brilho: nada se desligado ou desabilitado; aura parada com `reduce_motion` ou sem shader.
pub fn glow_mode(glow: bool, disabled: bool, reduce_motion: bool, has_shader: bool) -> GlowMode {
    if !glow || disabled {
        GlowMode::Off
    } else if reduce_motion || !has_shader {
        GlowMode::Aura
    } else {
        GlowMode::Shine
    }
}

/// Cor da aura: o fundo da variante, ou `primary` quando ela é transparente (ghost).
pub fn aura_color(theme: &Theme, c: &VariantColors) -> Color {
    let base = if c.bg.a > 0.3 { c.bg } else { theme.primary };
    base.alpha(0.45)
}

/// `params` do shader: base, brilho (alfa = intensidade) e `(período, largura, inclinação, fração)`.
pub fn glow_params(base: Color, shine: Color) -> ShaderParams {
    let mut p: ShaderParams = [[0.0; 4]; 16];
    p[0] = base.into();
    p[1] = shine.into();
    p[2] = [GLOW_PERIOD, GLOW_WIDTH, GLOW_SLANT, GLOW_MOVING];
    p
}

/// Aplica o brilho ao botão `e` (fundo/sombra), segundo o modo.
pub(super) fn apply<V>(e: Element<V>, theme: &Theme, c: &VariantColors, glow: bool, disabled: bool, reduce_motion: bool) -> Element<V> {
    let shader = if glow { GLOW.with(|s| s.clone()) } else { None };
    match (glow_mode(glow, disabled, reduce_motion, shader.is_some()), shader) {
        (GlowMode::Shine, Some(s)) => e.shadow(aura_color(theme, c), AURA_BLUR).shader(&s, glow_params(c.bg, c.fg.alpha(0.35))),
        (GlowMode::Aura, _) => e.shadow(aura_color(theme, c), AURA_BLUR),
        _ => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::basic::variant_colors;
    use crate::components::Variant;

    #[test]
    fn modo_respeita_desligado_desabilitado_reduce_e_fallback() {
        assert_eq!(glow_mode(false, false, false, true), GlowMode::Off);
        assert_eq!(glow_mode(true, true, false, true), GlowMode::Off);
        assert_eq!(glow_mode(true, false, true, true), GlowMode::Aura);
        assert_eq!(glow_mode(true, false, false, false), GlowMode::Aura);
        assert_eq!(glow_mode(true, false, false, true), GlowMode::Shine);
    }

    #[test]
    fn aura_usa_a_cor_da_variante_ou_primary() {
        let t = Theme::dark();
        let solid = variant_colors(&t, Variant::Default);
        assert_eq!(aura_color(&t, &solid), solid.bg.alpha(0.45));
        let ghost = variant_colors(&t, Variant::Ghost);
        assert_eq!(aura_color(&t, &ghost), t.primary.alpha(0.45));
    }

    #[test]
    fn params_levam_base_brilho_e_ciclo() {
        let (b, g) = (crate::rgb(0x112233), crate::rgb(0xffffff).alpha(0.3));
        let p = glow_params(b, g);
        assert_eq!(p[0], <[f32; 4]>::from(b));
        assert_eq!(p[1], <[f32; 4]>::from(g));
        assert_eq!(p[2][0], GLOW_PERIOD);
    }

    #[cfg(feature = "shaders")]
    #[test]
    fn shader_do_brilho_traduz_e_e_animado() {
        let s = Shader::wgsl(include_str!("glow.wgsl")).expect("WGSL válido");
        assert!(s.animated(true).is_animated());
    }
}

#[cfg(test)]
mod tests_render {
    use crate::anim::Animator;
    use crate::components::basic::{Button, Component, IconButton};
    use crate::element::Element;

    fn botao(reduce: bool, glow: bool, disabled: bool, icon: bool) -> Element<()> {
        let mut anim = Animator::default();
        anim.set_reduce_motion(reduce);
        let theme = crate::Theme::dark();
        let mut cx: crate::RenderCx<'_, ()> = crate::RenderCx::new(&theme, crate::BackendKind::Auto, &[], crate::Stats::default(), &mut anim);
        if icon {
            IconButton::new("r", "play").glow(glow).disabled(disabled).render(&mut cx)
        } else {
            Button::new("r", "Run").glow(glow).disabled(disabled).render(&mut cx)
        }
    }

    #[test]
    fn parado_ou_sem_glow_nao_usa_shader() {
        for icon in [false, true] {
            assert!(botao(true, true, false, icon).style.shader.is_none(), "reduce_motion, icon={icon}");
            assert!(botao(false, false, false, icon).style.shader.is_none());
            assert!(botao(false, true, true, icon).style.shader.is_none(), "desabilitado");
            assert!(botao(true, true, false, icon).style.shadow.is_some(), "aura estática");
        }
    }

    #[cfg(feature = "shaders")]
    #[test]
    fn com_glow_o_shader_e_animado() {
        for icon in [false, true] {
            let e = botao(false, true, false, icon);
            assert!(e.style.shader.as_ref().expect("shader").shader.is_animated());
        }
    }
}

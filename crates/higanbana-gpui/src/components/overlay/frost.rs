//! Fundo desfocado ("vidro fosco") do `Command` e dos diálogos (`.backdrop_blur(true)`): o painel
//! vira um shader WGSL (`frost.wgsl`) que lê o backdrop com `backdrop_blur` e o tinge com a cor do
//! tema. Não anima, então `reduce_motion` não muda nada.
//!
//! Limites do backdrop: só `rect +- 64 px` físicos é copiado e o raio é preso a esse valor; acima
//! de ~20 px aparecem "fantasmas" em traços finos, por isso o padrão é [`FROST_RADIUS`]. O desfoque
//! é do que está sob o painel; borrar a janela inteira atrás do modal exigiria um scrim por shader
//! no core (o `backdrop` do overlay é só uma cor).
//!
//! Sem a feature `shaders` (ou se a tradução falhar) o painel fica como antes, com o fundo sólido.
use crate::color::Color;
use crate::element::Element;
use crate::gfx::{Shader, ShaderParams};
use crate::style::Styled;

/// Raio padrão do desfoque, em px lógicos (abaixo do limite de ~20 px sem fantasmas).
pub const FROST_RADIUS: f32 = 12.0;
/// Força da tinta sobre o desfoque: o painel continua legível sobre qualquer fundo.
pub const FROST_TINT: f32 = 0.78;

thread_local! {
    static FROST: Option<Shader> = Shader::wgsl(include_str!("frost.wgsl")).ok().map(|s| s.backdrop(true));
}

/// O painel usa o shader? Só com `.backdrop_blur(true)` e shader traduzido.
pub fn frost_active(enabled: bool, has_shader: bool) -> bool {
    enabled && has_shader
}

/// `params` do shader: tinta (a cor do painel com alfa [`FROST_TINT`]) e raio.
pub fn frost_params(panel: Color, radius: f32) -> ShaderParams {
    let mut p: ShaderParams = [[0.0; 4]; 16];
    p[0] = panel.alpha(FROST_TINT).into();
    p[1] = [radius.clamp(0.0, 20.0), 0.0, 0.0, 0.0];
    p
}

/// Troca o fundo de `e` pelo vidro fosco tingido de `panel`; sem shader devolve `e` intacto
/// (o chamador já pôs o fundo sólido).
pub(crate) fn frosted<V>(e: Element<V>, panel: Color, enabled: bool) -> Element<V> {
    let shader = if enabled { FROST.with(|s| s.clone()) } else { None };
    match (frost_active(enabled, shader.is_some()), shader) {
        (true, Some(s)) => e.shader(&s, frost_params(panel, FROST_RADIUS)),
        _ => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ativo_so_ligado_e_com_shader() {
        assert!(frost_active(true, true));
        assert!(!frost_active(false, true));
        assert!(!frost_active(true, false));
    }

    #[test]
    fn params_levam_tinta_do_tema_e_raio_preso() {
        let c = crate::rgb(0x102030);
        let p = frost_params(c, 12.0);
        assert_eq!(p[0], <[f32; 4]>::from(c.alpha(FROST_TINT)));
        assert_eq!(p[1][0], 12.0);
        assert_eq!(frost_params(c, 500.0)[1][0], 20.0);
        assert_eq!(frost_params(c, -3.0)[1][0], 0.0);
    }

    #[test]
    fn desligado_nao_troca_o_fundo() {
        let e: Element<()> = frosted(crate::element::div().bg(crate::rgb(0x111111)), crate::rgb(0x111111), false);
        assert!(e.style.shader.is_none());
        assert!(e.style.background.is_some());
    }

    #[cfg(feature = "shaders")]
    #[test]
    fn ligado_usa_shader_de_backdrop_sem_animar() {
        let e: Element<()> = frosted(crate::element::div(), crate::rgb(0x111111), true);
        let f = e.style.shader.as_ref().expect("shader");
        assert!(f.shader.is_backdrop() && !f.shader.is_animated());
    }

    #[cfg(feature = "shaders")]
    #[test]
    fn shader_fosco_traduz() {
        assert!(Shader::wgsl(include_str!("frost.wgsl")).is_ok());
    }
}

#[cfg(test)]
mod tests_componentes {
    use crate::anim::Animator;
    use crate::components::form::test_util::with_cx;
    use crate::components::{Command, CommandState, Component, Dialog};
    use crate::element::Element;

    fn tem_shader(e: &Element<()>) -> bool {
        e.style.shader.is_some() || e.children.iter().any(tem_shader)
    }

    fn command(blur: bool) -> Element<()> {
        let st = CommandState::default();
        with_cx(&mut Animator::default(), |cx| Command::new("c", &st, |_: &mut ()| -> &mut CommandState { unreachable!() }).backdrop_blur(blur).render(cx))
    }

    fn dialog(blur: bool) -> Element<()> {
        let mut anim = Animator::default();
        anim.set_reduce_motion(true); // abre direto, sem a entrada animada
        with_cx(&mut anim, |cx| Dialog::new("d", true).title("t").backdrop_blur(blur).render(cx))
    }

    #[test]
    fn sem_backdrop_blur_nao_ha_shader() {
        assert!(!tem_shader(&command(false)));
        assert!(!tem_shader(&dialog(false)));
    }

    #[cfg(feature = "shaders")]
    #[test]
    fn com_backdrop_blur_command_e_dialog_usam_o_shader() {
        assert!(tem_shader(&command(true)));
        assert!(tem_shader(&dialog(true)));
    }
}

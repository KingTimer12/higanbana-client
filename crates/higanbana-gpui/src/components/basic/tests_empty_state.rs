//! EmptyState/Welcome: escalonamento da entrada, elevação e movimento reduzido.
use super::tests::{with_cx, V};
use super::*;
use crate::anim::Animator;
use super::empty_state::{backdrop_for, gradient_params, static_gradient, WelcomeBackdrop, GRADIENT_SPEED};
use crate::color::Color;
use crate::cx::FocusInfo;
#[cfg(feature = "shaders")]
use crate::gfx::Shader;
use crate::theme::Theme;
use std::time::Duration;

#[test]
fn entrada_escalonada_de_40_ms() {
    assert_eq!(entry_transition(0).delay, Duration::ZERO);
    assert_eq!(entry_transition(3).delay, Duration::from_millis(3 * STAGGER_MS));
    assert_eq!(STAGGER_MS, 40);
}

#[test]
fn elevacao_sobe_e_aumenta_a_sombra() {
    assert_eq!(card_lift(0.0), (0.0, 2.0));
    let (y, blur) = card_lift(1.0);
    assert!(y < 0.0 && blur > 2.0);
    assert_eq!(card_lift(5.0), card_lift(1.0));
}

fn welcome() -> Welcome<V> {
    Welcome::new("w", "Bem-vindo").card(WelcomeCard::new("plus", "Nova")).card(WelcomeCard::new("folder-open", "Abrir"))
}

#[test]
fn entrada_anima_sem_reduce_motion() {
    let mut a = Animator::default();
    a.begin();
    with_cx(&mut a, FocusInfo::default(), |cx| welcome().render(cx));
    assert!(a.is_active());
}

#[test]
fn reduce_motion_nao_cria_tweens() {
    let mut a = Animator::default();
    a.set_reduce_motion(true);
    a.begin();
    with_cx(&mut a, FocusInfo::default(), |cx| {
        welcome().render(cx);
        EmptyState::<V>::new("Nada aqui").icon("inbox").description("Crie uma conexão.").render(cx);
    });
    assert!(!a.is_active());
    assert!(a.is_empty());
}

#[test]
fn fundo_escolhe_shader_estatico_ou_nada() {
    assert_eq!(backdrop_for(false, false, true), WelcomeBackdrop::None);
    assert_eq!(backdrop_for(true, false, true), WelcomeBackdrop::Shader);
    assert_eq!(backdrop_for(true, false, false), WelcomeBackdrop::Static);
    assert_eq!(backdrop_for(true, true, true), WelcomeBackdrop::Static);
}

#[test]
fn gradiente_estatico_e_params_vem_do_tema() {
    let t = Theme::dark();
    let g = static_gradient(&t);
    assert_eq!(g.sample(0.0), t.background);
    assert_ne!(g.sample(1.0), t.background);
    let p = gradient_params(&t);
    assert_eq!(p[0], <[f32; 4]>::from(t.background));
    assert_eq!(p[3][0], GRADIENT_SPEED);
}

#[test]
fn lerp_de_cor_prende_e_interpola() {
    let (a, b) = (Color::BLACK, Color::WHITE);
    assert_eq!(a.lerp(b, 0.0), a);
    assert_eq!(a.lerp(b, 2.0), b);
    assert_eq!(a.lerp(b, 0.5).r, 0.5);
}

fn render_gradient(reduce: bool) -> Element<V> {
    let mut a = Animator::default();
    a.set_reduce_motion(reduce);
    a.begin();
    with_cx(&mut a, FocusInfo::default(), |cx| welcome().gradient(true).render(cx))
}

#[test]
fn reduce_motion_usa_gradiente_estatico_sem_shader() {
    let e = render_gradient(true);
    assert!(e.style.shader.is_none() && e.style.gradient.is_some());
}

#[cfg(feature = "shaders")]
#[test]
fn com_shader_o_fundo_e_animado() {
    let e = render_gradient(false);
    let f = e.style.shader.as_ref().expect("shader do fundo");
    assert!(f.shader.is_animated());
    assert!(e.style.gradient.is_none());
}

#[cfg(feature = "shaders")]
#[test]
fn shader_do_fundo_traduz() {
    assert!(Shader::wgsl(include_str!("welcome_gradient.wgsl")).is_ok());
}

#[test]
fn sem_gradient_nao_ha_fundo() {
    let mut a = Animator::default();
    let e = with_cx(&mut a, FocusInfo::default(), |cx| welcome().render(cx));
    assert!(e.style.shader.is_none() && e.style.gradient.is_none());
}

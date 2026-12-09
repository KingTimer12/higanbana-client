//! EmptyState/Welcome: escalonamento da entrada, elevação e movimento reduzido.
use super::tests::{with_cx, V};
use super::*;
use crate::anim::Animator;
use crate::cx::FocusInfo;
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

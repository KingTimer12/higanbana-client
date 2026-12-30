use super::beam::BorderBeam;
use super::layers::{grain_params, inner_params};
use super::spotlight::spot_params;
use super::*;
use crate::anim::Animator;
use crate::components::form::test_util::with_cx;
use crate::components::Component;
use crate::layout::{tests::build, FakeMeasurer};
use crate::prelude::*;
use crate::tree::motion::Moved;
use crate::{point, Tree};
use std::time::Instant;

#[test]
fn params_presos_a_faixas_validas() {
    assert_eq!((grain_params(3.0)[0][0], grain_params(-1.0)[0][0]), (1.0, 0.0));
    assert_eq!(inner_params(Color::BLACK, 0.0, point(1.0, 2.0))[1], [0.5, 1.0, 2.0, 0.0]);
    assert_eq!(spot_params(Color::WHITE, 0.0, point(3.0, 4.0))[1], [3.0, 4.0, 1.0, 0.0]);
    let b = BorderBeam::new().width(0.0).length(9.0).period(0.0);
    assert_eq!(b.params((Color::WHITE, Color::BLACK), true)[2], [0.5, 10.0, 1.0, 0.2]);
}

#[test]
fn camadas_nao_mudam_o_layout_do_pai() {
    let t = build::<()>(div().child(div().relative().child(div().size(20.0)).child(grain(0.1, 4.0)).child(inner_shadow(Color::BLACK, 4.0, point(0.0, 1.0), 4.0))), 100.0, 100.0);
    assert_eq!(t.rect(1).size, crate::size(20.0, 100.0));
    assert_eq!((t.rect(3), t.rect(4)), (t.rect(1), t.rect(1)));
}

#[cfg(feature = "shaders")]
#[test]
fn borda_so_anima_sem_movimento_reduzido() {
    for reduce in [false, true] {
        let mut anim = Animator::default();
        anim.set_reduce_motion(reduce);
        let e: Element<()> = with_cx(&mut anim, |cx| BorderBeam::new().render(cx));
        let f = e.style.shader.clone().expect("beam.wgsl traduz");
        assert_eq!(f.shader.is_animated(), !reduce);
        assert_eq!(f.params[2][3] == 0.0, reduce, "parada = contorno inteiro");
    }
}

#[cfg(feature = "shaders")]
#[test]
fn luz_segue_o_mouse_sem_notificar_a_view() {
    let st = SpotlightState::default();
    let card = with_cx(&mut Animator::default(), |cx| Spotlight::new("card", &st, div().size(50.0)).render(cx));
    let mut t: Tree<()> = build(div().items_start().p(10.0).child(card), 200.0, 200.0);
    t.run_motion(Instant::now(), &mut FakeMeasurer);
    let light = t.len() - 1;
    let at = |t: &Tree<()>| t.nodes[light].style.shader.as_ref().expect("spotlight.wgsl traduz").params[1];
    let mut cx = EventCx::default();
    assert!(t.pointer_move(point(30.0, 40.0), Default::default(), &mut (), &mut cx), "entrar acende: repinta");
    assert!(!cx.is_notified(), "a view não é reconstruída");
    assert_eq!(t.run_motion(Instant::now(), &mut FakeMeasurer).moved, Moved::Paint);
    assert_eq!(at(&t)[..2], [20.0, 30.0], "relativo ao card");
}

#[cfg(feature = "shaders")]
#[test]
fn shaders_traduzem() {
    for (name, src) in [("grain", include_str!("grain.wgsl")), ("inner", include_str!("inner_shadow.wgsl"))] {
        assert!(crate::Shader::wgsl(src).is_ok(), "{name}");
    }
}

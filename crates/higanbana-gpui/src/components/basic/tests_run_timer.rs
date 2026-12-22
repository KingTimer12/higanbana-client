//! RunTimer: formatação `mm:ss.d`, relógio puro e agendamento só enquanto corre.
use super::tests::with_cx;
use super::{format_elapsed, RunTimer, RunTimerState, RUN_TIMER_TICK};
use crate::anim::Animator;
use crate::components::Component;
use crate::cx::FocusInfo;
use std::time::{Duration, Instant};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn formata_minutos_segundos_e_decimo() {
    assert_eq!(format_elapsed(Duration::ZERO), "00:00.0");
    assert_eq!(format_elapsed(ms(99)), "00:00.0", "décimo truncado");
    assert_eq!(format_elapsed(ms(1_250)), "00:01.2");
    assert_eq!(format_elapsed(ms(61_000)), "01:01.0");
    assert_eq!(format_elapsed(ms(59 * 60_000 + 59_900)), "59:59.9");
}

#[test]
fn a_partir_de_uma_hora_mostra_horas() {
    assert_eq!(format_elapsed(ms(3_600_000)), "1:00:00.0");
    assert_eq!(format_elapsed(ms(3_600_000 + 61_500)), "1:01:01.5");
}

#[test]
fn relogio_conta_para_acumula_e_zera() {
    let t0 = Instant::now();
    let mut s = RunTimerState::default();
    assert!(!s.is_running() && s.elapsed(t0).is_zero());
    s.start(t0);
    assert_eq!(s.elapsed(t0 + ms(1_500)), ms(1_500));
    s.stop(t0 + ms(2_000));
    assert!(!s.is_running());
    assert_eq!(s.elapsed(t0 + ms(9_000)), ms(2_000), "parado não anda");
    s.resume(t0 + ms(10_000));
    assert_eq!(s.elapsed(t0 + ms(10_500)), ms(2_500), "retoma de onde parou");
    s.resume(t0 + ms(11_000));
    assert_eq!(s.elapsed(t0 + ms(11_000)), ms(3_000), "resume com o relógio correndo não reinicia o trecho");
    s.start(t0 + ms(20_000));
    assert_eq!(s.elapsed(t0 + ms(20_100)), ms(100), "start zera");
    s.reset();
    assert_eq!(s, RunTimerState::default());
}

#[test]
fn correndo_agenda_redraw_em_100ms_e_parado_nao() {
    let mut s = RunTimerState::default();
    s.start(Instant::now());
    let mut anim = Animator::default();
    let wake = with_cx(&mut anim, FocusInfo::default(), |cx| {
        let now = cx.now();
        let _ = RunTimer::new(&s).render(cx);
        cx.wake.map(|w| w.saturating_duration_since(now))
    });
    assert_eq!(wake, Some(RUN_TIMER_TICK));
    s.stop(Instant::now());
    let wake = with_cx(&mut anim, FocusInfo::default(), |cx| {
        let _ = RunTimer::new(&s).render(cx);
        cx.wake
    });
    assert_eq!(wake, None, "em repouso nenhum redraw agendado");
    assert!(!anim.is_active());
}

#[test]
fn nao_usa_tween_e_nao_pede_frames_da_animacao() {
    let mut s = RunTimerState::default();
    s.start(Instant::now());
    let mut anim = Animator::default();
    anim.begin();
    with_cx(&mut anim, FocusInfo::default(), |cx| RunTimer::new(&s).render(cx));
    assert!(!anim.is_active(), "relógio usa wake, não o animador");
}

#[test]
fn formato_e_passo_configuraveis() {
    fn segundos(d: Duration) -> String {
        format!("{} s", d.as_secs())
    }
    let mut s = RunTimerState::default();
    s.start(Instant::now() - ms(2_050));
    let (el, wake) = with_cx(&mut Animator::default(), FocusInfo::default(), |cx| {
        let el = RunTimer::new(&s).format(segundos).tick(Duration::from_secs(1)).render(cx);
        (el, cx.wake.map(|w| w - cx.now()))
    });
    assert!(matches!(&el.children[0].kind, crate::element::Kind::Text(t) if &**t == "2 s"));
    assert_eq!(wake, Some(Duration::from_secs(1)), "sem décimos na tela, não acorda dez vezes por segundo");
}

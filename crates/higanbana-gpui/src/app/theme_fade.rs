//! Cross-fade do tema quando o tema do sistema muda, conduzido pelo `Animator`.
//!
//! Puro (sem janela): o laço chama `start` ao receber `Event::Appearance` e `step` a cada
//! render, entre `Animator::begin` e `end`. Enquanto o tween anda, o `Animator` pede o
//! próximo quadro; terminado, `step` devolve o tema final uma vez e não pede mais nada.
//! Com movimento reduzido o tween devolve o alvo na hora (troca instantânea).
use crate::anim::{Animator, Easing, Transition};
use crate::element::ElementId;
use crate::theme::Theme;
use std::time::{Duration, Instant};

/// Duração do cross-fade.
pub(crate) const THEME_FADE: Duration = Duration::from_millis(250);

struct Fade {
    from: Theme,
    to: Theme,
    key: usize,
}

#[derive(Default)]
pub(crate) struct ThemeFader {
    fade: Option<Fade>,
    generation: usize,
}

impl ThemeFader {
    /// Começa um fade de `current` (o tema mostrado agora, mesmo no meio de outro fade)
    /// até `to`. `false` = nada a fazer (já é o tema mostrado e não há fade).
    pub fn start(&mut self, current: &Theme, to: Theme) -> bool {
        if *current == to && self.fade.is_none() {
            return false;
        }
        self.generation += 1;
        self.fade = Some(Fade { from: current.clone(), to, key: self.generation });
        true
    }

    /// Corta o fade em curso (o app fixou outro tema).
    pub fn cancel(&mut self) {
        self.fade = None;
    }

    #[cfg(test)]
    pub fn is_active(&self) -> bool {
        self.fade.is_some()
    }

    /// Tema deste quadro (`None` = sem fade, mantém o atual).
    pub fn step(&mut self, animator: &mut Animator, now: Instant) -> Option<Theme> {
        let f = self.fade.as_ref()?;
        let tr = Transition::ms(THEME_FADE.as_millis() as u64).easing(Easing::EaseInOut);
        let t = animator.value(ElementId::from(("hgui-theme-fade", f.key)), 0.0, 1.0, tr, now);
        let theme = f.from.lerp(&f.to, t);
        if t >= 1.0 {
            self.fade = None;
        }
        Some(theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(f: &mut ThemeFader, a: &mut Animator, now: Instant) -> Option<Theme> {
        a.begin();
        let t = f.step(a, now);
        a.end();
        t
    }

    #[test]
    fn fade_vai_do_atual_ao_alvo_e_para() {
        let (d, l) = (Theme::dark(), Theme::light());
        let (mut f, mut a) = (ThemeFader::default(), Animator::default());
        let t0 = Instant::now();
        assert!(f.start(&d, l.clone()));
        assert_eq!(frame(&mut f, &mut a, t0), Some(d.clone()), "começa no tema atual");
        assert_eq!(a.next_frame(), Some(Duration::ZERO), "pede quadro enquanto anda");
        let mid = frame(&mut f, &mut a, t0 + THEME_FADE / 2).unwrap();
        assert!(mid != d && mid != l, "no meio é uma mistura");
        assert_eq!(frame(&mut f, &mut a, t0 + THEME_FADE), Some(l.clone()), "termina exato no alvo");
        assert!(!f.is_active());
        assert_eq!(frame(&mut f, &mut a, t0 + THEME_FADE * 2), None, "em repouso não mexe no tema");
        a.begin();
        a.end();
        assert_eq!(a.next_frame(), None, "nem pede quadros");
    }

    #[test]
    fn reduce_motion_troca_na_hora() {
        let (d, l) = (Theme::dark(), Theme::light());
        let (mut f, mut a) = (ThemeFader::default(), Animator::default());
        a.set_reduce_motion(true);
        f.start(&d, l.clone());
        assert_eq!(frame(&mut f, &mut a, Instant::now()), Some(l));
        assert!(!f.is_active());
        assert_eq!(a.next_frame(), None);
    }

    #[test]
    fn mesmo_tema_sem_fade_nao_faz_nada_e_cancel_corta() {
        let d = Theme::dark();
        let mut f = ThemeFader::default();
        assert!(!f.start(&d, d.clone()));
        assert!(f.start(&d, Theme::light()));
        f.cancel();
        assert!(!f.is_active());
    }

    #[test]
    fn fade_novo_no_meio_parte_do_tema_mostrado() {
        let (d, l) = (Theme::dark(), Theme::light());
        let (mut f, mut a) = (ThemeFader::default(), Animator::default());
        let t0 = Instant::now();
        f.start(&d, l.clone());
        frame(&mut f, &mut a, t0);
        let mid = frame(&mut f, &mut a, t0 + THEME_FADE / 2).unwrap();
        assert!(f.start(&mid, d.clone()), "volta ao escuro no meio");
        let t1 = t0 + THEME_FADE / 2;
        assert_eq!(frame(&mut f, &mut a, t1), Some(mid), "sem salto: parte do meio");
        assert_eq!(frame(&mut f, &mut a, t1 + THEME_FADE), Some(d));
    }
}

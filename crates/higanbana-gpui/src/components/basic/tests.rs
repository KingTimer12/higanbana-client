//! Button e Badge sem GPU: clique, desabilitado, teclado, cores e anel de foco.
use super::*;
use crate::anim::Animator;
use crate::components::{ComponentSize, Variant};
use crate::cx::FocusInfo;
use crate::layout::tests::build;
use crate::prelude::*;
use crate::{point, Modifiers, MouseButton, Stats};

#[derive(Default)]
pub(super) struct V {
    pub clicks: u32,
}

/// Roda `f` com um `RenderCx` de teste (tema escuro, foco dado).
pub(super) fn with_cx<R>(anim: &mut Animator, focus: FocusInfo, f: impl FnOnce(&mut RenderCx<'_, V>) -> R) -> R {
    let theme = Theme::dark();
    let mut cx = RenderCx::new(&theme, BackendKind::D3D11, &[], Stats::default(), anim).with_focus(focus);
    f(&mut cx)
}

pub(super) fn render(c: impl Component<V>) -> Element<V> {
    with_cx(&mut Animator::default(), FocusInfo::default(), |cx| c.render(cx))
}

fn button(disabled: bool) -> Element<V> {
    render(Button::new("ok", "OK").disabled(disabled).on_click(|v: &mut V, _, cx| {
        v.clicks += 1;
        cx.notify();
    }))
}

fn click(disabled: bool) -> u32 {
    let mut t = build(div().child(button(disabled)), 200.0, 100.0);
    let (mut v, mut cx) = (V::default(), EventCx::default());
    let m = Modifiers::default();
    t.mouse_down(point(5.0, 5.0), MouseButton::Left, m, &mut v, &mut cx);
    t.mouse_up(point(5.0, 5.0), MouseButton::Left, m, &mut v, &mut cx);
    v.clicks
}

#[test]
fn click_fires_and_disabled_does_not() {
    assert_eq!(click(false), 1);
    assert_eq!(click(true), 0);
    let e = button(true);
    assert_eq!(e.style.opacity, 0.5);
    assert_eq!(e.style.cursor, Some(CursorStyle::NotAllowed));
}

#[test]
fn enter_activates_focused_button() {
    let mut t = build(div().child(button(false)), 200.0, 100.0);
    let (mut v, mut cx) = (V::default(), EventCx::default());
    t.focus("ok");
    assert!(t.key_down(&KeyEvent::new(Key::Enter, Modifiers::default()), &mut v, &mut cx));
    assert_eq!(v.clicks, 1);
}

#[test]
fn button_default_size_and_pointer() {
    let t = build(div().child(button(false)), 200.0, 100.0);
    assert_eq!(t.rect(1).size.height, ComponentSize::Md.height());
    assert_eq!(button(false).style.cursor, Some(CursorStyle::Pointer));
}

#[test]
fn variant_colors_map_to_theme_tokens() {
    let th = Theme::dark();
    for (variant, bg) in [
        (Variant::Default, th.primary),
        (Variant::Secondary, th.secondary),
        (Variant::Destructive, th.destructive),
        (Variant::Outline, th.background),
    ] {
        let e = render(Button::<V>::new("b", "b").variant(variant));
        assert_eq!(e.style.background, Some(bg), "{variant:?}");
    }
    let c = variant_colors(&th, Variant::Default);
    assert_eq!(c.hover_bg, th.primary.alpha(0.9));
    assert_eq!(variant_colors(&th, Variant::Outline).border, th.input);
    let badge = render(Badge::new("x").variant(Variant::Outline));
    assert_eq!(badge.style.border_color, th.border);
    assert_eq!(render(Badge::new("x")).style.background, Some(th.primary));
}

#[test]
fn focus_ring_only_with_keyboard_focus() {
    let mk = |visible| {
        let focus = FocusInfo { focused: Some("ok".into()), visible };
        with_cx(&mut Animator::default(), focus, |cx| Button::<V>::new("ok", "OK").render(cx))
    };
    assert!(mk(false).interact.as_ref().unwrap().focus_style.is_none(), "foco por mouse: sem anel");
    let e = mk(true);
    let ring = (e.interact.as_ref().unwrap().focus_style.as_ref().unwrap())(e.style.clone());
    let th = Theme::dark();
    assert_eq!(ring.shadow.unwrap().color, th.ring.alpha(0.5));
    assert_eq!(ring.border_color, th.ring);
}

#[test]
fn kbd_formata_atalho() {
    use crate::components::Kbd;
    use super::kbd::label_for;
    assert_eq!(label_for("ctrl-k", false), "Ctrl+K");
    assert_eq!(label_for("alt-left", false), "Alt+Left");
    assert_eq!(label_for("shift-enter", false), "Shift+Enter");
    assert_eq!(label_for("ctrl-alt-a", false), "Ctrl+Alt+A");
    assert_eq!(label_for("shift-pagedown", false), "Shift+Page Down");
    assert_eq!(label_for("a", false), "A");
    assert_eq!(label_for("ctrl-k", true), "⌘K");
    assert_eq!(label_for("ctrl-shift-p", true), "⇧⌘P");
    assert_eq!(label_for("alt-left", true), "⌥Left");
    assert_eq!(Kbd::label("ctrl-k"), if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" });
}

#[test]
fn esqueleto_pulsa_a_24_qps_sem_vsync() {
    let mut anim = crate::anim::Animator::default();
    let theme = crate::Theme::dark();
    let mut cx: crate::RenderCx<'_, ()> = crate::RenderCx::new(&theme, crate::BackendKind::Auto, &[], crate::Stats::default(), &mut anim);
    let now = cx.now();
    let _ = super::Skeleton::new("s").pulse().render(&mut cx);
    assert_eq!(cx.wake, Some(now + std::time::Duration::from_millis(41)));
    drop(cx);
    assert_ne!(anim.next_frame(), Some(std::time::Duration::ZERO), "nada de quadro imediato");
}

#[test]
fn icone_final_vem_depois_do_rotulo() {
    let mut anim = crate::anim::Animator::default();
    let theme = crate::Theme::dark();
    let mut cx: crate::RenderCx<'_, ()> = crate::RenderCx::new(&theme, crate::BackendKind::Auto, &[], crate::Stats::default(), &mut anim);
    let b = super::Button::new("b", "Ordenar").trailing_icon(crate::icon::icon("chevron-down").size(14.0)).render(&mut cx);
    let t = crate::components::form::test_util::build(crate::element::div().flex_col().child(b));
    let xs: Vec<f32> = (1..t.len()).map(|i| t.rect(i).origin.x).collect();
    let icon_x = (1..t.len()).find(|&i| t.rect(i).size.width == 14.0).map(|i| t.rect(i).origin.x).unwrap();
    assert!(icon_x > xs[1], "ícone à direita do texto: {xs:?}");
}

#[test]
fn kbd_from_keystroke_uses_display() {
    let ks = crate::input::Keystroke::parse("cmd-shift-k").unwrap();
    let k = super::Kbd::keystroke(&ks);
    assert_eq!(k.label.as_deref(), Some(ks.display().as_str()));
}

#[test]
fn callout_kinds_have_distinct_icons_and_theme_colors() {
    let t = Theme::dark();
    let kinds = [CalloutKind::Info, CalloutKind::Warning, CalloutKind::Error, CalloutKind::Success];
    let icons: std::collections::HashSet<_> = kinds.iter().map(|k| k.icon()).collect();
    assert_eq!(icons.len(), 4);
    assert_eq!(CalloutKind::Error.colors(&t).accent, t.destructive);
    assert_eq!(CalloutKind::Success.colors(&t).accent, t.success);
    let c = CalloutKind::Warning.colors(&t);
    assert!(c.bg.a < c.border.a && c.border.a < 1.0, "fundo e borda translúcidos");
}

#[test]
fn callout_renders_title_description_and_action() {
    let e = render(Callout::new(CalloutKind::Info, "Atualização").description("Reinicie o app.").action(div().id("ok").child(text("OK"))));
    let t = build(div().w(400.0).child(e), 400.0, 200.0);
    let ok = t.rect(t.find("ok").expect("ação"));
    assert!(ok.origin.x > 300.0, "ação à direita");
}

/// O hover do Button e do IconButton troca de cor aos poucos, só na pintura, e depois dorme.
#[test]
fn hover_dos_botoes_tem_transicao() {
    use crate::layout::FakeMeasurer;
    use std::time::{Duration, Instant};
    let t0 = Instant::now();
    let th = Theme::dark();
    for (e, from, to) in [
        (render(Button::new("ok", "OK").variant(Variant::Outline)), th.background, th.accent),
        (render(IconButton::new("ok", "x").variant(Variant::Outline)), th.background, th.accent),
    ] {
        let mut t = build(div().child(e), 200.0, 100.0);
        let i = t.find("ok").unwrap();
        assert_eq!(t.run_motion(t0, &mut FakeMeasurer).next, None, "parado não pede quadro");
        assert!(t.mouse_move(point(5.0, 5.0)));
        t.run_motion(t0, &mut FakeMeasurer);
        t.run_motion(t0 + Duration::from_millis(40), &mut FakeMeasurer);
        let mid = crate::components::form::test_util::paint(&t).quads.into_iter().find(|q| q.0 == t.rect(i)).unwrap().1;
        assert!(mid.r > from.r && mid.r < to.r, "no meio do caminho: {mid:?}");
        assert_eq!(t.run_motion(t0 + Duration::from_secs(1), &mut FakeMeasurer).next, None, "chegou: dorme");
    }
}

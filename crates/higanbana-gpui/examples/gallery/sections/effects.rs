//! Movimento resolvido na pintura, sinais, `cx.memo` e camadas de efeito. O contador de renders
//! mostra que nada disso reconstrói a view.
use super::{preview, row};
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;
use higanbana_gpui::{memo_key, point};

/// Estado da seção.
#[derive(Default)]
pub struct EffectsDemo {
    light: SpotlightState,
    level: Signal<f32>,
    replays: usize,
}

fn tile(cx: &RenderCx<'_, Gallery>, label: &'static str) -> Element<Gallery> {
    let t = cx.theme();
    div().relative().w(200.0).h(110.0).items_center().justify_center().rounded(t.radius_lg).bg(t.card).border(1.0, t.border).child(text(label))
}

pub fn effects(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let (t, d) = (cx.theme(), &v.effects);
    let r = t.radius_lg;
    let spot = tile(cx, "Spotlight");
    let layers = row()
        .gap(16.0)
        .child(tile(cx, "grain").child(grain(0.08, r)))
        .child(tile(cx, "inner_shadow").child(inner_shadow(Color::BLACK.alpha(0.6), 14.0, point(0.0, 4.0), r)))
        .child(tile(cx, "BorderBeam").child(BorderBeam::new().radius(r).render(cx)))
        .child(Spotlight::new("fx-luz", &d.light, spot).radius(r).render(cx));

    let accent = t.accent;
    let mut motion = row().gap(16.0);
    for (i, label) in ["hover_transition", "enter", "looping"].into_iter().enumerate() {
        let e = tile(cx, label).id(("fx-mov", i));
        motion = motion.child(match i {
            0 => e.hover(move |s| s.bg(accent).translate_y(-6.0).shadow(Color::BLACK.alpha(0.4), 16.0)).hover_transition(Transition::ms(200)),
            1 => e.id(("fx-entra", d.replays)).enter(Enter::from(0.0, 24.0), Transition::spring(170.0, 18.0)),
            _ => e.looping(Transition::ms(1200).easing(Easing::EaseInOut).yoyo(), |s, t| s.opacity(0.35 + 0.65 * t)),
        });
    }
    let again: Element<Gallery> = Button::new("fx-de-novo", "Tocar a entrada").variant(Variant::Outline).on_click(|v: &mut Gallery, _, cx| {
        v.effects.replays += 1;
        cx.notify();
    })
    .render(cx);

    // O arraste só mexe no sinal: barra e número seguem sem reconstruir a view.
    let level = d.level.clone();
    let set = level.clone();
    let bar = div()
        .w(320.0)
        .h(18.0)
        .rounded_full()
        .overflow_hidden()
        .bg(t.muted)
        .cursor_pointer()
        .on_mouse_down(|_, _, _| {})
        .on_mouse_move(move |_, ev, _| if ev.pressed { set.set(ev.fraction_x()) })
        .child(div().h_full().bg(t.primary).bind(&level, |s, v| s.w(pct(v * 100.0))));
    let signal = row().child(bar).child(live_text(&level, |v| format!("{:.0}%", v * 100.0)));

    let f = cx.last_frame();
    let muted = t.muted_foreground;
    let memo = cx.memo("fx-memo", memo_key(&d.replays), |cx| tile(cx, "cx.memo"));
    let count = text(format!("renders: {}, só pintura: {}, iguais: {}", f.renders, f.repaints, f.skipped)).text_size(13.0).text_color(muted);
    vec![
        preview(cx, "Camadas por shader", layers),
        preview(cx, "Movimento na pintura", div().flex_col().gap(12.0).child(motion).child(row().child(again))),
        preview(cx, "Sinal (arraste a barra)", signal),
        preview(cx, "Subárvore guardada", row().child(memo).child(count)),
    ]
}

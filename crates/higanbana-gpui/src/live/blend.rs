//! Mistura de dois estilos na pintura (hover com transição).
use crate::anim::Animatable;
use crate::color::Color;
use crate::style::{Shadow, Style};

pub(crate) fn mix<T: Animatable>(a: T, b: T, t: f32) -> T {
    let (a, b) = (a.to_arr(), b.to_arr());
    T::from_arr(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
}

/// Cor ausente vira a outra com alfa zero: some e aparece sem passar pelo preto.
fn color(a: Option<Color>, b: Option<Color>, t: f32) -> Option<Color> {
    match (a, b) {
        (None, None) => None,
        (Some(a), Some(b)) => Some(clear_aware(a, b, t)),
        (None, Some(b)) => Some(b.fade(t)),
        (Some(a), None) => Some(a.fade(1.0 - t)),
    }
}

fn clear_aware(a: Color, b: Color, t: f32) -> Color {
    match (a.is_transparent(), b.is_transparent()) {
        (true, false) => b.fade(t),
        (false, true) => a.fade(1.0 - t),
        _ => mix(a, b, t),
    }
}

fn shadow(a: Option<Shadow>, b: Option<Shadow>, t: f32) -> Option<Shadow> {
    let c = color(a.map(|s| s.color), b.map(|s| s.color), t)?;
    let blur = match (a, b) {
        (Some(a), Some(b)) => mix(a.blur, b.blur, t),
        (a, b) => a.or(b).map_or(0.0, |s| s.blur),
    };
    Some(Shadow { color: c, blur })
}

/// `from` rumo a `to`: cores, opacidade, borda, raio, sombra e transform interpolam; o resto
/// (gradiente, shader, cursor...) já é o de `to`. `inherited` = cor de texto sem refinamento.
pub(crate) fn blend(from: &Style, mut to: Style, t: f32, inherited: Color) -> Style {
    to.background = color(from.background, to.background, t);
    to.border_color = clear_aware(from.border_color, to.border_color, t);
    to.border_width = mix(from.border_width, to.border_width, t);
    to.opacity = mix(from.opacity, to.opacity, t);
    to.shadow = shadow(from.shadow, to.shadow, t);
    to.translate = mix(from.translate, to.translate, t);
    to.scale = mix(from.scale, to.scale, t);
    let (a, b) = (from.radius, to.radius);
    to.radius.top_left = mix(a.top_left, b.top_left, t);
    to.radius.top_right = mix(a.top_right, b.top_right, t);
    to.radius.bottom_right = mix(a.bottom_right, b.bottom_right, t);
    to.radius.bottom_left = mix(a.bottom_left, b.bottom_left, t);
    if let (Some(a), Some(b)) = (from.zoom.or(to.zoom.map(|_| 1.0)), to.zoom.or(from.zoom.map(|_| 1.0))) {
        to.zoom = Some(mix(a, b, t));
    }
    if from.text.color.is_some() || to.text.color.is_some() {
        let (a, b) = (from.text.color.unwrap_or(inherited), to.text.color.unwrap_or(inherited));
        to.text.color = Some(clear_aware(a, b, t));
    }
    to
}

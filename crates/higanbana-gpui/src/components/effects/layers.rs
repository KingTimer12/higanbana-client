//! Efeitos parados: granulado e sombra interna.
use super::layer;
use crate::color::Color;
use crate::element::Element;
use crate::geometry::Point;
use crate::gfx::{Shader, ShaderParams};

thread_local! {
    static GRAIN: Option<Shader> = Shader::wgsl(include_str!("grain.wgsl")).ok();
    static INNER: Option<Shader> = Shader::wgsl(include_str!("inner_shadow.wgsl")).ok();
}

pub(super) fn grain_params(strength: f32) -> ShaderParams {
    let mut p: ShaderParams = [[0.0; 4]; 16];
    p[0] = [strength.clamp(0.0, 1.0), 0.0, 0.0, 0.0];
    p
}

/// Granulado fino sobre o pai: textura discreta que também disfarça faixas em degradês escuros.
/// `strength` 0..1 (0.03 a 0.08 já aparece); `radius` = cantos do pai.
pub fn grain<V>(strength: f32, radius: f32) -> Element<V> {
    layer(GRAIN.with(Clone::clone), grain_params(strength), radius)
}

pub(super) fn inner_params(color: Color, blur: f32, offset: Point) -> ShaderParams {
    let mut p: ShaderParams = [[0.0; 4]; 16];
    p[0] = color.into();
    p[1] = [blur.max(0.5), offset.x, offset.y, 0.0];
    p
}

/// Sombra para dentro (campo afundado, borda superior acesa): `blur` px a partir da borda,
/// deslocada por `offset` (y positivo escurece mais em cima, como luz vinda do alto).
pub fn inner_shadow<V>(color: Color, blur: f32, offset: Point, radius: f32) -> Element<V> {
    layer(INNER.with(Clone::clone), inner_params(color, blur, offset), radius)
}

//! `BorderBeam`: um facho de luz que corre pela borda (algo em andamento, item em destaque).
use super::layer;
use crate::color::Color;
use crate::components::Component;
use crate::cx::RenderCx;
use crate::element::Element;
use crate::gfx::{Shader, ShaderParams};
use crate::style::Styled;

thread_local! {
    static BEAM: Option<Shader> = Shader::wgsl(include_str!("beam.wgsl")).ok();
}

/// `BorderBeam::new().radius(t.radius_lg).render(cx)`, como último filho de um elemento
/// `relative()`. Com movimento reduzido vira um contorno parado na mesma cor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BorderBeam {
    colors: Option<(Color, Color)>,
    width: f32,
    glow: f32,
    length: f32,
    period: f32,
    radius: f32,
}

impl Default for BorderBeam {
    fn default() -> Self {
        BorderBeam { colors: None, width: 1.5, glow: 10.0, length: 0.35, period: 4.0, radius: 0.0 }
    }
}

impl BorderBeam {
    pub fn new() -> Self {
        Self::default()
    }

    /// Cor da ponta e da cauda (padrão: `ring` e `primary` do tema).
    pub fn colors(mut self, head: Color, tail: Color) -> Self {
        self.colors = Some((head, tail));
        self
    }

    /// Espessura da linha em px.
    pub fn width(mut self, px: f32) -> Self {
        self.width = px.max(0.5);
        self
    }

    /// Alcance do brilho para dentro em px (0 = só a linha).
    pub fn glow(mut self, px: f32) -> Self {
        self.glow = px.max(0.0);
        self
    }

    /// Comprimento do facho, em fração da volta (0..1).
    pub fn length(mut self, frac: f32) -> Self {
        self.length = frac.clamp(0.05, 1.0);
        self
    }

    /// Segundos por volta.
    pub fn period(mut self, secs: f32) -> Self {
        self.period = secs.max(0.2);
        self
    }

    /// Cantos do elemento que a camada contorna.
    pub fn radius(mut self, px: f32) -> Self {
        self.radius = px;
        self
    }

    /// `params` do shader; `moving` falso = contorno inteiro, parado.
    pub(super) fn params(&self, (head, tail): (Color, Color), moving: bool) -> ShaderParams {
        let mut p: ShaderParams = [[0.0; 4]; 16];
        p[0] = head.into();
        p[1] = tail.into();
        p[2] = [self.width, self.glow, self.length, if moving { self.period } else { 0.0 }];
        p
    }
}

impl<V> Component<V> for BorderBeam {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let colors = self.colors.unwrap_or((t.ring, t.primary));
        let moving = !cx.reduce_motion();
        let shader = BEAM.with(Clone::clone).map(|s| s.animated(moving));
        if shader.is_none() {
            return layer(None, [[0.0; 4]; 16], self.radius).border(self.width, colors.0);
        }
        layer(shader, self.params(colors, moving), self.radius)
    }
}

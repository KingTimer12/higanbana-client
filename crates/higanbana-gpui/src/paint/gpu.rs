//! `Canvas` de GPU: escala para pixels físicos e grava na `DrawList`.
use super::canvas::Canvas;
use super::images::ImageCache;
use super::shaders::ShaderCache;
use crate::color::Color;
use crate::element::ImageSource;
use crate::error::Error;
use crate::geometry::{Corners, Point, Rect};
use crate::gfx::{Context, DrawList, Quad, Shader, ShaderDraw, ShaderFill};
use crate::style::TextStyle;

const FULL_UV: Rect = Rect::new(0.0, 0.0, 1.0, 1.0);

pub struct GpuCanvas<'l, 'a, 'c> {
    list: &'l mut DrawList<'a>,
    ctx: &'c Context,
    images: &'a ImageCache<'c>,
    /// `None` = sem shaders (desenhos de shader viram `missed`).
    shaders: Option<&'a ShaderCache<'c>>,
    scale: f32,
    /// Primeiro erro do frame (o resto do frame continua sendo desenhado).
    pub error: Option<Error>,
    /// Algum shader `animated` foi desenhado neste quadro (o laço pede o próximo).
    pub animated: bool,
    /// Shaders pedidos fora do cache (hover, canvas direto): o laço cria e repinta.
    pub missed: Vec<Shader>,
}

impl<'l, 'a, 'c> GpuCanvas<'l, 'a, 'c> {
    pub fn new(list: &'l mut DrawList<'a>, ctx: &'c Context, images: &'a ImageCache<'c>, scale: f32) -> Self {
        Self { list, ctx, images, shaders: None, scale, error: None, animated: false, missed: Vec::new() }
    }

    /// Liga os shaders do usuário (`Canvas::shader`) a este cache.
    pub fn with_shaders(mut self, shaders: &'a ShaderCache<'c>) -> Self {
        self.shaders = Some(shaders);
        self
    }

    fn record(&mut self, r: crate::Result<()>) {
        if let Err(e) = r {
            self.error.get_or_insert(e);
        }
    }

    fn corners(&self, c: Corners<f32>) -> Corners<f32> {
        let s = self.scale;
        Corners { top_left: c.top_left * s, top_right: c.top_right * s, bottom_right: c.bottom_right * s, bottom_left: c.bottom_left * s }
    }
}

impl<'a, 'c> Canvas for GpuCanvas<'_, 'a, 'c> {
    fn quad(&mut self, q: &Quad) {
        let s = self.scale;
        let scaled = Quad {
            rect: q.rect.scale(s),
            radius: self.corners(q.radius),
            border_width: q.border_width * s,
            shadow_blur: q.shadow_blur * s,
            ..*q
        };
        let r = self.list.quad(&scaled);
        self.record(r);
    }

    fn image(&mut self, src: &ImageSource, rect: Rect, radius: Corners<f32>, tint: Color) {
        let images: &'a ImageCache<'c> = self.images;
        let Some(img) = images.get(src) else { return };
        let (dest, radius) = (rect.scale(self.scale), self.corners(radius));
        let r = self.list.image(img, dest, FULL_UV, tint, radius);
        self.record(r);
    }

    fn image_uv(&mut self, src: &ImageSource, rect: Rect, uv: Rect, radius: Corners<f32>, tint: Color) {
        let images: &'a ImageCache<'c> = self.images;
        let Some(img) = images.get(src) else { return };
        let (dest, radius) = (rect.scale(self.scale), self.corners(radius));
        let r = self.list.image(img, dest, uv, tint, radius);
        self.record(r);
    }

    fn text(&mut self, text: &str, style: &TextStyle, origin: Point, max_width: Option<f32>, color: Color) {
        let s = self.scale;
        let r = self.ctx.font(&style.font).and_then(|font| {
            let mw = max_width.map_or(0.0, |w| w * s);
            self.list.text(font, style.size * s, origin.x * s, origin.y * s, mw, color, text)
        });
        self.record(r);
    }

    fn push_clip(&mut self, r: Rect) {
        let r = self.list.push_clip(r.scale(self.scale));
        self.record(r);
    }

    fn pop_clip(&mut self) {
        self.list.pop_clip();
    }

    fn layer(&mut self) {
        let r = self.list.layer();
        self.record(r);
    }

    fn shader(&mut self, rect: Rect, radius: Corners<f32>, fill: &ShaderFill, opacity: f32) {
        let shaders: Option<&'a ShaderCache<'c>> = self.shaders;
        if fill.shader.has_error() {
            // Mesmo aviso visual do pintor da árvore, para quem desenha direto no canvas.
            let q = Quad { rect, fill: crate::color::rgb(0xff00ff).fade(opacity), radius, ..Quad::default() };
            return self.quad(&q);
        }
        let Some(gpu) = shaders.and_then(|c| c.get(&fill.shader)) else {
            if !self.missed.iter().any(|m| m.key() == fill.shader.key()) {
                self.missed.push(fill.shader.clone());
            }
            return;
        };
        let d = ShaderDraw {
            rect: rect.scale(self.scale),
            radius: self.corners(radius),
            // Sem `animated(true)` ninguém pede o próximo quadro: o tempo fica em 0 e o desenho não
            // muda quando outra coisa repinta.
            time: if fill.shader.is_animated() { fill.shader.time() } else { 0.0 },
            scale: self.scale,
            opacity,
            params: fill.params,
        };
        let r = self.list.shader(gpu, &d);
        self.record(r);
        self.animated |= fill.shader.is_animated();
    }
}

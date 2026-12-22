//! `Sparkline`: linha por shader WGSL de polilinha (pontos em `params`) e área por `polygon`.
//!
//! O runtime não tem traço nem caminho, então a linha é um shader que mede a distância do pixel
//! aos segmentos vizinhos, e a área sob ela é um `polygon` (rasterizado na CPU com cache por
//! forma). Os `params` têm 16 `vec4`: o 0 é a cor, o 1 a configuração e os 2..9 guardam até
//! `SPARK_MAX_POINTS` alturas, duas por `f32` em 12 bits. Séries maiores passam por `decimate`.
//!
//! Ao empurrar um valor com a janela cheia, a camada desliza um passo para a esquerda com
//! `animate_value` (a forma não muda durante o deslize, então o cache do polígono vale).
//! Com `reduce_motion` o deslize vai direto ao fim. Em repouso nada anima.
//! Sem a feature `shaders` sobra só a área, um pouco mais forte.
use crate::labels::labels;
use crate::color::Color;
use crate::components::basic::Component;
use crate::cx::RenderCx;
use crate::element::{div, polygon, text, Element, ElementId};
use crate::gfx::{Shader, ShaderParams};
use crate::style::{pct, Styled};
use crate::anim::Transition;
use std::borrow::Cow;
use std::collections::VecDeque;

/// Máximo de pontos que cabem nos `params` do shader.
pub const SPARK_MAX_POINTS: usize = 64;
const QUANT: f32 = 4095.0;
const SLIDE: Transition = Transition::ms(240);

/// Reduz `values` a no máximo `max` pontos mantendo a ordem: em cada balde ficam o mínimo e o
/// máximo (na ordem em que aparecem), então picos e vales não somem. `max < 2` vira 2.
pub fn decimate(values: &[f32], max: usize) -> Vec<f32> {
    let max = max.max(2);
    if values.len() <= max {
        return values.to_vec();
    }
    let buckets = max / 2;
    let mut out = Vec::with_capacity(max);
    for b in 0..buckets {
        let (s, e) = (b * values.len() / buckets, (b + 1) * values.len() / buckets);
        let chunk = &values[s..e];
        let (mut lo, mut hi) = (0, 0);
        for (i, v) in chunk.iter().enumerate() {
            if *v < chunk[lo] {
                lo = i;
            }
            if *v > chunk[hi] {
                hi = i;
            }
        }
        if lo == hi {
            out.push(chunk[lo]);
        } else {
            let (a, b) = if lo < hi { (lo, hi) } else { (hi, lo) };
            out.push(chunk[a]);
            out.push(chunk[b]);
        }
    }
    out
}

/// Leva `values` para 0..1 pelo mínimo e máximo (ignora não finitos, que viram 0).
/// Série constante fica no meio (0,5).
pub fn normalize(values: &[f32]) -> Vec<f32> {
    let finite = values.iter().copied().filter(|v| v.is_finite());
    let (lo, hi) = finite.fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let span = hi - lo;
    values
        .iter()
        .map(|&v| if !v.is_finite() { 0.0 } else if span <= f32::EPSILON { 0.5 } else { (v - lo) / span })
        .collect()
}

/// Empacota até `SPARK_MAX_POINTS` alturas 0..1 em `params` 2..9 (duas por `f32`, 12 bits cada),
/// com a cor em 0 e `(n, espessura, margem, 0)` em 1. Pontos a mais são ignorados.
pub fn pack_points(norm: &[f32], color: Color, width: f32, pad: f32) -> ShaderParams {
    let mut p: ShaderParams = [[0.0; 4]; 16];
    let n = norm.len().min(SPARK_MAX_POINTS);
    p[0] = color.into();
    p[1] = [n as f32, width, pad, 0.0];
    for (i, v) in norm.iter().take(n).enumerate() {
        let q = (v.clamp(0.0, 1.0) * QUANT).round();
        let slot = &mut p[2 + i / 8][(i % 8) / 2];
        *slot += if i.is_multiple_of(2) { q * 4096.0 } else { q };
    }
    p
}

/// Série da sparkline: janela deslizante de até `capacity` valores.
#[derive(Debug, Clone)]
pub struct SparklineState {
    values: VecDeque<f32>,
    capacity: usize,
    seq: u64,
}

impl Default for SparklineState {
    fn default() -> Self {
        Self::new(SPARK_MAX_POINTS)
    }
}

impl SparklineState {
    /// Janela vazia de `capacity` valores (mínimo 2).
    pub fn new(capacity: usize) -> Self {
        Self { values: VecDeque::new(), capacity: capacity.max(2), seq: 0 }
    }

    /// Janela com `values` (os últimos `capacity`), sem animar.
    pub fn with_values(capacity: usize, values: impl IntoIterator<Item = f32>) -> Self {
        let mut s = Self::new(capacity);
        s.set(values);
        s
    }

    /// Troca toda a série sem animar.
    pub fn set(&mut self, values: impl IntoIterator<Item = f32>) {
        self.values = values.into_iter().collect();
        while self.values.len() > self.capacity {
            self.values.pop_front();
        }
    }

    /// Acrescenta um valor; com a janela cheia o mais antigo sai e a linha desliza.
    pub fn push(&mut self, v: f32) {
        self.values.push_back(v);
        if self.values.len() > self.capacity {
            self.values.pop_front();
            self.seq += 1;
        }
    }

    pub fn clear(&mut self) {
        self.values.clear();
    }

    pub fn values(&self) -> impl Iterator<Item = f32> + '_ {
        self.values.iter().copied()
    }

    pub fn last(&self) -> Option<f32> {
        self.values.back().copied()
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Quantos deslizes já houve (cresce a cada `push` com a janela cheia).
    pub fn seq(&self) -> u64 {
        self.seq
    }
}

thread_local! {
    /// Traduzido uma vez por thread: o cache de GPU é por `Shader`.
    static LINE: Option<Shader> = Shader::wgsl(include_str!("sparkline.wgsl")).ok();
}

/// `Sparkline::new("cpu", &self.cpu).w(120.0).render(cx)`.
pub struct Sparkline<'a> {
    id: ElementId,
    state: &'a SparklineState,
    width: Option<f32>,
    height: f32,
    line_width: f32,
    color: Option<Color>,
    area: bool,
    empty: Cow<'static, str>,
}

impl<'a> Sparkline<'a> {
    pub fn new(id: impl Into<ElementId>, state: &'a SparklineState) -> Self {
        Self { id: id.into(), state, width: None, height: 32.0, line_width: 1.5, color: None, area: true, empty: labels().no_data.into() }
    }

    /// Largura fixa (padrão: ocupa a largura do pai).
    pub fn w(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    /// Altura (padrão 32).
    pub fn h(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    /// Espessura da linha em px (padrão 1,5).
    pub fn line_width(mut self, w: f32) -> Self {
        self.line_width = w.max(0.5);
        self
    }

    /// Cor da linha (padrão `primary`); a área usa a mesma cor transparente.
    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }

    /// Área preenchida sob a linha (padrão sim).
    pub fn area(mut self, on: bool) -> Self {
        self.area = on;
        self
    }

    /// Texto sem dados (vazio = só a linha de base).
    pub fn empty(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.empty = t.into();
        self
    }
}

impl<V: 'static> Component<V> for Sparkline<'_> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let color = self.color.unwrap_or(t.primary);
        let h = self.height;
        let mut root = div().relative().flex_shrink_0().h(h).overflow_hidden();
        root = match self.width {
            Some(w) => root.w(w),
            None => root.w_full(),
        };
        let st = self.state;
        // O deslize segue `seq` mesmo sem desenhar, para não animar ao reaparecer.
        let shown = cx.animate_value(ElementId::from(("spark-seq", self.id.0 as usize)), st.seq() as f32, SLIDE);
        if st.is_empty() {
            let base = div().absolute().left(0.0).top(h / 2.0).w_full().h(1.0).border_dashed().border(1.0, t.border);
            root = root.child(base);
            if !self.empty.is_empty() {
                let label = div().absolute().left(0.0).top(0.0).size_full().items_center().justify_center();
                root = root.child(label.text_size(t.typography.xs).text_color(t.muted_foreground).child(text(self.empty.clone())));
            }
            return root;
        }
        let raw: Vec<f32> = st.values().collect();
        let mut pts = normalize(&decimate(&raw, SPARK_MAX_POINTS));
        if pts.len() == 1 {
            pts.push(pts[0]);
        }
        let n = pts.len();
        // Deslize só quando cada ponto é um valor (sem decimação) e a janela está cheia.
        let slide = if raw.len() <= SPARK_MAX_POINTS && st.len() == st.capacity() { (st.seq() as f32 - shown).clamp(0.0, 1.0) } else { 0.0 };
        let pad = self.line_width + 1.0;
        let y = |v: f32| (pad + (1.0 - v) * (h - 2.0 * pad)) / h;
        let mut layer = div().absolute().top(0.0).left(pct(slide * 100.0 / (n - 1) as f32)).size_full();
        let line = LINE.with(|s| s.clone());
        if self.area {
            let mut shape: Vec<(f32, f32)> = pts.iter().enumerate().map(|(i, &v)| (i as f32 / (n - 1) as f32, y(v))).collect();
            shape.push((1.0, 1.0));
            shape.push((0.0, 1.0));
            let a = if line.is_some() { 0.16 } else { 0.4 };
            layer = layer.child(polygon(shape, color.alpha(color.a * a)).absolute().left(0.0).top(0.0).size_full());
        }
        if let Some(s) = line {
            let params = pack_points(&pts, color, self.line_width, pad);
            layer = layer.child(div().absolute().left(0.0).top(0.0).size_full().shader(&s, params));
        }
        root.child(layer)
    }
}

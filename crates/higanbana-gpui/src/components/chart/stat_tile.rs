//! `StatTile`: número grande com tween e contagem rolando (odômetro), delta e tendência opcionais.
//!
//! `StatTileState::set` guarda o valor anterior e sobe uma geração; o componente anima a geração
//! com `cx.animate` e interpola entre os dois valores em `f64` (sem perder precisão em números
//! grandes). Durante o tween cada dígito é uma coluna recortada que rola: o das unidades gira
//! contínuo e os de cima só viram quando o de baixo passa de 9 para 0 (`odometer`). Parado, é
//! texto comum. Com `reduce_motion` o número salta direto.
use crate::anim::Transition;
use crate::color::Color;
use crate::components::basic::Component;
use crate::cx::RenderCx;
use crate::element::{div, text, Element, ElementId};
use crate::icon::icon;
use crate::style::Styled;
use crate::theme::Theme;
use std::borrow::Cow;

const TWEEN: Transition = Transition::ms(700);
/// Abaixo disto (em pontos percentuais) o delta conta como estável.
pub const FLAT_TOLERANCE: f64 = 0.05;

/// Um caractere do número: dígito com quanto já rolou para o próximo (0..1), ou símbolo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Glyph {
    Digit { d: u8, frac: f32 },
    Sym(char),
}

/// Glifos de `v` com `decimals` casas no formato pt-BR (`1.234,5`). `frac` de cada dígito diz
/// quanto ele já rolou rumo ao seguinte: o último gira com a parte fracionária, os outros só
/// quando tudo abaixo deles está em 9 (como um odômetro).
pub fn odometer(v: f64, decimals: u32) -> Vec<Glyph> {
    if !v.is_finite() {
        return "—".chars().map(Glyph::Sym).collect();
    }
    let m = v.abs() * 10f64.powi(decimals as i32);
    let base = (m + 1e-9).floor();
    let fract = (m - base).max(0.0);
    let base = base as u128;
    let digits = base.to_string().len().max(decimals as usize + 1);
    let mut out = Vec::with_capacity(digits + digits / 3 + 2);
    if v < 0.0 && (base > 0 || fract > 0.0) {
        out.push(Glyph::Sym('-'));
    }
    for j in (0..digits).rev() {
        let pow = 10u128.pow(j as u32);
        let d = ((base / pow) % 10) as u8;
        let frac = if j == 0 {
            fract
        } else {
            let r = ((base % pow) as f64 + fract) / pow as f64;
            (r * 10.0 - 9.0).max(0.0)
        };
        out.push(Glyph::Digit { d, frac: frac as f32 });
        let k = j as i64 - decimals as i64; // potência de 10 deste dígito no número real
        if k == 0 && decimals > 0 {
            out.push(Glyph::Sym(','));
        } else if k > 0 && k % 3 == 0 {
            out.push(Glyph::Sym('.'));
        }
    }
    out
}

/// `v` arredondado em `decimals` casas, formato pt-BR (`-1.234,50`).
pub fn format_number(v: f64, decimals: u32) -> String {
    let q = 10f64.powi(decimals as i32);
    let r = (v * q).round() / q;
    odometer(r, decimals)
        .into_iter()
        .map(|g| match g {
            Glyph::Digit { d, .. } => (b'0' + d) as char,
            Glyph::Sym(c) => c,
        })
        .collect()
}

/// Valor entre `from` e `to` no progresso `p` (0..1, cortado).
pub fn tween(from: f64, to: f64, p: f32) -> f64 {
    from + (to - from) * p.clamp(0.0, 1.0) as f64
}

/// Sentido do delta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatTrend {
    Up,
    Down,
    Flat,
}

impl StatTrend {
    /// Tendência de um delta em pontos percentuais (`FLAT_TOLERANCE` conta como estável).
    pub fn of(delta: f64) -> Self {
        if !delta.is_finite() || delta.abs() < FLAT_TOLERANCE {
            StatTrend::Flat
        } else if delta > 0.0 {
            StatTrend::Up
        } else {
            StatTrend::Down
        }
    }

    /// Cor: subir é bom (`success`) a menos que `down_is_good`.
    pub fn color(self, t: &Theme, down_is_good: bool) -> Color {
        match (self, down_is_good) {
            (StatTrend::Flat, _) => t.muted_foreground,
            (StatTrend::Up, false) | (StatTrend::Down, true) => t.success,
            _ => t.destructive,
        }
    }
}

/// Texto do delta: `+12,3%`, `−4,0%`, `0,0%`.
pub fn format_delta(delta: f64) -> String {
    let s = format_number(delta.abs(), 1);
    match StatTrend::of(delta) {
        StatTrend::Up => format!("+{s}%"),
        StatTrend::Down => format!("−{s}%"),
        StatTrend::Flat => format!("{}%", format_number(0.0, 1)),
    }
}

/// Valor exibido pelo `StatTile`: guarda o anterior para o tween.
#[derive(Debug, Clone, Default)]
pub struct StatTileState {
    prev: f64,
    value: f64,
    generation_n: u64,
}

impl StatTileState {
    /// Começa em `v`, sem animar.
    pub fn new(v: f64) -> Self {
        Self { prev: v, value: v, generation_n: 0 }
    }

    /// Novo valor: anima do atual até `v`. Igual ao atual não faz nada.
    pub fn set(&mut self, v: f64) {
        if v != self.value {
            self.prev = self.value;
            self.value = v;
            self.generation_n += 1;
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn previous(&self) -> f64 {
        self.prev
    }

    /// Quantas trocas já houve.
    pub fn generation(&self) -> u64 {
        self.generation_n
    }
}

/// `StatTile::new("receita", "Receita", &self.receita).prefix("R$ ").delta(12.5).render(cx)`.
pub struct StatTile<'a> {
    id: ElementId,
    label: Cow<'static, str>,
    state: &'a StatTileState,
    decimals: u32,
    prefix: Cow<'static, str>,
    suffix: Cow<'static, str>,
    delta: Option<f64>,
    down_is_good: bool,
    caption: Cow<'static, str>,
    loading: bool,
}

impl<'a> StatTile<'a> {
    pub fn new(id: impl Into<ElementId>, label: impl Into<Cow<'static, str>>, state: &'a StatTileState) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            state,
            decimals: 0,
            prefix: "".into(),
            suffix: "".into(),
            delta: None,
            down_is_good: false,
            caption: "".into(),
            loading: false,
        }
    }

    /// Casas decimais (padrão 0).
    pub fn decimals(mut self, n: u32) -> Self {
        self.decimals = n.min(6);
        self
    }

    pub fn prefix(mut self, s: impl Into<Cow<'static, str>>) -> Self {
        self.prefix = s.into();
        self
    }

    pub fn suffix(mut self, s: impl Into<Cow<'static, str>>) -> Self {
        self.suffix = s.into();
        self
    }

    /// Variação em pontos percentuais, com seta e cor.
    pub fn delta(mut self, pct: f64) -> Self {
        self.delta = Some(pct);
        self
    }

    /// Cair é bom (latência, erros): inverte as cores do delta.
    pub fn down_is_good(mut self, on: bool) -> Self {
        self.down_is_good = on;
        self
    }

    /// Texto pequeno ao lado do delta (ex.: "vs. semana passada").
    pub fn caption(mut self, s: impl Into<Cow<'static, str>>) -> Self {
        self.caption = s.into();
        self
    }

    /// Mostra `—` no lugar do número.
    pub fn loading(mut self, on: bool) -> Self {
        self.loading = on;
        self
    }
}

impl<V: 'static> Component<V> for StatTile<'_> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let size = t.typography.xl * 1.5;
        let line_h = (size * 1.25).round();
        let st = self.state;
        let g = st.generation() as f32;
        let shown_gen = cx.animate(ElementId::from(("stat-gen", self.id.0 as usize)), g, TWEEN);
        let p = 1.0 - (g - shown_gen).clamp(0.0, 1.0);

        let mut number = div().flex_row().items_center().h(line_h).text_size(size).font_weight(600).text_color(t.foreground).whitespace_nowrap();
        if !self.prefix.is_empty() {
            number = number.child(text(self.prefix.clone()));
        }
        if self.loading {
            number = number.child(div().text_color(t.muted_foreground).child(text("—")));
        } else if p >= 1.0 {
            number = number.child(text(format_number(st.value(), self.decimals)));
        } else {
            // Rolando: dígitos em colunas de largura fixa recortadas na altura da linha.
            let dw = cx.measure_text("0", size, None).width.ceil();
            let shown = tween(st.previous(), st.value(), p);
            for gl in odometer(shown, self.decimals) {
                number = number.child(match gl {
                    Glyph::Sym(c) => text(c.to_string()),
                    Glyph::Digit { d, frac } => {
                        let next = (d + 1) % 10;
                        let strip = div().flex_col().translate_y(-frac * line_h).child(div().h(line_h).items_center().child(text(d.to_string()))).child(div().h(line_h).items_center().child(text(next.to_string())));
                        div().w(dw).h(line_h).overflow_hidden().child(strip)
                    }
                });
            }
        }
        if !self.suffix.is_empty() {
            number = number.child(text(self.suffix.clone()));
        }

        let mut tile = div()
            .flex_col()
            .gap(4.0)
            .p(16.0)
            .min_w(160.0)
            .rounded(t.radius)
            .border(1.0, t.border)
            .bg(t.card)
            .child(div().text_size(t.typography.sm).text_color(t.muted_foreground).child(text(self.label.clone())))
            .child(number);
        if self.delta.is_some() || !self.caption.is_empty() {
            let mut foot = div().flex_row().items_center().gap(6.0).text_size(t.typography.xs).text_color(t.muted_foreground);
            if let Some(dv) = self.delta {
                let tr = StatTrend::of(dv);
                let c = tr.color(t, self.down_is_good);
                let name = match tr {
                    StatTrend::Up => "arrow-up",
                    StatTrend::Down => "arrow-down",
                    StatTrend::Flat => "minus",
                };
                let badge = div().flex_row().items_center().gap(2.0).px(6.0).py(1.0).rounded(t.radius).bg(c.alpha(0.12)).text_color(c).font_weight(600).child(icon(name).size(12.0)).child(text(format_delta(dv)));
                foot = foot.child(badge);
            }
            if !self.caption.is_empty() {
                foot = foot.child(text(self.caption.clone()));
            }
            tile = tile.child(foot);
        }
        tile
    }
}

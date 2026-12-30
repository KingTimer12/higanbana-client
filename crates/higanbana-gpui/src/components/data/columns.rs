//! Colunas da grade: definição, larguras (somas prefixas via `Axis1D`) e auto-ajuste.
use crate::color::Color;
use crate::components::list::Axis1D;
use std::borrow::Cow;

/// Menor largura do auto-ajuste e do padrão.
pub const FIT_MIN: f32 = 72.0;
/// Maior largura do auto-ajuste e do padrão.
pub const FIT_MAX: f32 = 380.0;
/// Menor largura num arraste da borda.
pub const DRAG_MIN: f32 = 40.0;
/// Linhas usadas como amostra no auto-ajuste.
pub const FIT_SAMPLE: usize = 64;

/// Lado do ícone do cabeçalho e o espaço entre as partes dele.
pub(super) const HEADER_ICON: f32 = 14.0;
const HEADER_GAP: f32 = 4.0;

/// Alinhamento do texto na coluna (números à direita).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Right,
}

/// Uma coluna: nome, ícone e detalhe no cabeçalho, alinhamento, largura inicial e se ordena.
#[derive(Clone, Debug)]
pub struct GridColumn {
    pub name: Cow<'static, str>,
    pub align: Align,
    /// Largura inicial; `None` = padrão do Violet pelo nome.
    pub width: Option<f32>,
    pub sortable: bool,
    /// Texto discreto depois do nome (o tipo da coluna).
    pub detail: Option<Cow<'static, str>>,
    /// Ícone Lucide antes do nome.
    pub icon: Option<&'static str>,
    /// Cor do ícone; `None` = `muted_foreground`.
    pub icon_color: Option<Color>,
}

impl GridColumn {
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        GridColumn { name: name.into(), align: Align::Left, width: None, sortable: true, detail: None, icon: None, icon_color: None }
    }

    /// Alinha à direita (números).
    pub fn numeric(mut self) -> Self {
        self.align = Align::Right;
        self
    }

    pub fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn sortable(mut self, on: bool) -> Self {
        self.sortable = on;
        self
    }

    /// Texto discreto depois do nome, como o tipo (`id int4`). Com pouco espaço, some antes dele.
    pub fn detail(mut self, d: impl Into<Cow<'static, str>>) -> Self {
        self.detail = Some(d.into());
        self
    }

    /// Ícone Lucide antes do nome (chave primária, tipo).
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn icon_color(mut self, c: Color) -> Self {
        self.icon_color = Some(c);
        self
    }

    /// Largura do conteúdo do cabeçalho. `measure(texto, pequeno)` mede o nome e o detalhe.
    pub(super) fn header_width(&self, mut measure: impl FnMut(&str, bool) -> f32) -> f32 {
        let icon = if self.icon.is_some() { HEADER_ICON + HEADER_GAP } else { 0.0 };
        let detail = self.detail.as_deref().map_or(0.0, |d| measure(d, true) + HEADER_GAP);
        icon + measure(&self.name, false) + detail
    }

    /// Largura inicial sem amostras: a de `default_width` mais o ícone e o detalhe.
    fn initial_width(&self) -> f32 {
        let chars = |s: &str| s.chars().count() as f32;
        let extra = self.header_width(|s, small| if small { chars(s) * 6.6 } else { 0.0 });
        (default_width(&self.name, []) + extra).min(FIT_MAX)
    }
}

/// Largura inicial do Violet (`results.rs:1349`): pelo nome e pelo maior valor das
/// primeiras 64 amostras, em caracteres × 7,6 + 28, presa em 72..380.
pub fn default_width<'a>(name: &str, samples: impl IntoIterator<Item = &'a str>) -> f32 {
    let longest = samples
        .into_iter()
        .take(FIT_SAMPLE)
        .map(|v| v.lines().next().unwrap_or_default().chars().count())
        .max()
        .unwrap_or(4)
        .max(name.chars().count() + 3);
    (longest as f32 * 7.6 + 28.0).clamp(FIT_MIN, FIT_MAX)
}

/// Largura do auto-ajuste a partir da maior largura medida (texto) e do cabeçalho.
pub fn fit_width(widest_text: f32, header: f32) -> f32 {
    (widest_text + 24.0).max(header + 36.0).clamp(FIT_MIN, FIT_MAX)
}

/// Larguras efetivas: as guardadas, ou o padrão de cada coluna.
pub fn effective_widths(saved: &[f32], columns: &[GridColumn]) -> Vec<f32> {
    columns
        .iter()
        .enumerate()
        .map(|(i, c)| saved.get(i).copied().unwrap_or_else(|| c.width.unwrap_or_else(|| c.initial_width())))
        .collect()
}

/// Eixo horizontal das colunas (somas prefixas, busca binária).
pub fn axis(widths: &[f32]) -> Axis1D {
    Axis1D::from_sizes(widths, 0.0)
}

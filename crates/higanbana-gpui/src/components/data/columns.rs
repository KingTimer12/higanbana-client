//! Colunas da grade: definição, larguras (somas prefixas via `Axis1D`) e auto-ajuste.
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

/// Alinhamento do texto na coluna (números à direita).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Right,
}

/// Uma coluna: nome no cabeçalho, alinhamento, largura inicial e se ordena.
#[derive(Clone, Debug)]
pub struct GridColumn {
    pub name: Cow<'static, str>,
    pub align: Align,
    /// Largura inicial; `None` = padrão do Violet pelo nome.
    pub width: Option<f32>,
    pub sortable: bool,
}

impl GridColumn {
    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        GridColumn { name: name.into(), align: Align::Left, width: None, sortable: true }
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
        .map(|(i, c)| saved.get(i).copied().unwrap_or_else(|| c.width.unwrap_or_else(|| default_width(&c.name, []))))
        .collect()
}

/// Eixo horizontal das colunas (somas prefixas, busca binária).
pub fn axis(widths: &[f32]) -> Axis1D {
    Axis1D::from_sizes(widths, 0.0)
}

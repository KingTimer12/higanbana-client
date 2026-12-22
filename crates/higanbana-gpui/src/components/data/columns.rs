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
/// Ícone do cabeçalho e espaço entre as partes dele.
pub(crate) const HEAD_ICON: f32 = 12.0;
pub(crate) const HEAD_GAP: f32 = 4.0;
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
    /// Segundo texto do cabeçalho, discreto (ex.: o tipo).
    pub detail: Option<Cow<'static, str>>,
    /// Nome do ícone antes do nome da coluna.
    pub icon: Option<&'static str>,
    /// Cor do ícone; `None` = `primary` do tema.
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

    /// Segundo texto do cabeçalho, menor e apagado, depois do nome (ex.: o tipo). Falta de
    /// espaço corta ele antes do nome.
    pub fn detail(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.detail = Some(text.into());
        self
    }

    /// Ícone antes do nome (ex.: uma chave): um dos embutidos ou registrado com `icon::register`.
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn icon_color(mut self, c: Color) -> Self {
        self.icon_color = Some(c);
        self
    }

    /// Largura que o ícone e o detalhe (com `detail` px de texto) somam ao cabeçalho.
    pub(crate) fn extra_width(&self, detail: f32) -> f32 {
        let icon = if self.icon.is_some() { HEAD_ICON + HEAD_GAP } else { 0.0 };
        icon + if self.detail.is_some() { detail + HEAD_GAP } else { 0.0 }
    }

    /// Largura sem medição: a do nome mais o ícone e o detalhe (≈ 6,5 px por caractere).
    fn natural_width(&self) -> f32 {
        let detail = self.detail.as_ref().map_or(0.0, |d| d.chars().count() as f32 * 6.5);
        (default_width(&self.name, []) + self.extra_width(detail)).min(FIT_MAX)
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
        .map(|(i, c)| saved.get(i).copied().unwrap_or_else(|| c.width.unwrap_or_else(|| c.natural_width())))
        .collect()
}

/// Eixo horizontal das colunas (somas prefixas, busca binária).
pub fn axis(widths: &[f32]) -> Axis1D {
    Axis1D::from_sizes(widths, 0.0)
}

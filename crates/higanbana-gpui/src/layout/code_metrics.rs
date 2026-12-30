//! Grade do editor de código: largura da célula, altura da linha e do gutter.
use super::measure::{MeasureCache, TextMeasurer};
use crate::code::wrap::MIN_COLS;
use crate::element::CodeData;
use crate::style::TextStyle;

/// Medidas da grade monoespaçada, em pixels do layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CodeMetrics {
    pub cell_w: f32,
    pub line_h: f32,
    pub text_h: f32,
    pub gutter_w: f32,
}

/// Mede uma vez por (fonte, tamanho): o cache guarda as medidas de "0…0" e " ".
pub(crate) fn code_metrics(cache: &mut MeasureCache, m: &mut dyn TextMeasurer, d: &CodeData, style: &TextStyle) -> CodeMetrics {
    const ZEROS: &str = "0000000000000000";
    let cell_w = (cache.measure(m, ZEROS, style, None).width / ZEROS.len() as f32).max(1.0);
    let text_h = cache.measure(m, " ", style, None).height;
    let line_h = (style.size * d.line_height).max(text_h).round();
    let gutter_w = if d.gutter {
        // Dígitos da última linha (mínimo 3) + margem dos dois lados.
        let digits = (d.snap.line_count().ilog10() as usize + 1).max(3);
        (digits as f32 * cell_w + 2.0 * cell_w).ceil()
    } else {
        0.0
    };
    CodeMetrics { cell_w, line_h, text_h, gutter_w }
}

/// Colunas da quebra de linha num editor de `width` px (0 = sem quebra).
pub(crate) fn code_wrap_cols(d: &CodeData, k: &CodeMetrics, width: f32) -> usize {
    if !d.wrap {
        return 0;
    }
    (((width - k.gutter_w - 2.0 * d.padding) / k.cell_w).floor().max(0.0) as usize).max(MIN_COLS)
}

/// Tamanho natural (texto inteiro sem rolar). Com quebra, a altura depende da largura dada.
pub(crate) fn code_content_size(d: &CodeData, k: &CodeMetrics, width: Option<f32>) -> (f32, f32) {
    let w = k.gutter_w + d.snap.max_cols as f32 * k.cell_w + 2.0 * d.padding + k.cell_w;
    let map = width.filter(|_| d.wrap).map(|w| d.snap.wrap(code_wrap_cols(d, k, w)));
    let h = d.snap.rows(map.as_deref()).len() as f32 * k.line_h + 2.0 * d.padding;
    (w, h)
}

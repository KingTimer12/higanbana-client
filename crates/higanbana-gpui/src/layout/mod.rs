//! Layout com taffy: estilo -> taffy, medição de texto e posições absolutas.
mod answers;
mod code_metrics;
mod engine;
mod flat_tree;
mod measure;
mod position;
mod style_map;

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod tests_clamp;
#[cfg(test)]
mod tests_partial;

pub use engine::LayoutEngine;
pub use measure::{MeasureCache, TextMeasurer};
pub(crate) use measure::clamp_text;
pub(crate) use code_metrics::{code_content_size, code_metrics, code_wrap_cols, CodeMetrics};
pub(crate) use style_map::same_layout;
pub(crate) use position::{padding_box, position, ScrollOffsets};

#[cfg(test)]
pub(crate) use measure::tests::FakeMeasurer;

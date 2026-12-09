//! Gráficos pequenos para painéis: `Sparkline`, `BarChart` e `StatTile`.
//!
//! A conta (decimação, normalização, escala, ticks, odômetro) é pura e testada em `tests.rs`;
//! os arquivos de componente só montam elementos com as cores do `Theme`.
mod bar_chart;
mod sparkline;
mod stat_tile;
#[cfg(test)]
mod tests;

pub use bar_chart::{bar_span, fmt_tick, nice_ticks, BarChart};
pub use sparkline::{decimate, normalize, pack_points, Sparkline, SparklineState, SPARK_MAX_POINTS};
pub use stat_tile::{format_delta, format_number, odometer, tween, Glyph, StatTile, StatTileState, StatTrend, FLAT_TOLERANCE};

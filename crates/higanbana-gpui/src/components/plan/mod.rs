//! TreeTable: plano de execução de query (estilo EXPLAIN) e flame graph.
//!
//! Escolha: componente próprio sobre `TreeState` (não `DataGrid` com coluna em árvore).
//! A grade traz seleção retangular, edição e ordenação que não fazem sentido num plano
//! (ordenar quebraria a árvore), e as células do plano são barras e deltas, não texto.
//! `TreeState` já dá expansão e achatamento com cache; o resto é uma lista virtualizada
//! de linhas de altura fixa com colunas de largura fixa.
//!
//! - `plan`: arena, valores próprios, barras, layout do flame graph e deltas (puro);
//! - `plan_state`: `PlanState` (plano, plano anterior, métrica, expansão);
//! - `tree_table`: `TreeTable` e `FlameGraph` (render).
#[allow(clippy::module_inception)]
pub mod plan;
mod plan_state;
mod tree_table;
#[cfg(test)]
mod tests;

pub use plan::{bar_fraction, compare, flame_layout, heat_color, BadgeTone, Change, Delta, FlameRect, Metric, Plan, PlanBadge, PlanNode, Trend, SAME_TOLERANCE};
pub use plan_state::PlanState;
pub use tree_table::{FlameGraph, TreeTable, DETAIL_LINE_H, FLAME_ROW_H, PLAN_ROW_H};

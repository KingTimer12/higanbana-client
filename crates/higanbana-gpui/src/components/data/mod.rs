//! Componentes do grupo `data`: `DataGrid` (grade virtualizada de resultados).
//!
//! - `selection`: seleção do Violet guardada como retângulos;
//! - `grid_state`: `DataGridState`, navegação por teclado e ordenação;
//! - `columns`: colunas, larguras e auto-ajuste;
//! - `cells`: `CellContent` e tons de linha/célula;
//! - `edit`: edição inline com `Input` em overlay;
//! - `data_grid`: render.
mod cells;
mod columns;
mod data_grid;
mod edit;
mod grid_state;
mod selection;

#[cfg(test)]
mod tests;

pub use cells::{cell_tint, row_tint, CellContent, CellStyle, RowStyle};
pub use columns::{default_width, fit_width, Align, GridColumn, DRAG_MIN, FIT_MAX, FIT_MIN, FIT_SAMPLE};
pub use data_grid::{scroll_target, DataGrid, HEADER_H, ROW_H};
pub use grid_state::{DataGridState, EditState, GridKey, Nav, SortDir, FLASH};
pub use selection::{rows_to_delimited, Block, CellPos, Mode, Selection};

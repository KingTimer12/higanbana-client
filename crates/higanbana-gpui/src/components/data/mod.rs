//! Componentes do grupo `data`: `DataGrid` (grade virtualizada de resultados).
//!
//! - `selection`: seleção do Violet guardada como retângulos;
//! - `grid_state`: `DataGridState`, navegação por teclado e ordenação;
//! - `row_order`: `RowOrder`, permutação das linhas e as coordenadas de tela e de origem;
//! - `rows`: posição das linhas, com a linha extra (`detail`);
//! - `columns`: colunas, larguras e auto-ajuste;
//! - `cells`: `CellContent` e tons de linha/célula;
//! - `edit`: edição inline com `Input` em overlay;
//! - `cell_tip`: dica com o valor inteiro da célula sob o mouse;
//! - `data_grid`: render; `header`: cabeçalho; `pointer`: mouse e menu de contexto.
//!
//! E a `TreeView` (árvore virtualizada):
//! - `tree_state`: `TreeState`, achatamento com cache, filtro, seleção e teclado;
//! - `node_ids`: `NodeIds`, de chave do app para `NodeId`;
//! - `tree_view`: render, arrastar e soltar e animações.
mod cell_tip;
mod cells;
mod columns;
mod data_grid;
mod edit;
mod grid_state;
mod header;
mod node_ids;
mod pointer;
mod row_order;
mod rows;
mod selection;
mod tree_state;
mod tree_view;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_detail;
#[cfg(test)]
mod tests_menu;
#[cfg(test)]
mod tests_tree;

pub use cells::{cell_tint, row_tint, CellContent, CellStyle, RowStyle};
pub use columns::{default_width, fit_width, Align, GridColumn, DRAG_MIN, FIT_MAX, FIT_MIN, FIT_SAMPLE};
pub use data_grid::{scroll_target, DataGrid, HEADER_H, ROW_H};
pub use grid_state::{DataGridState, EditState, GridKey, Nav, SortDir, FLASH};
pub use pointer::GridTarget;
pub use row_order::RowOrder;
pub use selection::{grid_clipboard, grid_html, rows_to_delimited, Block, CellPos, Mode, Selection};
pub use node_ids::NodeIds;
pub use tree_state::{flatten, flatten_with, ChildState, FlattenOpts, match_span, matches_filter, Children, DropPosition, FlatRow, NodeId, RowKind, TreeKey, TreeState};
pub use tree_view::{status_color, NodeStatus, TreeDrag, TreeView, TREE_ROW_H};

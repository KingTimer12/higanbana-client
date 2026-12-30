//! Componentes do grupo `layout`: Splitter (painéis redimensionáveis).
//!
//! Segue as regras de `basic`: estado na view com lente, lógica pura em
//! `splitter_state.rs` (testada sem árvore) e animação só pelo `cx.animate*`.
mod splitter;
mod splitter_state;

#[cfg(test)]
mod tests;

pub use splitter::{Panel, Splitter, HANDLE_HIT, HANDLE_LINE};
pub use splitter_state::{drag, layout, split_fractions, Drag, PanelSize, PanelSpec, SplitterState};

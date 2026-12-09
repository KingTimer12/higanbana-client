//! DiffView: diff de linhas (Myers) com destaque por palavras, unificado ou lado a lado.
#[allow(clippy::module_inception)] // o roadmap pede `diff.rs`: Myers puro.
pub mod diff;
mod diff_state;
mod diff_view;
#[cfg(test)]
mod tests;

pub use diff::{diff, diff_limited, diff_lines, diff_words, split_words, DiffOp, DiffTag};
pub use diff_state::{segments, DiffMode, DiffRow, DiffState, RowKind};
pub use diff_view::DiffView;

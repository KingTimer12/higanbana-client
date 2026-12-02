//! Texto rico e de várias linhas: documento com estilos e blocos, layout com quebra de
//! linha, edição, atalhos de markdown e conversão para markdown/HTML. É o estado por
//! trás da `TextArea` e do `RichEditor`.
mod doc;
mod edit;
mod keys;
pub(crate) mod layout;
mod markdown;
mod state;

#[cfg(test)]
mod tests;

pub use doc::{Align, Attrs, Block, BlockKind, Fragment, Mark};
pub(crate) use doc::Doc;
pub use layout::FlowLayout;
pub(crate) use state::FlowView;
pub use state::{RichTextState, TextAreaState};

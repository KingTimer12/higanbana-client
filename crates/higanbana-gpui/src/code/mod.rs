//! Editor de código multilinha sem GPU: buffer com cursor e seleção, desfazer,
//! indentação, comentários, busca, realce de sintaxe, autocompletar e snippets.
//! O elemento `code_view` pinta o estado; o componente `CodeEditor` junta tudo.
mod completion;
mod edit;
mod extras;
mod find;
mod highlight;
mod keys;
pub(crate) mod lines;
mod nav;
mod smooth;
mod state;
pub(crate) mod wrap;

#[cfg(test)]
mod tests;

pub use completion::{Completion, CompletionItem, CompletionKind, CompletionRequest, CompletionTrigger, Snippet};
pub use extras::ExtrasState;
pub use find::{find_all, FindState};
pub use highlight::{Highlighter, Language, PlainText, SyntaxTheme, Token, TokenKind, TokenStyle};
pub use lines::Snapshot;
pub(crate) use smooth::ScrollAnim;
pub use smooth::{ease_out_cubic, eased, SCROLL_MS};
pub(crate) use state::HoverCard;
pub use state::{CodeEditorState, Diagnostic, EditorConfig, HoverInfo, Severity, Signature};

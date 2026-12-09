//! ChatPanel: conversa com um assistente, com resposta chegando aos pedaços (streaming).
//!
//! - `chat_state`: mensagens, divisão em trechos de markdown e de código, cache de alturas
//!   e regra de seguir o fim (puro);
//! - `chat_panel`: `ChatPanel` (render).
mod chat_panel;
mod chat_state;
#[cfg(test)]
mod tests;

pub use chat_panel::{ChatPanel, CHAT_ESTIMATE};
pub use chat_state::{dot_alpha, keep_following, split_segments, ChatMessage, ChatPart, ChatRole, ChatState, Segment};

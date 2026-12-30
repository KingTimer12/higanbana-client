//! Atualização sem reconstruir a view: sinais ligados a elementos e movimento resolvido
//! só na pintura (hover com transição, entrada, laço). O laço do app repinta (ou, se o estilo
//! ligado muda o layout, refaz só o layout) em vez de chamar `View::render`.
mod blend;
mod motion;
mod signal;
#[cfg(test)]
mod tests;

pub(crate) use blend::blend;
pub(crate) use motion::{BindTarget, Motion};
pub use motion::{live_text, Enter};
pub(crate) use signal::take_pending;
pub use signal::Signal;

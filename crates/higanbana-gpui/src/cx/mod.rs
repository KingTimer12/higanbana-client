//! Contextos entregues à view: de render (leitura, animação) e de evento (pedidos ao app).
mod event;
mod memo;
mod render;
mod timer;
mod mailbox;
pub(crate) mod services;
#[cfg(test)]
mod tests_services;
mod responder;
mod task;
#[cfg(test)]
mod tests_mailbox;
#[cfg(test)]
mod tests_task;

pub use mailbox::{Inbox, Mailbox};
pub(crate) use mailbox::inbox;

pub(crate) use event::{CaptureFn, FocusRequest};
pub use memo::memo_key;
pub(crate) use memo::{Read, Recording};
pub use event::{EventCx, ScrollRequest};
pub(crate) use render::Deferred;
pub use render::{FocusInfo, RenderCx};
pub use responder::Responder;
pub use task::{TaskId, Tasks};
pub use timer::{TimerId, Timers};

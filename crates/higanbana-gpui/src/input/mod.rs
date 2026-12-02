//! Entrada sobre a `Tree`: hit testing, hover, clique, ponteiro com captura, rolagem,
//! foco, teclado e fechamento de overlays.
mod dismiss;
mod dispatch;
mod drag;
mod focus;
mod hit;
mod hover;
mod key;
mod keyboard;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_focus;
#[cfg(test)]
mod tests_overlay;
#[cfg(test)]
mod tests_double_click;
#[cfg(test)]
mod tests_drag;

pub use dispatch::SCROLL_STEP;
pub(crate) use drag::DragSession;
pub use drag::{DragEndHandler, DragInfo, DragPayload, DragStartHandler, DropAccept, DropEvent, DropHandler, DRAG_THRESHOLD};
pub use key::{Key, KeyEvent};

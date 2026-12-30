//! Entrada sobre a `Tree`: hit testing, hover, clique, ponteiro com captura, rolagem,
//! foco, teclado e fechamento de overlays.
mod dismiss;
mod dispatch;
mod drag;
mod drag_repeat;
mod file_drop;
mod focus;
mod hit;
mod hover;
mod key;
mod keyboard;
mod keymap;
mod keystroke;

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
#[cfg(test)]
mod tests_keymap;
#[cfg(test)]
mod tests_file_drop;

pub use dispatch::SCROLL_STEP;
pub(crate) use drag::DragSession;
pub(crate) use drag_repeat::DragRepeat;
pub use drag::{DragEndHandler, DragInfo, DragPayload, DragStartHandler, DropAccept, DropEvent, DropHandler, DRAG_THRESHOLD};
pub use file_drop::{FileDragInfo, FileDropEvent, FileDropHandler};
pub use key::{Key, KeyEvent};
pub(crate) use keymap::{parse_or_panic, KeymapOp};
pub use keymap::{BindScope, Command, Keymap};
pub use keystroke::{Keystroke, KeystrokeError};

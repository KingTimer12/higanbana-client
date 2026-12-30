//! Componentes do grupo `overlay`: Dialog, Tabs, Select, Tooltip, Toast e menus.
//!
//! Todos seguem o mesmo padrão: `Comp::new(id, ...)` + métodos encadeados +
//! `.render(cx)` devolvendo `Element<V>`. O estado (aberto, seleção, fila) mora
//! na view do usuário e é alterado por callbacks ou por uma lente `|v| &mut v.campo`.
mod combobox;
mod combobox_state;
mod command;
mod command_state;
pub(crate) mod common;
mod confirm_dialog;
mod context_menu;
mod dialog;
mod dialog_state;
mod dropdown_menu;
pub mod frost;
mod menu_state;
mod notifier;
mod popover;
mod select;
mod select_state;
mod tab_bar;
mod tabs;
mod toast;
mod toast_state;
mod toaster;
mod tooltip;

#[cfg(test)]
pub(crate) mod tests;

pub use combobox::{ComboItem, Combobox};
pub use combobox_state::{show_create, ComboboxState};
pub use command::{Command, CommandGroup, CommandItem};
pub use command_state::CommandState;
pub use context_menu::ContextMenu;
pub use confirm_dialog::ConfirmDialog;
pub use dialog::{Dialog, DialogSize, DIALOG_MARGIN};
pub use dialog_state::DialogState;
pub use dropdown_menu::DropdownMenu;
pub use menu_state::{MenuItem, MenuKind, MenuState, MenuTarget, SafeZone, SAFE_ZONE_TIMEOUT, SUBMENU_DELAY};
pub use popover::{Popover, PopoverAnchor, PopoverState};
pub use select::Select;
pub use select_state::SelectState;
pub use tab_bar::TabBar;
pub use tabs::Tabs;
pub use notifier::Notifier;
pub use toast::{Toast, ToastId, ToastTone, Toasts, NOTIFICATION_DURATION};
pub use toaster::Toaster;
pub use tooltip::{Tooltip, TooltipState};

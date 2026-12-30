//! Navegação: Sidebar (grupos, itens, recolher para ícones), Breadcrumb e DocumentTabs.
mod breadcrumb;
mod doc_tab;
mod doc_tabs_state;
mod document_tabs;
mod sidebar;
mod sidebar_item;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_doc_tabs;

pub use breadcrumb::Breadcrumb;
pub use doc_tabs_state::{drag_shift, DocTabsState, TabId, TabPlacement};
pub use doc_tab::DocTab;
pub use document_tabs::{DocumentTabs, DOC_TAB_HEIGHT, DOC_TAB_SPRING};
pub use sidebar::{Sidebar, SidebarGroup, SidebarState, SidebarToggle, SIDEBAR_COLLAPSED_WIDTH, SIDEBAR_WIDTH};
pub use sidebar_item::SidebarItem;

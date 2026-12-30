//! Componentes prontos no estilo shadcn/ui, montados sobre `element` + `theme`.
//!
//! - `basic`: Button, Badge, Card, Separator, Skeleton, Avatar.
//! - `form`: Input, TextArea, Checkbox, Switch, Slider.
//! - `rich`: RichEditor (texto rico com barra de ferramentas).
//! - `code`: CodeEditor (editor de código com realce e autocompletar).
//! - `overlay`: Dialog, Tabs, Select, Tooltip, Toast.
//! - `list`: VirtualList.
//! - `data`: DataGrid.
//! - `effects`: granulado, sombra interna, BorderBeam, Spotlight (camadas por shader).
//! - `layout`: Splitter.
//! - `nav`: Sidebar.
//! - `window`: TitleBar (barra customizada).
//! - `video` (feature `video`): VideoPlayer.
pub mod basic;
pub mod chart;
pub mod chat;
pub mod carousel;
pub mod code;
pub mod data;
pub mod effects;
pub mod form;
pub mod layout;
pub mod list;
pub mod diff;
pub mod log;
pub mod plan;
pub mod nav;
pub mod overlay;
pub mod rich;
#[cfg(feature = "video")]
pub mod video;
pub mod window;
mod shared;
#[cfg(test)]
mod tests_kit_extras;

pub use basic::*;
pub use chat::{ChatMessage, ChatPanel, ChatPart, ChatRole, ChatState};
pub use chart::{BarChart, Sparkline, SparklineState, StatTile, StatTileState, StatTrend};
pub use carousel::{Carousel, CarouselState};
pub use data::*;
pub use effects::{grain, inner_shadow, BorderBeam, Spotlight, SpotlightState};
pub use code::{CodeEditor, CodeEditorColors, KindColors};
pub use form::*;
pub use layout::{split_fractions, Panel, PanelSize, Splitter, SplitterState};
pub use list::*;
pub use diff::{DiffMode, DiffRow, DiffState, DiffView, RowKind};
pub use log::{follows_end, LogLevel, LogFind, LogState, LogView};
pub use plan::{BadgeTone, FlameGraph, Metric, Plan, PlanBadge, PlanNode, PlanState, TreeTable, Trend};
pub use nav::*;
pub use overlay::*;
pub use rich::{RichEditor, ToolbarItems};
#[cfg(feature = "video")]
pub use video::{Seekbar, SeekbarState, SEEKBAR_HOVER_BOTTOM, AutoHide, ClickGate, VideoSurface, DOUBLE_CLICK, HIDE_AFTER, VideoPlayer, VideoState};
pub use window::*;
pub use shared::{ComponentSize, Variant};

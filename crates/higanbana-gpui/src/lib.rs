//! higanbana-gpui — API Rust segura sobre o core C (`higanbana-gpui-sys`).
//!
//! Camadas: `gfx` (handles do core), `style`/`element` (descrição da UI),
//! `layout` (taffy), `paint` (draw list), `input` (hit test, hover, clique, rolagem)
//! `app` (laço que só refaz trabalho quando algo mudou), `anim` (tweens e timers),
//! `text_input` (edição de texto) e overlays (camada acima da árvore).
pub mod anim;
pub mod app;
pub mod code;
pub mod color;
pub mod components;
pub mod cx;
pub mod element;
pub mod error;
pub mod geometry;
pub mod icon;
pub mod labels;
pub mod gfx;
mod hash;
pub mod input;
pub mod layout;
pub mod live;
pub mod paint;
pub mod rich;
pub mod style;
pub mod testing;
pub mod text_input;
pub mod theme;
pub mod tree;
#[cfg(feature = "video")]
pub mod video;

pub use app::{App, FrameReport, FrameWork, View};
pub use color::{premultiply_rgba8, rgb, rgba, Color};
pub use anim::{Easing, Transition};
pub use cx::{memo_key, EventCx, FocusInfo, RenderCx, Responder, TimerId};
pub use element::{
    code_view, div, flow_view, img, on_visible, overlay, polygon, scroll, scroll_x, scroll_xy, text, text_field, Anchor, AnchorAlign, CodeColors, Decoration, DecorationKind, Element, ElementId, FlowColors, ImageData, ImageSource,
    MouseEvent, Overlay, PointerEvent, Side, WheelEvent,
};
pub use icon::{icon, IconSet};
pub use live::{live_text, Enter, Signal};
pub use labels::Labels;
pub use input::{BindScope, Command, DragInfo, DragPayload, DropEvent, FileDragInfo, FileDropEvent, Key, KeyEvent, Keymap, Keystroke, KeystrokeError, DRAG_THRESHOLD};
pub use text_input::{ClipboardItem, InputOutcome, TextInputState};
pub use code::CodeEditorState;
pub use rich::{RichTextState, TextAreaState};
pub use error::{Error, ErrorKind, Result};
pub use geometry::{point, size, Corners, Edges, Point, Rect, Size};
pub use gfx::*;
pub use style::{auto, pct, px, Length, ObjectFit, Style, Styled, TextStyle};
pub use theme::Theme;
pub use tree::Tree;

/// Tudo que uma view costuma precisar.
pub mod prelude {
    pub use crate::{
        auto, code_view, div, flow_view, icon, img, on_visible, overlay, polygon, pct, px, rgb, rgba, scroll, scroll_x, scroll_xy, text, text_field, Anchor, AnchorAlign, App, BackendKind,
        Color, CursorStyle, Easing, Element, EventCx, ImageData, ImageSource, Key, KeyEvent, MouseEvent, PointerEvent, WheelEvent,
        RenderCx, Shader, Side, Styled, TextInputState, CodeEditorState, RichTextState, TextAreaState, Theme, Transition, View, WindowOptions, Decorations, HitKind,
        WindowCommand, WindowState, IconSet, NavDirection, DragInfo, DropEvent, live_text, memo_key, Enter, Signal,
    };
    pub use crate::params;
}

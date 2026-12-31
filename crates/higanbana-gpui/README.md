# higanbana-gpui

A retained-lite, GPU-rendered UI library for Windows and macOS desktop apps, written in Rust on top
of a small C11 core. You describe the UI as a tree of elements every time state changes; the library
lays it out with flexbox, paints it with one of six GPU backends, and sleeps when nothing changes.

```text
your app (View::render -> Element tree)
        |
higanbana-gpui        Rust API: elements, styles, layout (taffy), input, animation,
        |             theme, components, user shaders (WGSL -> naga)
higanbana-gpui-sys    FFI bindings (bindgen) + the WGPU backend written in Rust
        |
core/ (C11 + ObjC)     window (Win32 / Cocoa), events, text (DirectWrite / CoreText), atlas,
        |             draw list, images, shaders, backend switching
        v
Windows: D3D11 | D3D12 | OpenGL | Vulkan | WGPU      macOS: Metal | WGPU
```

- **Platforms:** Windows (Win32 windows, DirectWrite text, HWND handles) and macOS (Cocoa windows,
  CoreText text, the native handle is the content `NSView`, backed by a `CAMetalLayer`). The macOS
  code lives in `core/src/platform/macos` and `core/src/backends/metal`; the build script picks
  the sources for the target.
- **Backend selection:** `BackendKind::Auto` (default) tries D3D11, then OpenGL, then WGPU on
  Windows, and Metal, then WGPU on macOS. Asking for a specific backend (`D3D11`, `D3D12`,
  `Vulkan`, `OpenGL`, `Wgpu`, `Metal`) tries it first and then falls back to the same list.
  `RenderCx::backends()` lists what this machine supports.
- **Switching at runtime:** `EventCx::switch_backend(kind)` moves every window to another backend
  without closing it. Images and shaders are re-created on demand.
- **Idle cost:** the loop blocks on the next event, timer, animation frame or caret blink. A frame
  is rebuilt, re-laid out or only repainted, depending on what changed.
- **Paint cost:** each frame is compared with the one on screen. An identical frame is neither drawn
  nor presented; on D3D11 a small change redraws only the rectangles that changed (up to 4). The
  other backends redraw the whole window. Shaped text is cached between frames (2 MB cap on Windows).
- **Rebuild cost:** when the element tree keeps its shape, only nodes whose style or measured
  content changed are laid out again. Each node remembers what its parent asked and what it
  answered; a change moves up only while some answer is different, so a bar growing inside a
  fixed-size box never reaches the root. Values bound to signals skip even the comparison.
  Parts wrapped in `cx.memo` skip the rebuild altogether. `examples/frame_bench.rs` measures each
  phase of a frame and `examples/motion_bench.rs` compares the ways to animate.

Contents:
[Quick start](#quick-start) ·
[App and loop](#app-and-the-event-loop) ·
[Contexts](#contexts-rendercx-and-eventcx) ·
[Elements](#elements) ·
[Styling](#styling-the-styled-trait) ·
[Layout](#layout) ·
[Events, focus, keyboard](#events-focus-and-keyboard) ·
[Text and fonts](#text-and-fonts) ·
[Images and icons](#images-and-icons) ·
[Animation](#animation) ·
[Theme](#theme) ·
[Components](#components) ·
[Video](#video-feature-video) ·
[Shaders](#user-shaders-feature-shaders) ·
[Low-level API](#low-level-gfx-api) ·
[Examples](#examples) ·
[Features and tests](#cargo-features-and-tests)

## Quick start

```toml
[dependencies]
higanbana-gpui = { path = "crates/higanbana-gpui" }
```

```rust
use higanbana_gpui::prelude::*;

struct Counter {
    count: u32,
}

impl View for Counter {
    fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> {
        let t = cx.theme();
        div()
            .size_full()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(12.0)
            .bg(t.background)
            .text_color(t.foreground)
            .child(text(format!("Clicked {} times", self.count)).text_size(t.typography.xl))
            .child(
                div()
                    .id("inc")
                    .px(16.0)
                    .py(8.0)
                    .rounded(t.radius)
                    .bg(t.primary)
                    .text_color(t.primary_foreground)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .on_click(|v: &mut Counter, _, cx| {
                        v.count += 1;
                        cx.notify();
                    })
                    .child("Increment"),
            )
    }
}

fn main() -> higanbana_gpui::Result<()> {
    App::new().run(WindowOptions { title: "Counter".into(), ..Default::default() }, Counter { count: 0 })
}
```

The rules behind that snippet:

- Your state is a `View`. `View::render` builds an `Element<Self>` tree.
- Handlers receive `&mut YourView` plus an `EventCx`. Call `cx.notify()` when state changed and the
  tree must be rebuilt.
- Anything that must survive rebuilds (scroll offset, hover, focus, animation) is keyed by an
  `ElementId`. `.id("name")`, `("item", i)`, `String` and `u64` all convert into one.

`higanbana_gpui::prelude::*` brings in the common names: `div`, `text`, `img`, `icon`, `polygon`,
`overlay`, `scroll`, `scroll_x`, `scroll_xy`, `text_field`, `on_visible`, `px`, `pct`, `auto`, `rgb`, `rgba`,
`App`, `View`, `Element`, `RenderCx`, `EventCx`, `Styled`, `Theme`, `Color`, `Transition`,
`Easing`, `Key`, `KeyEvent`, `MouseEvent`, `PointerEvent`, `ImageData`, `ImageSource`, `IconSet`,
`TextInputState`, `Anchor`, `AnchorAlign`, `Side`, `BackendKind`, `CursorStyle`, `WindowOptions`,
`Decorations`, `HitKind`, `WindowCommand`, `WindowState`, `NavDirection`, `Shader` and the
`params!` macro. Components live in `higanbana_gpui::components::*`.

## App and the event loop

`App` is a builder. `run` blocks until the window closes or a handler calls `cx.quit()`.

| Method | What it does |
| --- | --- |
| `App::new()` / `App::default()` | Auto backend, dark theme, vsync on. |
| `.backend(BackendKind)` | Preferred backend (falls back if unavailable). |
| `.theme(Theme)` | Fixed theme (does not follow the OS). |
| `.system_theme(light, dark)` | Follows the OS light/dark setting: opens with the matching theme and cross-fades every token (`Theme::lerp`, 250 ms through the `Animator`, instant with reduced motion, no frames at rest) when the user switches. Opt-in; without it the theme is fixed. |
| `.fonts_dir(path)` | Folder of `.ttf`/`.otf` files loaded without installing them. Can be called more than once. |
| `.icons(IconSet)` | Adds the app's SVG icons to the built-in Lucide set. |
| `preload_gpu()` | Free function, not a builder: starts the GPU driver on another thread. Call it first in `main` if the app has work to do before `run` (Windows, default backend; about 50 ms saved). |
| `.mailbox::<V>()` | Returns a `Mailbox<V>` other threads use to send work to the view. Call before `run`. |
| `.on_window(f)` | Called once with the native window handle as `usize` (HWND on Windows, `NSView*` on macOS). |
| `.show_stats(bool)` | Draws backend, memory and the cost of the last frame in a corner (`cx.last_frame()` returns the same `FrameReport`: work done, time per phase, nodes, share of the window redrawn, counters). `HIGANBANA_FRAMES=1` prints one line per frame to stderr. |
| `.vsync(bool)` | Presents with or without vsync. |
| `.run(WindowOptions, view)` | Opens the window and runs the loop. |

`WindowOptions { title, size, resizable, decorations, min_size, icon, app_id, placement }` defaults to a
960x640 resizable window with `Decorations::Native`. `icon: Some(WindowIcon::from_rgba(w, h, rgba)?)`
(straight-alpha RGBA8) sets the title bar and taskbar icon on Windows (`WM_SETICON`, big and small)
and the Dock icon on macOS. `app_id` sets the Windows AppUserModelID of the process (taskbar
grouping) and is ignored on macOS, where the bundle id comes from `Info.plist`. `cx.set_title(s)`
changes the title after the handler.

**Saving the window position.** `cx.window_placement()` returns a `WindowPlacement { x, y, width,
height, maximized }` (native screen coordinates; the size is always the restored one, even when
maximized or in full screen). `placement.encode()` / `WindowPlacement::decode(&str)` give a short
text to store, and `WindowOptions.placement` restores it before the window is shown (the OS pulls it
back onto a visible screen if that monitor is gone).

**Closing.** The close button, Alt+F4, Cmd+Q and `WindowCommand::Close` call `View::on_close(&mut
self, cx) -> bool` (default `true`). Save there; return `false` to keep the window open (e.g. to ask
"save changes?") and call `cx.quit()` later. From code, `cx.close()` asks the same way (use it for a "Quit" menu item);
`cx.quit()` ends the app right away and never goes through `on_close`.

```rust
impl View for Editor {
    fn render(&mut self, cx: &mut RenderCx<'_, Self>) -> Element<Self> { /* ... */ }
    fn on_close(&mut self, cx: &mut EventCx) -> bool {
        if let Some(p) = cx.window_placement() { let _ = std::fs::write(&self.place_file, p.encode()); }
        if self.dirty { self.ask_save = true; cx.notify(); return false; }
        true
    }
}
``` `Decorations::Custom` removes the system title bar. You then mark
drag areas with `.window_drag()` and buttons with `.window_control(HitKind::Maximize)` (Windows 11
snap layouts keep working), or use the [`TitleBar`](#window) component. On macOS the content goes up
to the top edge, the native title bar turns transparent and its buttons are hidden; resizing, the
shadow, rounded corners and native full screen stay with the system. `Decorations::CustomWithButtons`
keeps the three macOS buttons visible over the content (pair it with `TitleBar::native_buttons()`,
which leaves room for them); on Windows it is the same as `Custom`.

Each frame does only as much work as needed: **rebuild** (call `View::render`), **relayout** or
**repaint**. A shader marked `animated(true)` asks only for a repaint, never a rebuild.

## Contexts: `RenderCx` and `EventCx`

### `RenderCx` (inside `View::render`)

| Group | Methods |
| --- | --- |
| Environment | `theme()`, `system_dark()`, `backend()`, `backends()`, `stats()`, `viewport()`, `scale()`, `window_state()`, `now()`, `waker()` |
| Focus and hover | `is_focused(id)`, `focus()` (returns `FocusInfo`), `request_focus(id)` (focuses after this frame's layout, even an element born in it; ask once, not on every render), `is_hovered(id)` (the element needs `on_hover`) |
| Last layout | `bounds(id)` (needs `.track_bounds()`), `scroll_offset(id)`, `scroll_max(id)`, `scroll_view(id)`, `scroll_offset_xy(id)`, `scroll_max_xy(id)`, `scroll_view_size(id)` |
| Scrolling | `scroll_to(id, offset)`, `scroll_to_xy(id, point)` (applied after this frame's layout) |
| Animation | `animate`, `animate_from`, `animate_value`, `animate_value_from`, `presence`, `animate_loop` (see [Animation](#animation)) |
| Scheduling | `request_redraw_in(Duration)`, `request_animation_frame()`, `defer(\|v, cx: &mut EventCx\| ..)` (runs once after this frame's layout, with everything `EventCx` offers; asks for no extra frame unless it calls `notify()`) |
| Text | `measure_text(text, size, family) -> Size` (one line, weight 400; `None` = theme family; same measurer and shaped-text cache as layout) |
| Background work | `spawn(work, done)` |
| Reuse | `memo(id, deps, f)` (see [Skipping work with `memo`](#skipping-work-with-memo)) |
| Diagnostics | `last_frame()` |

`FocusInfo.visible` is true when focus came from the keyboard. Show focus rings only then.

### `EventCx` (handlers, timers, tasks, mailbox)

| Group | Methods |
| --- | --- |
| State | `notify()`, `is_notified()` |
| Propagation | `stop_propagation()`, `propagation_stopped()` |
| Shortcuts | `bind("cmd-k", \|v: &mut V, cx\| ..)`, `unbind("cmd-k")` (window keymap, applied after the handler) |
| Focus | `focus(id)`, `blur()`, `focus_next()`, `focus_prev()` |
| Scrolling | `scroll_to(id, offset)`, `scroll_to_xy(id, point)`, `scroll_into_view(container, child)` |
| Timers | `spawn_timer(delay, f) -> TimerId`, `cancel_timer(id)` |
| Tasks | `spawn(work, done) -> TaskId`, `cancel_task(id)`, `responder(done) -> Responder<T>` (`Send`; for results another API delivers later: `reply.send(value)` from any thread runs `done` on the UI, dropping it cancels; holds no pool thread) |
| App | `switch_backend(kind)`, `set_theme(theme)` (fixed; stops following the OS; 250 ms cross-fade), `set_theme_now(theme)` (no fade), `set_system_theme(light, dark)` (follows the OS again), `system_dark()`, `set_reduce_motion(bool)`, `set_title(s)`, `window_placement()`, `window_command(WindowCommand)`, `close()` (goes through `View::on_close`, can be vetoed), `quit()` (does not) |
| Shell | `open_url(&str)` (default app; needs a scheme such as `https:`/`mailto:`, `file:` and bare paths are refused), `reveal_path(path)` (Explorer/Finder with the file selected; Windows uses `SHOpenFolderAndSelectItems`, so commas in names work). Errors go to stderr; the free functions `higanbana_gpui::open_url`/`reveal_path` return `Result` |
| Frames | `request_animation_frame()`, `capture_frame(\|v, Result<FrameImage>, cx\|)` (pixels of the next frame, with what the handler just changed; any backend; `FrameImage::save_png(path)`, `.rgba()`, `.pixel(x, y)`; encode in `cx.spawn` for big windows) |
| Text | `measure_text(text, size, family) -> Size` (zero outside a running app) |
| Clipboard | `clipboard_set_text(&str)`, `clipboard_get_text() -> Option<String>`, `clipboard_write(&ClipboardItem)`, `clipboard_read()`. `ClipboardItem::text(t).html(h).tsv(table)` writes every format in one go (Windows: one `OpenClipboard`, `CF_UNICODETEXT` plus "HTML Format" with the CF_HTML header; macOS: string, `public.html` and tab-separated text; Windows has no standard TSV format, so the table becomes the text when there is no text). `as_text`/`as_html`/`as_tsv` read them back |

```rust
// Timer: runs once, on the UI thread, with the view.
cx.spawn_timer(Duration::from_millis(300), |v: &mut MyView, cx| {
    v.debounced = true;
    cx.notify();
});

// Task: `work` runs on a thread pool, `done` runs on the UI thread with the result.
// There is no async runtime; `work` may call `runtime.block_on(fut)`.
cx.spawn(
    || std::fs::read_to_string("notes.txt").unwrap_or_default(),
    |v: &mut MyView, text, cx| {
        v.notes = text;
        cx.notify();
    },
);
```

If the window closes before a task finishes, its result is dropped.

**Mailbox.** Use it for long-lived producers such as sockets or watchers:

```rust
let mut app = App::new();
let mailbox = app.mailbox::<MyView>();
std::thread::spawn(move || {
    mailbox.send(|v: &mut MyView, cx| {
        v.online = true;
        cx.notify();
    });
});
app.run(WindowOptions::default(), MyView::default())?;
```

`Mailbox::send` returns `false` once the window is closed. A message (or a `spawn` result) only
rebuilds the view if it calls `cx.notify()`. `RenderCx::waker()` returns a `Waker` that rebuilds the
view from any thread. The video player uses it.

`WindowCommand` is one of `Minimize`, `Maximize`, `Restore`, `ToggleMaximize`, `Close`,
`EnterFullscreen`, `ExitFullscreen` or `ToggleFullscreen`. `WindowState { maximized, minimized,
fullscreen, focused }` is readable through `cx.window_state()`.

## Elements

| Constructor | Element |
| --- | --- |
| `div()` | Flex box (row by default) with children. |
| `text(s)` | Text. Font, size and color are inherited. `&'static str` and `String` also convert into `Element` directly (`.child("Hi")`). |
| `img(ImageSource)` | Image. Without an explicit size it uses its natural size. |
| `icon("name")` | Registered SVG icon, 16 px, in the inherited text color. |
| `polygon(points, color)` | Filled polygon. Points are fractions (0..1) of its own box. Rasterized on the CPU and cached. |
| `scroll(id)` | Vertical scroll column. Its offset persists by `id`. |
| `scroll_x(id)` | Horizontal scroll row (Shift + wheel or a horizontal touchpad). |
| `text_field(id, &state, lens)` | Single-line text field bound to a `TextInputState`. |
| `code_view(id, &state, lens)` | Code editor surface bound to a `CodeEditorState` (monospace grid, gutter, highlighting, own scroll). See [Code and multi-line text](#code-and-multi-line-text). |
| `flow_view(id, &state, lens, rich)` | Multi-line wrapped text bound to a `RichTextState`: plain (`rich = false`, text area) or rich (blocks and styles). |
| `overlay(anchor, content)` | Content painted on a layer above the whole tree (portal). |
| `on_visible(margin, f)` | Invisible layer that calls `f` once when its parent comes within `margin` px of the visible area (lazy loading). |

Methods every `Element` has:

- `.id(id)`, `.child(e)`, `.children(iter)`
- `.when(cond, |e| ...)`, `.when_some(opt, |e, v| ...)`
- `.hover(|style| ...)`: style while the mouse is over it, with no relayout.
- `.on_click(|v, &MouseEvent, cx| ...)`
- Interaction: `.focusable()`, `.track_focus(id)`, `.focus(|style| ...)`, `.disabled(bool)`,
  `.disabled_style(|style| ...)`, `.on_key_down`, `.on_char`, `.on_mouse_down`, `.on_mouse_up`,
  `.on_mouse_move`, `.on_mouse_move_passive`, `.on_hover`, `.on_double_click` and
  `.on_navigate` (mouse back/forward buttons), `.on_wheel(|v, delta, mods, cx| ...)` (runs before
  the nearest scroll container; `cx.stop_propagation()` consumes the wheel, `Tree::wheel` dispatches it)
  and `.on_wheel_event(|v, &WheelEvent, cx| ...)` (same slot, with the mouse position)
- `text_field` only: `.caret_color(c)`, `.selection_color(c)`, `.placeholder_color(c)`
- `code_view` only: `.code_colors`, `.syntax(theme)`, `.decorations(vec)`, `.gutter(bool)`,
  `.line_height(k)`, `.code_padding(p)`, `.indent_guides(bool)`, `.show_whitespace(bool)`,
  `.rulers(vec)`, `.line_markers(vec)`
- `flow_view` only: `.flow_colors`, `.flow_padding(x, y)`, `.flow_line_height(k)`,
  `.paragraph_gap(px)`, `.mono_font(family)`, `.min_lines(n)`, `.max_lines_visible(n)`
- `.style()` returns the current `Style`.

### Text fields

```rust
struct Form { name: TextInputState }

// in render:
text_field("name", &self.name, |v: &mut Form| &mut v.name)
    .w(240.0)
    .px(8.0)
    .py(6.0)
    .border(1.0, theme.input)
    .rounded(theme.radius)
```

`TextInputState::new()`, `with_text(s)` and `.placeholder(s)` create one. Read it with `text()`,
`is_empty()`, `caret()`, `selection()`, `has_selection()` and `selected_text()`. Change it with
`set_text`, `set_placeholder`, `set_caret(i, extend)`, `select_all`, `select_word_at`, `insert`,
`backspace`, `delete`, `move_left`, `move_right`, `move_home`, `move_end`, `copy`, `cut` and
`paste`. The field handles keys (`handle_key`, `handle_char` returning `InputOutcome`), grapheme
cursor movement, the clipboard, mouse selection and a blinking caret (`CARET_BLINK_MS` = 530).
For a styled input with placeholder, password and submit, use the `Input` component.

### Code and multi-line text

Three editors share one model: the view owns the state, the element reads it and edits it through
a lens, and the tree keeps the scroll position by id. Only visible lines are painted.

**`CodeEditorState`** (`higanbana_gpui::code`) is a code buffer with a monospace grid. Tab stops
and wide (CJK/emoji) characters are handled.

- **Highlighting:** `Language` is a configurable lexer. Its builders are `keywords`, `types`,
  `functions`, `constants`, `line_comment`, `block_comment`, `strings`, `quoted_identifiers`,
  `parameters`, `auto_pairs`, `word_chars`, `plain_members` (`obj.word` is never a keyword) and
  `prefixed('$', kind)` (`$operator`, also as a quoted key), and `Language::sql()` is ready-made. You can also
  implement the `Highlighter` trait. Colors come from `SyntaxTheme::from_theme`.
- **Editing:**
  - undo/redo grouped by typing bursts, auto-pairs and auto-indent;
  - Tab/Shift+Tab, Ctrl+/ (comment), Alt+↑/↓ (move lines), Alt+Shift+↑/↓ (duplicate), Ctrl+Shift+K;
  - bracket matching, find/replace (`find_all`, `FindState`);
  - snippets with `${1:value}` / `$0` tab stops, or `Snippet::new(text).stop(range)` with plain
    ranges (nothing to escape); `CompletionItem::key(u64)` comes back in `on_accept`.
- **Text and selection:** `with_text`, `set_text`, `replace_range`, `selection`, `line_col`,
  `offset_of`, `go_to(line, col)`, `word_occurrences` and `select_next_occurrence`.

**`RichTextState`** (`higanbana_gpui::rich`, also exported as `TextAreaState`) is a wrapped,
proportional-font document.

- **Content:** paragraphs split by `\n`, each with a `Block`.
  - Block kinds (`BlockKind`): `Paragraph`, `Heading(1..=3)`, `Bullet`, `Numbered`, `Todo(done)`,
    `Quote` and `CodeBlock`.
  - Each block also has an `Align` and an `indent`.
  - Text runs carry `Attrs`: bold, italic, underline, strike, inline code, color, background and
    link.
- **Layout:** each paragraph is cached by content and width, so typing in one paragraph re-measures
  only that one. ↑/↓/Home/End move by visual (wrapped) lines.
- **Text area mode:** `rich = false` ignores blocks and styles and uses the inherited text style.
- **Formatting:** `toggle_mark(Mark)`, `set_color`, `set_background`, `clear_formatting`,
  `toggle_block(kind)`, `set_align`, `indent`, `outdent`, `toggle_todo`, `set_link` and `link_at`.
- **State:** `max_chars` (limit), `read_only`, `undo` and `redo`.
- **Conversions:** `from_markdown`, `set_markdown`, `to_markdown`, `to_html` and `text()` (plain
  text). Markdown covers headings, lists, tasks, quotes, fenced code, `**`, `*`, `~~`, `` ` ``,
  links and `<u>`. Color and alignment only survive in HTML.
- **Markdown while typing (rich mode):**
  - `# `, `- `, `1. `, `> `, `[] ` and three backticks followed by a space turn the paragraph into
    a block;
  - closing `**x**`, `*x*`, `~~x~~` or a backtick-quoted span applies the style.
- **Keys:** Enter on an empty list item leaves the list, and Backspace at a block start removes the
  block first. Copy and paste between editors in the app keeps formatting.

### Overlays

```rust
overlay(Anchor::below("menu-button").align(AnchorAlign::End), menu_panel)
    .gap(4.0)
    .offset(0.0, 2.0)
    .match_width()
    .on_dismiss(|v: &mut MyView, cx| {
        v.menu_open = false;
        cx.notify();
    })
```

The anchors are `Anchor::center()`, `Anchor::window(x, y)` (fractions of the window),
`Anchor::below(id)`, `above`, `left_of`, `right_of`, `Anchor::at(point)` for context menus and
`Anchor::text(id, byte)` / `Anchor::text_above(id, byte)` to pin an overlay to a character of a
`code_view` or `flow_view` (completion lists, link cards). The overlay hides when that character is
scrolled out of view.
`.align(AnchorAlign::Start | Center | End)` aligns along the anchor side. If the overlay doesn't fit,
it flips to the opposite `Side` (a submenu `Anchor::right_of(item)` opens to the left near the right
edge). `Anchor::at(point)` mirrors to the left of / above the point when the content doesn't fit to the
right / below, and is clamped to the window otherwise. Overlay modifiers: `.modal()`, `.backdrop(color)`, `.gap`,
`.offset`, `.match_width()` and `.on_dismiss`. Escape or a click outside calls `on_dismiss`.
`.autofocus(id)` focuses `id` when the overlay first appears (keeping the keyboard/mouse origin of
the current focus for the ring). A `.modal()` overlay remembers who had focus when it opened and
gives it back when it closes or stops being modal, as long as focus was lost with it (nested modals
restore in order). `.group(id)` ties a menu and its submenus: a click inside any overlay of the group
doesn't dismiss the others, a click outside all of them (or Escape) dismisses only the top one.
`Overlay<V>` converts into `Element<V>`.

### Scrolling and virtual lists

`scroll("list")` keeps its offset across rebuilds. Read it with `cx.scroll_offset("list")` and
change it with `cx.scroll_to`. `.rerender_on_scroll()` rebuilds the view while it scrolls. For long
lists, use [`VirtualList`](#list), which builds only the visible range plus one screen on each side.

`scroll_xy("sheet")` scrolls on both axes: the vertical wheel moves y, a horizontal wheel or Shift +
wheel moves x. Read it with `cx.scroll_offset_xy(id)`, `cx.scroll_max_xy(id)` and
`cx.scroll_view_size(id)`, and move it with `cx.scroll_to_xy(id, point(x, y))`. `scroll_into_view`
works on both axes. Scrollbars of any scroll container can be dragged by the thumb, and a click on
the track jumps one page.

`VirtualList::uniform(id, count, height)` finds the visible range in O(1) and suits lists of
millions of rows. For variable heights, build `Axis1D::from_sizes(&heights, gap)` once, keep it, and
pass it to `VirtualList::axis(id, axis)` (O(log n) per frame). `VirtualList::new(id, heights)` still
works but scans every height on each render.

## Styling: the `Styled` trait

`Element`, `Style` (inside `.hover`/`.focus` closures) and a few components implement `Styled`.
Every method takes and returns `self`. Lengths accept `f32` (pixels), `px(v)`, `pct(v)` (0..100) or
`auto()`.

| Group | Methods |
| --- | --- |
| Display and direction | `flex`, `hidden`, `flex_row`, `flex_col`, `flex_row_reverse`, `flex_col_reverse`, `flex_wrap` |
| Flex item | `flex_grow`, `flex_shrink_0`, `flex_1`, `flex_none`, `basis(len)` |
| Gap and padding (px) | `gap`, `gap_x`, `gap_y`, `p`, `px`, `py`, `pt`, `pr`, `pb`, `pl` |
| Margin (length) | `m`, `mx`, `my`, `mt`, `mr`, `mb`, `ml` (negative values allowed) |
| Size | `w`, `h`, `size`, `w_full`, `h_full`, `size_full`, `min_w`, `min_h`, `max_w`, `max_h` |
| Cross-axis alignment | `items_start`, `items_center`, `items_end`, `items_stretch`, `items_baseline`, `self_start`, `self_center`, `self_end` |
| Main-axis justification | `justify_start`, `justify_center`, `justify_end`, `justify_between`, `justify_around`, `justify_evenly` |
| Position | `relative`, `absolute`, `top`, `right`, `bottom`, `left`, `inset`, `overflow_hidden` |
| Fill | `bg(color)`, `bg_gradient(LinearGradient)`, `shader(&Shader, params)` |
| Border and corners | `border(width, color)`, `border_color`, `border_dashed`, `rounded(r)`, `rounded_corners(Corners)`, `rounded_full` |
| Effects | `shadow(color, blur)`, `opacity(0..1)` |
| Transform (paint and hit test only) | `translate(x, y)`, `translate_x`, `translate_y`, `scale(k)`, `rotate(turns)` (icons, in 7.5° steps) |
| Images | `object_fit(ObjectFit::Fill \| Contain \| Cover)`, `zoom(k)` |
| Cursor | `cursor(CursorStyle)`, `cursor_pointer` |
| Text (inherited) | `text_color`, `text_size`, `font_weight(u16)`, `font_bold`, `italic`, `font_family(&str)`, `whitespace_nowrap`, `line_clamp(lines)` |
| Window | `window_drag()`, `window_control(HitKind)` |
| Tracking | `track_bounds()` (enables `cx.bounds(id)`), `rerender_on_scroll()` |

`overflow_hidden` on a rounded container also rounds the backgrounds, gradients and images that reach
its corners. Text, icons, shaders and boxes with a border or shadow that get cut follow the plain rectangle.

`scale` only applies in the base style. To animate it, use `cx.animate`. `CursorStyle` is one of
`Arrow`, `Pointer`, `Text`, `Crosshair`, `NotAllowed`, `ResizeHorizontal`, `ResizeVertical`,
`Move`, `Wait` or `None`.

Gradients live in `higanbana_gpui::style`:

```rust
use higanbana_gpui::style::{GradientDir, LinearGradient};

div().bg_gradient(LinearGradient::scrim(GradientDir::Up, rgba(0x000000cc), Color::TRANSPARENT))
// or LinearGradient::new(GradientDir::Right, vec![(0.0, a), (0.5, b), (1.0, c)])
```

Colors: `rgb(0xRRGGBB)`, `rgba(0xRRGGBBAA)`, `Color::from_hex("#rgb" | "#rrggbb" | "#rrggbbaa")`,
`Color::WHITE`, `BLACK` and `TRANSPARENT`, plus `.alpha(a)` and `.fade(k)`. Colors use straight
(non-premultiplied) alpha.

## Layout

Layout is flexbox, done by [taffy](https://crates.io/crates/taffy) (flexbox only). The defaults match
CSS: `div()` is a row with `flex-shrink: 1`. `absolute()` children are placed against the nearest
positioned ancestor using `top`, `right`, `bottom`, `left` and `inset`. Text is measured through
DirectWrite (CoreText on macOS) and cached. `.hover(..)` styles and `translate` don't change layout, so they only
repaint.

## Events, focus and keyboard

- **Mouse:** `MouseEvent { position, button, mods }` for clicks. `PointerEvent { position, local,
  bounds, button, mods, pressed, text_index }` for down, up and move. `fraction_x()` gives a 0..1
  position inside `bounds`, which is useful for sliders. `WheelEvent { delta, position, local,
  bounds, mods }` says where the wheel turned (zoom around the pointer). A click is matched by
  element identity (its `.id`, or the nearest ancestor's), so `on_mouse_down` may reorder siblings
  that have ids. A mouse-down on an element captures the
  pointer until mouse-up, so drags keep working outside it.
- **Drag and drop:** `.draggable(|v| payload)` turns an element into a drag source; the drag starts
  once the mouse moves `DRAG_THRESHOLD` (4 px) with the left button held, so a smaller move still
  clicks. `.on_drop::<T>(|v, &T, &DropEvent, cx| ...)` accepts payloads of type `T`;
  `.drop_target(accept, on_drop)` takes any filter over `&dyn Any`. Nested targets: the innermost
  one that accepts wins. `DropEvent { payload, source, position, local, bounds }` with
  `fraction()` (0..1 inside the target; split `y` in thirds for before/inside/after). Escape or a
  release outside an accepting target cancels; `.on_drag_end(|v, cancelled, cx| ...)` runs on the
  source either way. While dragging the view rebuilds on each move and `cx.drag()` returns
  `DragInfo { payload, source, start, position, over, over_bounds }`: draw the preview with
  `overlay(Anchor::at(d.position), ..)` and highlight `d.over`. With no drag in progress nothing
  extra runs.
- **Files from the OS:** `.on_file_drop(|v, &FileDropEvent, cx| ...)` receives files dropped from
  Explorer/Finder when the element is the innermost file target under the pointer (disabled ones are
  skipped). `FileDropEvent { paths: Vec<PathBuf>, position, local, bounds }`; paths keep non-ASCII
  names (UTF-16 on Windows and UTF-8 on macOS, converted by the core). While files hover over the
  window, `cx.file_drag()` returns `FileDragInfo { paths, position, over, over_bounds }`, and the view
  rebuilds only when the target under the pointer changes. Windows uses an OLE `IDropTarget`
  (hover and leave) and falls back to `WM_DROPFILES` (drop only) when OLE can't start on the thread.
- **Keyboard:** `on_key_down(|v, &KeyEvent, cx| ...)`. The event bubbles from the focused element
  to the root until something calls `cx.stop_propagation()`. `KeyEvent { key, mods, repeat }`.
  `Key` is one of `Tab`, `Enter`, `Escape`, `Backspace`, `Delete`, `Space`, `Left`, `Right`, `Up`,
  `Down`, `Home`, `End`, `PageUp`, `PageDown`, `Insert`, `CapsLock`, `F(n)`, `Char(c)` or
  `Other(vk)`. Typed text arrives through `on_char`. On macOS key codes are mapped to the same
  Windows virtual keys and dead keys
  (´ + a = á) arrive as one character.
- **Window keymap:** `App::new().bind("cmd-shift-k", |v: &mut MyView, cx| ...)` or, at runtime,
  `cx.bind(..)` / `cx.unbind(..)`. `Keystroke::parse` accepts `cmd`/`command` (Cmd on macOS,
  Ctrl elsewhere), `ctrl`, `alt`/`option`, `shift`, `meta`/`super`/`win` plus a key (`a`-`z`,
  `0`-`9`, `enter`, `escape`/`esc`, `tab`, `space`, `backspace`, `delete`, `insert`, arrows,
  `home`/`end`, `pageup`/`pagedown`, `f1`-`f24`, punctuation such as `/` `,` `.`; `ctrl--` is
  Ctrl+Minus). Invalid strings make `bind` panic; use `Keystroke::parse` to validate user input.
  Matching is exact (Caps Lock ignored). On macOS, where Cmd still arrives as `ctrl + meta`,
  `ctrl` only counts when `meta` is up, so `"cmd-x"` and `"ctrl-x"` are different shortcuts.
  Order: a binding with ctrl/cmd/alt/meta runs **before** element handlers (a focused text field
  does not swallow it), unless the focused element claims that key with
  `.claim_keys(|ev| bool)`: then its `on_key_down` goes first and the binding runs only if nobody
  stopped it (a `TextArea` with `on_submit` claims Ctrl+Enter; a recording `ShortcutRecorder` claims
  everything). `bind_in(BindScope::OutsideModals, "cmd-w", ..)`, on `App` and `EventCx`, skips the
  binding while a modal overlay (`Dialog`) is open. A plain one (`"f5"`, `"escape"`) runs **after** handlers and the defaults
  (Tab, Escape dismiss, Enter/Space), only if nothing handled the key. Rebinding replaces; with no
  bindings dispatch costs nothing. `Keystroke::display()` gives `⌘⇧K` on macOS, `Ctrl+Shift+K`
  elsewhere.
- **Modifiers:** `Modifiers { shift, ctrl, alt, meta, caps_lock }`. `meta` is Cmd on macOS and the
  Windows key on Windows; `caps_lock` is the toggled Caps Lock state. `mods.command()` is the
  platform shortcut key (Cmd on macOS, Ctrl elsewhere) and `ev.command('c')` tests for a platform
  shortcut without Alt: use it for copy, paste, undo and select all. `ev.ctrl('c')` tests Ctrl.
  During a transition, Cmd on macOS also sets `ctrl` (old meaning), so existing `ev.ctrl` checks
  keep working; later `ctrl` will mean only Control. `gfx::caps_lock()` reads the current Caps
  Lock state before any key event arrives. `Modifiers::platform_command()` builds what the OS
  delivers for the command key (handy in tests).
- **Focus:** `.focusable()` (needs an `id`) or `.track_focus(id)`. Tab and Shift+Tab move focus.
  Clicking inside `.keep_focus()` (a floating list, a toolbar) leaves the focus where it was.
  Enter or Space on a focused element with `on_click` fires the click. `.focus(|s| ...)` styles the
  focused state.
- **Disabled:** `.disabled(true)` removes click, focus and hover and shows the not-allowed cursor.
- **Hover:** `.hover(|s| ...)` restyles without a rebuild. `on_hover(|v, entered, cx| ...)` makes
  `cx.is_hovered(id)` work.
- **Back/forward:** `.on_navigate(|v, NavDirection::Back | Forward, cx| ...)`.

## Text and fonts

- The default family comes from `theme.typography.family` (`"Segoe UI"`). Sizes come from
  `typography.xs`, `sm`, `base`, `lg`, `xl` and `xxl` (12, 14, 16, 18, 20, 24). The root text style
  uses `typography.sm`, `foreground` and weight 400.
- `App::new().fonts_dir("assets/fonts")` registers every `.ttf`/`.otf` in the folder with the
  context before the window opens. A missing folder is ignored. If the theme family still doesn't
  exist afterwards, the library falls back to Segoe UI.
- On macOS, Windows family names map to the closest system font: `"Segoe UI"` (and
  `"system-ui"`) is the system UI font (SF Pro), `"Consolas"`/`"Cascadia Code"` is Menlo and
  `"Segoe UI Symbol"` is Apple Symbols. Other families are looked up by name and fall back to the
  system font. Missing glyphs (CJK, symbols) come from the system fallback on both platforms.
- Use `font_family("Name")`, `font_weight(100..=900)`, `italic()`, `whitespace_nowrap()` and
  `line_clamp(n)` (ends with "…") on any ancestor. Text wraps at the available width by default.
- Lower level: `font_files_in(dir)`, `Context::add_font_file`, `Context::has_font_family`,
  `Context::font(&FontSpec)` and `Context::measure_text`.

## Images and icons

```rust
let cover: ImageSource = ImageData::from_rgba8(w, h, rgba_pixels); // straight-alpha RGBA8
img(cover.clone()).w(96.0).h(128.0).rounded(8.0).object_fit(ObjectFit::Cover)
```

- `ImageSource` is an `Rc<ImageData>`, so it is cheap to clone. Pixels leave Rust memory as soon as
  the core uploads them. After a backend switch a static image comes back empty, and the view has
  to create a new `ImageData`.
- `ImageData::dynamic(w, h)` plus `set_frame(w, h, pixels)` is for changing frames (video), with
  `set_recycler` to reuse buffers. Other accessors are `size()`, `id()` and `is_dynamic()`.
- `premultiply_rgba8(&mut pixels)` converts to the core's format when you go below `img`.

Icons are SVGs rasterized at physical pixel size and cached:

```rust
icon("play").size(20.0).text_color(theme.primary)

App::new().icons(IconSet::new().add("logo", include_bytes!("../assets/logo.svg")))
// or the macro: higanbana_gpui::icon_set!["logo" => "../assets/logo.svg"]
```

The built-in set covers the Lucide icons the apps use, in kebab-case: `"arrow-left"`,
`"chevron-down"`, `"circle-check"`, `"volume-2"` and so on (see `icons/lucide`). Related functions
are `IconSet::lucide()`, `icon::exists(name)` and `icon::register(set)`. An unknown name draws an
empty box; debug builds also report it once per name on stderr.

## Animation

Animations are tweens keyed by id and queried during render. While something animates, the app
rebuilds every frame. When it settles, the app goes back to sleep.

```rust
let open = cx.animate("panel", if self.open { 1.0 } else { 0.0 }, Transition::ms(200));
let color = cx.animate_value("tint", target_color, Transition::default()); // f32, Color, Point, Size, Rect
let x = cx.animate_from("intro", -40.0, 0.0, Transition::spring(170.0, 26.0));

// Presence: Some(0..1) while visible or animating out, None once fully gone.
if let Some(p) = cx.presence("toast", self.show, Transition::ms(150)) {
    root = root.child(card.opacity(p).translate_y((1.0 - p) * 8.0));
}

// Endless 0..1 progress (spinners, pulses). Stops when render stops asking.
let t = cx.animate_loop("pulse", Transition::ms(1000).easing(Easing::EaseInOut).yoyo());
```

- `Transition::new(duration, easing)`, `Transition::ms(ms)` (ease-out) and `Transition::default()`
  (150 ms, ease-out).
- Springs: `Transition::spring(stiffness, damping)` or
  `Transition::with_spring(anim::Spring::new(..))` (`Spring::DEFAULT` is 170 / 26).
  Changing the target keeps the velocity.
- Modifiers: `.easing(Easing)`, `.delay(ms)`, `.repeat(Repeat::Once | Times(n) | Forever)`, `.yoyo()`
  and `.fps(n)` to cap frame rate for slow motions and save CPU.
- `Easing::Linear`, `EaseIn`, `EaseOut`, `EaseInOut` or `Custom(fn(f32) -> f32)`.
- Implement `anim::Animatable` to animate your own types.
- `cx.request_redraw_in(d)` schedules a rebuild (clocks, carousels) without a timer.
- Component texts: the strings the components draw themselves (buttons, empty states, menus) are
  Portuguese by default. `App::labels(Labels::en())` switches to English, and
  `Labels { browse: "Pick…", ..Labels::en() }` overrides single texts. `labels::set` changes them
  at runtime. A component's own method (`.empty(..)`, `.confirm_label(..)`) wins.
- Reduced motion: by default the app follows the OS setting (`gfx::system_reduce_motion()`:
  "Show animations in Windows" off, or "Reduce motion" on macOS). `App::reduce_motion(bool)` fixes
  it instead, and `cx.set_reduce_motion(on)` in a handler overrides it (and stops following the OS).
  The `Animator` handles it centrally, so components need nothing: `animate*` return the target,
  `presence` is `Some(1.0)`/`None` with no fade and `animate_loop` stays at 1.0 with no frames.
  `cx.reduce_motion()` reads it in render (e.g. to swap a spinner for static text). Free when off.

### Motion without rebuilding the view

`cx.animate*` calls `View::render` on every frame. The methods below are resolved right before
painting, so an animation costs a repaint of the element instead of a rebuild of the window.
Give the element an `.id(..)` so the motion survives rebuilds.

| Method | Effect |
| --- | --- |
| `.hover(f).hover_transition(t)` | Eases into and out of the hover style. Colors, opacity, border, radius, shadow, `translate`, `scale` and `zoom` interpolate. |
| `.hover_group(id)` | The hover style applies while the pointer is over the ancestor `id` (a ring that lights up with the whole card). |
| `.enter(Enter::fade() / from(x, y) / pop(scale), t)` | Plays once when the element appears. |
| `.transition(t)` | When a render or signal changes opacity, background, `translate`, `scale`, width or height, eases to the new value. |
| `.looping(t, \|style, progress\| ..)` | Repeats forever (spinners, pulses). No frames while off screen. |
| `.bind(&signal, \|style, value\| ..)` | Reapplies the style when the signal changes. |
| `live_text(&signal, \|v\| ..)` | Text that follows a signal. |

A `Signal<T>` lives in the view. `signal.set(v)` repaints the bound elements (or redoes only the
layout, if the style change needs it) without `cx.notify()`:

```rust
struct Player { time: Signal<f64> }

// render: runs once
live_text(&self.time, |t| format_time(*t))
// handler or mailbox message: no rebuild
v.time.set(now);
```

All of them respect reduced motion.

### Skipping work with `memo`

`cx.memo(id, deps, |cx| ..)` runs the closure only when `deps` changes; otherwise the elements,
handlers and layout from the last rebuild are moved into the new tree. What the closure reads from
`cx` (theme, focus, hover, scroll, bounds, window) is tracked for you. **Everything it reads from
your view must be in `deps`**, including values captured by handlers, or it will show stale data. A
part that is animating through `cx.animate*`, reads `cx.now()` or has an overlay open is rebuilt
every time until that ends. When `deps` borrow the same view the closure uses, hash them first:

```rust
let key = memo_key(&(&v.sections, v.path(), v.collapsed));
cx.memo("sidebar", key, |cx| sidebar(v, cx))
```

## Theme

`Theme` holds shadcn/ui-style tokens: `background`, `foreground`, `card`, `popover`, `primary`,
`secondary`, `muted`, `accent` and `destructive` (each with `_foreground`), `border`, `input`,
`ring`, `primary_hover`, `primary_active`, `secondary_hover`, `group_box`, `list_hover`,
`list_active`, `list_active_border`, `success`, `warning` and `info` (with `_foreground`), `link`,
`selection`, `overlay`, the `sidebar*` tokens, `title_bar`, `title_bar_border`, `skeleton`,
`switch` and `scrollbar_thumb`. It also has `base: BaseColors` (red, green, blue, yellow, magenta
and cyan, plus `_light` variants), `radius`, `radius_lg`, `spacing` (`spacing.s(n)`) and
`typography`.

```rust
App::new().theme(Theme::light());
cx.set_theme(current.toggled());                      // in a handler: dark <-> light, cross-faded
let t = Theme::from_json(include_str!("theme.json"))?; // gpui-kit theme JSON format
```

`Theme::from_json` reads the first theme in the file, or the one marked `is_default`. Missing keys
or invalid colors keep the default value for that mode.

**System theme.** `gfx::system_dark()` reads the OS setting (Windows `AppsUseLightTheme`, macOS
dark appearance); `cx.system_dark()` has the last known value. When it (or the OS "reduce motion"
setting) changes, every window gets `Event::Appearance { dark, reduce_motion }` and the app
rebuilds. `App::system_theme(light, dark)` makes the app follow it with a cross-fade;
`theme.lerp(&other, t)` mixes every color token and the radii (`dark`, spacing and typography flip at
`t = 0.5`).

```rust
App::new().system_theme(Theme::light(), Theme::dark());
```

## Components

Components are shadcn/ui and gpui-kit style builders in `higanbana_gpui::components`. Each one is
plain data until you call `.render(cx)` from the `Component<V>` trait. That call reads theme tokens
and focus, and may animate. Your view owns the state. Components hand changes back through
callbacks or a **lens** (`|v: &mut MyView| &mut v.field`). Interactive components need an id.

```rust
use higanbana_gpui::components::*;

Button::new("save", "Save")
    .variant(Variant::Default)
    .icon(icon("check"))
    .on_click(|v: &mut MyView, _, cx| { v.saved = true; cx.notify(); })
    .render(cx)
```

The shared types are `Variant`, which is one of `Default`, `Secondary`, `Outline`, `Ghost`,
`Destructive` or `Link`, and `ComponentSize` (`Xs`, `Sm`, `Md`, `Lg`, `Icon`, `Regular`, `Compact`,
with `.height()`). The helpers are `focus_ring(style, color)` and `variant_colors(theme, variant)`.
Many components have a `.kit()` method that switches to the gpui-kit look.

### `basic`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `Button<V>` | `new(id, label)`, `.variant`, `.size`, `.icon(el)`, `.trailing_icon(el)`, `.disabled`, `.full_width`, `.glow(bool)` (brilho de botão de execução: faixa de luz por shader WGSL e aura na cor da variante, só habilitado; sem `shaders` ou com `reduce_motion` fica só a aura; pura `glow_mode(glow, disabled, reduce_motion, has_shader)`), `.on_click` | `Button::new("ok", "OK").variant(Variant::Outline).render(cx)` |
| `Badge` | `new(label)`, `.variant` | `Badge::new("New").variant(Variant::Secondary).render(cx)` |
| `Tag` | `Tag::secondary(label)` / `Tag::outline(label)`, `.small`, `.xsmall` | `Tag::outline("1080p").small().render(cx)` |
| `Card<V>`, `CardHeader` | `Card::new().header(CardHeader::new(t).description(d)).content(el).footer(el)` | `Card::new().header(CardHeader::new("Plan")).content(body).render(cx)` |
| `Separator` | `Separator::horizontal()` / `vertical()` (`Orientation`) | `Separator::horizontal().render(cx)` |
| `Skeleton` | `new(id)`, `.w`, `.h`, `.rounded_full`, `.pulse()` (brilho por shader WGSL `animated`; sem a feature `shaders` pulsa a opacidade em `PULSE_MS`; parado com `reduce_motion`) | `Skeleton::new("sk").w(200.0).h(16.0).render(cx)` |
| `Avatar` | `new(name)`, `.image(src)`, `.size(ComponentSize)`. Shows `initials(name)` without an image. | `Avatar::new("Ada Lovelace").render(cx)` |
| `Progress<V>` | `new(id)`, `.value(0..100)`, `.size(ProgressSize::Small \| Medium \| Large)`, `.color`, `.indeterminate()` (barra deslizante em laço, parada com `reduce_motion`) | `Progress::new("dl").value(42.0).render(cx)` |
| `Spinner<V>` | `new(id)`, `.size(px)`, `.color`, `.icon(name)` | `Spinner::new("busy").size(20.0).render(cx)` |
| `RunTimer`, `RunTimerState` | `RunTimer::new(&estado)`, `.size(px)`, `.format(fn(Duration) -> String)`, `.tick(Duration)`. Estado: `start(now)`, `resume(now)`, `stop(now)`, `reset()`, `is_running()`, `elapsed(now)`. Mostra `mm:ss.d` (`format_elapsed`) e só agenda redraw (100 ms, ou o `.tick`) enquanto corre \| parado não pede nada | `RunTimer::new(&self.cron).render(cx)` |
| `IconButton<V>` | `new(id, icon)`, `.variant` (default `Ghost`), `.ghost`, `.size`, `.toggle(pressed)`, `.on_toggle(\|v, bool, cx\|)`, `.on_click`, `.disabled`, `.glow(bool)` (brilho de botão de execução, ver `Button`), `.tooltip(&state, lens, label)`, `.shortcut("ctrl-b")` (shown with `Kbd` in the tooltip); pure `icon_button_colors(theme, variant, pressed)` (pressed = `accent` background) and `icon_button_metrics(size)` | `IconButton::new("bold", "bold").toggle(self.bold).on_toggle(\|v, on, cx\| { v.bold = on; cx.notify() }).tooltip(&self.tip, \|v: &mut F\| &mut v.tip, "Bold").shortcut("ctrl-b").render(cx)` |
| `EmptyState<V>`, `Welcome<V>`, `WelcomeCard<V>` | `EmptyState::new(title)`, `.icon(name)`, `.description`, `.action(el)`. `Welcome::new(id, title)`, `.subtitle`, `.card(WelcomeCard::new(icon, title).description(d).on_click(..))`, `.card_width`, `.gradient(bool)` (fundo de manchas animadas por shader WGSL com as cores `primary`/`accent` do tema; sem a feature `shaders` ou com `reduce_motion` cai num `bg_gradient` estático; pura `backdrop_for(enabled, reduce_motion, has_shader)`); `Welcome::card_id(id, i)`. Cards use registry SVG icons, lift on hover (`card_lift(t)`) and enter staggered with `entry_transition(i)` (`delay(i * STAGGER_MS)`, 40 ms); with `reduce_motion` they appear at rest | `Welcome::new("home", "Welcome").card(WelcomeCard::new("plus", "New connection").on_click(App::new_conn)).render(cx)` |
| `Kbd` | `new("ctrl-k")`, `keystroke(&ks)` (same text as `Keystroke::display`), `.outline` (`Kbd::label` turns it into `Ctrl+K`, or `⌘K` on macOS, where Command arrives as `ctrl`) | `Kbd::new("ctrl-k").render(cx)` |
| `SelectableText` | `new(id, text)`. Read-only text that can be selected and copied, with no state in the view: drag, double click (word), Shift+click, Shift+arrows, Ctrl/Cmd+A, Ctrl/Cmd+C. Inherits font, size and color like `text(..)`; not a Tab stop; no `line_clamp`; the click does not reach a clickable parent | `SelectableText::new("err", self.error.clone()).render(cx).text_color(red)` |
| `Link<V>` | `new(id, label)`, `.on_click(\|v, cx\| ..)` | `Link::new("docs", "Docs").on_click(open).render(cx)` |
| `Callout<V>`, `CalloutKind`, `CalloutColors` | `new(CalloutKind::Info \| Warning \| Error \| Success, title)`, `.description`, `.icon(name)`, `.action(el)`; `CalloutKind::icon()`, `CalloutKind::colors(&theme)` (accent from `info`/`warning`/`destructive`/`success`, translucent background and border) | `Callout::new(CalloutKind::Error, "Connection failed").action(retry).render(cx)` |

### `effects`

Shader layers for a `.relative()` parent. They cover it, take its corner radius, never affect layout
and never rebuild the view. Without the `shaders` feature they draw nothing (`BorderBeam` falls back
to a plain border).

| Component | Use |
| --- | --- |
| `grain(strength, radius)` | Fine static noise; also hides banding in dark gradients. |
| `inner_shadow(color, blur, offset, radius)` | Shadow going inwards from the edge. |
| `BorderBeam` | `BorderBeam::new().radius(r).render(cx)`: light running along the border. `.colors(head, tail)`, `.width`, `.glow`, `.length`, `.period`. Animates every frame while shown; static outline with reduced motion. |
| `Spotlight`, `SpotlightState` | `Spotlight::new("card", &v.light, content).radius(r).render(cx)`: soft light under the pointer. |

### `form`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `Input<'a, V, L>` | `new(id, &state, lens)`, `.placeholder`, `.width`, `.height`, `.prefix(icon)`, `.password`, `.invalid`, `.disabled`, `.kit`, `.on_change(\|v, &str, cx\|)`, `.on_submit` | `Input::new("email", &self.email, \|v: &mut F\| &mut v.email).placeholder("you@x.com").render(cx)` |
| `PasswordInput<'a, V>` | `new(id, &PasswordState, lens)`, `.placeholder`, `.width`, `.remask_on_blur(bool)` (default `true`), `.saved(bool)`, `.on_forget(\|v, cx\|)`, `.strength(\|&str\| Strength)`, `.invalid`, `.disabled`, `.on_change`, `.on_submit`; `PasswordState::shake(cx)`, `.start_shake()` (same, without an `EventCx`, for async failures), `.clear()`, `.set_revealed`. Eye/eye-off reveal, Caps Lock icon with tooltip, copy/cut blocked while masked, secret zeroized buffer and no IME / secure input while focused | `PasswordInput::new("pw", &self.pw, \|v: &mut F\| &mut v.pw).strength(Strength::estimate).render(cx)` |
| `Checkbox<V>` | `new(id, state)` (`bool` or `CheckState::Unchecked \| Checked \| Indeterminate`), `.label`, `.disabled`, `.on_change(\|v, bool, cx\|)` | `Checkbox::new("terms", self.terms).label("Accept").render(cx)` |
| `Switch<V>` | `new(id, checked)`, `.kit`, `.disabled`, `.on_change(\|v, bool, cx\|)` | `Switch::new("wifi", self.wifi).on_change(\|v, on, cx\| { v.wifi = on; cx.notify() }).render(cx)` |
| `Slider<V>` | `new(id, value)`, `.range(min, max)`, `.step`, `.width`, `.kit`, `.disabled`, `.on_change`, `.on_release` | `Slider::new("vol", self.vol).range(0.0, 100.0).step(1.0).render(cx)` |
| `RadioGroup<V>` | `new(id, Option<usize>)`, `.item`, `.items(iter)`, `.horizontal`, `.kit`, `.on_change(\|v, usize, cx\|)` | `RadioGroup::new("q", Some(0)).items(["720p", "1080p"]).render(cx)` |
| `TextArea<'a, V, L>` | `new(id, &TextAreaState, lens)`, `.placeholder`, `.width`, `.rows(min)`, `.max_rows(max)` (grows, then scrolls), `.height` (fixed), `.max_length(n)` (cuts and shows `n/max`), `.show_count`, `.invalid`, `.disabled`, `.on_change(\|v, &str, cx\|)`, `.on_submit` (Ctrl+Enter), `.submit_on_enter()` (Enter sends, Shift+Enter breaks; `form::is_submit_key`) | `TextArea::new("bio", &self.bio, \|v: &mut F\| &mut v.bio).rows(3).max_rows(8).max_length(280).render(cx)` |
| `Form<'a, V>`, `FormState`, `FormSection<V>`, `Field<V>`, `LabelPosition` | `Form::new(id, &FormState, lens)`, `.field(Field)`, `.row([Field, ..])` (side by side, equal shares unless `Field::weight(f32)` or `Field::width(px)`; also on `FormSection`), `.section(FormSection)`, `.child(el)`, `.label_position(Top \| Left)`, `.label_width`, `.gap`, `.on_submit(\|v, cx\|)` (Enter in a single-line field without its own `on_submit`). `Field::new(label, control)`, `.control_id(id)` (label click focuses it), `.required`, `.description`, `.error(Option<msg>)`, `.label_position`; renders on its own too. `FormSection::new(id, title)`, `.description`, `.field`, `.child`, `.collapsible(open, \|v, open, cx\|)` (height springs between 0 and the measured content; no fixed-height box at rest). `FormState::focus_first_invalid(cx)` (also `Form::focus_first_invalid(&mut state, cx)`) focuses the first field with `error` on the next render, opening its collapsed section first; pure `first_invalid` | `Form::new("conn", &self.form, \|v: &mut App\| &mut v.form).field(Field::new("Host", host).control_id("host").required(true).error(self.host_err)).on_submit(App::save).render(cx)` |
| `NumberInput<'a, V>`, `NumberState`, `NumberRange`, `parse_number` | `new(id, &NumberState, lens)`, `.range(min, max)`, `.step` (Shift ×10), `.decimals`, `.width`, `.placeholder`, `.invalid`, `.disabled`, `.on_change(\|v, f64, cx\|)`; `NumberState::new(v)`, `.value()`, `.set_value`, `.text()`. Up/Down, wheel only while focused, −/+ buttons (disabled at the ends); invalid or out-of-range text reverts to the last valid value on blur. Pure `parse_number` (comma decimal) and `NumberRange::{clamp, step_by, format, parse}` | `NumberInput::new("port", &self.port, \|v: &mut App\| &mut v.port).range(1.0, 65535.0).render(cx)` |
| `SegmentedControl<V>` | `new(id, selected)`, `by_value(id, &current, [(T, label), ..], \|v, T, cx\|)` (typed values instead of indexes), `.item`, `.items`, `.icon_item(icon, label)`, `.full_width`, `.disabled`, `.on_change(\|v, usize, cx\|)`. The indicator is a `Rect` animated with `SEGMENT_SPRING` from the options' tracked bounds; Left/Right/Home/End; pure `segment_key` | `SegmentedControl::new("view", self.view).items(["List", "Grid"]).on_change(\|v, i, cx\| { v.view = i; cx.notify() }).render(cx)` |
| `ColorSwatches<V>` | `new(id, Option<Color>)`, `.none()` ("no color" option), `.colors(iter of Color or [u8; 3])`, `.size(px)`, `.disabled`, `.on_change(\|v, Option<Color>, cx\|)`; arrows/Home/End move the choice. `Color::to_rgb8()` gives the bytes back | `ColorSwatches::new("tag", self.color.map(Into::into)).none().colors(TAGS).on_change(\|v, c, cx\| v.color = c.map(Color::to_rgb8)).render(cx)` |
| `FileField<'a, V, L>` | `new(id, &TextInputState, lens)`, `.placeholder`, `.button_label` (default `Procurar…`), `.width`, `.invalid`, `.disabled`, `.on_browse(\|v, cx\|)` (open the OS picker and write the path; a blocking picker freezes the window), `.on_browse_async(\|v, reply: Responder<Option<PathBuf>>, cx\|)` (answer later from any thread: create `rfd::AsyncFileDialog::new().pick_file()` in the handler and wait for it in a thread, `reply.send(pollster::block_on(picked).map(\|f\| f.path().to_owned()))`; on macOS it opens as a sheet and the window keeps drawing), `.folder()` (folder icon; a dropped file yields its folder), `.on_change`, `.on_drop(\|v, &[PathBuf], cx\|)`. Accepts files dropped from Explorer/Finder: the first path goes into the field (and `on_change`), with a `ring` border while files hover over it (`FileField::drop_id(id)`) | `FileField::new("cert", &self.cert, \|v: &mut App\| &mut v.cert).on_browse(App::pick_cert).render(cx)` |
| `ShortcutRecorder<V>`, `ShortcutRecorderState`, `RecordOutcome` | `new(id, &state, lens)`, `.placeholder`, `.prompt`, `.taken(iter of Keystroke)`, `.width`, `.disabled`, `.on_change(\|v, Option<Keystroke>, cx\|)`, `.on_conflict(\|v, Keystroke, index, cx\|)`. Click or Enter/Space starts recording; the next key with Ctrl/Alt/Cmd, or a bare F1-F24, is captured and shown with `Kbd::keystroke`; Escape cancels; Backspace/Delete clears; a combo in `taken` calls `on_conflict` and keeps the old value. Pure `ShortcutRecorderState::handle_key(ev, mac)`, `find_conflict`, `is_modifier_key`. While recording, combos bound with `App::bind` reach the field instead of running | `ShortcutRecorder::new("run", &self.rec, \|v: &mut App\| &mut v.rec).taken(used).on_conflict(App::warn).render(cx)` |
| `KeyValueList<'a, V>`, `KeyValueState`, `KeyValueRow` | `new(id, &KeyValueState, lens)`, `.key_placeholder`, `.value_placeholder`, `.add_label`, `.empty(text)`, `.disabled`, `.on_change(\|v, cx\|)`. Rows have stable ids (focus survives reordering); drag the grip to reorder (F0.7 drag and drop, insertion line while dragging); add focuses the new key. `KeyValueState::from_pairs`, `.push`, `.remove`, `.move_row`, `.pairs()` (skips blank rows); pure `reorder_index` | `KeyValueList::new("env", &self.env, \|v: &mut App\| &mut v.env).render(cx)` |

### `code`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `CodeEditor<'a, V, L>`, `CodeEditorColors`, `KindColors` | `new(id, &CodeEditorState, lens)`, `.syntax`, `.colors`, `.font`, `.font_size`, `.line_height`, `.gutter`, `.bordered`, `.diagnostics(vec)` (`Diagnostic::error(range, msg).detail(..)`; the mouse card shows the problems and the `.hover` info together), `.decorations(vec)`, `.completion(\|v, &CompletionRequest\| Option<Completion>)`, `.completion_mut` (same, with `&mut V`; when late data arrives call `CodeEditorState::refresh_completion()` and the provider is asked again at the caret), `.completion_triggers`, `.kind_style`, `.hover(\|v, text, byte\| Option<HoverInfo>)`, `.signature(\|v, text, byte\| Option<Signature>)`, `.formatter(\|v, text\| Option<String>)`, `.find_bar`, `.goto_bar`, `.bracket_matching`, `.highlight_occurrences`, `.indent_guides`, `.show_whitespace`, `.rulers(vec)`, `.smooth(bool)` (cursor desliza com `animate_value<Point>` e a rolagem até ele usa easing; padrão desligado, direto com `reduce_motion`), `.wrap(bool)` (soft wrap at the editor width, off by default; Up/Down, Home and End follow the screen rows), `.on_change`, `.on_accept`, `.on_key(\|v, ev, cx\| bool)`; `CodeEditor::find_id(id)` / `goto_id(id)` to focus the bars from an app shortcut. Fills its parent, or set `.h(..)` | `CodeEditor::new("sql", &self.sql, \|v: &mut F\| &mut v.sql).completion(\|_, r\| complete(r)).render(cx)` |

Keys beyond plain editing:

- Ctrl+Space: completion.
- Ctrl+F / Ctrl+H: find / replace.
- F3 / Shift+F3, or Enter / Shift+Enter in the find field: next / previous match.
- Tab inside a snippet: next stop, even with the list open (Enter accepts the item).
- Ctrl+G: go to line.
- Ctrl+D: select the word, then the next occurrence.
- Shift+Alt+F: format.
- Ctrl+= / Ctrl+- / Ctrl+0: zoom.

The mouse:

- A click in the gutter selects the line; dragging there extends by whole lines.
- Hovering shows the diagnostic or the `hover` provider's card.
- A selection dragged out of the editor keeps scrolling while the mouse stays still.

The completion list opens while typing a word or a trigger, and on Backspace and paste when a word
is left before the caret. It closes when the editor loses the focus.

### `rich`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `RichEditor<'a, V, L>`, `ToolbarItems` | `new(id, &RichTextState, lens)`, `.placeholder`, `.toolbar(bool)`, `.toolbar_items(ToolbarItems::default() \| minimal())`, `.bordered`, `.status_bar` (words and characters), `.min_lines`, `.max_lines`, `.colors(FlowColors)`, `.palette(vec)`, `.on_change(\|v, cx\|)`, `.on_key`, `.on_link(\|v, url, cx\|)` | `RichEditor::new("note", &self.note, \|v: &mut F\| &mut v.note).status_bar(true).render(cx)` |

- **Toolbar:** undo/redo, H1–H3, paragraph, bold, italic, underline, strike, code, bullet,
  numbered and task lists, quote, code block, alignment, text color, highlight, link and clear
  formatting. A button lights up when its style applies at the caret.
- **Shortcuts:**
  - Ctrl+B/I/U/E;
  - Ctrl+Shift+X (strike);
  - Ctrl+Alt+1/2/3/0 (headings, paragraph);
  - Ctrl+Shift+7/8/9 (lists);
  - Ctrl+Shift+L/E/R (alignment);
  - Ctrl+\\ (clear formatting);
  - Tab/Shift+Tab on list items;
  - Ctrl+K (link).
- **Links:** with the caret inside a link, a card shows the URL with open, edit and remove.
  Ctrl+click (Cmd on macOS) calls `on_link`. The URL comes from the document (typed, pasted or imported), so check its
  scheme before opening it. `to_html` only emits `href` for `http`, `https`, `mailto` and relative
  URLs.
- **Tasks:** clicking a task box toggles it.

### `overlay`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `Dialog<V>` | `new(id, open)`, `.title`, `.description`, `.child`, `.footer`, `.cancel(Button)`, `.primary(Button)`, `.footer_start(el)` and `.secondary(Button)` (left side of the footer), `.initial_focus(id)` (instead of the close button), `.size(DialogSize::{Sm, Md, Lg, Xl, Full})`, `.width`, `.busy(bool)`, `.backdrop_blur(bool)` (painel fosco: shader com `backdrop_blur` do que está atrás, tinta `background` a 78% e raio de 12 px; sem `shaders` fica o fundo sólido; o scrim da janela inteira não é desfocado), `.kit`, `.on_open_change(\|v, bool, cx\|)`; `Dialog::body_id(id)`. Header and footer stay fixed while the body scrolls inside a max height of the viewport minus `DIALOG_MARGIN`. `busy` disables the footer buttons and the close button, shows a spinner on the primary and ignores Escape/backdrop. Dialogs stack: Escape closes only the top one, focus is trapped in it and returns to the dialog below, then to the original trigger. Opens with a backdrop fade and a 0.95 → 1 spring scale (honors `reduce_motion`). | `Dialog::new("del", self.open).title("Delete?").size(DialogSize::Sm).primary(Button::new("ok", "Delete")).busy(self.saving).on_open_change(\|v, o, cx\| { v.open = o; cx.notify() }).render(cx)` |
| `DialogState<S>` | `open(S)`, `close()`, `take() -> Option<S>`, `is_open()`, `get()`, `get_mut()`. Dialog state instead of `Option<S>`: lenses cannot fail, so there is always an `S` (the default one while closed) and a late write does not reopen the dialog. The closing `Dialog` fades out with its last content, inert, as long as the app keeps building it with `open: false` | `Dialog::new("conn", self.conn.is_open()).on_open_change(\|v, _, _\| v.conn.close())` |
| `ConfirmDialog<V>` | `new(id, open)`, `.title`, `.text`, `.initial_focus(id)`, `.labels(confirm, cancel)`, `.destructive(bool)` (default `true`), `.busy`, `.dont_ask_again(Option<bool>)`, `.dont_ask_label`, `.on_dont_ask_again(\|v, bool, cx\|)`, `.on_confirm(\|v, Option<bool>, cx\|)`, `.on_cancel(\|v, Option<bool>, cx\|)`. A `Sm` dialog with a destructive confirm button; the callbacks receive the "don't ask again" checkbox value (`None` when hidden). | `ConfirmDialog::new("del", self.ask).title("Delete list?").dont_ask_again(Some(self.dont)).on_confirm(\|v, dont, cx\| v.delete(dont)).render(cx)` |
| `Tabs<V>` | `new(id, active, on_change)`, `.tab(label, content)`. Arrow keys, Home and End move between tabs. | `Tabs::new("t", self.tab, \|v, i, cx\| { v.tab = i; cx.notify() }).tab("A", a).tab("B", b).render(cx)` |
| `TabBar<V>` | `new(id, active, on_change)`, `.tab(label)`, `.underline` / `.pill` (triggers only) | `TabBar::new("tb", self.tab, set_tab).pill().tab("All").tab("Fav").render(cx)` |
| `Select<V>`, `SelectState` | `new(id, &state, lens)`, `.item`, `.items`, `.placeholder`, `.width`, `.max_height`, `.selected(Option<usize>)` (the app owns the value: a choice only shows if `on_change` accepts it), `.on_change(\|v, usize, cx\|)` | `Select::new("res", &self.res, \|v: &mut F\| &mut v.res).items(["720p", "1080p"]).render(cx)` |
| `Combobox<'a, V>`, `ComboboxState`, `ComboItem` | `by_value(id, &ComboboxState, lens, &current, options, \|v, T, cx\|)` (typed: the app keeps the choice, options are `(T, label)` or `(T, ComboItem)`, the full list is filtered by the search text; use `Option<T>` for a fixed "(root)" entry). By index: `new(id, &ComboboxState, lens)`, `.item`/`.items(ComboItem::new(value, label).icon(name).description(d))` (already filtered by the app, like `Command`), `.on_query(\|v, &str, cx\|)` (also `""` on open), `.on_change(\|v, value, cx\|)`, `.create(\|q\| label)` + `.on_create(\|v, &str, cx\|)` (offered when no label equals the query), `.placeholder`, `.search_placeholder`, `.empty`, `.width`, `.panel_width`, `.max_height`, `.trigger(el)` (custom trigger content, for pickers such as "all tabs"), `.disabled`. Search field autofocused in the panel; Up/Down/PgUp/PgDn, Enter, Escape returns focus. State: `select` (`SelectState` whose `selected` is the item value), `search`, `selected_label()`, `set_selected`; pure `show_create` | `Combobox::new("lang", &self.lang, \|v: &mut App\| &mut v.lang).items(self.filtered()).on_query(\|v, q, cx\| v.filter(q)).render(cx)` |
| `Popover<V>`, `PopoverState`, `PopoverAnchor` | `new(id, &state, lens, trigger)`, `.anchor(TopLeft \| TopRight \| BottomLeft \| BottomRight)`, `.w`, `.padding`, `.hover(delay)` (opens with the mouse resting on the trigger, stays while it is on the trigger or the panel), `.content(\|cx\| el)`; `PopoverState::new(open)` | `Popover::new("p", &self.pop, \|v: &mut F\| &mut v.pop, btn).content(\|_\| text("Hi")).render(cx)` |
| `ContextMenu<V>`, `MenuState`, `MenuItem<V>`, `MenuKind<V>` | `new(id, &state, lens)`, `.target(el)` (right mouse down opens it at the pointer, flipped if it does not fit), `.item(MenuItem)`, `.items(iter)`, `.items_for(\|MenuTarget { point, key }\| Vec<MenuItem>)` (built only while open; pair with `MenuState::open_for(p, key)`), `.min_width`, `.max_height`. Items: `MenuItem::action(label, f)`, `::check(label, on, f)`, `::radio(label, on, f)`, `::submenu(label, items)`, `::separator()`, plus `.icon(name)`, `.shortcut("ctrl-c")` / `.keystroke(&ks)` (only drawn with `Kbd`; wire the key with `App::bind`), `.disabled(bool)`, `.destructive()`. Keys: Up/Down (skip separators and disabled), Right opens a submenu, Left closes it, Enter, Escape, type-ahead. Submenus open on hover after `SUBMENU_DELAY` (150 ms) and stay open while the pointer is inside the safe triangle (`SafeZone`, `SAFE_ZONE_TIMEOUT` 300 ms). All panels share an `Overlay::group`, so a click outside closes the whole cascade. Opens with a 120 ms fade and 0.96 → 1 scale (honors `reduce_motion`). `MenuState::open_at(p)`, `open_with(anchor)`, `close()`. | `ContextMenu::new("files", &self.menu, \|v: &mut F\| &mut v.menu).target(list).item(MenuItem::action("Open", open).shortcut("ctrl-o")).render(cx)` |
| `DropdownMenu<V>` | `new(id, &MenuState, lens, trigger)`: a trigger plus a `ContextMenu` anchored below it (opens on click, Down, Enter or Space). `.item(MenuItem)`, `.items(iter)`, `.align(AnchorAlign)`, `.min_width`, `.max_height`. `item_id(id, i)`. | `DropdownMenu::new("m", &self.menu, \|v: &mut F\| &mut v.menu, btn).item(MenuItem::radio("Name", true, by_name)).render(cx)` |
| `Tooltip<V>`, `TooltipState` | `new(id, &state, lens, trigger, label)`, `.side(Side)`, `.delay(Duration)`, `.kit`, `.shortcut("ctrl-b")` (shortcut shown with `Kbd` after the text) | `Tooltip::new("tip", &self.tip, \|v: &mut F\| &mut v.tip, btn, "Save").render(cx)` |
| `Command<'a, V>`, `CommandState`, `CommandGroup`, `CommandItem` | `new(id, &state, lens)`, `.placeholder`, `.max_h`, `.backdrop_blur(bool)` (fundo fosco: o que está atrás aparece desfocado sob a tinta `popover`, via `overlay::frost`; sem `shaders` fica sólido), `.group(CommandGroup::new(label).item(CommandItem::new(id).child(el)))`, `.empty(el)`, `.on_query(\|v, &str, cx\|)`, `.on_confirm(\|v, (group, item), cx\|)`. The app does the filtering. | `Command::new("cmd", &self.cmd, \|v: &mut F\| &mut v.cmd).on_query(search).render(cx)` |
| `Toasts`, `Toast`, `Toaster<'a, V>` | `Toasts::new().max_visible(n)`, `.push(Toast::new(t).description(d).tone(ToastTone::Error).duration(d))` (the tone gives a colored icon and border; `Variant::Destructive` is the same as `Error`), `.push_success(msg)`, `.push_error(msg)`, `.dismiss(id)`. Render `Toaster::new(id, &toasts, lens)` once at the root (bottom right). Pilha física: mola no `y` ao entrar/sair/reordenar, arrastar na horizontal dispensa (distância ou velocidade) ou volta elástico, e o prazo de auto-dismiss congela no hover e durante o arraste; com `reduce_motion` vai direto ao alvo. | `self.toasts.push_success("Saved")` |
| `Notifier<'a, V>` | `new(id, &toasts, lens)`: the same `Toasts` queue in the kit's top-right notification style. `Toast::tone(ToastTone::Info \| Success \| Warning \| Error)` picks the icon and color (`NOTIFICATION_DURATION` = 5 s). | `Notifier::new("n", &self.toasts, \|v: &mut F\| &mut v.toasts).render(cx)` |

### `nav`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `Sidebar<'a, V>`, `SidebarState`, `SidebarGroup`, `SidebarItem` | `Sidebar::new(id, &state, lens).header(el).group(SidebarGroup::new(label).item(SidebarItem::new(id, label).icon(name).active(bool).on_click(..))).footer(el)`. It collapses to icons (`state.collapsed`, `SIDEBAR_WIDTH` 255 / `SIDEBAR_COLLAPSED_WIDTH` 48) and animates the width. | `Sidebar::new("nav", &self.side, \|v: &mut F\| &mut v.side).group(g).render(cx)` |
| `SidebarToggle<V>` | `new(id, collapsed)`, `.on_click` | `SidebarToggle::new("tog", self.side.collapsed).on_click(toggle).render(cx)` |
| `Breadcrumb<V>` | `new(id)`, `.link(label, go)`, `.item(label)` (last, not clickable) | `Breadcrumb::new("bc").link("Home", home).item("Settings").render(cx)` |

### `list`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `VirtualList` | `new(id, heights: Arc<[f32]>)`, `.gap`, `.render(cx, \|index, cx\| element)`. Helpers: `visible_range`, `item_offset` and `Range`. | `VirtualList::new("rows", self.heights.clone()).gap(4.0).render(cx, \|i, _\| row(i))` |
| `DataGrid<'a, V>`, `DataGridState`, `Selection`, `GridColumn`, `CellContent<V>` | `new(id, &state, lens, columns, rows, \|row, col\| CellContent)` (only visible rows × columns are built; 1M × 50 scrolls at ~1.3 ms/frame release), `.row_height`, `.row_style(\|r\| RowStyle::Inserted \| Deleted)`, `.cell_style(\|r, c\| CellStyle::Edited \| Success \| Error)` (`success`/`destructive`/`warning` at 0.15/0.18/0.22), `.loading(bool)` (skeleton rows), `.empty(el)`, `.detail(row, height, el)` (one extra row under a source row: visible width with `#`, no horizontal scroll, not selectable; keeps its own events but the vertical wheel; `DataGrid::detail_id(id)`), `.row_order(&[usize] \| Rc<[usize]> \| &RowOrder)` (screen row → source row: every single cell/row callback speaks source rows, `Selection` stays in screen rows; `RowOrder::source`/`screen` translate and `DataGridState::reorder(&old, &new, rows)` keeps the selection on the same data), `.cell_text(\|&v, cell\| Option<String>)`, `.editable(\|&v, cell\| bool)`, `.on_sort`, `.on_reach_end` (4 rows from the end, once per row count), `.on_edit`, `.on_context_menu(\|v, &Selection, Point, cx\|)`, `.on_menu(\|v, GridTarget::Cell(cell) \| Row(r) \| Header(c), &Selection, Point, cx\|)` (says where the right click landed, header included; wins over `on_context_menu`), `.cell_tooltip(\|row, col\| Option<Cow<str>>)` (hovered cell only, also for `Custom`; without it, cut or multi-line text shows whole), `.on_select(\|v, &Selection, cx\|)` (mouse or keyboard; `Selection::active_row()`), `.default_copy(headers)` (Cmd/Ctrl+C writes text, TSV and HTML from `cell_text`), `.on_copy` (overrides it), `.on_copy_advanced` (Cmd/Ctrl+Shift+C), `.on_follow`. `CellContent::Text \| Null \| Bool \| Link \| Custom`; `GridColumn::new(name).numeric().width(w).sortable(b).detail("int4").icon("key-round").icon_color(c)`. Fixed header and `#` column; drag a header border to resize, double click autofits (`cx.measure_text` over 64 rows, 72..380). Selection as DBeaver (click, Cmd/Ctrl toggles, Shift extends, row numbers pick rows, Cmd/Ctrl/Shift+header picks columns, drag), stored as rectangles (`Selection::blocks`), so select-all is one block. Keys: arrows, PgUp/PgDn, Home/End, Cmd/Ctrl+Home/End, Shift extends, Cmd/Ctrl+A, Cmd/Ctrl+C, Enter/F2 edit (Enter commits, Esc cancels, Tab/Shift+Tab move). `Selection::to_delimited(sep, headers, \|cell\| text)`, `rows_to_delimited`, `grid_html(&sel, headers, \|cell\| text)` (escaped `<table>` for rich paste), `grid_clipboard(&sel, &order, headers, \|cell\| text)` (both in one `ClipboardItem`, e.g. for a "Copy with headers" menu item). State: `widths()`/`set_widths()`, `sort`, `flash_row(row, now)` (600 ms green flash). | `DataGrid::new("res", &self.grid, \|v: &mut F\| &mut v.grid, cols, n, \|r, c\| CellContent::text(cell(r, c))).on_edit(\|v, cell, s, _\| v.save(cell, s)).render(cx)` |
| `TreeView<'a, V>`, `TreeState`, `Children<'a>`, `FlatRow`, `NodeId = u64` | `new(id, &state, lens, &roots, \|id\| Children, \|id\| Cow<str>)` on `VirtualList::uniform` (26 px rows; 100k open nodes scroll at ~0.22 ms/frame release), `.generation(u64)` (bump when your tree changes), `.icon(\|id\| Option<&str>)`, `.detail(\|id\| Option<Cow<str>>)` (muted text after the label, truncated first), row look: `.icon_color(\|id\| Option<Color>)`, `.label_weight(\|id\| Option<u16>)`, `.detail_right(true)` (flush right, up to 40% of the row, the label truncates first), `.detail_font(CODE_FONT)`, `.detail_color(\|id\| Option<Color>)`, `.status_color(\|id\| Option<Color>)`, `.indent(px)` (16), `.row_inset(x, y)` (keeps the selection and hover background off the edges; the whole row stays clickable), `.child_state(\|id\| Option<ChildState::Loading \| Error(msg)>)` (a state row above the children, for nodes that have both), `.filter_by(\|id, query\| bool)` (instead of matching the label), `.toggle_on_click(true)` or `.toggle_on_click_if(\|id\| bool)`, `.on_click(\|v, id, cx\|)` (single click on the row, not the chevron; once per double click, never for drags or modifiers; with it a double click no longer toggles), `.tooltip(\|id\| Option<Cow<str>>)` (below the row after 500 ms, no app state), `.context_menu(&MenuState, lens, \|id\| Vec<MenuItem>)` (opens, remembers the node and draws it), `.status(\|id\| Option<NodeStatus>)` (dot pulses while `Connecting`, springs to the final color), `.draggable(\|id\| bool)`, `.empty(el)`, `.on_toggle(\|v, id, open, cx\|)`, `.on_activate`, `.on_select(\|v, &BTreeSet, cx\|)`, `.on_context_menu(\|v, id, Point, cx\|)`, `.on_retry`, `.on_load_more`, `.on_drop(\|v, &[NodeId], target, DropPosition::Before \| Inside \| After, cx\|)` (thirds of the row; Esc cancels; dragging a selected node drags the selection). `Children::Leaf \| Loading \| Error(msg) \| Nodes(&[id]) \| Partial(&[id], more)` adds the synthetic Loading (skeleton), Error (retry) and LoadMore(n) rows; `Nodes(&[])` stays expandable and opens to nothing. `NodeIds<K>` interns app keys as ids without collisions (`id(key)`, `begin()` + `add(key)` for repeated keys, `get(&key)`, `key(id)`). Pure `flatten(roots, children, label, &expanded, filter)`; `TreeState::rows` caches it until `expanded`, the filter or `generation` change. `set_filter` is case-insensitive, keeps ancestors open and highlights the match (`match_span`). Keys: Up/Down, PgUp/PgDn, Home/End, Right opens or enters, Left closes or goes to the parent, Enter activates, letters type-ahead, Shift extends, Cmd/Ctrl+A; click with Cmd/Ctrl toggles and Shift extends over the flat list. State: `expand`/`collapse`/`toggle`/`set_expanded`, `selected`, `anchor`, `focus`. Chevron rotates, children fade and slide in (no height animation), all honoring `reduce_motion`. | `TreeView::new("db", &self.tree, \|v: &mut App\| &mut v.tree, &self.roots, \|id\| self.children(id), \|id\| self.name(id).into()).on_toggle(\|v, id, open, _\| if open { v.load(id) }).render(cx)` |
| `LogView<'a, V>`, `LogState`, `LogLevel`, `LogFind`, `follows_end` | `new(id, &LogState, lens)`, `.line_height` (20), `.font_size`, `.show_level` (`INF`/`WRN`/`ERR` column), `.empty(text)`; `LogView::list_id(id)` for `cx.scroll_to`. `VirtualList::uniform` in `CODE_FONT`, colors from the theme (`destructive`, `warning`, `muted_foreground`). Follows the end while the scroll offset equals the max (pure `follows_end(offset, max)`), otherwise shows a "↓ ir ao fim" button. Click selects a line, Shift extends, Cmd/Ctrl+A selects all, Cmd/Ctrl+C copies the lines to the clipboard, Esc clears; Cmd/Ctrl+F opens the find bar (reuses `code::find_all`; Enter/F3 next, Shift+F3 previous, `Aa` case, Esc closes), matches highlighted and the current line revealed. `LogState::push(level, msg)` appends to one `String` and stores `(LogLevel, Range)` per line (`\n` splits, `\r` dropped), `.line(i)`, `.len`, `.text`, `.clear`, `.select_line(i, extend)`, `.selection()`, `.selected_text()`, `.open_find`, `.find_matches()` (`(line, range)`, cached), `.find_step(±1)` | `LogView::new("log", &self.log, \|v: &mut App\| &mut v.log).render(cx)` |
| `DiffView<'a, V>`, `DiffState`, `DiffMode`, `DiffRow`, `RowKind`; `diff::{diff, diff_limited, diff_lines, diff_words, split_words, DiffOp, DiffTag}`, `segments` | `new(id, &DiffState, lens)`, `.language(impl Highlighter)` (per-line highlighting), `.syntax(SyntaxTheme)`, `.line_height` (20), `.font_size`, `.toolbar(bool)` (`+N −M`, expand/collapse, Unified/Side by side), `.expandable(bool)` (off: folded runs only tell the count), `.show_identical(bool)` (equal texts show their lines, as a reader), `.empty(text)`, `.identical(text)`; `DiffView::scroll_id(id)`. Virtualized: one `scroll_xy` (two axes) builds only the visible rows, width from the longest line in `CODE_FONT`. Changed lines tinted with `destructive`/`success`, changed words stronger (word diff on paired lines). Equal runs longer than the context become "⋯ N linhas iguais" rows, click expands. `DiffState::new(old, new)`, `.context(n)` (3), `.mode(DiffMode)`, `.set_texts`, `.toggle_mode`, `.rows()`, `.stats()` (`(added, removed)`), `.is_empty`, `.is_identical`, `.expand(block)`, `.collapse(block)`, `.is_expanded(block)`, `.expand_all`, `.collapse_all`, `.word_changes(old, new)`. Own Myers (prefix/suffix trimmed, O(D²) trace, `MAX_EDITS` fallback) instead of the `similar` crate | `DiffView::new("diff", &self.diff, \|v: &mut App\| &mut v.diff).language(Language::sql()).render(cx)` |
| `TreeTable<'a, V>`, `FlameGraph<'a>`, `PlanState`, `PlanNode`, `PlanBadge`, `BadgeTone`, `Plan`, `Metric`, `Trend`; `plan::{Change, bar_fraction, compare, flame_layout, Delta, FlameRect, SAME_TOLERANCE}`, `PLAN_ROW_H`, `FLAME_ROW_H` | `TreeTable::new(id, &PlanState, lens)`, `.toolbar(bool)` (total, open/close all, Cost/Time), `.heatmap(bool)` (barra da métrica ativa colorida pela intensidade relativa: `success` → `warning` → `destructive` do tema, pura `heat_color(theme, frac)`; CPU, sem shader; padrão desligado), `.empty(text)`, `TreeTable::scroll_id(id)`; `FlameGraph::new(id, &PlanState)`, `.min_width(frac)` (0.002), `.tooltip(bool)` (card with the step under the mouse, no app state; off by default), `.empty(text)`. `PlanNode::new(label, cost, time_ms, rows)` takes numbers or `Option` (missing draws `—` without a bar; a column nobody fills disappears), `.detail`, `.detail_lines([..])` (extra lines under the label), `.badge("text" or PlanBadge::{info,warning,error}(..).hint(..))`. Focused table: arrows, Home/End, ←/→, Enter opens/closes. Query plan (EXPLAIN): own component over `TreeState` (expansion + cached flattening) rather than `DataGrid` with a tree column, since grid selection/edit/sort don't fit a plan and cells are bars. Virtualized rows in a `scroll_xy`; tree column width measured once per plan with `cx.measure_text`. Cost and time cells are bars growing from the left on the largest total (active metric in `primary`); the node with the largest self value is highlighted. Flame graph (icicle, root on top) with absolutely positioned `div`s in percent: width = total, children normalized when they exceed the parent, colour by self value. With a baseline, a Δ column for the active metric (`.all_deltas(true)`: one per measure the plan has, cost, time and rows, the last uncoloured) and a strip under flame nodes shows `−35%`/`+120%`/`novo` in `success`/`destructive`, ±5% counts as equal. Steps are matched top down: roots by position, children by label and detail, then by label, then by order, so a step that took another's place (`Change::Replaced`) compares with it and says `era Seq Scan pedidos`; steps only the baseline has (`Change::Removed`) stay as dimmed rows where they were, marked `sumiu`. Their ids are not in `.plan()`: use `.node(id)`, `.change(id)`, `.before(id)` and `.selected_node()` (`.selected()` is `None` on them). `PlanState::new(PlanNode)`, `PlanState::from_roots([..])`, `.set_roots`, `.set_baseline_roots`, `.selected()`, `.with_baseline(PlanNode)`, `.set_plan(Option)`, `.set_baseline(Option)`, `.set_metric`, `.toggle(id)`, `.expand_all`, `.collapse_all`, `.rows()`, `.delta(id)` (active metric), `.delta_in(id, Metric)`, `.delta_rows(id)` | `TreeTable::new("plano", &self.plan, \|v: &mut App\| &mut v.plan).render(cx)` |
| `Sparkline<'a>`, `SparklineState`; `chart::{decimate, normalize, pack_points, SPARK_MAX_POINTS}` | `Sparkline::new(id, &SparklineState)`, `.w(px)` (default full width), `.h(px)` (32), `.line_width` (1.5), `.color` (`primary`), `.area(bool)`, `.empty(text)`. Line drawn by a WGSL polyline shader (`sparkline.wgsl`): `params` 0 = color, 1 = `(n, width, pad)`, 2..9 = up to 64 heights packed two per `f32` (12 bits each). Area under the line is a `polygon` (CPU, cached by shape). Series over 64 points go through `decimate` (min/max per bucket, keeps peaks and order). When `push` drops the oldest value the layer slides one step left with `animate_value` (shape unchanged, so the polygon cache holds); `reduce_motion` jumps; at rest nothing animates. Without the `shaders` feature only the area is drawn. `SparklineState::new(capacity)`, `.with_values`, `.set`, `.push`, `.clear`, `.values`, `.last`, `.seq` | `Sparkline::new("cpu", &self.cpu).w(120.0).render(cx)` |
| `BarChart`; `chart::{nice_ticks, bar_span, fmt_tick}` | `BarChart::new(id, Vec<(label, f64)>)`, `.h(px)` (200, labels included), `.negative(bool)` (default off: negatives become 0), `.ticks(n)` (≈4), `.empty(text)`. Plain `div`s: Y axis from `nice_ticks` (1/2/5 × 10^k steps, always including zero) with grid lines and a stronger zero line, bars positioned in percent by `bar_span` (grow up from zero, down when negative, `primary`/`destructive`), X labels below. Bar top/height animate with `cx.animate` only when data changes (`reduce_motion` jumps). Hover (`on_hover` + `cx.is_hovered`) brightens the bar and shows its value (`fmt_tick`: `2,5`, `25k`, `1,5M`) | `BarChart::new("vendas", vec![("jan".into(), 12.0)]).render(cx)` |
| `StatTile<'a>`, `StatTileState`, `StatTrend`; `chart::{odometer, format_number, format_delta, tween, Glyph, FLAT_TOLERANCE}` | `StatTile::new(id, label, &StatTileState)`, `.decimals(n)`, `.prefix`/`.suffix`, `.delta(pct)` (arrow + `+12,3%` badge), `.down_is_good(bool)` (inverts colors), `.caption(text)`, `.loading(bool)` (shows `—`). `StatTileState::set(v)` keeps the previous value and bumps a generation; the tile animates the generation with `cx.animate` and interpolates in `f64` (`tween`). While tweening each digit is a clipped column that rolls (`odometer`: last digit spins with the fraction, higher digits only turn when everything below is at 9); at rest it is plain text (`format_number`, pt-BR `1.234,50`). `StatTrend::of(delta)` (±0.05 is flat), `.color(theme, down_is_good)` → `success`/`destructive`/`muted_foreground`. `reduce_motion` jumps | `StatTile::new("receita", "Receita", &self.receita).prefix("R$ ").delta(12.5).render(cx)` |
| `ChatPanel<'a, V>`, `ChatState`, `ChatMessage`, `ChatPart`, `ChatRole`; `chat::{split_segments, Segment, keep_following, dot_alpha, CHAT_ESTIMATE}` | `ChatPanel::new(id, &ChatState, lens)`, `.on_send(\|v, texto, cx\|)` (Enter or Enviar; input is trimmed and cleared, ignored while streaming), `.on_insert(\|v, código, cx\|)` (adds "Inserir no editor" to code blocks), `.on_stop(\|v, cx\|)` (Parar while busy), `.insert_when(\|lang\| bool)` (which blocks get the insert button), `.entry(\|key, cx\| Element)` (draws the app's own items: tool calls, plans, notices), `.accessory(element)` (row under the input), `.disabled(bool)`, `.placeholder(text)` (input hint for this render; wins over the one in `ChatState::input`), `.empty(title, description)`, `ChatPanel::{list_id, message_id, input_id}`. Messages in a `VirtualList::axis` with variable heights: each message's height is read from the previous layout (`cx.bounds`) and cached in the state; only unmeasured messages and those whose content changed are re-measured, one extra frame at most, nothing at rest; width change drops the cache. Markdown split into text (`RichTextState::from_markdown`, read-only, selectable) and fenced code blocks (`split_segments`; an unclosed fence runs to the end) with Copiar (clipboard) and Inserir no editor. Empty streaming reply shows three dots via `cx.animate_loop` (static with `reduce_motion`). Input is a `TextArea::submit_on_enter()` (Enter sends, Shift+Enter breaks). Follows the end while at the end; scrolling up stops it (`keep_following`). `ChatState::new().plain_user(true)` / `.set_plain_user(bool)` show what the user typed as is, without reading markdown (off by default), `ChatState::push(role, md)`, `.push_entry(key)` (`ChatRole::Entry(key)`; the next `.append` opens a new reply), `.entry_changed(key)` (only needed when just the style changed), `.set_text(i, md)`, `.truncate(n)`, `.set_busy(bool)`, `.start_stream()`, `.append(delta)`, `.finish_stream()`, `.is_streaming()`, `.clear()`, `.take_input()` | `ChatPanel::new("chat", &self.chat, \|v: &mut App\| &mut v.chat).on_send(\|v, t, cx\| v.ask(t, cx)).render(cx)` |

### `layout`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `Splitter<V>`, `Panel<V>`, `SplitterState` | `Splitter::horizontal(id, &state, lens)` / `vertical`, `.panel(Panel::new(el).size(PanelSize::Px(n) \| Fraction(f)).min.max.flex.collapsible)`, `.on_resize(\|v, &[f32], cx\|)` (every move), `.on_resize_end(\|v, &[f32], cx\|)` (once, on release if it changed or on double click: save here; `split_fractions(px)` gives fractions); `SplitterState::with_sizes(saved)` restores, `toggle(i, &specs)`, `fractions(total, &specs)`. Handle: 8 px hit, 1 px line in `border`, lit with `ring` (`.line_color(c)`, `.active_line_color(c)`), double click collapses/restores with a spring. Pure logic: `layout(total, specs, sizes, open)`, `drag(sizes, specs, collapsed, handle, delta)` | `Splitter::horizontal("main", &self.split, \|v: &mut F\| &mut v.split).panel(Panel::new(side).size(PanelSize::Px(240.0)).min(160.0).collapsible()).panel(Panel::new(body).flex()).render(cx)` |
| `DocumentTabs<V>`, `DocTab`, `DocTabsState` | `DocumentTabs::new(id, &state, lens).tab(DocTab::new(id, title).icon(n).unsaved(b).loading(b).color(c)).empty(t)`, `.on_select(\|v, id, cx\|)`, `.on_close(\|v, id, cx\| -> bool)` (return `false` to veto), `.on_close_many(\|v, &[id], cx\| -> bool)` (one question for "close others" / "to the right"), `.menu_items(\|id\| Vec<MenuItem>)` (after the default ones), `.on_reorder(\|v, id, to, cx\|)`, `.on_rename(\|v, id, name, cx\|)`, `.on_pin(\|v, id, pinned, cx\|)`; `DocumentTabs::bind_keys(cx, lens, select, close)` for Ctrl+Tab, Cmd+1..9, Cmd+W. Close button on active/hover, middle click closes, unsaved dot, spinner, double click renames (Enter/Tab/click outside commit, Esc cancels), context menu (close, others, to the right, pin, rename), drag to reorder within the pinned/unpinned group with neighbors sliding on a spring, `scroll_x` overflow with arrows and an "all tabs" `Combobox`, width grows/collapses, active indicator slides as an animated `Rect`. New tabs open after the active one, or last with `DocTabsState::with_placement(TabPlacement::End)`; `sort_items(&mut docs, \|d\| d.id)` puts the app's `Vec` in tab order. Pure state: `next`, `prev`, `close`, `close_others`, `close_right`, `select_index`, `move_tab`, `set_pinned`, `start_rename`/`commit_rename` | `DocumentTabs::new("docs", &self.tabs, \|v: &mut F\| &mut v.tabs).tabs(docs).on_close(\|v, id, _\| v.can_close(id)).render(cx)` |

### `carousel`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `Carousel<V>`, `CarouselState` | `Carousel::new(id, &state, lens).items(vec).item_width(w).gap(g).controls(true).on_change(..)`, rendered with the inherent `.render(cx)`. `CarouselState::new(len).looping(bool).auto_advance(Duration)` and `next`, `prev`, `go`, `current(now)`, `set_paused`. Auto-advance is derived from the clock, with no timer. | `Carousel::new("hero", &self.car, \|v: &mut F\| &mut v.car).items(slides).controls(true).render(cx)` |

### `window`

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `TitleBar<V>` | `new(title)`, `.leading(el)`, `.content(el)`, `.trailing(el)`, `.kit`, `.native_buttons()` (macOS, with `Decorations::CustomWithButtons`: no own buttons, `MAC_BUTTONS_WIDTH` free on the left). For `Decorations::Custom`: it drags the window, double-click maximizes, has min/max/close buttons and is hidden in fullscreen. Constants: `TITLE_BAR_HEIGHT` 40, `KIT_TITLE_BAR_HEIGHT` 34, `CAPTION_BUTTON_WIDTH`. | `TitleBar::new("My app").kit().render(cx)` |

### `video` (feature `video`)

| Component | Constructor and main methods | Example |
| --- | --- | --- |
| `VideoPlayer<'s, V>`, `VideoState` | `VideoPlayer::new(id, &mut state, lens).fit(ObjectFit)`. Controls hide themselves after `HIDE_AFTER` (2.5 s). It has keyboard shortcuts, double-click fullscreen, and speed, audio and subtitle menus. | `VideoPlayer::new("player", state, \|v: &mut F\| v.video.as_mut().unwrap()).render(cx)` |
| `Seekbar<'a, V>`, `SeekbarState` | `new(id, &state, lens)`, `.duration`, `.position`, `.buffered`, `.marks(vec)`, `.played_color`, `.hover_content(\|secs, x, w\| el)`, `.on_seek`, `.on_drag` | `Seekbar::new("sb", &self.bar, \|v: &mut F\| &mut v.bar).duration(d).position(p).render(cx)` |
| `VideoSurface<'s, V>`, `ClickGate` | `new(id, &mut player, gate_lens)`, `.fit`, `.cursor_hidden`, `.on_click`, `.on_double_click` (`DOUBLE_CLICK` window) | `VideoSurface::new("surf", &mut player, \|v: &mut F\| &mut v.gate).render(cx)` |
| `AutoHide` | `new(after, now)`, `poke`, `tick`, `hidden(hold)`, `idle` | building block for custom players |

## Video (feature `video`)

`higanbana_gpui::video` plays media with **libmpv**, loaded at runtime and not linked:
`libmpv-2.dll` on Windows, `libmpv.2.dylib` on macOS (`HIGANBANA_MPV_DLL` overrides the path; on
macOS the bundle's `Contents/Frameworks` and Homebrew's `/opt/homebrew/lib` and `/usr/local/lib`
are also searched, so `brew install mpv` is enough for development). On D3D11, mpv draws with
OpenGL straight into a D3D11 texture that the UI shows (`RenderPath::Gpu`). On other backends
(Metal and WGPU included), or when interop fails, it renders on the CPU and the frame becomes a
dynamic image (`RenderPath::Cpu`).

```rust
use higanbana_gpui::video::Player;

let player = Player::new(cx.waker())?; // create it in render: it needs the window's waker
player.load("movie.mkv");
self.video = Some(VideoState::new(player));
```

- `Player`: `new(waker)`, `with_options(waker, PlayerOptions)`, `headless(options)` (no frames, for
  thumbnails), `detached()` (for UI tests). Commands are `load`, `load_at`, `play`, `pause`,
  `toggle_pause`, `seek`, `seek_preview`, `seek_relative`, `set_volume`, `toggle_mute`,
  `set_speed`, `set_audio_track`, `set_sub_track`, `set_property` and `command_blocking`. State
  comes from `state() -> PlayerState` (`status: Status`, `position`, `duration`, `volume`, `muted`,
  `speed`, `audio_tracks`/`sub_tracks: Vec<Track>`, `chapters: Vec<Chapter>`, `cache_ahead`,
  `buffering` and more). Frames come from `frame()` and `render_path()`.
- `PlayerOptions::default().set("cache", "yes").gpu(false)`. `PlayerOptions::empty()` and
  `DEFAULT_OPTIONS` are also available. `HIGANBANA_VIDEO_GPU=0` turns the GPU path off by default.

## User shaders (feature `shaders`)

Any element can be filled by a WGSL fragment function. The library translates it at runtime with
[naga](https://crates.io/crates/naga) for every backend: HLSL compiled with `D3DCompile` for
D3D11 and D3D12, GLSL for OpenGL, SPIR-V for Vulkan, MSL compiled by the driver for Metal, and
WGSL as-is for WGPU.

### The WGSL contract

You write only one function:

```wgsl
fn shade(p: ShadeInput) -> vec4<f32> {
    // return a NON-premultiplied color; the library clips rounded corners (SDF anti-aliasing),
    // multiplies by inherited opacity and blends premultiplied, like regular quads.
}
```

The library builds the module as **prelude + your code + entry points**. The prelude provides:

```wgsl
struct ShadeInput {
    uv: vec2<f32>,     // 0..1 inside the rectangle
    px: vec2<f32>,     // pixel position inside the rectangle
    size: vec2<f32>,   // rectangle size in pixels
    screen: vec2<f32>, // pixel position in the window (origin top-left on every backend)
    time: f32,         // seconds since the Shader was created (0 unless `.animated(true)`)
    scale: f32,        // DPI scale (physical pixels per logical pixel)
    radius: vec4<f32>, // corner radii tl, tr, br, bl in pixels
}

fn param(i: u32) -> vec4<f32>                                     // app parameter 0..15 (higher reads 15)
fn backdrop(screen_px: vec2<f32>) -> vec4<f32>                    // what is already drawn behind (bilinear)
fn backdrop_blur(screen_px: vec2<f32>, radius: f32) -> vec4<f32>  // 5x5 binomial blur of the backdrop
fn rounded_sdf(px: vec2<f32>, size: vec2<f32>, radius: vec4<f32>) -> f32 // signed distance, < 0 inside
```

Rules and limits:

- `px`, `size` and `radius` are in **physical** pixels. Multiply logical values passed in params by
  `p.scale`.
- `backdrop` and `backdrop_blur` return transparent unless the shader was created with
  `.backdrop(true)`.
- Only `rect` ± 64 physical px is copied for each draw: sampling `backdrop`/`backdrop_blur` farther
  from the rectangle returns stale or undefined data (an older copy, or whatever the texture held).
- `backdrop_blur` clamps its radius to 64 px, the margin the backends copy around the rectangle.
  **Known limitation:** its 25 taps are r/2 apart and read the full-resolution texture with no
  mipmaps. Above about 20 px of radius, fine detail such as text and thin lines shows up as
  "ghost" copies. Keep the radius at or below 20 px for now. Averaging a second grid offset by half
  a step, as `liquid_glass.wgsl` does, smooths it further.
- You may not declare bindings, resources or entry points. Use `param(i)` and `backdrop()`. The
  `hg_` prefix is reserved.

### Rust API

```rust
use higanbana_gpui::prelude::*; // Shader, params!

// Translate once and keep it (in the view, a thread_local, ...). Clones share the translation.
let glass = Shader::wgsl(include_str!("glass.wgsl"))?
    .backdrop(true)   // copy what is behind the rectangle before drawing it
    .animated(true);  // ask for continuous frames while it is visible

div()
    .size(300.0)
    .rounded(24.0)
    .shader(&glass, params![[32.0, 8.0, 24.0, 1.0], Color::WHITE.alpha(0.08)])
    .child(text("Hello"))
```

- `Shader::wgsl(src) -> Result<Shader, ShaderError>` composes and translates once. `Shader` is an
  `Rc` handle and cheap to clone. The GPU cache is keyed by the handle, so don't call `wgsl` every
  frame.
- Builders: `.backdrop(bool)` and `.animated(bool)`. Accessors: `is_backdrop()`, `is_animated()`,
  `time()`, `source()`, `translations()`, `same(&other)` and `last_error()`.
- `params![a, b, ...]` builds `ShaderParams` (`[[f32; 4]; 16]`). Each value goes through
  `Into<[f32; 4]>`, so `[f32; 4]` and `Color` both work. Unused slots are zero, and more than 16
  values panics.
- `Styled::shader(&Shader, ShaderParams)` replaces `bg` and `bg_gradient` for that element.
  **Paint order:** shadow, then shader, then border, then children. A shadow on the shader element
  itself is drawn first, so it lands inside its own backdrop. A glass panel usually has no
  `shadow`.
- **Animation:** an `animated(true)` shader asks only for a repaint, never a rebuild, and only when
  it was actually painted this frame and the window is not minimized. Unfocused or covered windows
  keep animating, as video does. Off-screen shaders don't.
- **Cost:** translation runs once per `Shader`. Native compilation runs once per (shader, backend)
  on first draw. Apps without shaders pay nothing. Each backdrop shader copies only its rectangle
  plus the blur margin.

### Errors

`ShaderError` has four variants:

| Variant | When |
| --- | --- |
| `Parse { line, column, message }` | WGSL syntax or type error. |
| `Validate { line, column, message }` | naga validation or a contract rule, such as declaring a binding. |
| `Native(String)` | Backend compiler (D3DCompile, GL driver, Vulkan pipeline, WGPU). It appears on first draw. |
| `Unsupported` | Built without the `shaders` feature. |

`line` and `column` start at 1 and count only **your** code. `line == 0` means the error is in
library code, for example a missing `fn shade` or a wrong signature. `Parse` and `Validate` come
back from `Shader::wgsl`. A `Native` error is found later. In that case the element paints as a
**magenta** rectangle with the same corners, the error is printed once (`eprintln!`), and
`shader.last_error()` returns it. Errors are tracked per backend: after
`cx.switch_backend(..)` the library clears them and compiles again on the new backend.

With `default-features = false` (no `shaders`), the API still exists, so the app needs no `cfg`.
`Shader::wgsl` returns `Err(ShaderError::Unsupported)`, and the app can fall back to a plain `bg`.

### Example: LiquidGlass

`examples/gallery/sections/liquid_glass.rs` and `liquid_glass.wgsl` build a glass panel using only
the public API. The edge refracts (the backdrop is offset along the SDF normal across a bevel),
with chromatic dispersion, blur, a tint and a rotating specular highlight:

```rust
pub fn liquid_glass<V: View>(p: GlassParams) -> Element<V> {
    let base = div().rounded(p.radius); // no shadow: it would end up in the backdrop
    match GLASS.with(|s| s.clone()) {   // thread_local Option<Shader>, translated once
        Some(s) => base.shader(&s, params![[p.refraction, p.blur, p.bevel, p.shine], p.tint]),
        None => base.bg(p.tint.alpha(0.35)).border(1.0, Color::WHITE.alpha(0.3)),
    }
}
```

`examples/elements/shader.rs` is the minimal version, an animated cosine-palette gradient behind
text.

## Low-level gfx API

Most apps never need this level. It is useful for tests, tools and custom renderers.

- `Context::new(BackendKind)`, `backend()`, `backend_info()`, `switch_backend(kind)` and `stats()`
  (`Stats { frame_ms, gpu_bytes, arena_bytes, draw_calls, atlas_entries }`). `enumerate()` returns
  `Vec<BackendInfo { kind, name, adapter }>`. `BackendKind::label()` gives a short name.
- `Window::new(&ctx, &options)` with `poll_event`, `wait_event`, `wait_event_timeout`, `present`,
  `scale`, `logical_size`, `physical_size`, `set_cursor`, `set_title`, `placement`, `set_placement`, `command`, `state`, `waker` and
  `native_handle`. `Event` has the variants `Close`, `Resize`, `MouseMove`, `MouseDown`, `MouseUp`,
  `Scroll`, `KeyDown`, `KeyUp`, `Char`, `WindowState`, `Wake`, `Appearance` and `FileHover { paths,
  position }`, `FileDrop { paths, position }`, `FileLeave` (files dragged from the OS).
- `DrawList` with `quad(&Quad)`, `image`, `text`, `shader(&GpuShader, &ShaderDraw)`, `layer`,
  `clip`, `push_clip` and `pop_clip`. A shader draw closes the current layer: earlier draws stay
  behind it and later draws go on top.
- `Context::shader(&Shader) -> GpuShader`. `ShaderDraw { rect, radius, time, scale, opacity,
  params }` is in physical pixels.
- `paint::Canvas` is the painter's target trait (`quad`, `image`, `text`, `push_clip`, `pop_clip`,
  `layer`, `shader(rect, radius, &ShaderFill, opacity)`). `paint::GpuCanvas` implements it over a
  `DrawList`. `ShaderFill { shader, params }` is what `Styled::shader` stores.
- `gfx::shell::{open_url, reveal_path}` (also re-exported at the crate root), `gfx::clipboard::{get_text, set_text, set_rich, get(Format)}`, `Image` (GPU texture) and `VideoTarget` (D3D11/GL
  interop for video).
- `Tree<V>` and `layout::LayoutEngine` are the retained tree and the layout engine, exposed for
  tests.

## Examples

```sh
# All base elements: scroll, cards, images, text field, tooltip, dialog,
# live backend and theme switching, WGSL shader card.
cargo run -p higanbana-gpui --example elements

# Component gallery (shadcn docs style), including the LiquidGlass section.
cargo run -p higanbana-gpui --example gallery

# SQL code editor: highlighting, completion with snippets, signature and hover cards,
# diagnostics, find/replace, go to line, formatter (Shift+Alt+F), Ctrl+Enter runs the statement.
cargo run -p higanbana-gpui --example code_editor

# Rich editor (toolbar, markdown shortcuts, tasks, links, live markdown output) and a text area.
cargo run -p higanbana-gpui --example text_editors

# CPU cost of a frame by phase (elements, tree + layout, paint, submit): [cards] [frames] [1 = one card changes per frame].
cargo run -r -p higanbana-gpui --example frame_bench -- 400 300 1

# Video player (needs libmpv: libmpv-2.dll next to the exe, or `brew install mpv` on macOS).
cargo run -p higanbana-gpui --features video --example video_player -- <file or URL>
```

The gallery reads environment variables for screenshots: `HGUI_GALLERY_SECTION=<index>`,
`HGUI_GALLERY_STATE=dialog|select|toast|backend|popover`, `HGUI_GALLERY_THEME=light` and
`HGUI_GALLERY_BACKEND=vulkan|opengl|d3d11|d3d12|wgpu|metal`. In the `elements` example,
`HGUI_DEMO_OPEN=1` opens the tooltip and the dialog; in `code_editor` it opens the completion list.

## Cargo features and tests

| Feature | Default | Effect |
| --- | --- | --- |
| `wgpu` | yes | Registers the WGPU backend (Rust, in `higanbana-gpui-sys`) with the core. |
| `shaders` | yes | User WGSL shaders, translated by `naga` at runtime. Off: `Shader::wgsl` returns `ShaderError::Unsupported`. |
| `video` | no | `video` module and `components::video` (libmpv loaded at runtime via `libloading`). |

```sh
cargo test -p higanbana-gpui                       # unit tests + GPU integration tests
cargo test -p higanbana-gpui --test shader_backends # user shaders on each available backend
cargo test -p higanbana-gpui --test shader_wgpu     # WGPU shaders, in their own process
cargo test -p higanbana-gpui --features video       # video tests (need libmpv for the GPU/player ones)

# macOS
cargo test -p higanbana-gpui --test gpu_macos       # tree -> pixels, dynamic images, Waker (Metal)
cargo test -p higanbana-gpui --test shader_macos    # user shaders on Metal and WGPU
```

**Testing your app without a window.** `testing::Headless` runs the `App` cycle for a view the test
owns: render, layout, what the render deferred (`defer`, `spawn`, `request_focus`,
`CodeEditorState::refresh_completion`), timers and tasks. The clock only moves with `advance`, and
the clipboard stays in memory.

```rust
let mut app = Headless::new(1360.0, 860.0); // or `with_render(w, h, |v, cx| ..)` for one component
app.click(&mut view, "name");
app.type_text(&mut view, "Ana");
app.press(&mut view, "cmd-s");
app.advance(&mut view, Duration::from_secs(2));      // fires the timers due on the way, in order
assert!(app.wait_tasks(&mut view, Duration::from_secs(5))); // delivers background results
app.update(&mut view, |v, cx| v.reload(cx));         // any other handler
```

`frame` draws one frame, `settle` draws until nothing else changes (and panics if the app would
never sleep), `dispatch` gives the `Tree` for other events, and `tree`, `title()`,
`take_window_commands()`, `has_quit()`, `pending_timers()` and `pending_tasks()` tell what happened.

Integration tests in `tests/` open real windows (`gpu.rs`, `fonts.rs`, `dynamic_image.rs`,
`shader_backends.rs`, `shader_wgpu.rs`, `video*.rs`). The WGPU shader test runs in its own process
because creating a WGPU swapchain next to Vulkan fails intermittently. AppKit only creates windows
on the main thread, so on macOS the window tests run in `gpu_macos.rs` and `shader_macos.rs`
(`harness = false`, same cases) and the Windows ones are compiled out. When the test window stays
hidden (a terminal on top, another Space), Metal still draws offscreen and reads pixels back, but
the WGPU cases are skipped: wgpu does not draw into hidden windows. Unit tests sit next to the
code (`tests*.rs` in each module) and use recording canvases and measurers, so they need no GPU.

//! Área de transferência, espera com prazo e cursor.
use higanbana_gpui_sys::*;
use std::time::Instant;
mod common;
use common::{Fixture, OK};

fn get_clipboard() -> String {
    let mut len = 0usize;
    assert_eq!(unsafe { hg_clipboard_get_text(std::ptr::null_mut(), 0, &mut len) }, OK);
    let mut buf = vec![0u8; len];
    assert_eq!(unsafe { hg_clipboard_get_text(buf.as_mut_ptr().cast(), buf.len(), &mut len) }, OK);
    String::from_utf8(buf).unwrap()
}

#[test]
fn clipboard_round_trip_unicode() {
    let text = "copiar 日本語 😀 ok";
    assert_eq!(unsafe { hg_clipboard_set_text(text.as_ptr().cast(), text.len()) }, OK);
    assert_eq!(get_clipboard(), text);
    let bad = [0xffu8];
    assert_eq!(unsafe { hg_clipboard_set_text(bad.as_ptr().cast(), 1) }, HG_ERR_INVALID as i32);
}

#[test]
fn wait_timeout_returns_none_after_deadline() {
    let f = Fixture::new();
    let mut ev: hg_event = unsafe { std::mem::zeroed() };
    while unsafe { hg_window_poll_event(f.win, &mut ev) } != 0 {}
    let t = Instant::now();
    assert_eq!(unsafe { hg_window_wait_event_timeout(f.win, 60, &mut ev) }, OK);
    assert_eq!(ev.kind, hg_event_kind_HG_EVENT_NONE);
    assert!(t.elapsed().as_millis() >= 45, "{:?}", t.elapsed());
}

#[test]
fn wait_timeout_returns_queued_event_immediately() {
    let f = Fixture::new();
    let mut ev: hg_event = unsafe { std::mem::zeroed() };
    while unsafe { hg_window_poll_event(f.win, &mut ev) } != 0 {}
    unsafe { hg__window_inject_resize(f.win, 100, 100) };
    let t = Instant::now();
    assert_eq!(unsafe { hg_window_wait_event_timeout(f.win, 5000, &mut ev) }, OK);
    assert_eq!(ev.kind, hg_event_kind_HG_EVENT_RESIZE);
    assert!(t.elapsed().as_millis() < 1000);
}

#[test]
fn cursor_set_and_get() {
    let f = Fixture::new();
    assert_eq!(unsafe { hg_window_cursor(f.win) }, hg_cursor_HG_CURSOR_ARROW);
    assert_eq!(unsafe { hg_window_set_cursor(f.win, hg_cursor_HG_CURSOR_IBEAM) }, OK);
    assert_eq!(unsafe { hg_window_cursor(f.win) }, hg_cursor_HG_CURSOR_IBEAM);
    assert_eq!(unsafe { hg_window_set_cursor(f.win, 99) }, HG_ERR_INVALID as i32);
}

#[test]
fn modifier_flags_are_distinct_bits() {
    let flags = [HG_MOD_SHIFT, HG_MOD_CTRL, HG_MOD_ALT, HG_MOD_META, HG_MOD_CAPS];
    assert_eq!(flags.iter().fold(0, |a, f| a | f).count_ones(), flags.len() as u32);
    assert_eq!((HG_MOD_META, HG_MOD_CAPS), (8, 16));
}

#[test]
fn caps_lock_query_is_boolean() {
    let v = unsafe { hg_keyboard_caps_lock() };
    assert!(v == 0 || v == 1, "{v}");
}

#[test]
fn text_input_mode_round_trip() {
    let f = Fixture::new();
    assert_eq!(unsafe { hg_window_text_input(f.win) }, hg_text_input_HG_TEXT_INPUT_NORMAL);
    assert_eq!(unsafe { hg_window_set_text_input(f.win, hg_text_input_HG_TEXT_INPUT_SECRET) }, OK);
    assert_eq!(unsafe { hg_window_text_input(f.win) }, hg_text_input_HG_TEXT_INPUT_SECRET);
    assert_eq!(unsafe { hg_window_set_text_input(f.win, hg_text_input_HG_TEXT_INPUT_NORMAL) }, OK);
    assert_eq!(unsafe { hg_window_text_input(f.win) }, hg_text_input_HG_TEXT_INPUT_NORMAL);
    assert_eq!(unsafe { hg_window_set_text_input(f.win, 7) }, HG_ERR_INVALID as i32);
}

#[test]
fn reduce_motion_query_is_boolean() {
    let v = unsafe { hg_system_reduce_motion() };
    assert!(v == 0 || v == 1, "{v}");
}

#[test]
fn system_dark_query_is_boolean() {
    let v = unsafe { hg_system_dark() };
    assert!(v == 0 || v == 1, "{v}");
}

#[test]
fn injected_appearance_arrives_as_event() {
    let f = Fixture::new();
    let mut ev: hg_event = unsafe { std::mem::zeroed() };
    while unsafe { hg_window_poll_event(f.win, &mut ev) } != 0 {}
    unsafe { hg__window_inject_appearance(f.win, 1, 0) };
    assert_eq!(unsafe { hg_window_poll_event(f.win, &mut ev) }, 1);
    assert_eq!(ev.kind, hg_event_kind_HG_EVENT_APPEARANCE);
    assert_eq!(unsafe { (ev.u.appearance.dark, ev.u.appearance.reduce_motion) }, (1, 0));
    unsafe { hg__window_inject_appearance(f.win, 0, 7) };
    assert_eq!(unsafe { hg_window_poll_event(f.win, &mut ev) }, 1);
    assert_eq!(unsafe { (ev.u.appearance.dark, ev.u.appearance.reduce_motion) }, (0, 1), "normalizado para 0/1");
}

#[test]
fn set_title_accepts_utf8_and_rejects_null() {
    let f = Fixture::new();
    let t = std::ffi::CString::new("título 日本").unwrap();
    assert_eq!(unsafe { hg_window_set_title(f.win, t.as_ptr()) }, OK);
    assert_eq!(unsafe { hg_window_set_title(f.win, std::ptr::null()) }, HG_ERR_INVALID as i32);
}

#[test]
fn placement_round_trip_and_invalid() {
    let f = Fixture::new();
    let mut p: hg_window_placement = unsafe { std::mem::zeroed() };
    assert_eq!(unsafe { hg_window_get_placement(f.win, &mut p) }, OK);
    assert!(p.width > 0 && p.height > 0 && p.maximized == 0, "{p:?}");
    let want = hg_window_placement { x: 100, y: 120, width: 500, height: 360, maximized: 0 };
    assert_eq!(unsafe { hg_window_set_placement(f.win, &want) }, OK);
    assert_eq!(unsafe { hg_window_get_placement(f.win, &mut p) }, OK);
    assert_eq!((p.x, p.y, p.width, p.height), (100, 120, 500, 360));
    let max = hg_window_placement { maximized: 1, ..want };
    assert_eq!(unsafe { hg_window_set_placement(f.win, &max) }, OK);
    assert_eq!(unsafe { hg_window_get_placement(f.win, &mut p) }, OK);
    assert_eq!((p.width, p.height, p.maximized), (500, 360, 1), "maximizada guarda o tamanho normal");
    let bad = hg_window_placement { width: 0, ..want };
    assert_eq!(unsafe { hg_window_set_placement(f.win, &bad) }, HG_ERR_INVALID as i32);
}

fn dropped(win: *mut hg_window, i: u32) -> Option<String> {
    let mut len = 0usize;
    if unsafe { hg_window_dropped_path(win, i, std::ptr::null_mut(), 0, &mut len) } != OK {
        return None;
    }
    let mut buf = vec![0u8; len];
    assert_eq!(unsafe { hg_window_dropped_path(win, i, buf.as_mut_ptr().cast(), buf.len(), &mut len) }, OK);
    Some(String::from_utf8(buf).unwrap())
}

#[test]
fn file_drop_injected_event_and_paths() {
    let f = Fixture::new();
    let mut ev: hg_event = unsafe { std::mem::zeroed() };
    while unsafe { hg_window_poll_event(f.win, &mut ev) } != 0 {}
    let a = std::ffi::CString::new("C:\\Users\\José\\relatório 日本.txt").unwrap();
    let b = std::ffi::CString::new("C:\\a,b.csv").unwrap();
    let paths = [a.as_ptr(), b.as_ptr()];
    let kind = hg_event_kind_HG_EVENT_FILE_DROP;
    assert_eq!(unsafe { hg__window_inject_file(f.win, kind, 12.0, 34.0, paths.as_ptr(), 2) }, OK);
    assert_eq!(unsafe { hg_window_poll_event(f.win, &mut ev) }, 1);
    assert_eq!(ev.kind, kind);
    assert_eq!(unsafe { (ev.u.drop.x, ev.u.drop.y, ev.u.drop.count) }, (12.0, 34.0, 2));
    assert_eq!(dropped(f.win, 0).as_deref(), Some("C:\\Users\\José\\relatório 日本.txt"));
    assert_eq!(dropped(f.win, 1).as_deref(), Some("C:\\a,b.csv"));
    assert_eq!(dropped(f.win, 2), None, "índice fora");
    // Buffer pequeno: só informa o tamanho.
    let mut len = 0usize;
    let mut small = [0u8; 2];
    assert_eq!(unsafe { hg_window_dropped_path(f.win, 1, small.as_mut_ptr().cast(), small.len(), &mut len) }, OK);
    assert_eq!((len, small), (9, [0, 0]));
    // Hovers seguidos são fundidos; LEAVE não traz caminhos.
    let hover = hg_event_kind_HG_EVENT_FILE_HOVER;
    unsafe { hg__window_inject_file(f.win, hover, 1.0, 1.0, paths.as_ptr(), 1) };
    unsafe { hg__window_inject_file(f.win, hover, 2.0, 2.0, paths.as_ptr(), 1) };
    unsafe { hg__window_inject_file(f.win, hg_event_kind_HG_EVENT_FILE_LEAVE, 0.0, 0.0, std::ptr::null(), 0) };
    assert_eq!(unsafe { hg_window_poll_event(f.win, &mut ev) }, 1);
    assert_eq!((ev.kind, unsafe { ev.u.drop.x }), (hover, 2.0));
    assert_eq!(unsafe { hg_window_poll_event(f.win, &mut ev) }, 1);
    assert_eq!((ev.kind, unsafe { ev.u.drop.count }), (hg_event_kind_HG_EVENT_FILE_LEAVE, 0));
    assert_eq!(unsafe { hg__window_inject_file(f.win, hg_event_kind_HG_EVENT_CLOSE, 0.0, 0.0, std::ptr::null(), 0) }, HG_ERR_INVALID as i32);
}

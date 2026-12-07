//! SegmentedControl: teclas puras e caixa do indicador.
use super::segment_key;
use super::segmented::indicator_rect;
use crate::input::Key;
use crate::Rect;

#[test]
fn keys_move_and_stop_at_ends() {
    assert_eq!(segment_key(Key::Right, 0, 3), Some(1));
    assert_eq!(segment_key(Key::Right, 2, 3), Some(2));
    assert_eq!(segment_key(Key::Left, 0, 3), Some(0));
    assert_eq!(segment_key(Key::End, 0, 3), Some(2));
    assert_eq!(segment_key(Key::Home, 2, 3), Some(0));
    assert_eq!(segment_key(Key::Enter, 1, 3), None);
    assert_eq!(segment_key(Key::Right, 0, 0), None, "sem opções");
}

#[test]
fn indicator_is_option_relative_to_container() {
    let r = indicator_rect(Rect::new(10.0, 20.0, 300.0, 36.0), Rect::new(113.0, 23.0, 80.0, 30.0));
    assert_eq!(r, Rect::new(103.0, 3.0, 80.0, 30.0));
}

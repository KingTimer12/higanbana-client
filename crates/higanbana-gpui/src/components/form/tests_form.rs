//! Form: busca pura do primeiro campo inválido.
use super::first_invalid;
use crate::ElementId;

#[test]
fn first_invalid_skips_valid_and_fields_without_id() {
    let a: ElementId = "a".into();
    let b: ElementId = "b".into();
    assert_eq!(first_invalid([(Some(a), false), (None, true), (Some(b), true)]), Some(b));
    assert_eq!(first_invalid([(Some(a), false)]), None);
    assert_eq!(first_invalid(std::iter::empty()), None);
}

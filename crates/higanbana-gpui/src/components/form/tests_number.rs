//! NumberInput: leitura, limite, passos e formato (lógica pura).
use super::{parse_number, NumberRange};

#[test]
fn parse_accepts_comma_signs_and_spaces() {
    assert_eq!(parse_number(" 12 "), Some(12.0));
    assert_eq!(parse_number("-3,5"), Some(-3.5));
    assert_eq!(parse_number("+.25"), Some(0.25));
    for bad in ["", "  ", "abc", "1e3", "inf", "NaN", "1.2.3", "--1", "12a"] {
        assert_eq!(parse_number(bad), None, "{bad:?}");
    }
}

#[test]
fn clamp_limits_and_rounds_to_decimals() {
    let r = NumberRange { min: 0.0, max: 10.0, step: 0.5, decimals: 1 };
    assert_eq!(r.clamp(-4.0), 0.0);
    assert_eq!(r.clamp(99.0), 10.0);
    assert_eq!(r.clamp(3.14159), 3.1);
    assert_eq!(r.parse("12"), Some(10.0), "fora da faixa vira o limite");
    assert_eq!(r.parse("x"), None);
    let inverted = NumberRange { min: 5.0, max: 1.0, ..r };
    assert_eq!(inverted.clamp(3.0), 5.0, "faixa invertida fica no mínimo");
}

#[test]
fn step_by_moves_and_stops_at_ends() {
    let r = NumberRange { min: 0.0, max: 20.0, step: 1.0, decimals: 0 };
    assert_eq!(r.step_by(5.0, 1), 6.0);
    assert_eq!(r.step_by(5.0, -10), 0.0, "Shift ×10 para no mínimo");
    assert_eq!(r.step_by(15.0, 10), 20.0);
    let f = NumberRange { min: 0.0, max: 1.0, step: 0.1, decimals: 1 };
    assert_eq!(f.step_by(0.2, 1), 0.3, "sem erro de ponto flutuante visível");
}

#[test]
fn format_uses_fixed_decimals_without_negative_zero() {
    let r = NumberRange { decimals: 2, ..NumberRange::default() };
    assert_eq!(r.format(1.5), "1.50");
    assert_eq!(r.format(-0.0001), "0.00");
    assert_eq!(NumberRange::default().format(-3.0), "-3");
}

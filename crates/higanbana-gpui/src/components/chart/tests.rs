use super::*;
use crate::color::Color;
use crate::gfx::ShaderParams;

// ---- Sparkline ----

#[test]
fn decimate_nao_mexe_em_series_curtas() {
    let v = [1.0, 3.0, 2.0];
    assert_eq!(decimate(&v, 64), v.to_vec());
}

#[test]
fn decimate_limita_e_preserva_extremos_e_ordem() {
    let v: Vec<f32> = (0..1000).map(|i| ((i as f32) * 0.37).sin() * (i as f32)).collect();
    let d = decimate(&v, SPARK_MAX_POINTS);
    assert!(d.len() <= SPARK_MAX_POINTS && d.len() >= SPARK_MAX_POINTS / 2);
    let max = v.iter().copied().fold(f32::MIN, f32::max);
    let min = v.iter().copied().fold(f32::MAX, f32::min);
    assert!(d.contains(&max) && d.contains(&min));
    // Ordem: cada valor aparece em `v` depois do anterior.
    let mut at = 0;
    for x in &d {
        at += v[at..].iter().position(|y| y == x).expect("fora de ordem");
    }
}

#[test]
fn decimate_com_pico_isolado_nao_perde_o_pico() {
    let mut v = vec![0.0; 500];
    v[251] = 9.0;
    assert!(decimate(&v, 16).contains(&9.0));
}

#[test]
fn normalize_vai_de_zero_a_um_e_constante_fica_no_meio() {
    assert_eq!(normalize(&[2.0, 4.0, 3.0]), vec![0.0, 1.0, 0.5]);
    assert_eq!(normalize(&[7.0, 7.0]), vec![0.5, 0.5]);
    assert_eq!(normalize(&[1.0, f32::NAN, 3.0]), vec![0.0, 0.0, 1.0]);
}

/// Mesma decodificação do `sparkline.wgsl`.
fn unpack(p: &ShaderParams, i: usize) -> f32 {
    let f = p[2 + i / 8][(i % 8) / 2];
    let hi = (f / 4096.0).floor();
    let lo = f - hi * 4096.0;
    (if i.is_multiple_of(2) { hi } else { lo }) / 4095.0
}

#[test]
fn pack_points_ida_e_volta_com_erro_menor_que_um_quantum() {
    let v: Vec<f32> = (0..SPARK_MAX_POINTS).map(|i| i as f32 / 63.0).collect();
    let p = pack_points(&v, Color::WHITE, 2.0, 3.0);
    assert_eq!(p[1], [64.0, 2.0, 3.0, 0.0]);
    assert_eq!(p[0], [1.0, 1.0, 1.0, 1.0]);
    for (i, x) in v.iter().enumerate() {
        assert!((unpack(&p, i) - x).abs() <= 0.5 / 4095.0 + 1e-6, "ponto {i}");
    }
    // Nada além dos params 2..9.
    assert!(p[10..].iter().all(|q| *q == [0.0; 4]));
}

#[test]
fn pack_points_ignora_excesso() {
    let v = vec![1.0; 100];
    assert_eq!(pack_points(&v, Color::WHITE, 1.0, 1.0)[1][0], 64.0);
}

#[test]
fn estado_desliza_so_com_janela_cheia() {
    let mut s = SparklineState::new(3);
    s.push(1.0);
    s.push(2.0);
    s.push(3.0);
    assert_eq!(s.seq(), 0);
    s.push(4.0);
    assert_eq!(s.seq(), 1);
    assert_eq!(s.values().collect::<Vec<_>>(), vec![2.0, 3.0, 4.0]);
    s.set([9.0, 8.0, 7.0, 6.0]);
    assert_eq!(s.values().collect::<Vec<_>>(), vec![8.0, 7.0, 6.0]);
    assert_eq!(s.seq(), 1);
}

#[cfg(feature = "shaders")]
#[test]
fn shader_da_sparkline_traduz() {
    let r = crate::gfx::Shader::wgsl(include_str!("sparkline.wgsl"));
    assert!(r.is_ok(), "{:?}", r.err());
}

// ---- BarChart ----

#[test]
fn nice_ticks_redondos_e_com_zero() {
    assert_eq!(nice_ticks(0.0, 87.0, 4), vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
    assert_eq!(nice_ticks(-30.0, 45.0, 4), vec![-40.0, -20.0, 0.0, 20.0, 40.0, 60.0]);
    assert_eq!(nice_ticks(5.0, 9.0, 4), vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
    let z = nice_ticks(0.0, 0.0, 4);
    assert_eq!((z.len(), z[0]), (6, 0.0));
    assert!((z[5] - 1.0).abs() < 1e-9);
    assert_eq!(nice_ticks(-8.0, -2.0, 4), vec![-8.0, -6.0, -4.0, -2.0, 0.0]);
}

#[test]
fn bar_span_sai_do_zero() {
    // Escala -50..50: zero no meio.
    assert_eq!(bar_span(25.0, -50.0, 50.0), (0.25, 0.25));
    assert_eq!(bar_span(-50.0, -50.0, 50.0), (0.5, 0.5));
    assert_eq!(bar_span(0.0, -50.0, 50.0), (0.5, 0.0));
    // Fora da escala é cortado.
    assert_eq!(bar_span(200.0, 0.0, 100.0), (0.0, 1.0));
}

#[test]
fn fmt_tick_compacto() {
    assert_eq!(fmt_tick(20.0), "20");
    assert_eq!(fmt_tick(2.5), "2,5");
    assert_eq!(fmt_tick(-0.0), "0");
    assert_eq!(fmt_tick(25_000.0), "25k");
    assert_eq!(fmt_tick(1_500_000.0), "1,5M");
}

//! Lógica pura do plano: arena, valores próprios, barras, flame graph e deltas.
use super::plan::*;
use super::plan_state::PlanState;

fn sample(scan_cost: f64) -> PlanNode {
    PlanNode::new("Sort", 100.0, 10.0, 50)
        .child(PlanNode::new("Hash Join", 80.0, 8.0, 50).child(PlanNode::new("Seq Scan", scan_cost, 5.0, 1000)).child(PlanNode::new("Hash", 20.0, 2.0, 10).child(PlanNode::new("Seq Scan", 15.0, 1.5, 10))))
}

#[test]
fn arena_em_pre_ordem_com_pais_e_profundidade() {
    let p = Plan::new(sample(50.0));
    assert_eq!(p.len(), 5);
    assert_eq!(p.roots(), &[0]);
    assert_eq!(p.children(0), &[1]);
    assert_eq!(p.children(1), &[2, 3]);
    assert_eq!(p.parent(4), Some(3));
    assert_eq!(p.depth(4), 3);
    assert_eq!(p.node(4).label, "Seq Scan");
    assert!(Plan::default().roots().is_empty());
}

#[test]
fn valor_proprio_desconta_filhos_e_nunca_fica_negativo() {
    let p = Plan::new(sample(50.0));
    assert_eq!(p.self_value(0, Metric::Cost), 20.0);
    assert_eq!(p.self_value(1, Metric::Cost), 10.0);
    assert_eq!(p.self_value(2, Metric::Cost), 50.0);
    assert_eq!(p.hottest(Metric::Cost), Some(2));
    let p = Plan::new(sample(90.0)); // filhos somam mais que o pai
    assert_eq!(p.self_value(1, Metric::Cost), 0.0);
    assert_eq!(p.max_value(Metric::Time), 10.0);
}

#[test]
fn barra_proporcional_presa_entre_zero_e_um() {
    assert_eq!(bar_fraction(50.0, 100.0), 0.5);
    assert_eq!(bar_fraction(150.0, 100.0), 1.0);
    assert_eq!(bar_fraction(-1.0, 100.0), 0.0);
    assert_eq!(bar_fraction(5.0, 0.0), 0.0);
    assert_eq!(bar_fraction(f64::NAN, 10.0), 0.0);
}

#[test]
fn flame_filhos_dividem_a_faixa_do_pai() {
    let p = Plan::new(sample(50.0));
    let r = flame_layout(&p, Metric::Cost, 0.0);
    assert_eq!(r.len(), 5);
    let get = |id| *r.iter().find(|f| f.id == id).unwrap();
    assert_eq!((get(0).x, get(0).w), (0.0, 1.0));
    assert!((get(1).w - 0.8).abs() < 1e-6);
    assert!((get(2).w - 0.5).abs() < 1e-6 && get(2).x == 0.0);
    assert!((get(3).x - 0.5).abs() < 1e-6 && (get(3).w - 0.2).abs() < 1e-6);
    assert_eq!(get(2).heat, 1.0);
    assert_eq!(get(4).depth, 3);
}

#[test]
fn flame_normaliza_filhos_excedentes_e_corta_estreitos() {
    let p = Plan::new(sample(90.0)); // 90 + 20 > 80
    let r = flame_layout(&p, Metric::Cost, 0.0);
    let kids: f32 = r.iter().filter(|f| f.depth == 2).map(|f| f.w).sum();
    assert!((kids - 0.8).abs() < 1e-5, "{kids}");
    let r = flame_layout(&p, Metric::Cost, 0.2);
    assert!(r.iter().all(|f| f.w >= 0.2));
    assert!(!r.iter().any(|f| f.id == 4), "descendente de estreito some");
}

#[test]
fn delta_tendencia_e_rotulo() {
    let d = |b, a| Delta { before: b, after: a };
    assert_eq!(d(100.0, 65.0).trend(), Trend::Better);
    assert_eq!(d(100.0, 65.0).label(), "−35%");
    assert_eq!(d(100.0, 220.0).trend(), Trend::Worse);
    assert_eq!(d(100.0, 220.0).label(), "+120%");
    assert_eq!(d(100.0, 103.0).trend(), Trend::Same);
    assert_eq!(d(100.0, 100.0).label(), "=");
    assert_eq!(d(0.0, 5.0).trend(), Trend::Worse);
    assert_eq!(d(0.0, 5.0).label(), "novo");
    assert_eq!(d(0.0, 0.0).trend(), Trend::Same);
}

#[test]
fn compara_por_caminho_estrutural_com_irmaos_de_mesmo_rotulo() {
    let before = Plan::new(sample(50.0));
    let after = Plan::new(sample(20.0).child(PlanNode::new("Limit", 1.0, 0.1, 1)));
    let ds = compare(&before, &after, Metric::Cost);
    assert_eq!(ds.len(), after.len());
    assert_eq!(ds[2], Some(Delta { before: 50.0, after: 20.0 }));
    assert_eq!(ds[4], Some(Delta { before: 15.0, after: 15.0 }));
    assert_eq!(ds[5], None, "Limit é novo");
}

#[test]
fn estado_expande_tudo_alterna_e_compara_na_metrica() {
    let mut s = PlanState::new(sample(50.0));
    assert_eq!(s.rows().len(), 5);
    s.toggle(3);
    assert_eq!(s.rows().len(), 4);
    s.toggle(4); // folha: nada
    s.collapse_all();
    assert_eq!(s.rows().len(), 1);
    s.expand_all();
    assert_eq!(s.rows().len(), 5);
    assert_eq!(s.delta(2), None);
    s.set_baseline(Some(sample(100.0)));
    assert_eq!(s.delta(2), Some(Some(Delta { before: 100.0, after: 50.0 })));
    s.set_metric(Metric::Time);
    assert_eq!(s.delta(2), Some(Some(Delta { before: 5.0, after: 5.0 })));
    s.set_plan(None);
    assert!(s.is_empty() && s.rows().is_empty());
}

#[test]
fn heat_color_vai_do_barato_ao_caro_pelo_tema() {
    use crate::theme::Theme;
    let t = Theme::dark();
    let (frio, meio, quente) = (heat_color(&t, 0.0), heat_color(&t, 0.5), heat_color(&t, 1.0));
    let perto = |a: crate::color::Color, b: crate::color::Color| (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs() < 1e-5;
    assert!(perto(frio, t.success) && perto(meio, t.warning) && perto(quente, t.destructive));
    assert!(frio.a < meio.a && meio.a < quente.a, "esquenta e fica mais opaco");
}

#[test]
fn heat_color_prende_e_tolera_valores_invalidos() {
    use crate::theme::Theme;
    let t = Theme::light();
    assert_eq!(heat_color(&t, -3.0), heat_color(&t, 0.0));
    assert_eq!(heat_color(&t, 9.0), heat_color(&t, 1.0));
    assert_eq!(heat_color(&t, f32::NAN), heat_color(&t, 0.0));
    let q = heat_color(&t, 0.75);
    assert!(q.r != t.warning.r || q.g != t.warning.g, "entre o aviso e o destrutivo");
}

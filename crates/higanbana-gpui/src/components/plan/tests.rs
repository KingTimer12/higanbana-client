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

#[test]
fn varias_raizes_dividem_o_flame_e_comparam_pela_posicao() {
    let roots = || [PlanNode::new("A", 30.0, 1.0, 1).child(PlanNode::new("Scan", 30.0, 1.0, 1)), PlanNode::new("B", 10.0, 1.0, 1)];
    let p = Plan::from_roots(roots());
    assert_eq!(p.roots(), &[0, 2]);
    assert_eq!(p.total(Metric::Cost), Some(40.0));
    let r = flame_layout(&p, Metric::Cost, 0.0);
    let get = |id| *r.iter().find(|f| f.id == id).unwrap();
    assert_eq!((get(0).x, get(0).w, get(2).x, get(2).w), (0.0, 0.75, 0.75, 0.25));
    assert_eq!(get(1).w, 0.75);
    let mut s = PlanState::from_roots(roots());
    assert_eq!(s.rows().len(), 3);
    s.set_baseline_roots([PlanNode::new("A", 30.0, 1.0, 1), PlanNode::new("outra", 5.0, 1.0, 1)]);
    assert_eq!(s.delta(2), Some(Some(Delta { before: 5.0, after: 10.0 })));
    assert_eq!(s.delta(1), Some(None), "Scan é novo");
    s.set_baseline_roots([]);
    assert!(!s.has_baseline());
}

#[test]
fn valores_ausentes_nao_somam_nem_comparam() {
    let n = PlanNode::new("Scan", None, 5.0, None);
    assert_eq!((n.cost, n.time_ms, n.rows), (None, Some(5.0), None));
    let mut s = PlanState::new(n);
    assert_eq!(s.metric(), Metric::Time, "sem custo, usa o tempo");
    assert!(!s.plan().has(Metric::Cost));
    assert_eq!(s.plan().total(Metric::Cost), None);
    s.set_baseline(Some(PlanNode::new("Scan", 1.0, None, 1)));
    assert_eq!(s.delta(0), None, "o anterior não tinha tempo");
    assert_eq!(Plan::new(PlanNode::new("x", None, None, None)).hottest(Metric::Cost), None);
}

#[test]
fn flame_sem_valor_usa_os_filhos_ou_divide_por_igual() {
    // O pai não tem custo: pesa o que os filhos pesam.
    let p = Plan::from_roots([PlanNode::new("pai", None, None, None).child(PlanNode::new("f", 30.0, None, None)), PlanNode::new("b", 10.0, None, None)]);
    let r = flame_layout(&p, Metric::Cost, 0.0);
    assert_eq!(r.iter().map(|f| f.w).collect::<Vec<_>>(), [0.75, 0.75, 0.25]);
    // Ninguém tem (SQLite).
    let leaf = || PlanNode::new("f", None, None, None);
    let r = flame_layout(&Plan::new(leaf().child(leaf()).child(leaf())), Metric::Cost, 0.0);
    assert_eq!(r.iter().map(|f| (f.x, f.w)).collect::<Vec<_>>(), [(0.0, 1.0), (0.0, 0.5), (0.5, 0.5)]);
}

#[test]
fn selos_dao_a_gravidade_do_no() {
    let n = PlanNode::new("Scan", 1.0, None, None).badge(PlanBadge::info("índice")).badge("tabela inteira").badge(PlanBadge::error("x").hint("y"));
    assert_eq!(n.badges.iter().map(|b| b.tone).collect::<Vec<_>>(), [BadgeTone::Info, BadgeTone::Warning, BadgeTone::Error]);
    assert_eq!(n.tone(), Some(BadgeTone::Error));
}

/// `(rótulo, mudança, era)` de cada linha, na ordem da tela.
fn changes(s: &PlanState) -> Vec<(String, Change, Option<String>)> {
    s.rows().iter().map(|r| (s.node(r.id).unwrap().label.clone(), s.change(r.id).unwrap(), s.before(r.id).map(|b| b.label.clone()))).collect()
}

#[test]
fn passo_trocado_compara_com_o_que_estava_no_lugar() {
    let join = |l: PlanNode, r: PlanNode| PlanNode::new("Join", 100.0, None, None).child(l).child(r);
    let scan = |l: &str, d: &str, c: f64| PlanNode::new(l, c, None, None).detail(d);
    let mut s = PlanState::new(join(scan("Index Scan", "a", 5.0), scan("Seq Scan", "b", 30.0).child(scan("Filtro", "", 1.0))));
    s.set_baseline(Some(join(scan("Seq Scan", "a", 50.0), scan("Seq Scan", "b", 30.0).child(scan("Filtro", "", 2.0)))));
    assert_eq!(s.change(1), Some(Change::Replaced));
    assert_eq!(s.before(1).map(|b| (b.label.as_str(), b.detail.as_str())), Some(("Seq Scan", "a")), "o de `b` já tem par");
    assert_eq!(s.delta(1), Some(Some(Delta { before: 50.0, after: 5.0 })));
    assert_eq!((s.change(2), s.change(3)), (Some(Change::Same), Some(Change::Same)));
    assert_eq!(s.rows().len(), 4, "ninguém sumiu");
    // Só trocou de alvo: também é outro passo.
    s.set_plan(Some(scan("Seq Scan", "x", 1.0)));
    s.set_baseline(Some(scan("Seq Scan", "y", 1.0)));
    assert_eq!(s.change(0), Some(Change::Replaced));
    s.set_baseline(None);
    assert_eq!((s.change(0), s.before(0)), (None, None));
}

#[test]
fn passos_que_sumiram_ficam_no_lugar_de_onde_sairam() {
    let n = |l: &str| PlanNode::new(l, 1.0, None, None);
    let mut s = PlanState::from_roots([n("Raiz").child(n("B")).child(n("D"))]);
    s.set_baseline_roots([n("Raiz").child(n("A")).child(n("B")).child(n("C").child(n("C1"))).child(n("D")), n("Outra")]);
    let got = changes(&s);
    let labels: Vec<_> = got.iter().map(|c| (c.0.as_str(), c.1)).collect();
    use Change::*;
    assert_eq!(labels, [("Raiz", Same), ("A", Removed), ("B", Same), ("C", Removed), ("C1", Removed), ("D", Same), ("Outra", Removed)]);
    assert_eq!(s.rows().iter().map(|r| r.depth).collect::<Vec<_>>(), [0, 1, 1, 1, 2, 1, 0]);
    let c = s.rows()[3].id;
    assert_eq!(s.delta(c), None);
    // Fecha e abre como qualquer outro; "fechar tudo" e "abrir tudo" também o alcançam.
    s.toggle(c);
    assert_eq!(s.rows().len(), 6);
    s.collapse_all();
    assert_eq!(s.rows().len(), 2);
    s.expand_all();
    assert_eq!(s.rows().len(), 7);
    // Escolhido, não vira um id que `plan()` não conhece.
    s.tree.focus = Some(c);
    assert_eq!((s.selected(), s.selected_node().map(|n| n.label.as_str())), (None, Some("C")));
    s.toggle(0);
    s.set_baseline(Some(n("Raiz")));
    assert!(s.selected_node().is_none(), "o plano anterior mudou");
    assert_eq!(s.rows().len(), 1, "o que o usuário fechou continua fechado");
    s.set_baseline(None);
    s.expand_all();
    assert_eq!(s.rows().len(), 3);
}

#[test]
fn folha_que_ganha_so_filhos_que_sumiram_abre() {
    let n = |l: &str| PlanNode::new(l, 1.0, None, None);
    let mut s = PlanState::from_roots([n("Raiz").child(n("Folha")).child(n("Pai").child(n("Filho")))]);
    let before = || n("Raiz").child(n("Folha").child(n("Sumiu"))).child(n("Pai").child(n("Filho")));
    s.toggle(2);
    s.set_baseline(Some(before()));
    let labels = |s: &PlanState| s.rows().iter().map(|r| s.node(r.id).unwrap().label.clone()).collect::<Vec<_>>();
    assert_eq!(labels(&s), ["Raiz", "Folha", "Sumiu", "Pai"], "a folha abre; o que o usuário fechou, não");
    // Fechada pelo usuário, outra comparação não a reabre; sem comparação ela volta a ser folha.
    s.toggle(1);
    s.set_baseline(Some(before()));
    assert_eq!(labels(&s), ["Raiz", "Folha", "Pai"]);
    s.set_baseline(None);
    s.set_baseline(Some(before()));
    assert_eq!(labels(&s), ["Raiz", "Folha", "Sumiu", "Pai"]);
}

#[test]
fn delta_de_cada_medida_nao_depende_da_metrica_ativa() {
    let mut s = PlanState::new(PlanNode::new("Scan", 50.0, None, 30).child(PlanNode::new("Novo", 1.0, 1.0, 1)));
    assert_eq!((s.delta_in(0, Metric::Cost), s.delta_rows(0)), (None, None), "sem plano anterior");
    s.set_baseline(Some(PlanNode::new("Scan", 100.0, 5.0, 10)));
    for m in [Metric::Cost, Metric::Time] {
        s.set_metric(m);
        assert_eq!(s.delta_in(0, Metric::Cost), Some(Some(Delta { before: 100.0, after: 50.0 })));
        assert_eq!(s.delta_in(0, Metric::Time), None, "o novo não tem tempo");
        assert_eq!(s.delta_rows(0), Some(Some(Delta { before: 10.0, after: 30.0 })));
        assert_eq!((s.delta(0), s.delta_rows(1)), (s.delta_in(0, m), Some(None)));
    }
}

#[test]
fn plano_vazio_mostra_so_se_houver_plano() {
    let mut s = PlanState::default();
    s.set_baseline(Some(sample(1.0)));
    assert!(s.is_empty(), "sem plano atual não há o que comparar");
    s.set_plan(Some(sample(1.0)));
    assert!(changes(&s).iter().all(|c| c.1 == Change::Same));
}

mod tela {
    use super::*;
    use crate::anim::Animator;
    use crate::components::basic::Component;
    use crate::components::form::test_util::{key, paint, with_cx};
    use crate::components::plan::{FlameGraph, TreeTable, PLAN_ROW_H};
    use crate::layout::FakeMeasurer;
    use crate::prelude::*;
    use crate::{size, Modifiers, MouseButton, TextStyle, Tree};

    #[derive(Default)]
    struct V {
        plan: PlanState,
    }

    const W: f32 = 900.0;
    const H: f32 = 160.0;

    fn frame(t: &mut Tree<V>, v: &V, f: impl Fn(&V, &mut RenderCx<'_, V>) -> Element<V>) {
        let mut a = Animator::default();
        let root = with_cx(&mut a, |cx| {
            cx.load_tree_state(t, size(W, H));
            div().size_full().child(f(v, cx))
        });
        t.rebuild(root, &TextStyle::default(), size(W, H), &mut FakeMeasurer);
    }

    fn table(v: &V, cx: &mut RenderCx<'_, V>) -> Element<V> {
        TreeTable::new("p", &v.plan, |v: &mut V| &mut v.plan).toolbar(false).render(cx)
    }

    fn y_of(t: &Tree<V>, s: &str) -> f32 {
        (0..t.len()).find(|&i| t.text_shown(i) == s).map(|i| t.rect(i).origin.y).unwrap_or_else(|| panic!("{s} não está na tela"))
    }

    #[test]
    fn linhas_de_detalhe_empurram_a_linha_seguinte_e_ausente_vira_traco() {
        let v = V { plan: PlanState::new(PlanNode::new("Join", 10.0, 1.0, 5).detail_lines(["a = b", "c > 1"]).badge(PlanBadge::warning("Lento").hint("muitas linhas")).child(PlanNode::new("Scan", None, 1.0, None))) };
        let mut t = Tree::new();
        frame(&mut t, &v, table);
        let r = paint(&t);
        for s in ["a = b", "c > 1", "Lento", "muitas linhas"] {
            assert!(r.texts.iter().any(|x| x == s), "{s}: {:?}", r.texts);
        }
        assert_eq!(r.texts.iter().filter(|s| *s == "—").count(), 2, "custo e linhas do Scan");
        assert!(y_of(&t, "Scan") - y_of(&t, "Join") > PLAN_ROW_H + 2.0 * 17.0, "altura cabe os detalhes");
        assert!(y_of(&t, "c > 1") < y_of(&t, "Scan"));
    }

    #[test]
    fn comparacao_mostra_o_que_sumiu_e_o_que_foi_trocado() {
        let new = PlanNode::new("Join", 10.0, None, None).child(PlanNode::new("Index Scan", 1.0, None, None).detail("pedidos"));
        let old = PlanNode::new("Join", 90.0, None, 3).child(PlanNode::new("Seq Scan", 80.0, None, None).detail("pedidos")).child(PlanNode::new("Hash", 5.0, None, 9));
        let mut v = V { plan: PlanState::new(new).with_baseline(old) };
        let mut t = Tree::new();
        frame(&mut t, &v, table);
        let r = paint(&t);
        for s in ["era Seq Scan pedidos", "−99%", "Hash", "sumiu", "9"] {
            assert!(r.texts.iter().any(|x| x == s), "{s}: {:?}", r.texts);
        }
        let p = crate::point(300.0, y_of(&t, "Hash") + 4.0);
        t.mouse_down(p, MouseButton::Left, Modifiers::default(), &mut v, &mut EventCx::default());
        assert_eq!((v.plan.selected(), v.plan.selected_node().map(|n| n.label.as_str())), (None, Some("Hash")));
        frame(&mut t, &v, table);
    }

    #[test]
    fn all_deltas_mostra_uma_coluna_por_medida() {
        let all = |v: &V, cx: &mut RenderCx<'_, V>| TreeTable::new("p", &v.plan, |v: &mut V| &mut v.plan).toolbar(false).all_deltas(true).render(cx);
        let new = PlanNode::new("Join", 50.0, 3.0, 7).child(PlanNode::new("Extra", 1.0, 1.0, 1));
        let old = PlanNode::new("Join", 100.0, 1.0, 0);
        let v = V { plan: PlanState::new(new).with_baseline(old) };
        let mut t = Tree::new();
        frame(&mut t, &v, all);
        let r = paint(&t);
        for s in ["Δ Custo", "Δ Tempo", "Δ Linhas", "−50%", "+200%", "+7"] {
            assert!(r.texts.iter().any(|x| x == s), "{s}: {:?}", r.texts);
        }
        assert_eq!(r.texts.iter().filter(|s| *s == "novo").count(), 1, "uma vez por passo");
        frame(&mut t, &v, table);
        let r = paint(&t);
        assert!(r.texts.iter().any(|s| s == "Δ") && !r.texts.iter().any(|s| s == "+200%"), "{:?}", r.texts);
        // Sem medida nenhuma, sobra a coluna que diz o que é novo.
        let bare = |l: &str| PlanNode::new(l, None, None, None);
        let v = V { plan: PlanState::new(bare("SCAN").child(bare("Extra"))).with_baseline(bare("SCAN")) };
        frame(&mut t, &v, all);
        let r = paint(&t);
        assert!(["Δ", "novo"].iter().all(|s| r.texts.iter().any(|x| x == s)), "{:?}", r.texts);
    }

    #[test]
    fn coluna_que_ninguem_preenche_some() {
        let v = V { plan: PlanState::new(PlanNode::new("SCAN t", None, None, None)) };
        let mut t = Tree::new();
        frame(&mut t, &v, table);
        let r = paint(&t);
        assert!(!r.texts.iter().any(|s| ["Custo", "Tempo", "Linhas", "—"].contains(&s.as_str())), "{:?}", r.texts);
    }

    #[test]
    fn setas_andam_fecham_e_rolam() {
        let mut root = PlanNode::new("Append", 100.0, 1.0, 1);
        for i in 0..30 {
            root = root.child(PlanNode::new(format!("Scan {i}"), 1.0, 1.0, 1));
        }
        let mut v = V { plan: PlanState::new(root) };
        let mut t = Tree::new();
        frame(&mut t, &v, table);
        t.focus("p");
        let mut cx = EventCx::default();
        t.key_down(&key(Key::Down), &mut v, &mut cx);
        assert_eq!(v.plan.selected(), Some(0));
        t.key_down(&key(Key::Down), &mut v, &mut cx);
        assert_eq!(v.plan.selected(), Some(1));
        assert!(cx.scroll_requests.is_empty(), "já à vista");
        t.key_down(&key(Key::End), &mut v, &mut cx);
        assert_eq!(v.plan.selected(), Some(30));
        assert_eq!(cx.scroll_requests.len(), 1, "rola até a última");
        t.key_down(&key(Key::Left), &mut v, &mut cx);
        assert_eq!(v.plan.selected(), Some(0), "← numa folha vai ao pai");
        t.key_down(&key(Key::Left), &mut v, &mut cx);
        assert_eq!(v.plan.rows().len(), 1);
        t.key_down(&key(Key::Enter), &mut v, &mut cx);
        assert_eq!(v.plan.rows().len(), 31, "Enter abre");
        v.plan.set_plan(Some(PlanNode::new("x", 1.0, 1.0, 1)));
        assert_eq!(v.plan.selected(), None, "plano novo esquece a escolha");
    }

    #[test]
    fn clique_escolhe_a_linha_e_foca() {
        let mut v = V { plan: PlanState::new(sample(50.0)) };
        let mut t = Tree::new();
        frame(&mut t, &v, table);
        let p = crate::point(300.0, y_of(&t, "Hash Join") + 4.0);
        t.mouse_down(p, MouseButton::Left, Modifiers::default(), &mut v, &mut EventCx::default());
        assert_eq!(v.plan.selected(), Some(1));
    }

    #[test]
    fn tooltip_do_flame_segue_o_mouse_sem_estado_no_app() {
        let mut v = V { plan: PlanState::new(PlanNode::new("Join", 10.0, None, 5).child(PlanNode::new("Scan", 10.0, None, 7).detail_lines(["x = 1"]).badge("Lento"))) };
        let flame = |on: bool| move |v: &V, cx: &mut RenderCx<'_, V>| FlameGraph::new("f", &v.plan).tooltip(on).render(cx);
        let mut t = Tree::new();
        frame(&mut t, &v, flame(true));
        assert_eq!(t.overlay_count(), 0);
        // Segundo nível: o Scan.
        let mut cx = EventCx::default();
        t.pointer_move(crate::point(50.0, 30.0), Modifiers::default(), &mut v, &mut cx);
        assert!(cx.is_notified());
        frame(&mut t, &v, flame(true));
        assert_eq!(t.overlay_count(), 1);
        let r = paint(&t);
        for s in ["x = 1", "Lento", "Custo 10.00 · Linhas 7"] {
            assert!(r.texts.iter().any(|x| x == s), "{s}: {:?}", r.texts);
        }
        frame(&mut t, &v, flame(false));
        assert_eq!(t.overlay_count(), 0);
    }
}

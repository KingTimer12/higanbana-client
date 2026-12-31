//! Testes do Splitter: lógica pura (layout, arraste, recolher) e um render com eventos.
use super::splitter_state::{drag, layout, split_fractions, PanelSize, PanelSpec, SplitterState};
use PanelSize::{Fraction, Px};

fn spec(size: PanelSize) -> PanelSpec {
    PanelSpec { size, ..PanelSpec::default() }
}

fn approx(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len(), "{a:?} x {b:?}");
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() < 0.01, "{a:?} x {b:?}");
    }
}

fn lay(total: f32, panels: &[PanelSpec]) -> Vec<f32> {
    SplitterState::default().layout(total, panels)
}

#[test]
fn fracoes_dividem_o_total() {
    approx(&lay(1000.0, &[spec(Fraction(0.25)), spec(Fraction(0.75))]), &[250.0, 750.0]);
}

#[test]
fn sem_flex_todos_dividem_a_sobra_proporcionalmente() {
    approx(&lay(600.0, &[spec(Px(100.0)), spec(Px(200.0))]), &[200.0, 400.0]);
}

#[test]
fn flex_absorve_a_sobra_e_fixo_mantem_px() {
    let p = [spec(Px(240.0)), PanelSpec { flex: true, ..spec(Px(1.0)) }];
    approx(&lay(1000.0, &p), &[240.0, 760.0]);
    approx(&lay(500.0, &p), &[240.0, 260.0]);
}

#[test]
fn soma_sempre_igual_ao_total() {
    let p = [spec(Px(200.0)), PanelSpec { flex: true, ..spec(Px(1.0)) }, spec(Fraction(0.2))];
    for total in [300.0, 800.0, 1920.0] {
        let s = lay(total, &p);
        assert!((s.iter().sum::<f32>() - total).abs() < 0.01, "{s:?}");
    }
}

#[test]
fn min_e_max_prendem_o_tamanho_inicial() {
    let p = [PanelSpec { min: 300.0, ..spec(Px(100.0)) }, PanelSpec { flex: true, ..spec(Px(1.0)) }];
    approx(&lay(1000.0, &p), &[300.0, 700.0]);
    let p = [PanelSpec { max: 200.0, ..spec(Fraction(0.5)) }, PanelSpec { flex: true, ..spec(Px(1.0)) }];
    approx(&lay(1000.0, &p), &[200.0, 800.0]);
}

#[test]
fn flex_no_maximo_repassa_a_sobra_para_outro_flex() {
    let p = [PanelSpec { flex: true, max: 300.0, ..spec(Px(1.0)) }, PanelSpec { flex: true, ..spec(Px(1.0)) }];
    approx(&lay(1000.0, &p), &[300.0, 700.0]);
}

#[test]
fn flex_no_minimo_e_fixo_encolhe_quando_falta_espaco() {
    let p = [spec(Px(400.0)), PanelSpec { flex: true, min: 200.0, ..spec(Px(1.0)) }];
    approx(&lay(500.0, &p), &[300.0, 200.0]);
    let p = [PanelSpec { min: 350.0, ..spec(Px(400.0)) }, PanelSpec { flex: true, min: 200.0, ..spec(Px(1.0)) }];
    approx(&lay(500.0, &p), &[350.0, 200.0]); // não cabe: mínimos vencem
}

#[test]
fn total_zero_ou_negativo_nao_quebra() {
    let p = [spec(Fraction(0.5)), spec(Fraction(0.5))];
    approx(&lay(0.0, &p), &[0.0, 0.0]);
    approx(&lay(-10.0, &p), &[0.0, 0.0]);
    assert!(lay(100.0, &[]).is_empty());
}

#[test]
fn abertura_parcial_escala_o_painel() {
    let p = [PanelSpec { min: 100.0, ..spec(Px(200.0)) }, PanelSpec { flex: true, ..spec(Px(1.0)) }];
    approx(&layout(1000.0, &p, &[], &[0.5, 1.0]), &[100.0, 900.0]);
    approx(&layout(1000.0, &p, &[], &[0.0, 1.0]), &[0.0, 1000.0]);
}

#[test]
fn arraste_move_a_alca_e_conserva_a_soma() {
    let p = [spec(Px(0.0)), spec(Px(0.0)), spec(Px(0.0))];
    approx(&drag(&[100.0, 200.0, 300.0], &p, &[], 0, 50.0), &[150.0, 150.0, 300.0]);
    approx(&drag(&[100.0, 200.0, 300.0], &p, &[], 1, -50.0), &[100.0, 150.0, 350.0]);
}

#[test]
fn arraste_preso_pelos_vizinhos() {
    let p = [PanelSpec { max: 180.0, ..spec(Px(0.0)) }, PanelSpec { min: 50.0, ..spec(Px(0.0)) }];
    approx(&drag(&[100.0, 200.0], &p, &[], 0, 500.0), &[180.0, 120.0]); // max do esquerdo
    let p = [spec(Px(0.0)), PanelSpec { min: 150.0, ..spec(Px(0.0)) }];
    approx(&drag(&[100.0, 200.0], &p, &[], 0, 500.0), &[150.0, 150.0]); // min do direito
    let p = [PanelSpec { min: 80.0, ..spec(Px(0.0)) }, spec(Px(0.0))];
    approx(&drag(&[100.0, 200.0], &p, &[], 0, -500.0), &[80.0, 220.0]);
}

#[test]
fn arraste_ignora_alca_invalida_e_painel_recolhido() {
    let p = [spec(Px(0.0)), spec(Px(0.0))];
    approx(&drag(&[100.0, 200.0], &p, &[], 1, 50.0), &[100.0, 200.0]);
    approx(&drag(&[0.0, 300.0], &p, &[true, false], 0, 50.0), &[0.0, 300.0]);
}

#[test]
fn estado_arrasta_desde_o_inicio_sem_acumular() {
    let p = [spec(Px(200.0)), PanelSpec { flex: true, ..spec(Px(1.0)) }];
    let mut s = SplitterState::default();
    s.begin_drag(0, 200.0, 1000.0, &p);
    assert_eq!(s.dragging(), Some(0));
    assert!(s.drag_to(260.0, 1000.0, &p));
    assert!(s.drag_to(230.0, 1000.0, &p));
    approx(&s.layout(1000.0, &p), &[230.0, 770.0]);
    assert!(!s.drag_to(230.0, 1000.0, &p), "mesma posição não muda nada");
    s.end_drag();
    assert_eq!(s.dragging(), None);
    // O fixo continua px quando a janela muda; o flex absorve.
    approx(&s.layout(600.0, &p), &[230.0, 370.0]);
}

#[test]
fn fim_do_arraste_so_devolve_tamanhos_se_mudou() {
    let p = [spec(Px(200.0)), PanelSpec { flex: true, ..spec(Px(1.0)) }];
    let mut s = SplitterState::default();
    assert_eq!(s.finish_drag(1000.0, &p), None, "sem arraste");
    s.begin_drag(0, 200.0, 1000.0, &p);
    assert_eq!(s.finish_drag(1000.0, &p), None, "clique sem mover");
    s.begin_drag(0, 200.0, 1000.0, &p);
    s.drag_to(300.0, 1000.0, &p);
    s.drag_to(200.0, 1000.0, &p);
    assert_eq!(s.finish_drag(1000.0, &p), None, "voltou ao começo");
    s.begin_drag(0, 200.0, 1000.0, &p);
    s.drag_to(250.0, 1000.0, &p);
    approx(&s.finish_drag(1000.0, &p).expect("mudou"), &[250.0, 750.0]);
    assert_eq!(s.dragging(), None);
}

#[test]
fn fracoes_e_tamanhos_restaurados() {
    approx(&split_fractions(&[250.0, 750.0]), &[0.25, 0.75]);
    approx(&split_fractions(&[0.0, 0.0]), &[0.0, 0.0]);
    let p = [PanelSpec { min: 160.0, ..spec(Px(240.0)) }, PanelSpec { flex: true, ..spec(Px(1.0)) }];
    // O salvo vence a spec, o resto vem dela e o mínimo continua valendo.
    approx(&SplitterState::with_sizes(vec![Px(300.0)]).fractions(1000.0, &p), &[0.3, 0.7]);
    approx(&SplitterState::with_sizes(vec![Px(10.0)]).layout(1000.0, &p), &[160.0, 840.0]);
}

#[test]
fn arraste_mantem_fracao_como_fracao() {
    let p = [spec(Fraction(0.5)), spec(Fraction(0.5))];
    let mut s = SplitterState::default();
    s.begin_drag(0, 500.0, 1000.0, &p);
    s.drag_to(600.0, 1000.0, &p);
    assert_eq!(s.sizes[0], Fraction(0.6));
    approx(&s.layout(2000.0, &p), &[1200.0, 800.0]);
}

#[test]
fn arraste_entre_dois_flex_vira_peso() {
    let f = PanelSpec { flex: true, ..spec(Px(1.0)) };
    let p = [spec(Px(100.0)), f, f];
    let mut s = SplitterState::default();
    s.begin_drag(1, 0.0, 900.0, &p);
    s.drag_to(200.0, 900.0, &p);
    approx(&s.layout(900.0, &p), &[100.0, 600.0, 200.0]);
    approx(&s.layout(1700.0, &p), &[100.0, 1200.0, 400.0]);
}

#[test]
fn recolher_e_restaurar_volta_ao_tamanho_anterior() {
    let p = [PanelSpec { collapsible: true, min: 120.0, ..spec(Px(240.0)) }, PanelSpec { flex: true, ..spec(Px(1.0)) }];
    let mut s = SplitterState::default();
    assert!(s.toggle(0, &p));
    assert!(s.is_collapsed(0));
    approx(&s.layout(1000.0, &p), &[0.0, 1000.0]);
    assert!(s.toggle(0, &p));
    approx(&s.layout(1000.0, &p), &[240.0, 760.0]);
}

#[test]
fn toggle_ignora_painel_nao_recolhivel_ou_inexistente() {
    let p = [spec(Px(240.0)), spec(Px(1.0))];
    let mut s = SplitterState::default();
    assert!(!s.toggle(0, &p));
    assert!(!s.toggle(9, &p));
    assert!(!s.is_collapsed(0));
}

#[test]
fn arraste_nao_mexe_no_tamanho_guardado_do_recolhido() {
    let c = PanelSpec { collapsible: true, ..spec(Px(200.0)) };
    let p = [c, spec(Px(300.0)), PanelSpec { flex: true, ..spec(Px(1.0)) }];
    let mut s = SplitterState::default();
    s.toggle(0, &p);
    s.begin_drag(1, 0.0, 1000.0, &p);
    s.drag_to(100.0, 1000.0, &p);
    approx(&s.layout(1000.0, &p), &[0.0, 400.0, 600.0]);
    s.toggle(0, &p);
    assert_eq!(s.sizes[0], Px(200.0));
}

mod render {
    use crate::anim::Animator;
    use crate::components::basic::Component;
    use crate::components::layout::{Panel, PanelSize, Splitter, SplitterState};
    use crate::cx::{EventCx, FocusInfo, RenderCx};
    use crate::gfx::{BackendKind, Stats};
    use crate::layout::FakeMeasurer;
    use crate::prelude::*;
    use crate::{point, size, Modifiers, MouseButton, TextStyle, Tree};
    use std::time::Instant;

    #[derive(Default)]
    struct V {
        s: SplitterState,
        resized: Vec<Vec<f32>>,
        ended: Vec<Vec<f32>>,
    }

    fn frame(tree: &mut Tree<V>, v: &V, anim: &mut Animator, now: Instant) {
        let theme = Theme::dark();
        anim.begin();
        let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Stats::default(), anim).with_focus(FocusInfo::default());
        cx.now = now;
        cx.viewport = size(800.0, 600.0);
        let el = Splitter::horizontal("sp", &v.s, |v: &mut V| &mut v.s)
            .panel(Panel::new(div().id("a").size_full()).size(PanelSize::Px(200.0)).min(100.0).collapsible())
            .panel(Panel::new(div().id("b").size_full()).flex())
            .on_resize(|v: &mut V, s, _| v.resized.push(s.to_vec()))
            .on_resize_end(|v: &mut V, s, _| v.ended.push(s.to_vec()))
            .render(&mut cx);
        anim.end();
        tree.rebuild(div().size_full().child(el), &TextStyle::default(), size(800.0, 600.0), &mut FakeMeasurer);
    }

    #[test]
    fn arrastar_a_alca_redimensiona_e_avisa() {
        let (mut t, mut v, mut anim, now) = (Tree::<V>::default(), V::default(), Animator::default(), Instant::now());
        frame(&mut t, &v, &mut anim, now);
        let a = t.rect(t.find("a").unwrap());
        assert!((a.size.width - 200.0).abs() < 0.5, "{a:?}");
        let mut cx = EventCx::default();
        t.mouse_down(point(200.0, 300.0), MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
        assert_eq!(v.s.dragging(), Some(0));
        t.pointer_move(point(280.0, 300.0), Modifiers::default(), &mut v, &mut cx);
        t.pointer_move(point(320.0, 300.0), Modifiers::default(), &mut v, &mut cx);
        assert!(v.ended.is_empty(), "só ao soltar");
        t.mouse_up(point(320.0, 300.0), MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
        assert_eq!(v.s.dragging(), None);
        assert_eq!(v.resized.len(), 2);
        assert_eq!(v.resized.last().map(|s| s[0].round()), Some(320.0));
        assert_eq!(v.ended, [v.resized[1].clone()]);
        frame(&mut t, &v, &mut anim, now);
        let a = t.rect(t.find("a").unwrap());
        assert!((a.size.width - 320.0).abs() < 0.5, "{a:?}");
    }

    #[test]
    fn cor_da_linha_em_repouso_e_acesa() {
        use crate::components::form::test_util::paint;
        let (theme, now) = (Theme::dark(), Instant::now());
        let (rest, lit) = (rgb(0x112233), rgb(0x445566));
        let mut s = SplitterState::default();
        for (dragging, custom, want) in [(false, false, theme.border), (true, false, theme.ring), (false, true, rest), (true, true, lit)] {
            if dragging {
                s.begin_drag(0, 200.0, 800.0, &[Default::default(), Default::default()]);
            } else {
                s.end_drag();
            }
            let mut anim = Animator::default();
            anim.begin();
            let mut cx = RenderCx::new(&theme, BackendKind::Auto, &[], Stats::default(), &mut anim);
            cx.now = now;
            let mut sp = Splitter::horizontal("sp", &s, |v: &mut V| &mut v.s).panel(Panel::new(div())).panel(Panel::new(div()).flex());
            if custom {
                sp = sp.line_color(rest).active_line_color(lit);
            }
            let el = sp.render(&mut cx);
            let mut t = Tree::<V>::default();
            t.rebuild(div().size_full().child(el), &TextStyle::default(), size(800.0, 600.0), &mut FakeMeasurer);
            let quads = paint(&t).quads;
            assert!(quads.iter().any(|q| q.0.size.width == 1.0 && q.1 == want), "{dragging} {custom}: {quads:?}");
        }
    }

    #[test]
    fn duplo_clique_recolhe_com_mola_e_restaura() {
        let (mut t, mut v, mut anim, now) = (Tree::<V>::default(), V::default(), Animator::default(), Instant::now());
        frame(&mut t, &v, &mut anim, now);
        let mut cx = EventCx::default();
        for _ in 0..2 {
            t.mouse_down(point(200.0, 300.0), MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
            t.mouse_up(point(200.0, 300.0), MouseButton::Left, Modifiers::default(), &mut v, &mut cx);
        }
        assert!(v.s.is_collapsed(0));
        assert_eq!(v.resized.last().map(|s| s[0]), Some(0.0));
        assert_eq!(v.ended, v.resized, "cliques sem mover não avisam; o duplo clique avisa uma vez");
        frame(&mut t, &v, &mut anim, now + std::time::Duration::from_millis(16));
        frame(&mut t, &v, &mut anim, now + std::time::Duration::from_millis(80));
        let w = t.rect(t.find("a").unwrap()).size.width;
        assert!(w > 0.0 && w < 200.0, "no meio da mola: {w}");
        frame(&mut t, &v, &mut anim, now + std::time::Duration::from_secs(3));
        assert_eq!(t.rect(t.find("b").unwrap()).size.width.round(), 800.0);
    }
}

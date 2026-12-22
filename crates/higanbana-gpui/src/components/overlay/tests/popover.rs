//! Popover: abrir/fechar pelo gatilho, Esc, clique fora, alinhamento e seguir a âncora.
use super::{center, click, key, Harness};
use crate::components::{Component, Popover, PopoverAnchor, PopoverState};
use crate::prelude::*;
use crate::{point, Tree};

#[derive(Default)]
struct V {
    p: PopoverState,
    left: f32,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V, anchor: PopoverAnchor) {
    let left = v.left;
    h.frame(t, |cx| {
        let pop = Popover::new("menu", &v.p, |v: &mut V| &mut v.p, div().w(40.0).h(20.0).child(text("Abrir")))
            .anchor(anchor)
            .w(200.0)
            .content(|_| div().id("conteudo").h(50.0).child(text("Itens")))
            .render(cx);
        div().size_full().pl(left).pt(300.0).child(pop)
    });
}

fn open(anchor: PopoverAnchor) -> (Harness, Tree<V>, V) {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { left: 400.0, ..V::default() });
    frame(&mut h, &mut t, &v, anchor);
    let p = center(&t, "menu");
    click(&mut t, &mut v, p);
    assert!(v.p.open, "clique no gatilho abre");
    frame(&mut h, &mut t, &v, anchor);
    h.advance(300);
    frame(&mut h, &mut t, &v, anchor);
    (h, t, v)
}

#[test]
fn click_trigger_toggles() {
    let (mut h, mut t, mut v) = open(PopoverAnchor::BottomLeft);
    assert_eq!(t.overlay_count(), 1);
    let p = center(&t, "menu");
    click(&mut t, &mut v, p);
    assert!(!v.p.open, "segundo clique fecha");
    frame(&mut h, &mut t, &v, PopoverAnchor::BottomLeft);
    assert_eq!(t.overlay_count(), 1, "saída animando");
    h.advance(500);
    frame(&mut h, &mut t, &v, PopoverAnchor::BottomLeft);
    assert_eq!(t.overlay_count(), 0, "some depois da animação de saída");
}

#[test]
fn escape_closes() {
    let (_, mut t, mut v) = open(PopoverAnchor::BottomLeft);
    let mut cx = EventCx::default();
    t.key_down(&key(Key::Escape), &mut v, &mut cx);
    assert!(!v.p.open);
}

#[test]
fn click_outside_closes() {
    let (_, mut t, mut v) = open(PopoverAnchor::BottomLeft);
    let p = center(&t, "conteudo");
    click(&mut t, &mut v, p);
    assert!(v.p.open, "clique dentro não fecha");
    click(&mut t, &mut v, point(5.0, 5.0));
    assert!(!v.p.open);
}

#[test]
fn bottom_right_opens_above_and_aligns_right_edges() {
    let (_, t, _) = open(PopoverAnchor::BottomRight);
    let trig = t.rect(t.find("menu").unwrap());
    let panel = t.rect(t.find("conteudo").unwrap());
    assert!(panel.bottom() < trig.origin.y, "BottomRight abre acima do gatilho");
    let parent_panel = t.rect(t.find(Popover::<V>::panel_id("menu")).unwrap());
    assert!((parent_panel.right() - trig.right()).abs() < 0.5, "bordas direitas alinhadas");
}

#[test]
fn popover_follows_anchor() {
    let (mut h, mut t, mut v) = open(PopoverAnchor::TopLeft);
    let before = t.rect(t.find("conteudo").unwrap()).origin.x;
    v.left = 100.0;
    frame(&mut h, &mut t, &v, PopoverAnchor::TopLeft);
    let after = t.rect(t.find("conteudo").unwrap()).origin.x;
    assert!((before - after - 300.0).abs() < 0.5, "moveu junto com o gatilho: {before} -> {after}");
}

#[test]
fn popover_hidden_when_anchor_scrolled_out() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    let build = |h: &mut Harness, t: &mut Tree<V>, v: &V| {
        h.frame(t, |cx| {
            let pop = Popover::new("menu", &v.p, |v: &mut V| &mut v.p, div().w(40.0).h(20.0).child(text("Abrir")))
                .content(|_| div().id("conteudo").h(50.0).child(text("Itens")))
                .render(cx);
            let filler = div().h(400.0).flex_shrink_0();
            div().size_full().child(scroll("lista").w(300.0).h(200.0).child(div().flex_shrink_0().child(pop)).child(filler))
        })
    };
    build(&mut h, &mut t, &v);
    let p = center(&t, "menu");
    click(&mut t, &mut v, p);
    build(&mut h, &mut t, &v);
    h.advance(300);
    build(&mut h, &mut t, &v);
    let panel = center(&t, "conteudo");
    assert!(t.hit_test(panel).is_some(), "visível com o gatilho à vista");
    t.mouse_move(point(10.0, 100.0));
    assert!(t.scroll(-10.0));
    let panel = center(&t, "conteudo");
    let hit = t.hit_test(panel).map(|i| t.rect(i));
    let inside_panel = hit.is_some_and(|r| r == t.rect(t.find("conteudo").unwrap()));
    assert!(!inside_panel, "gatilho rolado para fora: painel não recebe clique");
}

mod hover {
    use super::*;
    use crate::testing::Headless;
    use crate::Modifiers;
    use std::time::Duration;

    fn setup() -> (Headless<V>, V) {
        let mut v = V::default();
        let mut h = Headless::with_render(800.0, 600.0, |v: &mut V, cx| {
            let pop = Popover::new("menu", &v.p, |v: &mut V| &mut v.p, div().w(40.0).h(20.0))
                .open_on_hover(true)
                .content(|_| div().id("conteudo").w(100.0).h(50.0))
                .render(cx);
            div().size_full().p(100.0).items_start().child(pop)
        });
        h.settle(&mut v);
        (h, v)
    }

    fn go(h: &mut Headless<V>, v: &mut V, p: crate::Point, ms: u64) {
        h.dispatch(v, |t, v, cx| t.pointer_move(p, Modifiers::default(), v, cx));
        h.advance(v, Duration::from_millis(ms));
    }

    const FORA: crate::Point = crate::Point { x: 700.0, y: 500.0 };

    #[test]
    fn abre_parado_e_fecha_ao_sair_dos_dois() {
        let (mut h, mut v) = setup();
        let trigger = center(&h.tree, "menu");
        go(&mut h, &mut v, trigger, 200);
        go(&mut h, &mut v, FORA, 1000);
        assert!(!v.p.open, "só passou por cima");
        go(&mut h, &mut v, trigger, 400);
        assert!(v.p.open);
        // Atravessa o vão até o painel sem fechar.
        go(&mut h, &mut v, FORA, 100);
        let panel = center(&h.tree, "conteudo");
        go(&mut h, &mut v, panel, 1000);
        assert!(v.p.open, "mouse no painel");
        go(&mut h, &mut v, FORA, 1000);
        assert!(!v.p.open);
        assert_eq!((h.tree.overlay_count(), h.pending_timers()), (0, 0));
    }

    #[test]
    fn clique_fixa_e_outro_fecha() {
        let (mut h, mut v) = setup();
        let trigger = center(&h.tree, "menu");
        go(&mut h, &mut v, trigger, 400);
        h.click(&mut v, "menu");
        assert!(v.p.open, "aberto pelo mouse: o clique fixa");
        go(&mut h, &mut v, FORA, 1000);
        assert!(v.p.open, "fixado");
        h.click(&mut v, "menu");
        h.advance(&mut v, Duration::from_secs(1));
        assert!(!v.p.open, "fechado, não reabre com o mouse parado");
        // Clique antes do prazo abre na hora; Esc fecha.
        go(&mut h, &mut v, FORA, 10);
        h.click(&mut v, "menu");
        assert!(v.p.open && h.pending_timers() == 0);
        h.press(&mut v, "escape");
        assert!(!v.p.open);
    }
}

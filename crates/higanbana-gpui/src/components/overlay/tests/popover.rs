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
    use super::{Component, Popover, PopoverState};
    use crate::prelude::*;
    use crate::testing::Headless;
    use crate::{point, Modifiers, Point};
    use std::time::Duration;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn app() -> (Headless<PopoverState>, PopoverState) {
        let app = Headless::with_render(400.0, 300.0, |v: &mut PopoverState, cx| {
            let p = Popover::new("menu", v, |v: &mut PopoverState| v, div().w(40.0).h(20.0))
                .hover(MS(300))
                .content(|_| div().id("conteudo").w(100.0).h(50.0))
                .render(cx);
            div().size_full().items_start().child(p)
        });
        (app.reduce_motion(), PopoverState::default())
    }

    fn move_to(app: &mut Headless<PopoverState>, v: &mut PopoverState, p: Point) {
        app.dispatch(v, |t, v, cx| t.pointer_move(p, Modifiers::default(), v, cx));
    }

    fn center(app: &Headless<PopoverState>, id: &'static str) -> Point {
        let r = app.tree.rect(app.tree.find(id).expect("na tela"));
        point(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0)
    }

    #[test]
    fn abre_com_o_mouse_parado_e_aceita_o_mouse_no_painel() {
        let (mut app, mut v) = app();
        app.settle(&mut v);
        let trigger = center(&app, "menu");
        move_to(&mut app, &mut v, trigger);
        app.advance(&mut v, MS(200));
        assert!(!v.open, "ainda não deu o tempo");
        app.advance(&mut v, MS(150));
        assert!(v.open);
        // Atravessa o vão e chega ao painel antes de fechar.
        move_to(&mut app, &mut v, point(300.0, 250.0));
        app.advance(&mut v, MS(100));
        let panel = center(&app, "conteudo");
        move_to(&mut app, &mut v, panel);
        app.advance(&mut v, MS(1000));
        assert!(v.open, "mouse no painel mantém aberto");
        move_to(&mut app, &mut v, point(300.0, 250.0));
        app.advance(&mut v, MS(250));
        assert!(!v.open);
        assert_eq!(app.pending_timers(), 0);
    }

    #[test]
    fn passar_rapido_nao_abre_e_o_clique_abre_na_hora() {
        let (mut app, mut v) = app();
        app.settle(&mut v);
        let trigger = center(&app, "menu");
        move_to(&mut app, &mut v, trigger);
        move_to(&mut app, &mut v, point(300.0, 250.0));
        app.advance(&mut v, MS(1000));
        assert!(!v.open);
        app.click(&mut v, "menu");
        assert!(v.open);
        app.click(&mut v, "menu");
        app.advance(&mut v, MS(1000));
        assert!(v.open, "o mouse continua em cima: clicar não fecha");
    }
}

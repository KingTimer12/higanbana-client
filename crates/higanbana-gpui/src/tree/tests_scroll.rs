//! Rolagem horizontal (`scroll_x`) e programática (`scroll_to`, `scroll_into_view`).
use crate::input::SCROLL_STEP;
use crate::layout::tests::build;
use crate::prelude::*;
use crate::{point, scroll_x, ElementId};

struct V;

fn row() -> Element<V> {
    let items = (0..10).map(|i| div().id(("card", i)).w(50.0).h(40.0).flex_shrink_0());
    div().child(scroll_x("linha").w(100.0).h(40.0).children(items))
}

fn list() -> Element<V> {
    let items = (0..10).map(|i| div().id(("item", i)).h(30.0).flex_shrink_0());
    div().child(scroll("lista").w(100.0).h(100.0).children(items))
}

#[test]
fn horizontal_scroll_moves_children() {
    let mut t = build::<V>(row(), 300.0, 300.0);
    t.mouse_move(point(10.0, 10.0));
    assert!(t.scroll_by(-1.0, 0.0, false), "roda horizontal (dx) rola em x");
    assert_eq!(t.scroll_offset("linha"), SCROLL_STEP);
    let first = t.find(("card", 0)).unwrap();
    assert_eq!(t.rect(first).origin.x, -SCROLL_STEP);
    assert_eq!(t.rect(first).origin.y, 0.0);
}

#[test]
fn shift_wheel_scrolls_x() {
    let mut t = build::<V>(row(), 300.0, 300.0);
    t.mouse_move(point(10.0, 10.0));
    assert!(!t.scroll_by(0.0, -1.0, false), "roda vertical sem shift não rola linha horizontal");
    assert!(t.scroll_by(0.0, -1.0, true));
    assert_eq!(t.scroll_offset("linha"), SCROLL_STEP);
}

#[test]
fn scroll_to_clamps() {
    let mut t = build::<V>(row(), 300.0, 300.0);
    t.scroll_to("linha", 9999.0);
    assert_eq!(t.scroll_offset("linha"), 400.0, "10*50 - 100");
    t.scroll_to("linha", -5.0);
    assert_eq!(t.scroll_offset("linha"), 0.0);
    assert_eq!(t.scroll_max("linha"), 400.0);
}

#[test]
fn scroll_into_view_reveals_child() {
    let mut t = build::<V>(list(), 300.0, 300.0);
    t.scroll_into_view("lista", ("item", 5));
    // item 5 ocupa 150..180 no conteúdo; a janela de 100 mostra 80..180.
    assert_eq!(t.scroll_offset("lista"), 80.0);
    let i = t.find(("item", 5)).unwrap();
    assert_eq!(t.rect(i).bottom(), 100.0);
    t.scroll_into_view("lista", ("item", 0));
    assert_eq!(t.scroll_offset("lista"), 0.0);
}

#[test]
fn event_cx_queues_scroll_requests_and_tree_applies() {
    let mut t = build::<V>(row(), 300.0, 300.0);
    let mut cx = EventCx::default();
    cx.scroll_to("linha", 120.0);
    cx.scroll_into_view("linha", ("card", 0));
    for r in cx.scroll_requests.drain(..) {
        t.apply_scroll(r);
    }
    assert_eq!(t.scroll_offset("linha"), 0.0, "scroll_into_view do primeiro volta ao início");
    let states = t.scroll_states();
    assert_eq!(states, vec![(ElementId::from("linha"), 0.0, 400.0)]);
}

#[test]
fn render_cx_pede_rolagem_aplicada_depois_do_layout() {
    let theme = Theme::dark();
    let mut anim = crate::anim::Animator::default();
    let mut cx: RenderCx<'_, V> = RenderCx::new(&theme, BackendKind::D3D11, &[], crate::Stats::default(), &mut anim);
    cx.scroll_to("linha", 120.0);
    let mut t = build::<V>(row(), 300.0, 300.0);
    for r in cx.scroll_requests.drain(..) {
        t.apply_scroll(r);
    }
    assert_eq!(t.scroll_offset("linha"), 120.0);
}

#[test]
fn render_cx_reads_scroll_snapshot() {
    let theme = Theme::dark();
    let mut anim = crate::anim::Animator::default();
    let mut cx: RenderCx<'_, V> = RenderCx::new(&theme, BackendKind::D3D11, &[], crate::Stats::default(), &mut anim);
    cx.scroll = vec![(ElementId::from("linha"), 30.0, 400.0)];
    assert_eq!(cx.scroll_offset("linha"), 30.0);
    assert_eq!(cx.scroll_max("linha"), 400.0);
    assert_eq!(cx.scroll_max("outra"), 0.0);
}

/// Grade 10×10 de células 50×40 numa janela 100×100 com rolagem nos dois eixos.
fn grid() -> Element<V> {
    let rows = (0..10).map(|r| div().flex_row().flex_shrink_0().children((0..10).map(move |c| div().id(("cel", r * 10 + c)).w(50.0).h(40.0).flex_shrink_0())));
    div().child(crate::scroll_xy("grade").w(100.0).h(100.0).children(rows))
}

#[test]
fn xy_offsets_and_clamp() {
    let mut t = build::<V>(grid(), 300.0, 300.0);
    assert_eq!(t.scroll_max_xy("grade"), point(400.0, 300.0));
    assert!(t.scroll_to_xy("grade", point(9999.0, 120.0)));
    assert_eq!(t.scroll_offset_xy("grade"), point(400.0, 120.0));
    let c = t.find(("cel", 0)).unwrap();
    assert_eq!(t.rect(c).origin, point(-400.0, -120.0));
    t.scroll_to_xy("grade", point(-5.0, -5.0));
    assert_eq!(t.scroll_offset_xy("grade"), point(0.0, 0.0));
    // scroll_to num ScrollXY mexe só no y.
    t.scroll_to("grade", 50.0);
    assert_eq!(t.scroll_offset_xy("grade"), point(0.0, 50.0));
}

#[test]
fn xy_wheel_both_axes_and_shift() {
    let mut t = build::<V>(grid(), 300.0, 300.0);
    t.mouse_move(point(10.0, 10.0));
    assert!(t.scroll_by(-1.0, -1.0, false), "dx e dy juntos");
    assert_eq!(t.scroll_offset_xy("grade"), point(SCROLL_STEP, SCROLL_STEP));
    assert!(t.scroll_by(0.0, -1.0, true), "Shift: a roda vertical vira horizontal");
    assert_eq!(t.scroll_offset_xy("grade"), point(2.0 * SCROLL_STEP, SCROLL_STEP));
}

#[test]
fn xy_into_view_2d() {
    let mut t = build::<V>(grid(), 300.0, 300.0);
    // cel 55 = linha 5, coluna 5: x 250..300, y 200..240.
    assert!(t.scroll_into_view("grade", ("cel", 55)));
    assert_eq!(t.scroll_offset_xy("grade"), point(200.0, 140.0));
    assert!(!t.scroll_into_view("grade", ("cel", 55)), "já à vista");
    t.scroll_into_view("grade", ("cel", 0));
    assert_eq!(t.scroll_offset_xy("grade"), point(0.0, 0.0));
}

#[test]
fn scroll_views_use_the_scrolling_axis() {
    let t = build::<V>(row(), 300.0, 300.0);
    let v = t.scroll_views();
    assert_eq!(v[0].1, 100.0, "scroll_x devolve a largura");
    assert_eq!((v[0].2.width, v[0].2.height), (100.0, 40.0));
    let (_, _, xy) = build::<V>(grid(), 300.0, 300.0).scroll_info();
    assert_eq!(xy, vec![(ElementId::from("grade"), point(0.0, 0.0), point(400.0, 300.0))]);
}

#[test]
fn scrollbar_drag_math() {
    use crate::geometry::Rect;
    use crate::tree::scrollbar::bar;
    // Janela de 100, conteúdo 400 (máximo 300): polegar de 25, trilha livre de 75.
    let b = bar(Rect::new(0.0, 0.0, 100.0, 100.0), 300.0, 0.0, false, 0.0);
    assert_eq!(b.thumb_len, 25.0);
    assert_eq!(b.offset_at(10.0, 10.0, 300.0), 0.0);
    assert_eq!(b.offset_at(47.5, 10.0, 300.0), 150.0);
    assert_eq!(b.offset_at(500.0, 10.0, 300.0), 300.0, "preso ao fim");
    let b = bar(Rect::new(0.0, 0.0, 100.0, 100.0), 300.0, 300.0, true, 0.0);
    assert_eq!(b.thumb.origin.x, 75.0);
}

#[test]
fn scrollbar_thumb_drag_and_track_page() {
    let mut t = build::<V>(list(), 300.0, 300.0);
    let (mut v, mut cx, m) = (V, EventCx::default(), crate::Modifiers::default());
    // Lista: janela 100, conteúdo 300 (máximo 200); polegar 33,3 na borda direita.
    assert!(t.mouse_down(point(97.0, 5.0), crate::MouseButton::Left, m, &mut v, &mut cx));
    assert!(t.is_dragging_scrollbar());
    assert!(t.pointer_move(point(97.0, 5.0 + (100.0 - 100.0 / 3.0) / 2.0), m, &mut v, &mut cx));
    assert!((t.scroll_offset("lista") - 100.0).abs() < 1e-3);
    t.mouse_up(point(97.0, 60.0), crate::MouseButton::Left, m, &mut v, &mut cx);
    assert!(!t.is_dragging_scrollbar());
    // Clique na trilha abaixo do polegar: uma página para baixo.
    t.scroll_to("lista", 0.0);
    assert!(t.mouse_down(point(97.0, 90.0), crate::MouseButton::Left, m, &mut v, &mut cx));
    assert_eq!(t.scroll_offset("lista"), 100.0);
    assert!(!t.is_dragging_scrollbar());
    // Fora da faixa da barra: clique normal.
    assert!(!t.mouse_down(point(50.0, 50.0), crate::MouseButton::Left, m, &mut v, &mut cx));
}

#[test]
fn scrollbar_xy_horizontal_drag() {
    let mut t = build::<V>(grid(), 300.0, 300.0);
    let (mut v, mut cx, m) = (V, EventCx::default(), crate::Modifiers::default());
    assert!(t.mouse_down(point(3.0, 97.0), crate::MouseButton::Left, m, &mut v, &mut cx));
    t.pointer_move(point(500.0, 97.0), m, &mut v, &mut cx);
    assert_eq!(t.scroll_offset_xy("grade"), point(400.0, 0.0));
}

#[test]
fn on_wheel_runs_before_scroll_and_can_consume_it() {
    struct W(f32, bool);
    let list = |consume: bool| {
        let items = (0..10).map(|i| div().id(("item", i)).h(30.0).flex_shrink_0());
        let inner = div().id("roda").w(100.0).h(30.0).flex_shrink_0().on_wheel(move |v: &mut W, d, _, cx| {
            v.0 += d.y;
            if consume {
                cx.stop_propagation();
            }
        });
        div().child(scroll("lista").w(100.0).h(100.0).child(inner).children(items))
    };
    for consume in [true, false] {
        let mut t = build::<W>(list(consume), 300.0, 300.0);
        let (mut v, mut cx) = (W(0.0, consume), crate::cx::EventCx::default());
        t.mouse_move(point(10.0, 10.0));
        assert!(t.wheel(0.0, -1.0, crate::Modifiers::default(), &mut v, &mut cx));
        assert_eq!(v.0, -1.0);
        let rolled = t.scroll_offset("lista") > 0.0;
        assert_eq!(rolled, !v.1, "consumida não rola; senão rola");
    }
}

#[test]
fn on_wheel_event_diz_onde_esta_o_mouse() {
    let el = div().id("tela").ml(30.0).mt(20.0).w(100.0).h(80.0).on_wheel_event(|v: &mut Vec<crate::WheelEvent>, ev, _| v.push(*ev));
    let mut t = build::<Vec<crate::WheelEvent>>(div().child(el), 300.0, 300.0);
    let (mut v, mut cx) = (Vec::new(), crate::cx::EventCx::default());
    let mods = crate::Modifiers { ctrl: true, ..Default::default() };
    t.mouse_move(point(50.0, 60.0));
    t.wheel(0.0, 2.0, mods, &mut v, &mut cx);
    let [ev] = v[..] else { panic!("{v:?}") };
    assert_eq!((ev.delta, ev.position, ev.local, ev.mods), (point(0.0, 2.0), point(50.0, 60.0), point(20.0, 40.0), mods));
    assert_eq!(ev.bounds, crate::Rect::new(30.0, 20.0, 100.0, 80.0));
}

/// Sem `on_wheel` em lugar nenhum, `wheel` rola como antes (`scroll_by`): o contêiner
/// rolável mais interno sob o mouse, e o externo quando o mouse está fora do interno.
#[test]
fn wheel_sem_handler_rola_o_mais_interno() {
    let inner_items = (0..10).map(|i| div().id(("dentro", i)).h(30.0).flex_shrink_0());
    let inner = scroll("interna").w(100.0).h(60.0).flex_shrink_0().children(inner_items);
    let outer_items = (0..10).map(|i| div().id(("fora", i)).h(30.0).flex_shrink_0());
    let root = div().child(scroll("externa").w(100.0).h(100.0).child(inner).children(outer_items));
    let mut t = build::<V>(root, 300.0, 300.0);
    let (mut v, mut cx) = (V, crate::cx::EventCx::default());
    let m = crate::Modifiers::default();
    t.mouse_move(point(10.0, 10.0));
    assert!(t.wheel(0.0, -1.0, m, &mut v, &mut cx), "rola sem handler");
    assert_eq!(t.scroll_offset("interna"), SCROLL_STEP, "a interna rola");
    assert_eq!(t.scroll_offset("externa"), 0.0, "a externa fica parada");
    t.mouse_move(point(10.0, 80.0));
    assert!(t.wheel(0.0, -1.0, m, &mut v, &mut cx));
    assert_eq!(t.scroll_offset("externa"), SCROLL_STEP, "fora da interna rola a externa");
    assert_eq!(t.scroll_offset("interna"), SCROLL_STEP);
}

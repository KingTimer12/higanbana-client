//! Movimento na pintura: nada aqui chama `View::render` de novo.
use super::*;
use crate::layout::{tests::build, FakeMeasurer};
use crate::paint::Canvas;
use crate::prelude::*;
use crate::tree::motion::{Moved, Step};
use crate::{point, Style, Corners, Point, Quad, Rect, Tree};
use std::time::{Duration, Instant};

struct V;

#[derive(Default)]
struct Rec {
    quads: Vec<Quad>,
    colors: Vec<Color>,
}

impl Canvas for Rec {
    fn quad(&mut self, q: &Quad) {
        self.quads.push(*q);
    }
    fn image(&mut self, _: &ImageSource, _: Rect, _: Corners<f32>, _: Color) {}
    fn text(&mut self, _: &str, _: &crate::TextStyle, _: Point, _: Option<f32>, c: Color) {
        self.colors.push(c);
    }
    fn push_clip(&mut self, _: Rect) {}
    fn pop_clip(&mut self) {}
    fn layer(&mut self) {}
}

const RED: Color = rgb(0xff0000);
const BLUE: Color = rgb(0x0000ff);
const LINEAR: Transition = Transition::ms(100).easing(Easing::Linear);

fn ms(v: u64) -> Duration {
    Duration::from_millis(v)
}

fn step(t: &mut Tree<V>, now: Instant) -> Step {
    t.run_motion(now, &mut FakeMeasurer)
}

fn quads(t: &Tree<V>) -> Vec<Quad> {
    let mut r = Rec::default();
    t.paint(&mut r);
    r.quads
}

#[test]
fn hover_com_transicao_mistura_na_pintura() {
    let t0 = Instant::now();
    let mut t = build::<V>(div().child(div().id("b").size(10.0).bg(RED).hover(|s| s.bg(BLUE)).hover_transition(LINEAR)), 100.0, 100.0);
    assert_eq!(step(&mut t, t0).next, None, "parado não pede quadro");
    assert!(t.mouse_move(point(5.0, 5.0)), "entrar repinta");
    assert_eq!(step(&mut t, t0).next, Some(Duration::ZERO));
    let s = step(&mut t, t0 + ms(50));
    assert_eq!((s.moved, s.next), (Moved::Paint, Some(Duration::ZERO)));
    let c = quads(&t)[0].fill;
    assert!((c.r - 0.5).abs() < 0.01 && (c.b - 0.5).abs() < 0.01, "{c:?}");
    assert_eq!(step(&mut t, t0 + ms(120)).next, None, "chegou: dorme");
    assert_eq!(quads(&t)[0].fill, BLUE);
    t.mouse_move(point(50.0, 50.0));
    step(&mut t, t0 + ms(200));
    step(&mut t, t0 + ms(400));
    assert_eq!(quads(&t)[0].fill, RED);
}

#[test]
fn hover_do_grupo_acende_o_filho() {
    let ring = div().absolute().inset(0.0).border(1.0, BLUE).opacity(0.0).hover(|s| s.opacity(1.0)).hover_group("card");
    let mut t = build::<V>(div().child(div().id("card").relative().size(40.0).child(div().size(10.0)).child(ring)), 100.0, 100.0);
    step(&mut t, Instant::now());
    assert!(quads(&t).is_empty(), "apagado");
    assert!(t.mouse_move(point(5.0, 5.0)), "o card não tem hover próprio, mas o grupo repinta");
    step(&mut t, Instant::now());
    assert_eq!(quads(&t).len(), 1);
    assert!(t.mouse_move(point(90.0, 90.0)));
    assert!(quads(&t).is_empty());
}

#[test]
fn hover_que_levanta_move_a_caixa_e_volta() {
    let t0 = Instant::now();
    let mut t = build::<V>(div().child(div().id("b").size(20.0).bg(RED).hover(|s| s.translate(0.0, -4.0)).hover_transition(LINEAR)), 100.0, 100.0);
    step(&mut t, t0);
    t.mouse_move(point(5.0, 5.0));
    step(&mut t, t0);
    assert_eq!(step(&mut t, t0 + ms(50)).moved, Moved::Position);
    assert_eq!(t.rect(1).origin.y, -2.0);
    step(&mut t, t0 + ms(100));
    assert_eq!(t.rect(1).origin.y, -4.0);
    t.mouse_move(point(90.0, 90.0));
    step(&mut t, t0 + ms(100));
    step(&mut t, t0 + ms(300));
    assert_eq!(t.rect(1).origin.y, 0.0);
}

#[test]
fn entrada_toca_uma_vez_e_sobrevive_a_reconstrucao() {
    let t0 = Instant::now();
    let view = || div::<V>().child(div().id("p").size(10.0).bg(RED).enter(Enter::from(0.0, 10.0), LINEAR));
    let mut t = build(view(), 100.0, 100.0);
    step(&mut t, t0);
    assert!(quads(&t).is_empty(), "começa invisível");
    assert_eq!(t.rect(1).origin.y, 10.0);
    t.rebuild(view(), &Default::default(), crate::size(100.0, 100.0), &mut FakeMeasurer);
    step(&mut t, t0 + ms(50));
    assert_eq!(t.rect(1).origin.y, 5.0, "continua de onde estava");
    assert!((quads(&t)[0].fill.a - 0.5).abs() < 0.01);
    let end = step(&mut t, t0 + ms(100));
    assert_eq!((end.next, t.rect(1).origin.y, quads(&t)[0].fill.a), (None, 0.0, 1.0));
    t.rebuild(view(), &Default::default(), crate::size(100.0, 100.0), &mut FakeMeasurer);
    step(&mut t, t0 + ms(200));
    assert_eq!(quads(&t)[0].fill.a, 1.0, "não toca de novo");
}

#[test]
fn fora_da_area_visivel_nao_pede_quadros() {
    let t0 = Instant::now();
    let lista = scroll("l").w(50.0).h(50.0).child(div().h(200.0).flex_shrink_0()).child(div().id("s").size(10.0).flex_shrink_0().looping(LINEAR, |s, t| s.opacity(t)));
    let mut t = build::<V>(div().child(lista), 100.0, 100.0);
    assert_eq!(step(&mut t, t0).next, None);
    t.scroll_to("l", 500.0);
    assert_eq!(step(&mut t, t0).next, Some(Duration::ZERO), "apareceu");
}

#[test]
fn sinal_repinta_sem_layout_e_refaz_o_layout_quando_precisa() {
    let (cor, largura) = (Signal::new(0.2f32), Signal::new(10.0f32));
    let bar = div().size(10.0).bg(RED).bind(&cor, |s, v| s.opacity(*v)).bind(&largura, |s, w| s.w(*w));
    let mut t = build::<V>(div().child(bar).child(div().size(5.0)), 100.0, 100.0);
    let now = Instant::now();
    step(&mut t, now);
    assert!((quads(&t)[0].fill.a - 0.2).abs() < 1e-6, "valor inicial já aplicado");
    take_pending();
    cor.set(0.2);
    assert!(!take_pending(), "valor igual não pede quadro");
    cor.set(0.8);
    assert!(take_pending());
    assert_eq!(step(&mut t, now), Step { moved: Moved::Paint, next: None });
    assert!((quads(&t)[0].fill.a - 0.8).abs() < 1e-6);
    largura.set(40.0);
    assert_eq!(step(&mut t, now).moved, Moved::Layout);
    assert_eq!((t.rect(1).size.width, t.rect(2).origin.x), (40.0, 40.0), "o irmão anda junto");
    assert!((quads(&t)[0].fill.a - 0.8).abs() < 1e-6, "o outro valor ligado continua");
}

#[test]
fn texto_ligado_a_sinal() {
    let n = Signal::new(1);
    let mut t = build::<V>(div().items_start().child(live_text(&n, |n| format!("n={n}"))).child(div().size(1.0)), 200.0, 100.0);
    let now = Instant::now();
    assert_eq!(step(&mut t, now).moved, Moved::Paint);
    assert_eq!(t.text_shown(1), "n=1");
    let x = t.rect(2).origin.x;
    n.update(|n| *n = 1000);
    assert_eq!(step(&mut t, now).moved, Moved::Layout);
    assert_eq!(t.text_shown(1), "n=1000");
    assert!(t.rect(2).origin.x > x);
}

#[test]
fn cor_ligada_chega_ao_texto_filho() {
    let c = Signal::new(RED);
    let mut t = build::<V>(div().text_color(RED).bind(&c, |s, c| s.text_color(*c)).child("a"), 100.0, 100.0);
    let color = |t: &Tree<V>| {
        let mut r = Rec::default();
        t.paint(&mut r);
        r.colors[0]
    };
    step(&mut t, Instant::now());
    assert_eq!(color(&t), RED);
    c.set(BLUE);
    step(&mut t, Instant::now());
    assert_eq!(color(&t), BLUE);
}

#[test]
fn transicao_leva_a_largura_ao_novo_alvo() {
    let t0 = Instant::now();
    let view = |w: f32| div::<V>().child(div().id("b").h(5.0).w(w).bg(RED).transition(LINEAR));
    let mut t = build(view(20.0), 200.0, 100.0);
    assert_eq!(step(&mut t, t0).next, None, "o primeiro valor não anima");
    assert_eq!(t.rect(1).size.width, 20.0);
    t.rebuild(view(60.0), &Default::default(), crate::size(200.0, 100.0), &mut FakeMeasurer);
    step(&mut t, t0);
    assert_eq!(t.rect(1).size.width, 20.0);
    step(&mut t, t0 + ms(50));
    assert_eq!(t.rect(1).size.width, 40.0);
    assert_eq!(step(&mut t, t0 + ms(100)).next, None);
    assert_eq!(t.rect(1).size.width, 60.0);
}

#[test]
fn movimento_reduzido_vai_direto_ao_fim() {
    let t0 = Instant::now();
    let e = div().id("p").size(10.0).bg(RED).hover(|s| s.bg(BLUE)).hover_transition(LINEAR).enter(Enter::pop(0.5), LINEAR);
    let mut t = build::<V>(div().child(e).child(div().id("g").size(10.0).looping(LINEAR, |s, _| s)), 100.0, 100.0);
    t.set_reduce_motion(true);
    assert_eq!(step(&mut t, t0).next, None);
    assert_eq!((t.rect(1), quads(&t)[0].fill), (Rect::new(0.0, 0.0, 10.0, 10.0), RED));
    t.mouse_move(point(5.0, 5.0));
    assert_eq!(step(&mut t, t0).next, None);
    assert_eq!(quads(&t)[0].fill, BLUE);
}

#[test]
fn mistura_sem_fundo_nao_passa_pelo_preto() {
    let (a, b) = (Style::default(), Style::default().bg(RED).rounded(8.0));
    let m = blend(&a, b, 0.5, Color::WHITE);
    let c = m.background.unwrap();
    assert_eq!((c.r, c.a), (1.0, 0.5));
    assert_eq!(m.radius, Corners::all(4.0));
    assert_eq!(m.translate, Point::default());
}

#[test]
fn animacao_que_parte_do_tamanho_zero_chega_ao_fim() {
    let view = |w: f32| {
        let pop = div().id("p").size(50.0).bg(RED).enter(Enter::pop(0.0), LINEAR);
        div::<V>().child(pop).child(div().id("t").h(5.0).w(w).bg(RED).transition(LINEAR))
    };
    let t0 = Instant::now();
    let mut t = build(view(0.0), 200.0, 100.0);
    step(&mut t, t0);
    t.rebuild(view(100.0), &Default::default(), crate::size(200.0, 100.0), &mut FakeMeasurer);
    // Como o laço do app: só anda enquanto alguém pede o próximo quadro.
    let mut at = 0;
    while step(&mut t, t0 + ms(at)).next.is_some() {
        at += 16;
    }
    assert!(at >= 100, "parou em {at} ms");
    assert_eq!((t.rect(1).size.width, t.rect(2).size.width), (50.0, 100.0));
}

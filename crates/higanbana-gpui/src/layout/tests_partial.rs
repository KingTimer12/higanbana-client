//! Layout parcial: calcula pouco e chega ao mesmo lugar que calcular tudo.
use super::tests::build;
use super::FakeMeasurer;
use crate::prelude::*;
use crate::{size, Rect, TextStyle, Tree};
use std::time::Instant;

struct V;

const W: f32 = 600.0;
const H: f32 = 400.0;

fn rects(t: &Tree<V>) -> Vec<(Rect, Rect, f32)> {
    t.nodes.iter().map(|n| (n.rect, n.clip, n.scroll_max)).collect()
}

/// Cadeia funda com `leaves` barras em caixas de tamanho fixo e um texto cada.
fn deep(leaves: usize, bar: impl Fn(usize) -> Element<V>, label: impl Fn(usize) -> Element<V>) -> Element<V> {
    let mut root = div().size_full();
    for i in 0..leaves {
        let mut e = div().flex_col().flex_1().child(label(i)).child(div().w_full().h(3.0).child(bar(i)));
        for d in 0..8 {
            e = div().p(1.0).flex_1().with(|s| if d % 2 == 0 { s.direction = crate::style::Direction::Column }).child(e);
        }
        root = root.child(e);
    }
    root
}

#[test]
fn barra_em_caixa_fixa_nao_recalcula_a_janela() {
    let s = Signal::new(10.0f32);
    let bar = |_| div().h_full().w(pct(10.0)).bind(&s, |mut st, v: &f32| {
        st.width = pct(*v);
        st
    });
    let mut t = build::<V>(deep(20, bar, |i| text(format!("L{i:03}"))), W, H);
    let now = Instant::now();
    t.run_motion(now, &mut FakeMeasurer);
    s.set(50.0);
    t.run_motion(now, &mut FakeMeasurer);
    // Cada barra: ela e a caixa em volta, uma vez por pergunta do pai.
    let n = t.engine.computed();
    assert!(n > 0);
    let fresh = build::<V>(deep(20, |_| div().h_full().w(pct(50.0)), |i| text(format!("L{i:03}"))), W, H);
    assert_eq!(rects(&t), rects(&fresh));
    assert!(n * 3 < fresh.engine.computed(), "{n} cálculos, do zero {}", fresh.engine.computed());
}

#[test]
fn texto_que_muda_de_largura_sobe_ate_onde_importa() {
    let s = Signal::new(String::from("a"));
    let label = |i: usize| if i == 3 { live_text(&s, |v: &String| v.clone()) } else { text("fixo") };
    let mut t = build::<V>(deep(12, |_| div(), label), W, H);
    for v in ["texto bem mais comprido que antes", "b", "", "duas palavras"] {
        s.set(v.into());
        t.run_motion(Instant::now(), &mut FakeMeasurer);
        let fresh = build::<V>(deep(12, |_| div(), |i| text(if i == 3 { v } else { "fixo" })), W, H);
        assert_eq!(rects(&t), rects(&fresh), "{v:?}");
    }
}

/// Gerador simples e repetível.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// Descrição de um nó: dá para mudar um campo e montar o elemento de novo.
#[derive(Clone)]
struct Spec {
    style: crate::Style,
    text: Option<String>,
    kids: Vec<Spec>,
}

impl Spec {
    fn element(&self) -> Element<V> {
        match &self.text {
            Some(t) => text(t.clone()).with(|s| *s = self.style.clone()),
            None => div().with(|s| *s = self.style.clone()).children(self.kids.iter().map(Spec::element)),
        }
    }

    fn count(&self) -> usize {
        1 + self.kids.iter().map(Spec::count).sum::<usize>()
    }

    /// Nó `n` em pré-ordem.
    fn at(&mut self, n: &mut usize) -> Option<&mut Spec> {
        if *n == 0 {
            return Some(self);
        }
        *n -= 1;
        self.kids.iter_mut().find_map(|k| k.at(n))
    }
}

fn length(r: &mut Rng) -> crate::Length {
    match r.below(4) {
        0 => px(r.below(120) as f32),
        1 => pct(r.below(120) as f32),
        _ => auto(),
    }
}

fn mutate_style(r: &mut Rng, s: &mut crate::Style) {
    use crate::style::{Align, Direction, Display, Justify, Overflow, Position};
    match r.below(18) {
        0 => s.width = length(r),
        1 => s.height = length(r),
        2 => s.flex_grow = r.below(3) as f32,
        3 => s.flex_shrink = r.below(2) as f32,
        4 => s.flex_basis = length(r),
        5 => s.direction = if r.below(2) == 0 { Direction::Row } else { Direction::Column },
        6 => s.wrap = r.below(2) == 0,
        7 => (s.gap_x, s.gap_y) = (r.below(9) as f32, r.below(9) as f32),
        8 => s.padding.left = r.below(12) as f32,
        9 => s.align_items = [None, Some(Align::Start), Some(Align::Center), Some(Align::Baseline), Some(Align::Stretch)][r.below(5) as usize],
        10 => s.justify = [None, Some(Justify::Center), Some(Justify::SpaceBetween)][r.below(3) as usize],
        11 => s.overflow = [Overflow::Visible, Overflow::Hidden, Overflow::Scroll, Overflow::ScrollXY][r.below(4) as usize],
        12 => s.position = if r.below(3) == 0 { Position::Absolute } else { Position::Relative },
        13 => s.inset.top = length(r),
        14 => s.max_width = length(r),
        15 => s.min_height = length(r),
        16 => s.display = if r.below(4) == 0 { Display::None } else { Display::Flex },
        _ => s.margin.left = px(r.below(10) as f32),
    }
}

fn spec(r: &mut Rng, depth: u64) -> Spec {
    let mut style = crate::Style::default();
    for _ in 0..r.below(5) {
        mutate_style(r, &mut style);
    }
    if depth == 0 || r.below(6) == 0 {
        return Spec { style, text: Some("palavra ".repeat(1 + r.below(6) as usize)), kids: Vec::new() };
    }
    let kids = (0..1 + r.below(4)).map(|_| spec(r, depth - 1)).collect();
    Spec { style, text: None, kids }
}

fn scene(r: &mut Rng) -> Spec {
    Spec { style: crate::Style::default(), text: None, kids: (0..3).map(|_| spec(r, 5)).collect() }
}

/// Muda de 1 a 3 nós ao acaso.
fn mutate(r: &mut Rng, root: &mut Spec) {
    for _ in 0..1 + r.below(3) {
        let mut n = r.below(root.count() as u64) as usize;
        let s = root.at(&mut n).unwrap();
        if s.text.is_some() && r.below(2) == 0 {
            s.text = Some("outra ".repeat(r.below(8) as usize));
        } else {
            mutate_style(r, &mut s.style);
        }
    }
}

fn assert_same(t: &Tree<V>, fresh: &Tree<V>, at: &str) {
    let d = |x: f32, y: f32| (x - y).abs() < 0.01;
    let near = |a: Rect, b: Rect| d(a.origin.x, b.origin.x) && d(a.origin.y, b.origin.y) && d(a.size.width, b.size.width) && d(a.size.height, b.size.height);
    for (i, (a, b)) in rects(t).iter().zip(rects(fresh)).enumerate() {
        assert!(near(a.0, b.0) && near(a.1, b.1) && d(a.2, b.2), "{at} nó {i}: {a:?} != {b:?}");
    }
}

/// Mudanças ao acaso, uma ou várias por vez: a árvore que só refaz o que mudou tem de dar sempre
/// o mesmo layout que uma nova.
#[test]
fn mudancas_ao_acaso_dao_o_mesmo_que_do_zero() {
    let (mut partial, mut full) = (0u64, 0u64);
    for seed in 1..=20u64 {
        let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut root = scene(&mut r);
        let mut t = build::<V>(root.element(), W, H);
        for step in 0..40 {
            mutate(&mut r, &mut root);
            let (w, h) = if r.below(10) == 0 { (W / 2.0, H * 1.5) } else { (W, H) };
            t.rebuild(root.element(), &TextStyle::default(), size(w, h), &mut FakeMeasurer);
            let fresh = build::<V>(root.element(), w, h);
            partial += u64::from(t.engine.computed());
            full += u64::from(fresh.engine.computed());
            assert_same(&t, &fresh, &format!("semente {seed} passo {step}"));
        }
    }
    assert!(partial * 2 < full, "parcial {partial}, do zero {full}");
}

/// Estilos e textos de todos os nós, em pré-ordem.
fn flat(s: &Spec, out: &mut Vec<(crate::Style, String)>) {
    out.push((s.style.clone(), s.text.clone().unwrap_or_default()));
    s.kids.iter().for_each(|k| flat(k, out));
}

type Live = Signal<Vec<(crate::Style, String)>>;

/// A cena com cada nó ligado ao sinal: mudar não reconstrói a view.
fn live(s: &Spec, sig: &Live, n: &mut usize) -> Element<V> {
    let i = *n;
    *n += 1;
    let e = match &s.text {
        Some(_) => live_text(sig, move |v: &Vec<(crate::Style, String)>| v[i].1.clone()),
        None => div().children(s.kids.iter().map(|k| live(k, sig, n)).collect::<Vec<_>>()),
    };
    e.bind(sig, move |_, v| v[i].0.clone())
}

#[test]
fn sinais_ao_acaso_dao_o_mesmo_que_do_zero() {
    for seed in 1..=12u64 {
        let mut r = Rng(seed.wrapping_mul(0xd1b5_4a32_d192_ed03));
        let mut root = scene(&mut r);
        let values = |s: &Spec| {
            let mut v = Vec::new();
            flat(s, &mut v);
            v
        };
        let sig: Live = Signal::new(values(&root));
        let mut t = build::<V>(live(&root, &sig, &mut 0), W, H);
        for step in 0..40 {
            t.run_motion(Instant::now(), &mut FakeMeasurer);
            assert_same(&t, &build::<V>(root.element(), W, H), &format!("semente {seed} passo {step}"));
            mutate(&mut r, &mut root);
            sig.set(values(&root));
        }
    }
}

/// Barra lateral de largura ligada a `side` e 25 cards que dividem a largura, dentro de contêineres
/// sem tamanho próprio; um título segue `label`. Cada nível pergunta a mesma coisa de várias formas,
/// e parte das respostas vale para qualquer largura.
fn cards(label: &Signal<String>, side: &Signal<f32>) -> Element<V> {
    let card = |i: usize| {
        let title = if i == 12 { live_text(label, |v: &String| v.clone()) } else { text(format!("título do card número {i}")) };
        let tags = div().gap(4.0).child(text(format!("tag {i}"))).child(text("outra tag"));
        let words = div().flex_col().gap(2.0).child(title).child(tags).child(text("descrição que quebra conforme a largura do card"));
        div().flex_col().flex_1().min_w(120.0).p(8.0).gap(4.0).child(div().h(80.0).w_full()).child(words)
    };
    let row = |r: usize| div().gap(8.0).children((0..5).map(|c| card(r * 5 + c)).collect::<Vec<_>>());
    let mut e = div().flex_col().gap(8.0).children((0..5).map(row).collect::<Vec<_>>());
    for d in 0..6 {
        e = if d % 2 == 0 { div().flex_1().child(e) } else { div().flex_col().flex_1().child(e) };
    }
    let bar = div().flex_col().bind(side, |mut st, v: &f32| {
        st.width = px(*v);
        st
    });
    div().size_full().child(bar.child(text("menu"))).child(scroll("s").flex_col().flex_1().child(e))
}

/// Respostas de larguras que já passaram não podem encarecer as mudanças seguintes.
#[test]
fn depois_de_varias_larguras_mudar_um_texto_continua_barato() {
    let (label, side) = (Signal::new(String::from("a")), Signal::new(80.0));
    let mut t = build::<V>(cards(&label, &side), 2.0 * W, H);
    let full = t.engine.computed();
    let mut n = 0;
    let mut change = |t: &mut Tree<V>| {
        n += 1;
        label.set(format!("texto {n}"));
        t.run_motion(Instant::now(), &mut FakeMeasurer);
        t.engine.computed()
    };
    let first = change(&mut t);
    for i in 0..30 {
        t.relayout(size(2.0 * W - 7.0 * i as f32, H), &mut FakeMeasurer);
    }
    let after_resize = change(&mut t);
    for i in 0..30 {
        side.set(80.0 + 5.0 * i as f32);
        t.run_motion(Instant::now(), &mut FakeMeasurer);
    }
    let after_side = change(&mut t);
    let mut fresh = build::<V>(cards(&label, &side), 2.0 * W - 7.0 * 29.0, H);
    fresh.run_motion(Instant::now(), &mut FakeMeasurer);
    assert_same(&t, &fresh, "mesmo estado");
    let (most, fresh) = (t.engine.most_answers(), fresh.engine.most_answers());
    assert!(after_resize <= first * 2 && after_side <= first * 2, "antes {first}, depois da janela {after_resize}, da lateral {after_side}, do zero {full}");
    assert!(most <= fresh + 2, "{most} respostas num nó, do zero {fresh}");
}

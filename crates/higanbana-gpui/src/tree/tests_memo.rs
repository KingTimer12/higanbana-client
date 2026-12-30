//! `cx.memo`: pula a view, mas a árvore resultante é a mesma da reconstrução completa.
use crate::anim::Animator;
use crate::layout::FakeMeasurer;
use crate::prelude::*;
use crate::{point, size, Rect, Stats, TextStyle, Tree};
use std::cell::Cell;
use std::hash::Hash;
use std::rc::Rc;
use std::time::Instant;

#[derive(Default)]
struct V {
    clicks: u32,
}

/// Janela de teste: árvore, animações e quantas vezes cada memo rodou.
struct Win {
    tree: Tree<V>,
    anim: Animator,
    theme: Theme,
    theme_rev: u64,
    now: Instant,
}

impl Win {
    fn new() -> Self {
        Win { tree: Tree::new(), anim: Animator::default(), theme: Theme::dark(), theme_rev: 0, now: Instant::now() }
    }

    fn render(&mut self, f: impl FnOnce(&mut RenderCx<'_, V>) -> Element<V>) {
        self.render_with(&TextStyle::default(), f);
    }

    fn render_with(&mut self, base: &TextStyle, f: impl FnOnce(&mut RenderCx<'_, V>) -> Element<V>) {
        self.anim.begin();
        let root = {
            let mut cx = RenderCx::new(&self.theme, BackendKind::Auto, &[], Stats::default(), &mut self.anim);
            cx.load_tree_state(&self.tree, size(300.0, 200.0));
            cx.now = self.now;
            cx.theme_rev = self.theme_rev;
            f(&mut cx)
        };
        self.anim.end();
        self.tree.rebuild(root, base, size(300.0, 200.0), &mut FakeMeasurer);
    }

    fn rects(&self) -> Vec<Rect> {
        (0..self.tree.len()).map(|i| self.tree.rect(i)).collect()
    }
}

fn counted(runs: &Rc<Cell<u32>>, deps: impl Hash, label: &str, cx: &mut RenderCx<'_, V>) -> Element<V> {
    let (runs, label) = (runs.clone(), label.to_owned());
    cx.memo("m", deps, move |_| {
        runs.set(runs.get() + 1);
        div().id("caixa").p(4.0).on_click(|v: &mut V, _, _| v.clicks += 1).child(text(label))
    })
}

#[test]
fn so_roda_de_novo_quando_as_dependencias_mudam() {
    let (mut w, runs) = (Win::new(), Rc::new(Cell::new(0)));
    for (dep, n) in [(1, 1), (1, 1), (2, 2), (2, 2), (1, 3)] {
        w.render(|cx| div().child(counted(&runs, dep, &format!("d{dep}"), cx)));
        assert_eq!(runs.get(), n);
        assert_eq!(w.tree.text_shown(2), format!("d{dep}"));
    }
}

#[test]
fn reaproveitado_continua_clicavel_e_no_lugar_certo() {
    let (mut w, runs, mut v) = (Win::new(), Rc::new(Cell::new(0)), V::default());
    // Um irmão antes muda de tamanho e de quantidade de nós: índices e posições andam.
    for extra in [0usize, 3, 1, 0] {
        w.render(|cx| div().children((0..extra).map(|_| div().size(20.0))).child(counted(&runs, 0, "oi", cx)));
        let i = w.tree.find("caixa").unwrap();
        assert_eq!((i, w.tree.rect(i).origin.x), (1 + extra, 20.0 * extra as f32));
        let p = point(w.tree.rect(i).origin.x + 2.0, 2.0);
        let mut cx = EventCx::default();
        w.tree.mouse_down(p, crate::MouseButton::Left, Default::default(), &mut v, &mut cx);
        w.tree.mouse_up(p, crate::MouseButton::Left, Default::default(), &mut v, &mut cx);
    }
    assert_eq!((runs.get(), v.clicks), (1, 4));
}

#[test]
fn leituras_do_cx_sao_acompanhadas() {
    let (mut w, runs) = (Win::new(), Rc::new(Cell::new(0)));
    let draw = |w: &mut Win| {
        let r = runs.clone();
        w.render(move |cx| {
            let m = cx.memo("m", (), move |cx| {
                r.set(r.get() + 1);
                let on = cx.is_focused("campo");
                div().w(if on { 9.0 } else { 5.0 })
            });
            div().child(m).child(div().track_focus("campo").size(3.0)).child(div().track_focus("outro").size(3.0))
        });
        runs.get()
    };
    assert_eq!((draw(&mut w), draw(&mut w)), (1, 1));
    w.tree.focus("outro");
    w.render(|_| div());
    assert_eq!(draw(&mut w), 2, "sumiu da árvore: refaz");
    w.tree.focus("outro");
    // `focused` só entra no cx pelo App; aqui, direto no teste seguinte.
    w.theme_rev += 1;
    assert_eq!(draw(&mut w), 3, "tema novo refaz");
    assert_eq!(draw(&mut w), 3);
}

#[test]
fn foco_e_hover_lidos_refazem_so_quando_mudam() {
    let (mut w, runs) = (Win::new(), Rc::new(Cell::new(0)));
    let draw = |w: &mut Win, focused: Option<&str>, hovered: &[&str]| {
        let r = runs.clone();
        let f = crate::FocusInfo { focused: focused.map(Into::into), visible: false };
        let h: Vec<crate::ElementId> = hovered.iter().map(|s| (*s).into()).collect();
        w.render(move |cx| {
            (cx.focus, cx.hovered) = (f, h);
            cx.memo("m", (), move |cx| {
                r.set(r.get() + 1);
                let _ = (cx.is_focused("a"), cx.is_hovered("b"));
                div()
            })
        });
        runs.get()
    };
    assert_eq!(draw(&mut w, None, &[]), 1);
    assert_eq!(draw(&mut w, Some("x"), &["y"]), 1, "nada que ele leu mudou");
    assert_eq!(draw(&mut w, Some("a"), &["y"]), 2);
    assert_eq!(draw(&mut w, Some("a"), &["b"]), 3);
}

#[test]
fn animando_refaz_ate_parar() {
    let (mut w, runs) = (Win::new(), Rc::new(Cell::new(0)));
    let t0 = w.now;
    let mut at = |ms: u64| {
        w.now = t0 + std::time::Duration::from_millis(ms);
        let r = runs.clone();
        w.render(|cx| {
            cx.memo("fora", (), |cx| {
                let inner = cx.memo("m", (), move |cx| {
                    r.set(r.get() + 1);
                    let a = cx.animate_from("a", 0.0, 10.0, Transition::ms(100).easing(Easing::Linear));
                    div().w(a)
                });
                div().child(inner)
            })
        });
        (runs.get(), w.tree.rect(1).size.width)
    };
    assert_eq!(at(0), (1, 0.0));
    assert_eq!(at(50), (2, 5.0));
    assert_eq!(at(100), (3, 10.0));
    assert_eq!(at(150), (3, 10.0), "parou: reaproveita, também pelo de fora");
    assert_eq!(at(900), (3, 10.0), "o tween não se perde enquanto reaproveita");
}

#[test]
fn relogio_overlay_e_id_repetido_nao_guardam() {
    let runs = Rc::new(Cell::new(0));
    let check = |f: &dyn Fn(&mut RenderCx<'_, V>) -> Element<V>, want: u32| {
        let mut w = Win::new();
        runs.set(0);
        for _ in 0..2 {
            w.render(|cx| f(cx));
        }
        assert_eq!(runs.get(), want);
        w
    };
    let hit = || runs.set(runs.get() + 1);
    check(&|cx| cx.memo("m", (), |cx| { hit(); let _ = cx.now(); div() }), 2);
    let w = check(&|cx| cx.memo("m", (), |_| { hit(); div().child(overlay(Anchor::center(), div().size(9.0))) }), 2);
    assert_eq!(w.tree.overlay_count(), 1);
    let w = check(&|cx| { let (a, b) = (counted(&runs, 0, "a", cx), counted(&runs, 0, "b", cx)); div().child(a).child(b) }, 3);
    assert_eq!((w.tree.text_shown(2), w.tree.text_shown(4)), ("a", "b"));
}

#[test]
fn heranca_nova_chega_ao_trecho_reaproveitado() {
    let (mut w, runs) = (Win::new(), Rc::new(Cell::new(0)));
    let draw = |w: &mut Win, px: f32, off: bool| {
        w.render(|cx| div().items_start().child(div().text_size(px).disabled(off).child(counted(&runs, 0, "abcd", cx))));
        (w.tree.rect(3).size.width, w.tree.nodes[3].disabled)
    };
    assert_eq!(draw(&mut w, 10.0, false), (20.0, false));
    assert_eq!(draw(&mut w, 20.0, false), (40.0, false));
    assert_eq!(draw(&mut w, 20.0, true), (40.0, true));
    assert_eq!(draw(&mut w, 20.0, true), (40.0, true));
    assert_eq!(runs.get(), 1);
}

#[test]
fn nos_antigos_sao_soltos_uma_vez() {
    let token = Rc::new(());
    let mut w = Win::new();
    let view = |cx: &mut RenderCx<'_, V>, dep: u32, extra: bool| {
        let handler = |t: &Rc<()>| {
            let t = t.clone();
            move |_: &mut V, _: &MouseEvent, _: &mut EventCx| drop(t.clone())
        };
        let (a, b) = (handler(&token), handler(&token));
        let m = cx.memo("m", dep, |_| div().on_click(a));
        div().child(m).when(extra, |d| d.child(div().on_click(b)))
    };
    for (dep, extra, alive) in [(0, true, 3), (0, true, 3), (1, false, 2), (1, false, 2), (0, true, 3)] {
        w.render(|cx| view(cx, dep, extra));
        assert_eq!(Rc::strong_count(&token), alive, "dep {dep}, extra {extra}");
    }
    drop(w);
    assert_eq!(Rc::strong_count(&token), 1);
}

#[test]
fn id_de_memo_aninhado_usado_tambem_fora() {
    for inner_first in [false, true] {
        let mut w = Win::new();
        for _ in 0..3 {
            w.render(|cx| {
                let mut inner = |cx: &mut RenderCx<'_, V>, s: &'static str| cx.memo("x", (), |_| div().child(text(s)));
                let before = inner_first.then(|| inner(cx, "solto"));
                let outer = cx.memo("fora", (), |cx| div().child(cx.memo("x", (), |_| div().child(text("dentro")))));
                let after = (!inner_first).then(|| inner(cx, "solto"));
                div().children(before).child(outer).children(after)
            });
            let mut seen: Vec<_> = (0..w.tree.len()).map(|i| w.tree.text_shown(i)).filter(|s| !s.is_empty()).collect();
            seen.sort_unstable();
            assert_eq!(seen, ["dentro", "solto"], "inner_first {inner_first}");
        }
    }
}

/// Gerador simples e determinístico.
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// Modelo: blocos com versão; alguns com blocos dentro.
type Model = Vec<(usize, u64, Vec<(usize, u64)>)>;

fn leaf(id: usize, ver: u64) -> Element<V> {
    let n = (id as u64 * 7 + ver * 3) % 5;
    div().p(ver as f32 % 4.0).flex_wrap().children((0..n).map(move |k| text(format!("{id}-{ver}-{k}")))).child(div().w(3.0 * n as f32).h(4.0))
}

fn model_view(m: &Model, cx: &mut RenderCx<'_, V>, memo: bool) -> Element<V> {
    let mut root = div().flex_col().items_start();
    for (id, ver, inner) in m {
        let body = |cx: &mut RenderCx<'_, V>| {
            let mut d = div().gap(2.0).child(leaf(*id, *ver));
            for (k, v) in inner {
                d = d.child(if memo { cx.memo(("dentro", *k), v, |_| leaf(*k, *v)) } else { leaf(*k, *v) });
            }
            d
        };
        root = root.child(if memo { cx.memo(("bloco", *id), (ver, inner), body) } else { body(cx) });
    }
    root
}

#[test]
fn igual_a_reconstrucao_completa_em_sequencias_aleatorias() {
    for seed in 0..40 {
        let (mut rng, mut a, mut m) = (Rng(seed), Win::new(), Model::new());
        let (mut next, mut reused) = (0, 0);
        for step in 0..25 {
            match rng.next(6) {
                0 | 1 => {
                    let at = rng.next(m.len() as u64 + 1) as usize;
                    let inner = (0..rng.next(3)).map(|k| (1000 + next * 10 + k as usize, 0)).collect();
                    m.insert(at, (next, 0, inner));
                    next += 1;
                }
                2 if !m.is_empty() => {
                    let at = rng.next(m.len() as u64) as usize;
                    m.remove(at);
                }
                3 if m.len() > 1 => {
                    let (x, y) = (rng.next(m.len() as u64) as usize, rng.next(m.len() as u64) as usize);
                    m.swap(x, y);
                }
                4 if !m.is_empty() => {
                    let at = rng.next(m.len() as u64) as usize;
                    if let Some(i) = m[at].2.first_mut() { i.1 += 1 } else { m[at].1 += 1 }
                }
                _ => {}
            }
            a.render(|cx| model_view(&m, cx, true));
            reused += a.tree.reused;
            let mut b = Win::new();
            b.render(|cx| model_view(&m, cx, false));
            assert_eq!(a.rects(), b.rects(), "semente {seed}, passo {step}");
            let same = a.tree.nodes.iter().zip(&b.tree.nodes).all(|(x, y)| (x.parent, x.end) == (y.parent, y.end) && x.clip == y.clip);
            assert!(same, "semente {seed}, passo {step}");
        }
        assert!(reused > 0, "semente {seed} não reaproveitou nada");
    }
}

#[test]
fn memo_perde_as_reticencias_quando_o_pai_solta_o_limite_de_linhas() {
    let mut w = Win::new();
    let frase = "palavra palavra palavra palavra palavra palavra";
    for clamp in [true, false] {
        w.render(|cx| {
            let caixa = div().w(80.0).flex_col();
            let caixa = if clamp { caixa.line_clamp(1) } else { caixa };
            caixa.child(cx.memo("m", 0, |_| div().w(80.0).child(text(frase))))
        });
        let i = w.tree.len() - 1;
        assert_eq!(w.tree.text_shown(i).ends_with('…'), clamp, "{:?}", w.tree.text_shown(i));
    }
    assert_eq!(w.tree.text_shown(w.tree.len() - 1), frase);
}

/// Diálogo com um memo dentro. Fechado, o app já zerou o texto: a tela tem de mostrar o último.
fn dialogo(open: bool, body: &str, t: f32, cx: &mut RenderCx<'_, V>) -> Element<V> {
    let body = body.to_owned();
    let inner = cx.memo("corpo", &body.clone(), move |_| div().id("botao").size(40.0).on_click(|v: &mut V, _, _| v.clicks += 1).child(text(body)));
    let panel = div().id("painel").opacity(t).child(inner);
    div().child(overlay(Anchor::center(), panel).exit("painel".into(), !open))
}

#[test]
fn dialogo_saindo_guarda_o_conteudo_do_memo_e_reabre_vivo() {
    let (mut w, mut v) = (Win::new(), V::default());
    let shown = |w: &Win| (0..w.tree.len()).map(|i| w.tree.text_shown(i).to_owned()).collect::<String>();
    let click = |w: &mut Win, v: &mut V| {
        let i = w.tree.find("botao").unwrap();
        let p = w.tree.rect(i).center();
        let mut cx = EventCx::default();
        w.tree.mouse_down(p, crate::MouseButton::Left, Default::default(), v, &mut cx);
        w.tree.mouse_up(p, crate::MouseButton::Left, Default::default(), v, &mut cx);
    };
    // O memo muda ao fechar; ou nem muda, e a árvore tentaria reaproveitá-lo.
    for after in ["", "apagar?"] {
        v.clicks = 0;
        for _ in 0..2 {
            w.render(|cx| dialogo(true, "apagar?", 1.0, cx));
        }
        click(&mut w, &mut v);
        assert_eq!(v.clicks, 1);
        for t in [0.6, 0.3] {
            w.render(|cx| dialogo(false, after, t, cx));
            assert_eq!(shown(&w), "apagar?", "saindo com {after:?}");
            assert_eq!(w.tree.nodes[w.tree.find("painel").unwrap()].style.opacity, t);
            click(&mut w, &mut v);
            assert_eq!(v.clicks, 1, "saindo é inerte");
        }
        // Reabre antes de terminar de sair: os nós mudos não podem voltar pelo memo.
        w.render(|cx| dialogo(true, "apagar?", 0.5, cx));
        click(&mut w, &mut v);
        assert_eq!(v.clicks, 2, "reaberto responde");
    }
}

#[test]
fn memo_que_troca_do_dialogo_saindo_para_outro_overlay_nao_quebra() {
    let mut w = Win::new();
    let item = |cx: &mut RenderCx<'_, V>| cx.memo("item", 0, |_| div().size(10.0).child(text("item")));
    let scene = |cx: &mut RenderCx<'_, V>, open: bool| {
        let (a, b) = if open { (item(cx), div()) } else { (div(), item(cx)) };
        let first = overlay(Anchor::center(), div().id("painel").child(a)).exit("painel".into(), !open);
        let other = if open { div() } else { div().child(overlay(Anchor::center(), b)) };
        div().child(first).child(other)
    };
    w.render(|cx| scene(cx, true));
    w.render(|cx| scene(cx, false));
    w.render(|cx| scene(cx, false));
    assert_eq!((0..w.tree.len()).filter(|&i| w.tree.text_shown(i) == "item").count(), 2, "um saindo, outro no overlay novo");
}

#[test]
fn selecao_aparece_dentro_de_memo() {
    let mut w = Win::new();
    let view = |cx: &mut RenderCx<'_, V>| {
        let colors = crate::element::FlowColors::from_theme(cx.theme());
        div().child(cx.memo("m", 0, |_| div().child(crate::element::selectable_text("t", "abc def", colors))))
    };
    w.render(view);
    let flow = |w: &Win| match &w.tree.nodes[w.tree.find("t").unwrap()].kind {
        crate::tree::node::NodeKind::Flow(f) => (f.data.anchor, f.data.caret, f.data.selectable.clone().unwrap()),
        _ => panic!("texto selecionável"),
    };
    flow(&w).2.borrow_mut().select_all();
    w.render(view);
    assert_eq!(w.tree.reused, 2, "veio do memo");
    assert_eq!((flow(&w).0, flow(&w).1), (0, 7));
}

#[test]
fn pedidos_ao_app_e_troca_de_textos_refazem_o_memo() {
    let (mut w, runs) = (Win::new(), Rc::new(Cell::new(0)));
    let render = |w: &mut Win, defer: bool| {
        let r = runs.clone();
        w.render(|cx| {
            div().child(cx.memo("m", 0, move |cx| {
                r.set(r.get() + 1);
                if defer {
                    cx.defer(|_, _| {});
                }
                div()
            }))
        });
        runs.replace(0)
    };
    assert_eq!((render(&mut w, true), render(&mut w, true)), (1, 1), "o adiado roda em todo render");
    assert_eq!((render(&mut w, false), render(&mut w, false)), (1, 0));
    crate::labels::set(crate::Labels::en());
    assert_eq!((render(&mut w, false), render(&mut w, false)), (1, 0), "textos novos aparecem");
    crate::labels::set(crate::Labels::pt());
}

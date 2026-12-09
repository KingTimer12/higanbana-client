//! Dialog (F2.3): pilha de dois diálogos, tamanhos, corpo rolável, `busy` e escala de entrada.
use super::{center, click, key, Harness};
use crate::components::{Button, Component, Dialog, DialogSize, DIALOG_MARGIN};
use crate::prelude::*;
use crate::Tree;

#[derive(Default)]
struct V {
    a: bool,
    b: bool,
    busy: bool,
    saves: u32,
}

fn stacked(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    let (a, b) = (v.a, v.b);
    h.frame(t, |cx| {
        let da = Dialog::new("a", a)
            .title("A")
            .child(div().track_focus("campo-a").w(40.0).h(20.0))
            .on_open_change(|v: &mut V, o, _| v.a = o)
            .render(cx);
        let db = Dialog::new("b", b)
            .title("B")
            .child(div().track_focus("campo-b").w(40.0).h(20.0))
            .on_open_change(|v: &mut V, o, _| v.b = o)
            .render(cx);
        div().size_full().child(div().track_focus("gatilho").w(10.0).h(10.0)).child(da).child(db)
    });
}

fn settle(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    for _ in 0..3 {
        h.advance(200);
        stacked(h, t, v);
    }
}

#[test]
fn dois_dialogos_empilhados_esc_fecha_so_o_topo_e_foco_volta_em_cadeia() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    stacked(&mut h, &mut t, &v);
    t.focus("gatilho");
    v.a = true;
    settle(&mut h, &mut t, &v);
    t.focus("campo-a");
    v.b = true;
    settle(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 2);
    assert_eq!(t.focused(), Some(Dialog::<V>::close_id("b")));
    let mut cx = EventCx::default();
    for _ in 0..5 {
        t.key_down(&key(Key::Tab), &mut v, &mut cx);
        let f = t.focused();
        assert!(f == Some("campo-b".into()) || f == Some(Dialog::<V>::close_id("b")), "Tab preso no do topo: {f:?}");
    }
    assert!(t.key_down(&key(Key::Escape), &mut v, &mut cx));
    assert!((v.a, v.b) == (true, false), "Esc fecha só o do topo");
    settle(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 1);
    assert_eq!(t.focused(), Some("campo-a".into()), "foco volta ao diálogo de baixo");
    let mut cx = EventCx::default();
    assert!(t.key_down(&key(Key::Escape), &mut v, &mut cx));
    assert!(!v.a);
    settle(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 0);
    assert_eq!(t.focused(), Some("gatilho".into()), "e depois ao gatilho original");
}

fn sized(size: DialogSize, rows: usize) -> (Harness, Tree<V>) {
    let (mut h, mut t) = (Harness::new(), Tree::<V>::new());
    for _ in 0..4 {
        h.frame(&mut t, |cx| {
            let mut d = Dialog::new("dlg", true).title("T").size(size).footer(div().id("rodape").w(40.0).h(20.0));
            for i in 0..rows {
                d = d.child(div().id(("linha", i)).h(40.0).flex_shrink_0());
            }
            div().size_full().child(d.render(cx))
        });
        h.advance(500);
    }
    (h, t)
}

#[test]
fn tamanhos_nomeados() {
    for (s, w) in [(DialogSize::Sm, 384.0), (DialogSize::Md, 512.0), (DialogSize::Lg, 672.0), (DialogSize::Xl, 800.0 - 2.0 * DIALOG_MARGIN)] {
        let (_h, t) = sized(s, 1);
        assert_eq!(t.rect(t.find("dlg").unwrap()).size.width, w, "{s:?}");
    }
    let (_h, t) = sized(DialogSize::Full, 1);
    let r = t.rect(t.find("dlg").unwrap());
    assert_eq!((r.size.width, r.size.height), (800.0 - 32.0, 600.0 - 32.0), "Full ocupa a janela menos a margem");
}

#[test]
fn corpo_longo_rola_com_cabecalho_e_rodape_fixos() {
    let (_h, mut t) = sized(DialogSize::Md, 40);
    let panel = t.rect(t.find("dlg").unwrap());
    assert!(panel.size.height <= 600.0 - 2.0 * DIALOG_MARGIN + 0.5, "painel limitado à viewport: {}", panel.size.height);
    let body = Dialog::<V>::body_id("dlg");
    let rodape = t.rect(t.find("rodape").unwrap());
    assert!(rodape.origin.y + rodape.size.height <= panel.origin.y + panel.size.height, "rodapé visível dentro do painel");
    let before = rodape.origin.y;
    let p = center(&t, body);
    t.mouse_move(p);
    assert!(t.scroll_by(0.0, -3.0, false), "o corpo rola");
    assert!(t.scroll_offset(body) > 0.0);
    assert_eq!(t.rect(t.find("rodape").unwrap()).origin.y, before, "rodapé não se mexe");
}

fn busy_frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    let busy = v.busy;
    h.frame(t, |cx| {
        let d = Dialog::new("dlg", true)
            .busy(busy)
            .cancel(Button::new("cancelar", "Cancelar").on_click(|v: &mut V, _, _| v.saves += 100))
            .primary(Button::new("salvar", "Salvar").on_click(|v: &mut V, _, _| v.saves += 1))
            .on_open_change(|v: &mut V, o, _| v.a = o)
            .render(cx);
        div().size_full().child(d)
    });
}

#[test]
fn busy_desabilita_botoes_e_bloqueia_o_fechamento() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { a: true, busy: true, ..V::default() });
    for _ in 0..3 {
        busy_frame(&mut h, &mut t, &v);
        h.advance(300);
    }
    let salvar = t.find("salvar").unwrap();
    assert!(t.nodes[salvar].disabled && t.nodes[t.find("cancelar").unwrap()].disabled);
    let p = center(&t, "salvar");
    click(&mut t, &mut v, p);
    let p = center(&t, "cancelar");
    click(&mut t, &mut v, p);
    assert_eq!(v.saves, 0, "botões não respondem ocupado");
    let mut cx = EventCx::default();
    t.key_down(&key(Key::Escape), &mut v, &mut cx);
    assert!(v.a, "Escape não fecha enquanto ocupado");
    v.busy = false;
    busy_frame(&mut h, &mut t, &v);
    let p = center(&t, "salvar");
    click(&mut t, &mut v, p);
    assert_eq!(v.saves, 1);
}

fn scale_of(t: &Tree<V>) -> f32 {
    t.nodes[t.find("dlg").unwrap()].style.scale
}

fn open_frame(h: &mut Harness, t: &mut Tree<V>) {
    h.frame(t, |cx| div().size_full().child(Dialog::new("dlg", true).title("T").render(cx)));
}

#[test]
fn conteudo_entra_com_escala_em_mola_e_para_em_repouso() {
    let (mut h, mut t) = (Harness::new(), Tree::<V>::new());
    open_frame(&mut h, &mut t);
    assert!(t.find("dlg").is_none(), "presença 0 no primeiro quadro");
    h.advance(16);
    open_frame(&mut h, &mut t);
    assert!((scale_of(&t) - 0.95).abs() < 1e-3, "parte de 0,95");
    h.advance(50);
    open_frame(&mut h, &mut t);
    let mid = scale_of(&t);
    assert!(mid > 0.95 && mid < 1.0, "a meio caminho: {mid}");
    for _ in 0..30 {
        h.advance(100);
        open_frame(&mut h, &mut t);
    }
    assert_eq!(scale_of(&t), 1.0);
    assert!(!h.anim.is_active(), "em repouso não pede frames");
}

#[test]
fn reduce_motion_abre_direto_na_escala_final() {
    let (mut h, mut t) = (Harness::new(), Tree::<V>::new());
    h.anim.set_reduce_motion(true);
    open_frame(&mut h, &mut t);
    open_frame(&mut h, &mut t);
    assert_eq!(scale_of(&t), 1.0);
}

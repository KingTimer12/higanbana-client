//! Form: Enter em campo de uma linha envia, foco no primeiro inválido (abrindo a seção
//! recolhida) e altura animada da seção.
use super::{center, click, key, Harness};
use crate::components::{Button, Component, Field, Form, FormSection, FormState, Input};
use crate::prelude::*;
use crate::Tree;

#[derive(Default)]
struct V {
    form: FormState,
    name: TextInputState,
    host: TextInputState,
    name_err: Option<&'static str>,
    host_err: Option<&'static str>,
    open: bool,
    submits: u32,
    clicks: u32,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    h.frame(t, |cx| {
        let name = Input::new("nome", &v.name, |v: &mut V| &mut v.name).render(cx);
        let host = Input::new("host", &v.host, |v: &mut V| &mut v.host).render(cx);
        let ok = Button::new("ok", "OK").on_click(|v: &mut V, _, _| v.clicks += 1).render(cx);
        let sec = FormSection::new("avancado", "Avançado")
            .collapsible(v.open, |v: &mut V, open, _| v.open = open)
            .field(Field::new("Host", host).control_id("host").error(v.host_err));
        let f = Form::new("f", &v.form, |v: &mut V| &mut v.form)
            .field(Field::new("Nome", name).control_id("nome").required(true).error(v.name_err))
            .section(sec)
            .child(ok)
            .on_submit(|v: &mut V, _| v.submits += 1)
            .render(cx);
        div().size_full().p(10.0).child(div().w(400.0).child(f))
    });
}

/// Roda os `on_visible` pendentes (o runner faz isso depois de cada rebuild).
fn visible(t: &mut Tree<V>, v: &mut V) -> EventCx {
    let mut cx = EventCx::default();
    for f in t.take_visible() {
        f(v, &mut cx);
    }
    cx
}

fn focus_of(cx: &EventCx) -> Option<crate::ElementId> {
    match cx.focus {
        Some(crate::cx::FocusRequest::Focus(id)) => Some(id),
        _ => None,
    }
}

#[test]
fn enter_in_single_line_field_submits_but_not_on_button() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    t.focus("nome");
    t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
    assert_eq!(v.submits, 1);
    t.focus("ok");
    t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
    assert_eq!((v.submits, v.clicks), (1, 1), "Enter no botão só clica");
}

#[test]
fn focus_first_invalid_focuses_in_order() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { open: true, ..V::default() });
    frame(&mut h, &mut t, &v);
    v.host_err = Some("obrigatório");
    v.form.focus_first_invalid(&mut EventCx::default());
    frame(&mut h, &mut t, &v);
    let cx = visible(&mut t, &mut v);
    assert_eq!(focus_of(&cx), Some("host".into()));
    assert!(!v.form.focus_pending());
    v.name_err = Some("obrigatório");
    v.form.focus_first_invalid(&mut EventCx::default());
    frame(&mut h, &mut t, &v);
    assert_eq!(focus_of(&visible(&mut t, &mut v)), Some("nome".into()), "o primeiro na ordem");
    frame(&mut h, &mut t, &v);
    assert!(t.take_visible().is_empty(), "sem pedido, nada a fazer");
}

#[test]
fn invalid_field_in_collapsed_section_opens_it_first() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    v.host_err = Some("inválido");
    frame(&mut h, &mut t, &v);
    assert!(t.find("host").is_none(), "seção recolhida não desenha o campo");
    v.form.focus_first_invalid(&mut EventCx::default());
    frame(&mut h, &mut t, &v);
    let cx = visible(&mut t, &mut v);
    assert!(v.open && focus_of(&cx).is_none(), "abre antes de focar");
    frame(&mut h, &mut t, &v);
    assert_eq!(focus_of(&visible(&mut t, &mut v)), Some("host".into()));
}

#[test]
fn section_height_animates_and_rests() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    let hdr = center(&t, FormSection::<V>::header_id("avancado"));
    click(&mut t, &mut v, hdr);
    assert!(v.open);
    let body = FormSection::<V>::body_id("avancado");
    let clip = FormSection::<V>::clip_id("avancado");
    frame(&mut h, &mut t, &v);
    h.advance(16);
    frame(&mut h, &mut t, &v);
    h.advance(60);
    frame(&mut h, &mut t, &v);
    let full = t.rect(t.find(body).unwrap()).size.height;
    let mid = t.rect(t.find(clip).expect("recorte animando")).size.height;
    assert!(full > 0.0 && mid > 0.0 && mid < full, "altura no meio: {mid} de {full}");
    for _ in 0..80 {
        h.advance(16);
        frame(&mut h, &mut t, &v);
    }
    assert!(t.find(clip).is_none(), "em repouso sem caixa de altura fixa");
    assert!(h.wake.is_none(), "em repouso não pede frame");
    let hdr = center(&t, FormSection::<V>::header_id("avancado"));
    click(&mut t, &mut v, hdr);
    for _ in 0..80 {
        h.advance(16);
        frame(&mut h, &mut t, &v);
    }
    assert!(t.find(body).is_none(), "fechada some depois de animar");
}

#[test]
fn row_puts_fields_side_by_side_keeping_order_and_validation() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V { host_err: Some("inválido"), ..V::default() });
    v.form.focus_first_invalid(&mut EventCx::default());
    h.frame(&mut t, |cx| {
        let cell = |id: &'static str| div().track_focus(id).w_full().h(36.0);
        let f = Form::new("f", &v.form, |v: &mut V| &mut v.form)
            .gap(10.0)
            .row([
                Field::new("Host", cell("host")).control_id("host").weight(3.0).error(v.host_err),
                Field::new("Banco", cell("banco")).control_id("banco"),
                Field::new("Porta", cell("porta")).control_id("porta").width(80.0),
            ])
            .field(Field::new("Nome", cell("nome")).control_id("nome").error(Some("vazio")))
            .render(cx);
        div().size_full().child(div().w(500.0).child(f))
    });
    let r = |id: &'static str| t.rect(t.find(id).unwrap());
    // 500 - 80 fixos - 2 vãos de 10 = 400, em 3:1.
    assert_eq!((r("host").size.width, r("banco").size.width, r("porta").size.width), (300.0, 100.0, 80.0));
    assert_eq!((r("banco").origin.x, r("porta").origin.x), (310.0, 420.0));
    assert!(r("host").origin.y == r("banco").origin.y && r("nome").origin.y > r("host").origin.y, "erro não desloca a linha");
    assert_eq!(focus_of(&visible(&mut t, &mut v)), Some("host".into()), "o inválido da linha vem antes");
    let order: Vec<_> = (0..4).map(|_| { t.focus_next(false); t.focused().unwrap() }).collect();
    assert_eq!(order, ["host", "banco", "porta", "nome"].map(crate::ElementId::from));
}

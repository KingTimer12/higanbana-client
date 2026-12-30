//! Dialog (F6): saída com o último conteúdo, foco inicial e rodapé de dois lados.
use super::{center, click, key, Harness};
use crate::components::{Button, Component, Dialog, DialogState};
use crate::prelude::*;
use crate::tree::node::contains;
use crate::Tree;

#[derive(Default)]
struct V {
    form: DialogState<String>,
    top: bool,
    busy: bool,
    clicks: u32,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    h.frame(t, |cx| {
        let mut d = Dialog::new("dlg", v.form.is_open())
            .title("Conexão")
            .busy(v.busy)
            .initial_focus("campo")
            .footer_start(div().id("aviso").track_focus("aviso").w(30.0).h(20.0))
            .secondary(Button::new("testar", "Testar").on_click(|v: &mut V, _, _| v.clicks += 1))
            .primary(Button::new("salvar", "Salvar").on_click(|v: &mut V, _, _| v.clicks += 1))
            .on_open_change(|v: &mut V, _, _| v.form.close());
        // O app só monta o corpo enquanto há estado.
        if v.form.is_open() {
            d = d.child(div().track_focus("campo").h(120.0).on_key_down(|v: &mut V, _, _| v.clicks += 1).child(text(v.form.get().clone()).id("texto")));
        }
        let top = Dialog::new("topo", v.top).title("Topo").child(div().id("corpo-topo").h(30.0));
        let (d, top) = (d.render(cx), top.render(cx));
        div().size_full().child(div().track_focus("fora").w(10.0).h(10.0)).child(d).child(top)
    });
}

fn opened() -> (Harness, Tree<V>, V) {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    t.focus("fora");
    v.form.open("db.local".into());
    settle(&mut h, &mut t, &v);
    (h, t, v)
}

fn settle(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    for _ in 0..20 {
        frame(h, t, v);
        h.advance(100);
    }
}

/// Pais e fins coerentes depois de trocar os nós de lugar.
fn check(t: &Tree<V>) {
    for (i, n) in t.nodes.iter().enumerate() {
        assert!(n.end as usize > i && n.end as usize <= t.nodes.len());
        if n.parent != crate::tree::node::NO_PARENT {
            assert!(contains(&t.nodes, n.parent as usize, i), "pai de {i}");
        }
    }
}

#[test]
fn leaves_with_the_last_content_after_the_app_resets_the_state() {
    let (mut h, mut t, mut v) = opened();
    let height = t.rect(t.find("dlg").unwrap()).size.height;
    v.form.close();
    frame(&mut h, &mut t, &v);
    for _ in 0..2 {
        h.advance(40);
        frame(&mut h, &mut t, &v);
        check(&t);
        assert_eq!(t.text_shown(t.find("texto").expect("conteúdo antigo")), "db.local");
        let p = &t.nodes[t.find("dlg").unwrap()];
        assert!(p.style.opacity > 0.0 && p.style.opacity < 1.0, "some aos poucos: {}", p.style.opacity);
        assert!((p.rect.size.height / p.style.scale - height).abs() < 0.5, "mesmo tamanho");
    }
    settle(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 0);
    assert!(!h.anim.is_active(), "em repouso não pede frames");
}

#[test]
fn a_leaving_dialog_ignores_clicks_and_keys() {
    let (mut h, mut t, mut v) = opened();
    v.form.close();
    frame(&mut h, &mut t, &v);
    h.advance(40);
    frame(&mut h, &mut t, &v);
    assert_eq!(t.focused(), Some("fora".into()), "foco devolvido já no início");
    for id in ["salvar", "testar", "campo"] {
        let p = center(&t, id);
        click(&mut t, &mut v, p);
    }
    t.focus("campo");
    let mut cx = EventCx::default();
    t.key_down(&key(Key::Enter), &mut v, &mut cx);
    assert_eq!(v.clicks, 0);
}

#[test]
fn reopening_midway_shows_the_new_content() {
    let (mut h, mut t, mut v) = opened();
    v.form.close();
    frame(&mut h, &mut t, &v);
    h.advance(40);
    frame(&mut h, &mut t, &v);
    v.form.open("outro".into());
    frame(&mut h, &mut t, &v);
    assert_eq!(t.text_shown(t.find("texto").unwrap()), "outro");
    let p = center(&t, "salvar");
    click(&mut t, &mut v, p);
    assert_eq!(v.clicks, 1, "vivo de novo");
}

#[test]
fn both_stacked_dialogs_can_leave_together() {
    let (mut h, mut t, mut v) = opened();
    v.top = true;
    settle(&mut h, &mut t, &v);
    v.form.close();
    frame(&mut h, &mut t, &v);
    h.advance(40);
    frame(&mut h, &mut t, &v);
    check(&t);
    assert_eq!(t.nodes[t.barrier].end as usize, t.nodes.len(), "o modal do topo segue o índice certo");
    assert!(contains(&t.nodes, t.barrier, t.find("corpo-topo").unwrap()));
    v.top = false;
    frame(&mut h, &mut t, &v);
    h.advance(20);
    frame(&mut h, &mut t, &v);
    check(&t);
    assert!(t.find("texto").is_some() && t.find("corpo-topo").is_some());
}

#[test]
fn initial_focus_wins_over_the_close_button_and_may_change_while_open() {
    let (mut h, mut t, v) = opened();
    assert_eq!(t.focused(), Some("campo".into()));
    let mut open = |t: &mut Tree<V>, id: &'static str| {
        h.frame(t, |cx| {
            let d = Dialog::new("dlg", v.form.is_open()).initial_focus(id).child(div().track_focus("campo").h(9.0)).child(div().track_focus("b").h(9.0));
            div().size_full().child(div().track_focus("fora")).child(d.render(cx))
        });
    };
    open(&mut t, "b");
    assert_eq!(t.focused(), Some("campo".into()), "trocar depois de aberto não rouba o foco");
}

#[test]
fn the_left_side_of_the_footer_is_disabled_when_busy() {
    let (mut h, mut t, mut v) = opened();
    let panel = t.rect(t.find("dlg").unwrap());
    let x = |t: &Tree<V>, id: &str| t.rect(t.find(id.to_owned()).unwrap()).origin.x;
    let (aviso, testar, salvar) = (x(&t, "aviso"), x(&t, "testar"), x(&t, "salvar"));
    assert!(aviso < testar && testar < panel.center().x && salvar > panel.center().x);
    let p = center(&t, "testar");
    click(&mut t, &mut v, p);
    assert_eq!(v.clicks, 1);
    v.busy = true;
    frame(&mut h, &mut t, &v);
    click(&mut t, &mut v, p);
    assert_eq!(v.clicks, 1);
    assert!(t.nodes[t.find("aviso").unwrap()].disabled);
}

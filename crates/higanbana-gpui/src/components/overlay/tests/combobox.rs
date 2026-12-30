//! Combobox: abrir foca a busca, o app filtra pela consulta, setas e Enter escolhem por
//! valor, "criar" aparece sem rótulo igual, Escape fecha e devolve o foco.
use super::{center, click, key, Harness};
use crate::components::{show_create, ComboItem, Combobox, ComboboxState, Component};
use crate::prelude::*;
use crate::Tree;

const LANGS: [&str; 4] = ["Rust", "Ruby", "Go", "Python"];

#[derive(Default)]
struct V {
    c: ComboboxState,
    query: String,
    changed: Vec<usize>,
    created: Vec<String>,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V) {
    h.frame(t, |cx| {
        let q = v.query.to_lowercase();
        let items = LANGS
            .iter()
            .enumerate()
            .filter(|(_, l)| l.to_lowercase().contains(&q))
            .map(|(i, l)| ComboItem::new(i, *l).icon("code").description("linguagem"));
        let c = Combobox::new("lang", &v.c, |v: &mut V| &mut v.c)
            .items(items)
            .create(|q| format!("Criar \"{q}\""))
            .on_query(|v: &mut V, q, _| v.query = q.to_owned())
            .on_change(|v: &mut V, i, _| v.changed.push(i))
            .on_create(|v: &mut V, q, _| v.created.push(q.to_owned()))
            .render(cx);
        div().size_full().p(10.0).child(c)
    });
}

fn type_str(t: &mut Tree<V>, v: &mut V, s: &str) {
    for c in s.chars() {
        t.char_input(c, v, &mut EventCx::default());
    }
}

#[test]
fn create_row_rule() {
    assert!(show_create("Kotlin", ["Rust", "Go"]));
    assert!(!show_create(" rust ", ["Rust", "Go"]), "igual sem caixa não oferece criar");
    assert!(!show_create("  ", ["Rust"]));
}

#[test]
fn search_filters_and_enter_picks_by_value() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    let p = center(&t, "lang");
    click(&mut t, &mut v, p);
    assert!(v.c.is_open());
    frame(&mut h, &mut t, &v);
    assert_eq!(t.overlay_count(), 1);
    t.focus(Combobox::<V>::search_id("lang"));
    type_str(&mut t, &mut v, "r");
    assert_eq!(v.query, "r");
    frame(&mut h, &mut t, &v);
    // "r" casa Rust, Ruby (e "Criar" porque nenhum se chama "r").
    assert!(t.find(Combobox::<V>::row_id("lang", 2)).is_some(), "linha criar");
    assert!(t.find(Combobox::<V>::row_id("lang", 3)).is_none());
    let mut cx = EventCx::default();
    t.key_down(&key(Key::Down), &mut v, &mut cx);
    t.key_down(&key(Key::Enter), &mut v, &mut cx);
    assert_eq!(v.changed, [1], "Ruby tem valor 1");
    assert_eq!((v.c.selected(), v.c.selected_label(), v.c.is_open()), (Some(1), "Ruby", false));
}

#[test]
fn create_row_calls_on_create_with_query() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    t.focus("lang");
    t.key_down(&key(Key::Down), &mut v, &mut EventCx::default());
    assert!(v.c.is_open());
    frame(&mut h, &mut t, &v);
    t.focus(Combobox::<V>::search_id("lang"));
    type_str(&mut t, &mut v, "Zig");
    frame(&mut h, &mut t, &v);
    let p = center(&t, Combobox::<V>::row_id("lang", 0));
    click(&mut t, &mut v, p);
    assert_eq!(v.created, ["Zig"]);
    assert!(!v.c.is_open());
    assert!(v.changed.is_empty());
}

#[test]
fn escape_closes_and_empty_shows_message() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v);
    v.c.open();
    v.query = "xyz".into();
    frame(&mut h, &mut t, &v);
    assert!(t.find(Combobox::<V>::row_id("lang", 0)).is_none(), "sem itens e sem criar (busca vazia no estado)");
    t.focus(Combobox::<V>::search_id("lang"));
    let mut cx = EventCx::default();
    t.key_down(&key(Key::Escape), &mut v, &mut cx);
    assert!(!v.c.is_open());
    assert!(matches!(cx.focus, Some(crate::cx::FocusRequest::Focus(f)) if f == "lang".into()));
}

#[test]
fn by_value_filters_alone_and_hands_the_value_back() {
    #[derive(Default)]
    struct F {
        c: ComboboxState,
        folder: Option<&'static str>,
    }
    fn frame(h: &mut Harness, t: &mut Tree<F>, v: &F) -> Vec<String> {
        h.frame(t, |cx| {
            let options = std::iter::once((None, "(raiz)")).chain(["Banco", "Contas"].map(|f| (Some(f), f)));
            Combobox::by_value("pasta", &v.c, |v: &mut F| &mut v.c, &v.folder, options, |v: &mut F, f, _| v.folder = f).render(cx)
        });
        crate::components::form::test_util::paint(t).texts
    }
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), F::default());
    assert_eq!(frame(&mut h, &mut t, &v), ["(raiz)"], "None também é uma escolha com rótulo");
    t.focus("pasta");
    t.key_down(&key(Key::Down), &mut v, &mut EventCx::default());
    frame(&mut h, &mut t, &v);
    t.focus(Combobox::<F>::search_id("pasta"));
    for c in "CON".chars() {
        t.char_input(c, &mut v, &mut EventCx::default());
    }
    frame(&mut h, &mut t, &v);
    assert!(t.find(Combobox::<F>::row_id("pasta", 1)).is_none(), "filtrou sozinho");
    t.key_down(&key(Key::Enter), &mut v, &mut EventCx::default());
    assert_eq!(v.folder, Some("Contas"), "a posição filtrada não é a da lista");
    assert_eq!(frame(&mut h, &mut t, &v), ["Contas"]);
    v.folder = None;
    assert_eq!(frame(&mut h, &mut t, &v), ["(raiz)"], "quem manda é o app, não o estado");
}

//! FileField: o botão chama `on_browse`, o caminho é editável e desabilitado ignora.
use super::{center, click, Harness};
use crate::components::{Component, FileField};
use crate::prelude::*;
use crate::Tree;

#[derive(Default)]
struct V {
    path: TextInputState,
    browsed: u32,
    edits: Vec<String>,
}

fn frame(h: &mut Harness, t: &mut Tree<V>, v: &V, disabled: bool) {
    h.frame(t, |cx| {
        let f = FileField::new("cert", &v.path, |v: &mut V| &mut v.path)
            .disabled(disabled)
            .on_browse(|v: &mut V, _| {
                v.browsed += 1;
                v.path.set_text("/tmp/cert.pem");
            })
            .on_change(|v: &mut V, s, _| v.edits.push(s.to_owned()))
            .width(400.0)
            .render(cx);
        div().size_full().p(10.0).child(f)
    });
}

#[test]
fn browse_button_calls_back_and_text_is_editable() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v, false);
    let p = center(&t, FileField::<V, fn(&mut V) -> &mut TextInputState>::browse_id("cert"));
    click(&mut t, &mut v, p);
    assert_eq!((v.browsed, v.path.text()), (1, "/tmp/cert.pem"));
    t.focus("cert");
    t.char_input('x', &mut v, &mut EventCx::default());
    assert_eq!(v.edits, ["/tmp/cert.pemx"]);
}

#[test]
fn disabled_ignores_browse() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v, true);
    let p = center(&t, FileField::<V, fn(&mut V) -> &mut TextInputState>::browse_id("cert"));
    click(&mut t, &mut v, p);
    assert_eq!(v.browsed, 0);
}

#[test]
fn arquivo_solto_vai_para_o_campo() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v, false);
    let p = center(&t, "cert");
    let paths = vec![std::path::PathBuf::from("/Users/eu/Área de Trabalho/chave ç.pem"), "/tmp/b.pem".into()];
    assert!(t.file_hover(p, paths.clone()));
    let drop_id = FileField::<V, fn(&mut V) -> &mut TextInputState>::drop_id("cert");
    assert_eq!(t.file_drag_info().unwrap().over, Some(drop_id));
    assert!(t.file_drop(p, paths, &mut v, &mut EventCx::default()));
    assert_eq!(v.path.text(), "/Users/eu/Área de Trabalho/chave ç.pem");
    assert_eq!(v.edits, ["/Users/eu/Área de Trabalho/chave ç.pem"]);
}

#[test]
fn async_browse_answers_later_and_cancel_keeps_the_path() {
    use crate::cx::Responder;
    #[derive(Default)]
    struct A {
        path: TextInputState,
        edits: Vec<String>,
        reply: Option<Responder<Option<std::path::PathBuf>>>,
    }
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), A::default());
    h.frame(&mut t, |cx| {
        FileField::new("dir", &v.path, |v: &mut A| &mut v.path)
            .folder()
            .on_browse_async(|v: &mut A, reply, _| v.reply = Some(reply))
            .on_change(|v: &mut A, s, _| v.edits.push(s.to_owned()))
            .render(cx)
    });
    let p = center(&t, FileField::<A, fn(&mut A) -> &mut TextInputState>::browse_id("dir"));
    let mut tasks = crate::cx::Tasks::default();
    for (answer, expect) in [(Some("/tmp"), "/tmp"), (None, "/tmp")] {
        let mut cx = click(&mut t, &mut v, p);
        tasks.absorb(&mut cx, &crate::gfx::Waker::noop());
        assert!(tasks.drain(&mut v).is_none(), "a UI segue livre enquanto o seletor está aberto");
        v.reply.take().unwrap().send(answer.map(Into::into));
        tasks.drain(&mut v);
        assert_eq!(v.path.text(), expect);
    }
    assert_eq!(v.edits, ["/tmp"]);
}

#[test]
fn folder_field_takes_the_folder_of_a_dropped_file() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    h.frame(&mut t, |cx| FileField::new("dir", &v.path, |v: &mut V| &mut v.path).folder().render(cx));
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let p = center(&t, "dir");
    assert!(t.file_drop(p, vec![file], &mut v, &mut EventCx::default()));
    assert_eq!(v.path.text(), env!("CARGO_MANIFEST_DIR"));
}

#[test]
fn desabilitado_recusa_arquivo_solto() {
    let (mut h, mut t, mut v) = (Harness::new(), Tree::new(), V::default());
    frame(&mut h, &mut t, &v, true);
    let p = center(&t, "cert");
    assert!(!t.file_drop(p, vec!["/tmp/x".into()], &mut v, &mut EventCx::default()));
    assert_eq!(v.path.text(), "");
}

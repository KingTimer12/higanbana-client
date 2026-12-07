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

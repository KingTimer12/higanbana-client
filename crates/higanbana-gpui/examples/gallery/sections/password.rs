//! Seção PasswordInput: normal, revelado, Caps Lock, salva, força, erro (tremida) e desabilitado.
use super::preview;
use crate::Gallery;
use higanbana_gpui::components::*;
use higanbana_gpui::prelude::*;

/// Índices de `Gallery::pw` por estado mostrado.
const NORMAL: usize = 0;
const REVEALED: usize = 1;
const CAPS: usize = 2;
const SAVED: usize = 3;
const STRENGTH: usize = 4;
const ERROR: usize = 5;
const DISABLED: usize = 6;
/// Quantos estados a seção usa.
pub const STATES: usize = 7;

/// Estados iniciais da seção.
pub fn initial() -> [PasswordState; STATES] {
    let mut pw: [PasswordState; STATES] = Default::default();
    pw[REVEALED].input.set_text("frieren-1000");
    pw[REVEALED].set_revealed(true);
    pw[CAPS].input.set_text("himmel");
    pw[STRENGTH].input.set_text("Correto-Cavalo-9");
    pw[ERROR].input.set_text("errada");
    pw[DISABLED].input.set_text("bloqueada");
    pw
}

fn field(label: &'static str, control: Element<Gallery>, hint: Option<(&'static str, Color)>) -> Element<Gallery> {
    let hint = hint.map(|(t, c)| text(t).text_size(13.0).text_color(c));
    div().flex_col().gap(6.0).w(320.0).child(text(label).text_size(14.0).font_weight(500)).child(control).children(hint)
}

fn pw<'a>(v: &'a Gallery, i: usize, id: &'static str) -> PasswordInput<'a, Gallery> {
    PasswordInput::new(id, &v.pw[i], move |v: &mut Gallery| &mut v.pw[i])
}

pub fn password(v: &Gallery, cx: &mut RenderCx<'_, Gallery>) -> Vec<Element<Gallery>> {
    let theme = cx.theme();
    let (muted, red) = (theme.muted_foreground, theme.destructive);
    let normal = pw(v, NORMAL, "pw-normal").placeholder("Sua senha").render(cx);
    let revealed = pw(v, REVEALED, "pw-revelada").remask_on_blur(false).render(cx);
    let caps = pw(v, CAPS, "pw-caps").render(cx);
    let saved = pw(v, SAVED, "pw-salva")
        .saved(v.pw_saved)
        .on_forget(|v: &mut Gallery, cx| {
            v.pw_saved = false;
            cx.notify();
        })
        .render(cx);
    let strength = pw(v, STRENGTH, "pw-forca").strength(Strength::estimate).render(cx);
    let error = pw(v, ERROR, "pw-erro")
        .invalid(true)
        .on_submit(|v: &mut Gallery, _, cx| v.pw[ERROR].shake(cx))
        .render(cx);
    let shake = Button::new("pw-tremer", "Tremer").variant(Variant::Outline).on_click(|v: &mut Gallery, _, cx| v.pw[ERROR].shake(cx)).render(cx);
    let off = pw(v, DISABLED, "pw-off").disabled(true).render(cx);
    let grid = |a, b| div().gap(24.0).flex_wrap().justify_center().child(a).child(b);
    vec![
        preview(cx, "Normal e revelado", grid(field("Senha", normal, None), field("Revelada", revealed, Some(("Fica visível mesmo sem foco (remask_on_blur(false)).", muted))))),
        preview(cx, "Caps Lock e salva", grid(field("Senha", caps, Some(("Foque o campo com o Caps Lock ligado.", muted))), field("Senha salva", saved, Some(("Digite para trocar ou clique no X para esquecer.", muted))))),
        preview(cx, "Força", field("Nova senha", strength, Some(("Barra de 4 segmentos, cor animada.", muted)))),
        preview(cx, "Erro", div().flex_col().gap(12.0).items_center().child(field("Senha", error, Some(("Senha incorreta.", red)))).child(shake)),
        preview(cx, "Desabilitado", field("Senha", off, None)),
    ]
}

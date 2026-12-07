//! Input (shadcn): campo de texto de uma linha com placeholder, senha, erro e envio.
use super::input_keys::{attach, Callbacks, TextFn};
use super::password::patch_field;
use super::style::{disabled_look, ring};
use crate::color::Color;
use crate::components::basic::Component;
use crate::cx::{EventCx, RenderCx};
use crate::element::{text_field, Element, ElementId};
use crate::style::{pct, Length, Styled};
use crate::text_input::TextInputState;
use std::borrow::Cow;
use std::rc::Rc;

/// Campo de texto estilizado. O `TextInputState` mora na view; `lens` diz onde.
///
/// ```ignore
/// Input::new("email", &self.email, |v: &mut App| &mut v.email)
///     .placeholder("voce@exemplo.com")
///     .on_submit(|v, texto, cx| v.enviar(texto))
///     .render(cx)
/// ```
pub struct Input<'a, V, L> {
    id: ElementId,
    state: &'a TextInputState,
    lens: L,
    placeholder: Option<Cow<'static, str>>,
    width: Length,
    disabled: bool,
    password: bool,
    invalid: bool,
    height: f32,
    prefix: Option<&'static str>,
    kit: bool,
    cbs: Callbacks<V>,
    /// Recuo à direita (espaço para botões sobrepostos, como no `PasswordInput`).
    pad_right: f32,
}

impl<'a, V: 'static, L> Input<'a, V, L>
where
    L: Fn(&mut V) -> &mut TextInputState + Clone + 'static,
{
    pub fn new(id: impl Into<ElementId>, state: &'a TextInputState, lens: L) -> Self {
        Self {
            id: id.into(),
            state,
            lens,
            placeholder: None,
            width: pct(100.0),
            disabled: false,
            password: false,
            invalid: false,
            height: 36.0,
            prefix: None,
            kit: false,
            cbs: Callbacks { change: None, submit: None, key: None },
            pad_right: 12.0,
        }
    }

    /// Texto cinza com o campo vazio (sobrepõe o do estado).
    pub fn placeholder(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// Largura (padrão: 100% do pai, como `w-full`).
    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }

    /// Ícone à esquerda dentro do campo (ex.: `"search"`), 14 px.
    pub fn prefix(mut self, icon: &'static str) -> Self {
        self.prefix = Some(icon);
        self
    }

    /// Visual do kit: fundo transparente e 32 px de altura.
    pub fn kit(mut self) -> Self {
        self.kit = true;
        self.height = 32.0;
        self
    }

    /// Altura (padrão 36; `small` do kit = 32).
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Mostra bolinhas no lugar do texto e bloqueia copiar/recortar.
    pub fn password(mut self) -> Self {
        self.password = true;
        self
    }

    /// Estado de erro: borda e anel na cor `destructive`.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Recuo interno à direita (padrão 12).
    pub(crate) fn pad_right(mut self, px: f32) -> Self {
        self.pad_right = px;
        self
    }

    /// Gancho que vê toda tecla antes da edição.
    pub(crate) fn on_key_hook(mut self, f: super::input_keys::KeyFn<V>) -> Self {
        self.cbs.key = Some(f);
        self
    }

    /// Chamado a cada edição do texto, com o texto novo.
    pub fn on_change(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.cbs.change = Some(Rc::new(f) as TextFn<V>);
        self
    }

    /// Chamado com Enter, com o texto atual.
    pub fn on_submit(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.cbs.submit = Some(Rc::new(f) as TextFn<V>);
        self
    }
}

impl<V: 'static, L> Component<V> for Input<'_, V, L>
where
    L: Fn(&mut V) -> &mut TextInputState + Clone + 'static,
{
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let accent = if self.invalid { t.destructive } else { t.ring };
        let border = if self.invalid { t.destructive } else { t.input };
        let bg = if t.dark && !self.kit { t.input.alpha(0.3) } else { Color::TRANSPARENT };
        let (width, prefix, muted) = (self.width, self.prefix, t.muted_foreground);
        let mut e = text_field(self.id, self.state, self.lens.clone())
            .w(if prefix.is_some() { pct(100.0) } else { width })
            .h(self.height)
            .px(12.0)
            .pr(self.pad_right)
            .when(prefix.is_some(), |e| e.pl(32.0))
            .py(4.0)
            .rounded(t.radius - 2.0)
            .border(1.0, border)
            .bg(bg)
            .text_size(t.typography.sm)
            .text_color(t.foreground)
            .placeholder_color(t.muted_foreground)
            .selection_color(t.primary.alpha(0.35))
            .caret_color(t.foreground)
            .focus(ring(accent))
            .when(self.invalid, |e| e.shadow(t.destructive.alpha(0.2), 3.0));
        patch_field(&mut e, self.state, self.password, self.placeholder);
        let e = disabled_look(attach(e, self.lens, self.password, self.cbs), self.disabled);
        match prefix {
            None => e,
            Some(name) => {
                let ic = crate::icon::icon(name).size(14.0).text_color(muted);
                crate::element::div().relative().w(width).flex_shrink_0().child(e).child(crate::element::div().absolute().left(10.0).top(0.0).bottom(0.0).items_center().child(ic))
            }
        }
    }
}

//! PasswordInput: campo de senha com revelar (olho), aviso de Caps Lock, senha salva
//! com "Esquecer", barra de força e tremida de erro.
//!
//! Segurança: o buffer é secreto (`TextInputState::secret`), copiar/recortar ficam
//! bloqueados enquanto mascarado e, com o foco no campo, o runner liga o modo secreto
//! da janela (sem IME no Win32, `EnableSecureEventInput` no macOS).
use crate::labels::labels;
use super::input::Input;
use super::password_state::{PasswordState, Strength};
use crate::anim::Transition;
use crate::color::Color;
use crate::components::basic::Component;
use crate::components::overlay::common::{sub, Lens};
use crate::components::overlay::Tooltip;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, Element, ElementId};
use crate::style::{pct, Length, Styled};
use crate::theme::Theme;
use std::borrow::Cow;
use std::rc::Rc;

/// Placeholder de senha salva em português (a senha em si nunca vem para o campo). O campo usa
/// `Labels::saved_password`, que segue o idioma.
pub const SAVED_PLACEHOLDER: &str = "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}  (salva)";

type StrengthFn = Rc<dyn Fn(&str) -> Strength>;
type ActionFn<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;
type TextFn<V> = Rc<dyn Fn(&mut V, &str, &mut EventCx)>;

/// Campo de senha. O `PasswordState` mora na view; `lens` diz onde.
///
/// ```ignore
/// PasswordInput::new("senha", &self.senha, |v: &mut Login| &mut v.senha)
///     .strength(Strength::estimate)
///     .on_submit(|v, senha, cx| v.entrar(senha, cx))
///     .render(cx)
/// ```
pub struct PasswordInput<'a, V> {
    id: ElementId,
    state: &'a PasswordState,
    lens: Lens<V, PasswordState>,
    placeholder: Option<Cow<'static, str>>,
    width: Length,
    disabled: bool,
    invalid: bool,
    remask_on_blur: bool,
    saved: bool,
    strength: Option<StrengthFn>,
    on_forget: Option<ActionFn<V>>,
    on_change: Option<TextFn<V>>,
    on_submit: Option<TextFn<V>>,
}

impl<'a, V: 'static> PasswordInput<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a PasswordState, lens: impl Fn(&mut V) -> &mut PasswordState + 'static) -> Self {
        Self {
            id: id.into(),
            state,
            lens: Rc::new(lens),
            placeholder: None,
            width: pct(100.0),
            disabled: false,
            invalid: false,
            remask_on_blur: true,
            saved: false,
            strength: None,
            on_forget: None,
            on_change: None,
            on_submit: None,
        }
    }

    pub fn placeholder(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// Largura (padrão: 100% do pai).
    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Estado de erro: borda e anel `destructive` (combine com `PasswordState::shake`).
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Volta a mascarar quando o foco sai do campo (padrão `true`).
    pub fn remask_on_blur(mut self, on: bool) -> Self {
        self.remask_on_blur = on;
        self
    }

    /// Há senha salva: campo vazio mostra `••••••••  (salva)` e o botão Esquecer;
    /// digitar substitui.
    pub fn saved(mut self, saved: bool) -> Self {
        self.saved = saved;
        self
    }

    /// Barra de força de 4 segmentos calculada por `f` (ex.: `Strength::estimate`).
    pub fn strength(mut self, f: impl Fn(&str) -> Strength + 'static) -> Self {
        self.strength = Some(Rc::new(f));
        self
    }

    /// Botão Esquecer (com `.saved(true)` e campo vazio).
    pub fn on_forget(mut self, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        self.on_forget = Some(Rc::new(f));
        self
    }

    pub fn on_change(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn on_submit(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }
}

/// Cor da barra de força por nível.
pub(crate) fn strength_color(t: &Theme, s: Strength) -> Color {
    match s {
        Strength::Empty => t.muted,
        Strength::Weak => t.destructive,
        Strength::Fair => t.warning,
        Strength::Good => t.info,
        Strength::Strong => t.success,
    }
}

/// Botãozinho de ícone sobreposto ao campo (olho, Esquecer).
fn icon_button<V: 'static>(id: ElementId, icon: &'static str, fg: Color, hover: Color, disabled: bool, f: ActionFn<V>) -> Element<V> {
    let e = div()
        .track_focus(id)
        .w(24.0)
        .h(24.0)
        .rounded(4.0)
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(crate::icon::icon(icon).size(14.0).text_color(fg))
        .on_click(move |v, _, cx| f(v, cx));
    super::style::disabled_look(e, disabled)
}

impl<V: 'static> Component<V> for PasswordInput<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let id = self.id;
        let st = self.state;
        let (eye_id, forget_id) = (sub(id, "olho"), sub(id, "esquecer"));
        let focused = cx.is_focused(id) || cx.is_focused(eye_id);
        // Sem foco: volta a mascarar e esquece o Caps Lock (reconsulta no próximo foco).
        if !focused {
            if self.remask_on_blur && st.revealed.get() {
                st.revealed.set(false);
            }
            st.caps.set(None);
        } else if st.caps.get().is_none() {
            st.caps.set(Some(crate::gfx::caps_lock()));
        }
        let revealed = st.revealed.get();
        let caps = focused && st.caps_lock();
        let saved_empty = self.saved && st.is_empty();
        let theme = cx.theme().clone();

        // Tremida: spring amortecido enquanto ativo; em repouso, nenhum frame extra.
        let (mut dx, shaking) = st.shake_now(cx.now());
        if cx.reduce_motion() {
            dx = 0.0;
        } else if shaking {
            cx.request_animation_frame();
        }

        let lens = self.lens.clone();
        let mut field = Input::new(id, &st.input, move |v: &mut V| &mut lens(v).input)
            .width(pct(100.0))
            .disabled(self.disabled)
            .invalid(self.invalid);
        if !revealed {
            field = field.password();
        }
        let n_buttons = 1 + usize::from(caps) + usize::from(saved_empty && self.on_forget.is_some());
        field = field.pad_right(8.0 + 26.0 * n_buttons as f32);
        let placeholder = if saved_empty { Some(Cow::Borrowed(labels().saved_password)) } else { self.placeholder };
        if let Some(p) = placeholder {
            field = field.placeholder(p);
        }
        if let Some(f) = self.on_change {
            field = field.on_change(move |v, t, cx| f(v, t, cx));
        }
        if let Some(f) = self.on_submit {
            field = field.on_submit(move |v, t, cx| f(v, t, cx));
        }
        let lens = self.lens.clone();
        field = field.on_key_hook(Rc::new(move |v: &mut V, ev: &crate::input::KeyEvent, cx: &mut EventCx| {
            if lens(v).note_caps(ev.mods.caps_lock) {
                cx.notify();
            }
        }));
        let field = field.render(cx);

        let mut suffix = div().flex_row().items_center().gap(2.0);
        if caps {
            let ic = div().w(24.0).h(24.0).items_center().justify_center().child(crate::icon::icon("arrow-big-up").size(14.0).text_color(theme.warning));
            let lens = self.lens.clone();
            let tip = Tooltip::new(sub(id, "caps"), &st.caps_tip, move |v: &mut V| &mut lens(v).caps_tip, ic, labels().caps_lock_on).render(cx);
            suffix = suffix.child(tip);
        }
        if let (true, Some(f)) = (saved_empty, self.on_forget) {
            suffix = suffix.child(icon_button(forget_id, "x", theme.muted_foreground, theme.accent, self.disabled, f));
        }
        let lens = self.lens.clone();
        let toggle: ActionFn<V> = Rc::new(move |v, cx| {
            lens(v).toggle_revealed();
            cx.focus(id); // continua digitando no campo
            cx.notify();
        });
        let eye = if revealed { "eye-off" } else { "eye" };
        suffix = suffix.child(icon_button(eye_id, eye, theme.muted_foreground, theme.accent, self.disabled, toggle));

        let row = div().relative().w(pct(100.0)).child(field).child(div().absolute().right(6.0).top(0.0).bottom(0.0).items_center().child(suffix));
        let mut col = div().flex_col().gap(6.0).w(self.width).flex_shrink_0().translate_x(dx).child(row);
        if let Some(f) = self.strength {
            let s = f(st.text());
            let color = cx.animate_value(sub(id, "forca"), strength_color(&theme, s), Transition::ms(200));
            let mut bar = div().flex_row().gap(4.0).w(pct(100.0)).h(4.0);
            for i in 0..4 {
                let c = if i < s.level() { color } else { theme.muted };
                bar = bar.child(div().flex_1().h(4.0).rounded(2.0).bg(c));
            }
            col = col.child(bar);
        }
        col
    }
}

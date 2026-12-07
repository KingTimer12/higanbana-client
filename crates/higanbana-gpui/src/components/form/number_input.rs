//! NumberInput: campo numérico com botões −/+, setas (Shift ×10) e roda do mouse com foco.
//! O texto inválido ou fora da faixa volta ao último valor válido quando o campo perde o foco.
use super::input::Input;
use super::number_value::NumberRange;
use super::style::disabled_look;
use crate::components::basic::Component;
use crate::components::overlay::common::sub;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, Element, ElementId};
use crate::input::Key;
use crate::style::{pct, Length, Styled};
use crate::text_input::TextInputState;
use std::cell::RefCell;
use std::rc::Rc;

/// Estado na view: o valor válido e o texto do campo.
///
/// O texto fica num `RefCell` porque o render o devolve ao valor quando o campo
/// está sem foco (assim o texto inválido "reverte no blur").
#[derive(Debug, Default)]
pub struct NumberState {
    input: RefCell<TextInputState>,
    value: f64,
}

impl NumberState {
    pub fn new(value: f64) -> Self {
        Self { input: RefCell::new(TextInputState::with_text(format!("{value}"))), value }
    }

    /// Último valor válido (já limitado à faixa).
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Troca o valor e o texto.
    pub fn set_value(&mut self, v: f64) {
        self.value = v;
        self.input.get_mut().set_text(format!("{v}"));
    }

    /// Texto atual do campo (pode estar inválido enquanto há foco).
    pub fn text(&self) -> String {
        self.input.borrow().text().to_owned()
    }

    pub(crate) fn input_mut(&mut self) -> &mut TextInputState {
        self.input.get_mut()
    }
}

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut NumberState>;
type ChangeFn<V> = Rc<dyn Fn(&mut V, f64, &mut EventCx)>;

/// `NumberInput::new("qtd", &v.qtd, |v: &mut App| &mut v.qtd).range(0.0, 10.0).on_change(..)`.
pub struct NumberInput<'a, V> {
    id: ElementId,
    state: &'a NumberState,
    lens: Lens<V>,
    range: NumberRange,
    width: Length,
    placeholder: Option<&'static str>,
    disabled: bool,
    invalid: bool,
    on_change: Option<ChangeFn<V>>,
}

/// Lente do campo de texto dentro do estado.
fn text_lens<V>(l: Lens<V>) -> impl Fn(&mut V) -> &mut TextInputState + Clone {
    move |v| l(v).input_mut()
}

/// Aplica `v` ao estado e avisa se mudou.
fn commit<V>(v: &mut V, lens: &Lens<V>, x: f64, rewrite: Option<&NumberRange>, change: &Option<ChangeFn<V>>, cx: &mut EventCx) {
    let s = lens(v);
    let changed = s.value != x;
    s.value = x;
    if let Some(r) = rewrite {
        s.input.get_mut().set_text(r.format(x));
    }
    cx.notify();
    if changed && let Some(f) = change {
        f(v, x, cx);
    }
}

impl<'a, V: 'static> NumberInput<'a, V> {
    pub fn new(id: impl Into<ElementId>, state: &'a NumberState, lens: impl Fn(&mut V) -> &mut NumberState + 'static) -> Self {
        Self {
            id: id.into(),
            state,
            lens: Rc::new(lens),
            range: NumberRange::default(),
            width: pct(100.0),
            placeholder: None,
            disabled: false,
            invalid: false,
            on_change: None,
        }
    }

    /// Faixa `[min, max]` (padrão: sem limite).
    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.range.min = min;
        self.range.max = max;
        self
    }

    /// Passo das setas, roda e botões (padrão 1; Shift ×10).
    pub fn step(mut self, step: f64) -> Self {
        self.range.step = step;
        self
    }

    /// Casas decimais (padrão 0).
    pub fn decimals(mut self, n: usize) -> Self {
        self.range.decimals = n;
        self
    }

    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }

    pub fn placeholder(mut self, p: &'static str) -> Self {
        self.placeholder = Some(p);
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    /// Borda de erro (ex.: o `Field` tem `error`).
    pub fn invalid(mut self, i: bool) -> Self {
        self.invalid = i;
        self
    }

    /// Chamado com o valor novo (válido e limitado) a cada mudança.
    pub fn on_change(mut self, f: impl Fn(&mut V, f64, &mut EventCx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Id do botão "−" (`dir < 0`) ou "+".
    pub fn button_id(id: impl Into<ElementId>, dir: i32) -> ElementId {
        sub(id.into(), if dir < 0 { "menos" } else { "mais" })
    }
}

impl<V: 'static> Component<V> for NumberInput<'_, V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let (id, range, st) = (self.id, self.range, self.state);
        let focused = cx.is_focused(id);
        // Sem foco: o texto volta ao valor válido (reverte o que não deu para ler).
        if !focused {
            let want = range.format(st.value);
            let mut input = st.input.borrow_mut();
            if input.text() != want {
                input.set_text(want);
            }
        }
        let t = cx.theme();
        let (lens, change) = (self.lens.clone(), self.on_change.clone());
        let field_lens = text_lens(self.lens.clone());
        let mut field = {
            let guard = st.input.borrow();
            let mut i = Input::new(id, &guard, field_lens)
                .width(pct(100.0))
                .invalid(self.invalid)
                .disabled(self.disabled)
                .pad_right(64.0)
                .on_change(move |v, text, cx| {
                    if let Some(x) = range.parse(text) {
                        commit(v, &lens, x, None, &change, cx);
                    }
                });
            if let Some(p) = self.placeholder {
                i = i.placeholder(p);
            }
            i.render(cx)
        };
        // Setas antes da edição (o campo usaria Cima/Baixo como Home/End).
        let (lens, change) = (self.lens.clone(), self.on_change.clone());
        let edit = field.interact().on_key_down.take();
        field = field.on_key_down(move |v, ev, cx| {
            let dir = match ev.key {
                Key::Up => 1,
                Key::Down => -1,
                _ => 0,
            };
            if dir != 0 {
                let n = if ev.mods.shift { dir * 10 } else { dir };
                let x = range.step_by(lens(v).value, n);
                commit(v, &lens, x, Some(&range), &change, cx);
                cx.stop_propagation();
                return;
            }
            if let Some(h) = &edit {
                h(v, ev, cx);
            }
        });
        // Roda só com foco: sem foco a roda rola a página normalmente.
        if focused && !self.disabled {
            let (lens, change) = (self.lens.clone(), self.on_change.clone());
            field = field.on_wheel(move |v, d, mods, cx| {
                if d.y == 0.0 {
                    return;
                }
                let dir = if d.y > 0.0 { 1 } else { -1 };
                let x = range.step_by(lens(v).value, if mods.shift { dir * 10 } else { dir });
                commit(v, &lens, x, Some(&range), &change, cx);
                cx.stop_propagation();
            });
        }
        let button = |dir: i32| {
            let (lens, change) = (self.lens.clone(), self.on_change.clone());
            let at_end = if dir < 0 { st.value <= range.min } else { st.value >= range.max };
            let (fg, hover) = (t.muted_foreground, t.accent);
            let b = div()
                .id(Self::button_id(id, dir))
                .size(24.0)
                .items_center()
                .justify_center()
                .rounded(t.radius - 4.0)
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(crate::icon::icon(if dir < 0 { "minus" } else { "plus" }).size(14.0).text_color(fg))
                .on_click(move |v: &mut V, ev, cx| {
                    let n = if ev.mods.shift { dir * 10 } else { dir };
                    let x = range.step_by(lens(v).value, n);
                    commit(v, &lens, x, Some(&range), &change, cx);
                });
            disabled_look(b, self.disabled || at_end)
        };
        let buttons = div().absolute().right(6.0).top(0.0).bottom(0.0).items_center().gap(2.0).child(button(-1)).child(button(1));
        div().relative().w(self.width).flex_shrink_0().child(field).child(buttons)
    }
}

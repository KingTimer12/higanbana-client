//! FileField: caminho de arquivo num `Input` + botão "Procurar…" que chama o app
//! (ele abre o seletor do SO e grava o caminho). Soltar arquivo do SO fica para a F3.
use super::input::Input;
use crate::components::basic::{Button, Component};
use crate::components::overlay::common::sub;
use crate::components::Variant;
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, Element, ElementId};
use crate::style::{pct, Length, Styled};
use crate::text_input::TextInputState;
use std::borrow::Cow;
use std::rc::Rc;

type BrowseFn<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;
type EditFn<V> = Rc<dyn Fn(&mut V, &str, &mut EventCx)>;

/// `FileField::new("cert", &v.cert, |v: &mut App| &mut v.cert).on_browse(|v, cx| v.escolher(cx))`.
pub struct FileField<'a, V, L> {
    id: ElementId,
    state: &'a TextInputState,
    lens: L,
    placeholder: Option<Cow<'static, str>>,
    button: Cow<'static, str>,
    width: Length,
    disabled: bool,
    invalid: bool,
    on_browse: Option<BrowseFn<V>>,
    on_change: Option<EditFn<V>>,
}

impl<'a, V: 'static, L> FileField<'a, V, L>
where
    L: Fn(&mut V) -> &mut TextInputState + Clone + 'static,
{
    pub fn new(id: impl Into<ElementId>, state: &'a TextInputState, lens: L) -> Self {
        Self {
            id: id.into(),
            state,
            lens,
            placeholder: None,
            button: Cow::Borrowed("Procurar…"),
            width: pct(100.0),
            disabled: false,
            invalid: false,
            on_browse: None,
            on_change: None,
        }
    }

    pub fn placeholder(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(p.into());
        self
    }

    /// Rótulo do botão (padrão "Procurar…").
    pub fn button_label(mut self, l: impl Into<Cow<'static, str>>) -> Self {
        self.button = l.into();
        self
    }

    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    pub fn invalid(mut self, i: bool) -> Self {
        self.invalid = i;
        self
    }

    /// Clique no botão: o app abre o seletor de arquivo e grava o caminho no estado.
    pub fn on_browse(mut self, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        self.on_browse = Some(Rc::new(f));
        self
    }

    /// Caminho editado à mão.
    pub fn on_change(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Id do botão "Procurar…".
    pub fn browse_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "procurar")
    }
}

impl<V: 'static, L> Component<V> for FileField<'_, V, L>
where
    L: Fn(&mut V) -> &mut TextInputState + Clone + 'static,
{
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let mut input = Input::new(self.id, self.state, self.lens).invalid(self.invalid).disabled(self.disabled);
        if let Some(p) = self.placeholder {
            input = input.placeholder(p);
        }
        if let Some(f) = self.on_change {
            input = input.on_change(move |v, t, cx| f(v, t, cx));
        }
        let input = div().flex_1().min_w(0.0).child(input.render(cx));
        let browse = self.on_browse;
        let fg = cx.theme().muted_foreground;
        let button = Button::new(Self::browse_id(self.id), self.button)
            .variant(Variant::Outline)
            .icon(crate::icon::icon("folder-open").size(14.0).text_color(fg))
            .disabled(self.disabled)
            .on_click(move |v: &mut V, _, cx| {
                if let Some(f) = &browse {
                    f(v, cx);
                }
            })
            .render(cx);
        div().w(self.width).gap(8.0).items_center().child(input).child(div().flex_shrink_0().child(button))
    }
}

//! ConfirmDialog: pergunta curta de sim/não sobre um [`Dialog`] `Sm`, com botão
//! destrutivo e, opcional, a caixa "Não perguntar de novo" cujo valor chega ao callback.
use crate::labels::labels;
use super::common::{sub, OnChange};
use super::dialog::{Dialog, DialogSize};
use crate::components::basic::{Button, Component};
use crate::components::form::Checkbox;
use crate::components::Variant;
use crate::cx::{EventCx, RenderCx};
use crate::element::{text, Element, ElementId};
use crate::style::Styled;
use std::borrow::Cow;
use std::rc::Rc;

/// `ConfirmDialog::new("apagar", open).title("Apagar?").text("Sem volta.").on_confirm(..)`.
/// A view guarda `open` e, se usar, o `dont_ask_again` (controlado).
pub struct ConfirmDialog<V> {
    id: ElementId,
    open: bool,
    title: Cow<'static, str>,
    text: Option<Cow<'static, str>>,
    confirm_label: Cow<'static, str>,
    cancel_label: Cow<'static, str>,
    destructive: bool,
    busy: bool,
    dont_ask_again: Option<bool>,
    dont_ask_label: Cow<'static, str>,
    initial_focus: Option<ElementId>,
    on_dont_ask_again: Option<OnChange<V, bool>>,
    on_confirm: Option<OnChange<V, Option<bool>>>,
    on_cancel: Option<OnChange<V, Option<bool>>>,
}

impl<V: 'static> ConfirmDialog<V> {
    pub fn new(id: impl Into<ElementId>, open: bool) -> Self {
        Self {
            id: id.into(),
            open,
            title: labels().confirm_title.into(),
            text: None,
            confirm_label: labels().confirm.into(),
            cancel_label: labels().cancel.into(),
            destructive: true,
            busy: false,
            dont_ask_again: None,
            dont_ask_label: labels().dont_ask_again.into(),
            initial_focus: None,
            on_dont_ask_again: None,
            on_confirm: None,
            on_cancel: None,
        }
    }

    /// Id do botão de confirmar.
    pub fn confirm_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "confirmar")
    }

    /// Id do botão de cancelar.
    pub fn cancel_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "cancelar")
    }

    /// Id da caixa "Não perguntar de novo".
    pub fn dont_ask_id(id: impl Into<ElementId>) -> ElementId {
        sub(id.into(), "nao-perguntar")
    }

    pub fn title(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.title = t.into();
        self
    }

    /// Explicação abaixo do título.
    pub fn text(mut self, t: impl Into<Cow<'static, str>>) -> Self {
        self.text = Some(t.into());
        self
    }

    /// Rótulos dos botões (padrão "Confirmar" / "Cancelar").
    pub fn labels(mut self, confirm: impl Into<Cow<'static, str>>, cancel: impl Into<Cow<'static, str>>) -> Self {
        self.confirm_label = confirm.into();
        self.cancel_label = cancel.into();
        self
    }

    /// Botão de confirmar vermelho (`Variant::Destructive`, padrão) ou primário comum.
    pub fn destructive(mut self, d: bool) -> Self {
        self.destructive = d;
        self
    }

    /// Foco ao abrir: ver [`Dialog::initial_focus`]. Ex.: `ConfirmDialog::<V>::cancel_id(id)`.
    pub fn initial_focus(mut self, id: impl Into<ElementId>) -> Self {
        self.initial_focus = Some(id.into());
        self
    }

    /// Ocupado: ver [`Dialog::busy`].
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    /// `Some(marcada)` mostra a caixa "Não perguntar de novo"; `None` esconde.
    pub fn dont_ask_again(mut self, v: Option<bool>) -> Self {
        self.dont_ask_again = v;
        self
    }

    /// Rótulo da caixa "Não perguntar de novo".
    pub fn dont_ask_label(mut self, l: impl Into<Cow<'static, str>>) -> Self {
        self.dont_ask_label = l.into();
        self
    }

    /// A caixa mudou (a view guarda o novo valor e o devolve em `dont_ask_again`).
    pub fn on_dont_ask_again(mut self, f: impl Fn(&mut V, bool, &mut EventCx) + 'static) -> Self {
        self.on_dont_ask_again = Some(Rc::new(f));
        self
    }

    /// Confirmado; recebe o valor da caixa (`None` se ela não aparece). Não fecha sozinho:
    /// a view fecha (ou liga `busy` e fecha ao terminar).
    pub fn on_confirm(mut self, f: impl Fn(&mut V, Option<bool>, &mut EventCx) + 'static) -> Self {
        self.on_confirm = Some(Rc::new(f));
        self
    }

    /// Cancelado (botão, "×", Escape ou clique fora); a view deve fechar.
    pub fn on_cancel(mut self, f: impl Fn(&mut V, Option<bool>, &mut EventCx) + 'static) -> Self {
        self.on_cancel = Some(Rc::new(f));
        self
    }
}

impl<V: 'static> Component<V> for ConfirmDialog<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let id = self.id;
        let dont = self.dont_ask_again;
        let theme = cx.theme();
        let cancel = self.on_cancel;
        let cancel = move |v: &mut V, cx: &mut EventCx| {
            if let Some(f) = &cancel {
                f(v, dont, cx);
            }
            cx.notify();
        };
        let confirm = self.on_confirm;
        let variant = if self.destructive { Variant::Destructive } else { Variant::Default };
        let cancel_btn = {
            let cancel = cancel.clone();
            Button::new(Self::cancel_id(id), self.cancel_label).variant(Variant::Outline).on_click(move |v, _, cx| cancel(v, cx))
        };
        let confirm_btn = Button::new(Self::confirm_id(id), self.confirm_label).variant(variant).on_click(move |v, _, cx| {
            if let Some(f) = &confirm {
                f(v, dont, cx);
            }
            cx.notify();
        });
        let mut d = Dialog::new(id, self.open)
            .size(DialogSize::Sm)
            .title(self.title)
            .busy(self.busy)
            .cancel(cancel_btn)
            .primary(confirm_btn)
            .on_open_change(move |v, _, cx| cancel(v, cx));
        if let Some(f) = self.initial_focus {
            d = d.initial_focus(f);
        }
        if let Some(t) = self.text {
            d = d.child(text(t).text_color(theme.muted_foreground));
        }
        if let Some(on) = dont {
            let f = self.on_dont_ask_again;
            let cb = Checkbox::new(Self::dont_ask_id(id), on).label(self.dont_ask_label).disabled(self.busy).on_change(move |v, b, cx| {
                if let Some(f) = &f {
                    f(v, b, cx);
                }
            });
            d = d.child(cb.render(cx));
        }
        d.render(cx)
    }
}

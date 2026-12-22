//! ShortcutRecorder: campo que grava o próximo atalho (com modificador, ou F1..F24) e o mostra
//! com `Kbd`. Enquanto grava, recebe até as combinações ligadas em `App::bind`.
//! Clique ou Enter/Espaço começa a gravar; Escape cancela; Backspace/Delete limpa. Um atalho
//! que já está em `taken` chama `on_conflict` e não muda o valor.
use crate::labels::labels;
use super::shortcut_state::{find_conflict, RecordOutcome, ShortcutRecorderState};
use crate::components::basic::{focus_ring, Component, Kbd};
use crate::cx::{EventCx, RenderCx};
use crate::element::{div, text, Element, ElementId};
use crate::gfx::CursorStyle;
use crate::input::Keystroke;
use crate::style::Styled;
use std::borrow::Cow;
use std::rc::Rc;

type Lens<V> = Rc<dyn Fn(&mut V) -> &mut ShortcutRecorderState>;
type ChangeHandler<V> = Rc<dyn Fn(&mut V, Option<Keystroke>, &mut EventCx)>;
type ConflictHandler<V> = Rc<dyn Fn(&mut V, Keystroke, usize, &mut EventCx)>;

/// `ShortcutRecorder::new("atalho", &self.rec, |v: &mut App| &mut v.rec).taken(usados).on_conflict(..)`.
pub struct ShortcutRecorder<V> {
    id: ElementId,
    state: ShortcutRecorderState,
    lens: Lens<V>,
    placeholder: Cow<'static, str>,
    prompt: Cow<'static, str>,
    taken: Rc<[Keystroke]>,
    width: f32,
    disabled: bool,
    on_change: Option<ChangeHandler<V>>,
    on_conflict: Option<ConflictHandler<V>>,
}

impl<V: 'static> ShortcutRecorder<V> {
    pub fn new(id: impl Into<ElementId>, state: &ShortcutRecorderState, lens: impl Fn(&mut V) -> &mut ShortcutRecorderState + 'static) -> Self {
        Self {
            id: id.into(),
            state: *state,
            lens: Rc::new(lens),
            placeholder: labels().shortcut_none.into(),
            prompt: labels().shortcut_prompt.into(),
            taken: Rc::from(Vec::new()),
            width: 200.0,
            disabled: false,
            on_change: None,
            on_conflict: None,
        }
    }

    /// Texto sem atalho (padrão `Nenhum`).
    pub fn placeholder(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = p.into();
        self
    }

    /// Texto enquanto grava (padrão `Pressione o atalho…`).
    pub fn prompt(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.prompt = p.into();
        self
    }

    /// Atalhos já em uso: gravar um deles chama `on_conflict` em vez de `on_change`.
    pub fn taken(mut self, taken: impl IntoIterator<Item = Keystroke>) -> Self {
        self.taken = taken.into_iter().collect();
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }

    pub fn disabled(mut self, d: bool) -> Self {
        self.disabled = d;
        self
    }

    /// Valor novo (`None` = limpo). O estado já foi atualizado.
    pub fn on_change(mut self, f: impl Fn(&mut V, Option<Keystroke>, &mut EventCx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Atalho gravado que já está em `taken` (índice nele); o valor não muda.
    pub fn on_conflict(mut self, f: impl Fn(&mut V, Keystroke, usize, &mut EventCx) + 'static) -> Self {
        self.on_conflict = Some(Rc::new(f));
        self
    }
}

impl<V: 'static> Component<V> for ShortcutRecorder<V> {
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let id = self.id;
        let active = self.state.recording && cx.is_focused(id);
        let content: Element<V> = match (active, self.state.value) {
            (true, _) => text(self.prompt).text_color(t.muted_foreground),
            (false, Some(ks)) => Kbd::keystroke(&ks).outline().render(cx),
            (false, None) => text(self.placeholder).text_color(t.muted_foreground),
        };
        let ring = t.ring;
        let mut e = div()
            .track_focus(id)
            .items_center()
            .gap(6.0)
            .h(32.0)
            .w(self.width)
            .px(12.0)
            .rounded(t.radius)
            .border(1.0, if active { t.ring } else { t.input })
            .bg(t.background)
            .text_size(t.typography.sm)
            .whitespace_nowrap()
            .child(content);
        if self.disabled {
            return e.opacity(0.5).cursor(CursorStyle::NotAllowed).disabled(true);
        }
        if active || cx.focus().visible {
            e = e.focus(move |s| focus_ring(s, ring));
        }
        let lens = self.lens.clone();
        e = e.cursor_pointer().on_click(move |v: &mut V, _, cx| {
            lens(v).start();
            cx.focus(id);
            cx.notify();
        });
        if active {
            // Gravando, toda tecla é do campo: nenhum atalho da janela dispara no meio.
            e = e.claim_keys(|_| true);
        }
        let (lens, taken, change, conflict) = (self.lens, self.taken, self.on_change, self.on_conflict);
        e.on_key_down(move |v: &mut V, ev, cx| {
            let st = lens(v);
            let was_recording = st.recording;
            let out = st.handle_key(ev, cfg!(target_os = "macos"));
            match out {
                RecordOutcome::Ignored if !was_recording => return,
                RecordOutcome::Recorded(ks) => match find_conflict(&taken, &ks) {
                    Some(i) => {
                        if let Some(f) = &conflict {
                            f(v, ks, i, cx);
                        }
                    }
                    None => {
                        st.set(Some(ks));
                        if let Some(f) = &change {
                            f(v, Some(ks), cx);
                        }
                    }
                },
                RecordOutcome::Cleared => {
                    if let Some(f) = &change {
                        f(v, None, cx);
                    }
                }
                _ => {}
            }
            cx.stop_propagation();
            cx.notify();
        })
    }
}

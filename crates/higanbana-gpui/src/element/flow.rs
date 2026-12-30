//! Elemento de texto com quebra de linha e várias linhas: a base da `TextArea` (texto
//! simples) e do `RichEditor` (blocos e estilos). Pinta o `RichTextState`, rola sozinho
//! na vertical e edita o estado da view por uma lente, como o `text_field`.
use super::{element, Element, ElementId, Kind};
use crate::color::Color;
use crate::cx::EventCx;
use crate::input::KeyEvent;
use crate::gfx::CursorStyle;
use crate::rich::layout::FlowSettings;
use crate::rich::{Doc, FlowView, RichTextState};
use crate::style::{Overflow, Styled};
use crate::text_input::SystemClipboard;
use crate::theme::Theme;
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

/// Cores do texto fluido.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlowColors {
    pub text: Color,
    pub placeholder: Color,
    pub selection: Color,
    pub caret: Color,
    pub link: Color,
    /// Fundo do código em linha.
    pub code_bg: Color,
    /// Fundo dos blocos de código.
    pub code_block_bg: Color,
    pub quote_bar: Color,
    pub quote_text: Color,
    /// Marcadores e números das listas.
    pub marker: Color,
    /// Borda da caixa de tarefa; marcada usa `checked`.
    pub checkbox: Color,
    pub checked: Color,
    /// Texto de tarefa concluída.
    pub done_text: Color,
    pub scrollbar: Color,
}

impl FlowColors {
    pub fn from_theme(t: &Theme) -> Self {
        Self {
            text: t.foreground,
            placeholder: t.muted_foreground,
            selection: t.primary.alpha(0.3),
            caret: t.foreground,
            link: t.link,
            code_bg: t.muted.alpha(if t.dark { 0.9 } else { 1.0 }),
            code_block_bg: t.muted.alpha(if t.dark { 0.6 } else { 0.7 }),
            quote_bar: t.border,
            quote_text: t.muted_foreground,
            marker: t.muted_foreground,
            checkbox: t.input,
            checked: t.primary,
            done_text: t.muted_foreground,
            scrollbar: t.scrollbar_thumb,
        }
    }
}

impl Default for FlowColors {
    fn default() -> Self {
        Self::from_theme(&Theme::dark())
    }
}

/// Cópia leve do estado para medir e pintar.
pub(crate) struct FlowData {
    pub doc: Rc<Doc>,
    pub caret: usize,
    pub anchor: usize,
    pub epoch: Instant,
    pub placeholder: Cow<'static, str>,
    pub colors: FlowColors,
    pub settings: FlowSettings,
    /// Margem interna (x, y).
    pub padding: (f32, f32),
    /// Altura mínima e máxima em linhas (sem altura definida no estilo).
    pub min_lines: Option<u32>,
    pub max_lines: Option<u32>,
    pub view: Rc<RefCell<FlowView>>,
    /// Texto só selecionável (`SelectableText`): sem cursor, na cor herdada e na largura do texto.
    pub selectable: Option<super::selectable::Shared>,
}

/// Texto de várias linhas com quebra, ligado a `state` (lido agora) e a `lens`.
/// `rich = false` é a text area (tudo no estilo herdado); `true`, o editor rico.
/// Sem altura definida cresce com o texto (veja `.min_lines`/`.max_lines`).
pub fn flow_view<V: 'static>(
    id: impl Into<ElementId>,
    state: &RichTextState,
    lens: impl Fn(&mut V) -> &mut RichTextState + Clone + 'static,
    rich: bool,
) -> Element<V> {
    let data = FlowData {
        doc: state.doc.clone(),
        caret: state.caret(),
        anchor: state.anchor(),
        epoch: state.epoch(),
        placeholder: state.placeholder.clone(),
        colors: FlowColors::default(),
        settings: FlowSettings { rich, ..FlowSettings::default() },
        padding: (0.0, 0.0),
        min_lines: None,
        max_lines: None,
        view: state.view.clone(),
        selectable: None,
    };
    let mut e = element(Kind::Flow(Box::new(data)), Default::default());
    e.style.overflow = Overflow::Hidden;
    e.style.text.wrap = Some(true);
    attach_flow(e.track_focus(id).cursor(CursorStyle::Text), lens, rich, FlowHooks::default())
}

pub(crate) type FlowChangeFn<V> = Rc<dyn Fn(&mut V, &mut EventCx)>;
pub(crate) type FlowKeyFn<V> = Rc<dyn Fn(&mut V, &KeyEvent, &mut EventCx) -> bool>;
pub(crate) type FlowLinkFn<V> = Rc<dyn Fn(&mut V, &str, &mut EventCx)>;

/// Ganchos dos componentes por cima do teclado/mouse padrão.
pub(crate) struct FlowHooks<V> {
    /// Depois de qualquer evento que mudou o documento.
    pub change: Option<FlowChangeFn<V>>,
    /// Antes do padrão; `true` = tratou (para aí).
    pub key: Option<FlowKeyFn<V>>,
    /// Link clicado com Ctrl.
    pub link: Option<FlowLinkFn<V>>,
    /// Limite de caracteres imposto ao estado antes de cada edição.
    pub max_chars: Option<usize>,
}

impl<V> Default for FlowHooks<V> {
    fn default() -> Self {
        Self { change: None, key: None, link: None, max_chars: None }
    }
}

/// (Re)liga teclado e mouse de um `flow_view` com os ganchos dados.
pub(crate) fn attach_flow<V: 'static>(e: Element<V>, lens: impl Fn(&mut V) -> &mut RichTextState + Clone + 'static, rich: bool, hooks: FlowHooks<V>) -> Element<V> {
    let hooks = Rc::new(hooks);
    let (l1, l2, l3, l4, l5) = (lens.clone(), lens.clone(), lens.clone(), lens.clone(), lens);
    let (h1, h2, h3) = (hooks.clone(), hooks.clone(), hooks);
    // Avisa mudança se a versão do documento andou.
    fn changed<V>(h: &FlowHooks<V>, v: &mut V, before: u64, after: u64, cx: &mut EventCx) {
        if before != after
            && let Some(f) = &h.change {
                f(v, cx);
            }
    }
    e.on_key_down(move |v, ev, cx| {
        if let Some(f) = &h1.key {
            let before = l1(v).version();
            if f(v, ev, cx) {
                cx.stop_propagation();
                cx.notify();
                let after = l1(v).version();
                changed(&h1, v, before, after, cx);
                return;
            }
        }
        let s = l1(v);
        if h1.max_chars.is_some() {
            s.set_max_chars(h1.max_chars);
        }
        let before = s.version();
        if s.handle_key(ev, &mut SystemClipboard, rich).handled() {
            let after = s.version();
            cx.stop_propagation();
            cx.notify();
            changed(&h1, v, before, after, cx);
        }
    })
    .on_char(move |v, c, cx| {
        let s = l2(v);
        if h2.max_chars.is_some() {
            s.set_max_chars(h2.max_chars);
        }
        let before = s.version();
        if s.handle_char(c, rich).handled() {
            let after = s.version();
            cx.stop_propagation();
            cx.notify();
            changed(&h2, v, before, after, cx);
        }
    })
    .on_mouse_down(move |v, ev, cx| {
        let s = l3(v);
        let before = s.version();
        if rich
            && let Some(p) = s.todo_box_at(ev.position) {
                s.toggle_todo(p);
                let after = s.version();
                cx.notify();
                changed(&h3, v, before, after, cx);
                return;
            }
        let Some(i) = ev.text_index else { return };
        if rich && ev.mods.ctrl
            && let Some((_, url)) = s.link_at(i) {
                cx.notify();
                match &h3.link {
                    Some(f) => f(v, &url, cx),
                    None => l3(v).link_click = Some(url),
                }
                return;
            }
        s.set_caret(i, ev.mods.shift);
        cx.notify();
    })
    .on_mouse_move(move |v, ev, cx| {
        let Some(i) = ev.text_index.filter(|_| ev.pressed) else { return };
        let s = l4(v);
        if s.caret() != i {
            s.set_caret(i, true);
            cx.notify();
        }
    })
    .on_double_click(move |v, _, cx| {
        let s = l5(v);
        let at = s.caret();
        s.select_word_at(at);
        cx.notify();
    })
}

impl<V> Element<V> {
    fn flow(&mut self) -> Option<&mut FlowData> {
        match &mut self.kind {
            Kind::Flow(f) => Some(f),
            _ => None,
        }
    }

    /// Cores de um `flow_view`.
    pub fn flow_colors(mut self, c: FlowColors) -> Self {
        if let Some(d) = self.flow() {
            d.colors = c;
        }
        self
    }

    /// Margem interna do texto de um `flow_view` (a rolagem acontece dentro dela).
    pub fn flow_padding(mut self, x: f32, y: f32) -> Self {
        if let Some(d) = self.flow() {
            d.padding = (x.max(0.0), y.max(0.0));
        }
        self
    }

    /// Altura da linha em múltiplos da altura do texto (padrão 1.4).
    pub fn flow_line_height(mut self, k: f32) -> Self {
        if let Some(d) = self.flow() {
            d.settings.line_height = k.max(1.0);
        }
        self
    }

    /// Espaço entre parágrafos no modo rico (padrão 6).
    pub fn paragraph_gap(mut self, gap: f32) -> Self {
        if let Some(d) = self.flow() {
            d.settings.para_gap = gap.max(0.0);
        }
        self
    }

    /// Família monoespaçada do código.
    pub fn mono_font(mut self, family: impl Into<Rc<str>>) -> Self {
        if let Some(d) = self.flow() {
            d.settings.mono = family.into();
        }
        self
    }

    /// Altura mínima em linhas (sem altura definida).
    pub fn min_lines(mut self, n: u32) -> Self {
        if let Some(d) = self.flow() {
            d.min_lines = Some(n.max(1));
        }
        self
    }

    /// Altura máxima em linhas: passou disso, rola.
    pub fn max_lines_visible(mut self, n: u32) -> Self {
        if let Some(d) = self.flow() {
            d.max_lines = Some(n.max(1));
        }
        self
    }
}

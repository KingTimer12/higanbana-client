//! TextArea (shadcn): texto de várias linhas com quebra, que cresce com o conteúdo
//! entre `rows` e `max_rows` (depois rola), contador de caracteres, erro e envio por
//! Ctrl+Enter (ou Enter, com `submit_on_enter`, e Shift+Enter quebra a linha).
use crate::labels::labels;
use super::style::{disabled_look, ring};
use crate::color::Color;
use crate::components::basic::Component;
use crate::cx::{EventCx, RenderCx};
use crate::element::{attach_flow, Kind, div, flow_view, text, Element, ElementId, FlowColors, FlowHooks};
use crate::input::Key;
use crate::rich::RichTextState;
use crate::style::{pct, Length, Styled};
use std::borrow::Cow;
use std::rc::Rc;

type TextFn<V> = Rc<dyn Fn(&mut V, &str, &mut EventCx)>;

/// Área de texto estilizada. O `TextAreaState` mora na view; `lens` diz onde.
///
/// ```ignore
/// TextArea::new("bio", &self.bio, |v: &mut App| &mut v.bio)
///     .placeholder("Conte sobre você")
///     .rows(3)
///     .max_rows(8)
///     .max_length(280)
///     .render(cx)
/// ```
pub struct TextArea<'a, V, L> {
    id: ElementId,
    state: &'a RichTextState,
    lens: L,
    placeholder: Option<Cow<'static, str>>,
    width: Length,
    rows: u32,
    max_rows: Option<u32>,
    height: Option<f32>,
    disabled: bool,
    invalid: bool,
    max_length: Option<usize>,
    show_count: bool,
    change: Option<TextFn<V>>,
    submit: Option<TextFn<V>>,
    submit_on_enter: bool,
}

/// A tecla envia? Padrão: Ctrl+Enter. Com `on_enter`: Enter sem Shift (Shift+Enter quebra
/// a linha; Ctrl+Enter continua enviando).
pub fn is_submit_key(ev: &crate::input::KeyEvent, on_enter: bool) -> bool {
    ev.key == Key::Enter && (ev.mods.ctrl || (on_enter && !ev.mods.shift))
}

impl<'a, V: 'static, L> TextArea<'a, V, L>
where
    L: Fn(&mut V) -> &mut RichTextState + Clone + 'static,
{
    pub fn new(id: impl Into<ElementId>, state: &'a RichTextState, lens: L) -> Self {
        Self {
            id: id.into(),
            state,
            lens,
            placeholder: None,
            width: pct(100.0),
            rows: 3,
            max_rows: None,
            height: None,
            disabled: false,
            invalid: false,
            max_length: None,
            show_count: false,
            change: None,
            submit: None,
            submit_on_enter: false,
        }
    }

    /// Texto cinza com a área vazia (sobrepõe o do estado).
    pub fn placeholder(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// Largura (padrão: 100% do pai).
    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }

    /// Altura mínima em linhas (padrão 3).
    pub fn rows(mut self, n: u32) -> Self {
        self.rows = n.max(1);
        self
    }

    /// Cresce até `n` linhas; depois rola. Sem isso, cresce sem limite.
    pub fn max_rows(mut self, n: u32) -> Self {
        self.max_rows = Some(n.max(1));
        self
    }

    /// Altura fixa (ignora `rows`/`max_rows`); o texto rola dentro.
    pub fn height(mut self, h: f32) -> Self {
        self.height = Some(h);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Estado de erro: borda e anel na cor `destructive`.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Limite de caracteres (o excesso digitado/colado é cortado) e mostra o contador.
    pub fn max_length(mut self, n: usize) -> Self {
        self.max_length = Some(n);
        self.show_count = true;
        self
    }

    /// Mostra "n caracteres" (ou "n/máx") embaixo à direita.
    pub fn show_count(mut self, on: bool) -> Self {
        self.show_count = on;
        self
    }

    /// Chamado a cada edição, com o texto novo.
    pub fn on_change(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.change = Some(Rc::new(f));
        self
    }

    /// Enter envia (`on_submit`) e Shift+Enter quebra a linha, como num chat.
    pub fn submit_on_enter(mut self) -> Self {
        self.submit_on_enter = true;
        self
    }

    /// Chamado com Ctrl+Enter (Cmd+Enter no macOS), com o texto atual. Com o foco aqui, vence um
    /// atalho de `App::bind` com a mesma combinação.
    pub fn on_submit(mut self, f: impl Fn(&mut V, &str, &mut EventCx) + 'static) -> Self {
        self.submit = Some(Rc::new(f));
        self
    }
}

impl<V: 'static, L> Component<V> for TextArea<'_, V, L>
where
    L: Fn(&mut V) -> &mut RichTextState + Clone + 'static,
{
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let accent = if self.invalid { t.destructive } else { t.ring };
        let border = if self.invalid { t.destructive } else { t.input };
        let bg = if t.dark { t.input.alpha(0.3) } else { Color::TRANSPARENT };
        let lens = self.lens.clone();
        let max = self.max_length;
        let change = self.change.clone().map(|f| {
            let l = lens.clone();
            Rc::new(move |v: &mut V, cx: &mut EventCx| {
                let text = l(v).text().to_owned();
                f(v, &text, cx);
            }) as Rc<dyn Fn(&mut V, &mut EventCx)>
        });
        let on_enter = self.submit_on_enter;
        let key = self.submit.clone().map(|f| {
            let l = lens.clone();
            Rc::new(move |v: &mut V, ev: &crate::input::KeyEvent, cx: &mut EventCx| {
                if is_submit_key(ev, on_enter) {
                    let text = l(v).text().to_owned();
                    f(v, &text, cx);
                    return true;
                }
                false
            }) as Rc<dyn Fn(&mut V, &crate::input::KeyEvent, &mut EventCx) -> bool>
        });
        let mut colors = FlowColors::from_theme(t);
        colors.selection = t.primary.alpha(0.35);
        let mut field = flow_view(self.id, self.state, self.lens.clone(), false)
            .w(pct(100.0))
            .rounded(t.radius - 2.0)
            .border(1.0, border)
            .bg(bg)
            .text_size(t.typography.sm)
            .text_color(t.foreground)
            .flow_colors(colors)
            .flow_padding(12.0, 8.0)
            .flow_line_height(1.45)
            .focus(ring(accent))
            .when(self.invalid, |e| e.shadow(t.destructive.alpha(0.2), 3.0));
        field = match self.height {
            Some(h) => field.h(h),
            None => {
                let f = field.min_lines(self.rows);
                match self.max_rows {
                    Some(m) => f.max_lines_visible(m.max(self.rows)),
                    None => f,
                }
            }
        };
        if let (Some(p), Kind::Flow(d)) = (self.placeholder, &mut field.kind) {
            d.placeholder = p;
        }
        let sends = key.is_some();
        let field = attach_flow(field, self.lens, false, FlowHooks { change, key, link: None, max_chars: max })
            // Quem declara `on_submit` espera o Ctrl+Enter, mesmo que a janela também o use.
            .when(sends, |e| e.claim_keys(move |ev| is_submit_key(ev, on_enter)));
        let field = disabled_look(field, self.disabled);
        if !self.show_count {
            return div().w(self.width).flex_shrink_0().child(field);
        }
        let n = self.state.char_count();
        let label = match max {
            Some(m) => format!("{n}/{m}"),
            None => (labels().chars)(n),
        };
        let over = max.is_some_and(|m| n >= m);
        div()
            .w(self.width)
            .flex_shrink_0()
            .flex_col()
            .gap(4.0)
            .child(field)
            .child(
                div()
                    .flex_row()
                    .justify_end()
                    .text_size(t.typography.xs)
                    .text_color(if over { t.destructive } else { t.muted_foreground })
                    .child(text(label)),
            )
    }
}


//! Elemento editor de código: pinta o `CodeEditorState` (linhas visíveis, realce,
//! gutter, seleção, decorações e cursor) numa grade monoespaçada com rolagem própria.
//! Teclado e mouse editam o estado da view por uma lente, como o `text_field`.
use super::{element, Element, ElementId, Kind};
use crate::code::{CodeEditorState, Snapshot, SyntaxTheme};
use crate::color::Color;
use crate::gfx::CursorStyle;
use crate::style::{Overflow, Styled};
use crate::cx::services::AppClipboard;
use crate::theme::Theme;
use std::borrow::Cow;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

/// Família monoespaçada padrão ("Consolas" vira Menlo no macOS).
pub const CODE_FONT: &str = "Consolas";
/// Linhas por PageUp/PageDown quando o app não diz quantas cabem.
pub(crate) const DEFAULT_PAGE: usize = 20;

/// Cores do editor (o realce vem do `SyntaxTheme`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CodeColors {
    pub text: Color,
    pub gutter: Color,
    pub line_number: Color,
    pub line_number_active: Color,
    pub current_line: Color,
    pub selection: Color,
    pub caret: Color,
    pub placeholder: Color,
    pub scrollbar: Color,
    /// Guias verticais de indentação.
    pub indent_guide: Color,
    /// Pontos (espaços) e setas (tabs) do `show_whitespace`.
    pub whitespace: Color,
    /// Réguas verticais (`rulers`).
    pub ruler: Color,
}

impl CodeColors {
    pub fn from_theme(t: &Theme) -> Self {
        Self {
            text: t.foreground,
            gutter: Color::TRANSPARENT,
            line_number: t.muted_foreground.alpha(0.6),
            line_number_active: t.foreground,
            current_line: t.foreground.alpha(0.04),
            selection: t.primary.alpha(0.3),
            caret: t.foreground,
            placeholder: t.muted_foreground,
            scrollbar: t.scrollbar_thumb,
            indent_guide: t.foreground.alpha(0.08),
            whitespace: t.muted_foreground.alpha(0.45),
            ruler: t.foreground.alpha(0.07),
        }
    }
}

impl Default for CodeColors {
    fn default() -> Self {
        Self::from_theme(&Theme::dark())
    }
}

/// Como uma decoração aparece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecorationKind {
    /// Fundo atrás do texto (ocorrências da busca, par de parênteses).
    Background,
    /// Sublinhado (erros, avisos).
    Underline,
}

/// Trecho (bytes) marcado no editor.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoration {
    pub range: Range<usize>,
    pub color: Color,
    pub kind: DecorationKind,
}

impl Decoration {
    pub fn background(range: Range<usize>, color: Color) -> Self {
        Self { range, color, kind: DecorationKind::Background }
    }

    pub fn underline(range: Range<usize>, color: Color) -> Self {
        Self { range, color, kind: DecorationKind::Underline }
    }
}

/// Cópia leve do estado para pintar: o texto vem num `Rc` refeito só por edição.
pub(crate) struct CodeData {
    pub snap: Rc<Snapshot>,
    pub caret: usize,
    pub anchor: usize,
    pub epoch: Instant,
    pub tab: usize,
    pub placeholder: Cow<'static, str>,
    pub colors: CodeColors,
    pub syntax: Rc<SyntaxTheme>,
    pub decorations: Vec<Decoration>,
    pub gutter: bool,
    /// Altura da linha em múltiplos do tamanho da fonte.
    pub line_height: f32,
    /// Margem interna em volta do texto.
    pub padding: f32,
    pub indent_guides: bool,
    pub show_whitespace: bool,
    /// Colunas das réguas verticais.
    pub rulers: Vec<usize>,
    /// Marcas no gutter: (linha, cor), ordenadas por linha.
    pub line_markers: Vec<(usize, Color)>,
    /// x (janela) onde o gutter termina, escrito pela árvore a cada layout; os
    /// handlers de mouse usam para saber se o clique caiu nele.
    pub gutter_edge: Rc<Cell<f32>>,
    /// Rolagem até o cursor com easing (já resolvida contra `reduce_motion`).
    pub smooth: bool,
    /// Posição animada do cursor `(coluna, linha)` em células; `None` = no lugar exato.
    pub smooth_caret: Option<(f32, f32)>,
    /// Quebra as linhas na largura do editor.
    pub wrap: bool,
    /// Colunas da quebra, escritas pela árvore a cada layout (ver `WrapCols`).
    pub wrap_cols: Rc<Cell<usize>>,
}

/// Editor de código ligado a `state` (lido agora) e a `lens` (onde achar o estado
/// na view para editar). Focável pelo `id`; dê tamanho como a qualquer `div`.
/// Sem altura definida cresce com o texto.
///
/// ```ignore
/// code_view("sql", &self.sql, |v: &mut App| &mut v.sql).size_full().syntax(tema)
/// ```
pub fn code_view<V: 'static>(
    id: impl Into<ElementId>,
    state: &CodeEditorState,
    lens: impl Fn(&mut V) -> &mut CodeEditorState + Clone + 'static,
) -> Element<V> {
    let data = CodeData {
        snap: state.snapshot(),
        caret: state.caret(),
        anchor: state.anchor(),
        epoch: state.epoch(),
        tab: state.editor_config().tab_size,
        placeholder: state.placeholder.clone(),
        colors: CodeColors::default(),
        syntax: Rc::new(SyntaxTheme::default()),
        decorations: Vec::new(),
        gutter: true,
        line_height: 1.5,
        padding: 8.0,
        indent_guides: true,
        show_whitespace: false,
        rulers: Vec::new(),
        line_markers: Vec::new(),
        gutter_edge: Rc::new(Cell::new(f32::NEG_INFINITY)),
        smooth: false,
        smooth_caret: None,
        wrap: false,
        wrap_cols: state.wrap_cols.share(),
    };
    let edge = data.gutter_edge.clone();
    let mut e = element(Kind::Code(Box::new(data)), Default::default());
    e.style.overflow = Overflow::Hidden;
    e.style.text.family = Some(CODE_FONT.into());
    e.style.text.size = Some(13.0);
    e.style.text.wrap = Some(false);
    let (l1, l2, l3, l4, l5) = (lens.clone(), lens.clone(), lens.clone(), lens.clone(), lens);
    e.track_focus(id)
        .cursor(CursorStyle::Text)
        .on_key_down(move |v, ev, cx| {
            if l1(v).handle_key(ev, &mut AppClipboard, DEFAULT_PAGE).handled() {
                cx.stop_propagation();
                cx.notify();
            }
        })
        .on_char(move |v, c, cx| {
            if l2(v).handle_char(c).handled() {
                cx.stop_propagation();
                cx.notify();
            }
        })
        .on_mouse_down(move |v, ev, cx| {
            if let Some(i) = ev.text_index {
                l3(v).click_at(i, ev.position.x < edge.get(), ev.mods.shift);
                cx.notify();
            }
        })
        .on_mouse_move(move |v, ev, cx| {
            let Some(i) = ev.text_index.filter(|_| ev.pressed) else { return };
            if l4(v).drag_to(i) {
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
    /// O `gutter_edge` de um `code_view` (o componente troca os handlers e precisa dele).
    pub(crate) fn code_gutter_edge(&self) -> Option<Rc<Cell<f32>>> {
        match &self.kind {
            Kind::Code(c) => Some(c.gutter_edge.clone()),
            _ => None,
        }
    }

    fn code(&mut self) -> Option<&mut CodeData> {
        match &mut self.kind {
            Kind::Code(c) => Some(c),
            _ => None,
        }
    }

    /// Cores de um `code_view`.
    pub fn code_colors(mut self, c: CodeColors) -> Self {
        if let Some(d) = self.code() {
            d.colors = c;
        }
        self
    }

    /// Cores do realce de um `code_view`.
    pub fn syntax(mut self, t: impl Into<Rc<SyntaxTheme>>) -> Self {
        if let Some(d) = self.code() {
            d.syntax = t.into();
        }
        self
    }

    /// Trechos marcados (fundo ou sublinhado) de um `code_view`.
    pub fn decorations(mut self, list: Vec<Decoration>) -> Self {
        if let Some(d) = self.code() {
            d.decorations = list;
        }
        self
    }

    /// Mostra os números de linha (padrão: sim).
    pub fn gutter(mut self, on: bool) -> Self {
        if let Some(d) = self.code() {
            d.gutter = on;
        }
        self
    }

    /// Altura da linha em múltiplos do tamanho da fonte (padrão 1.5).
    pub fn line_height(mut self, k: f32) -> Self {
        if let Some(d) = self.code() {
            d.line_height = k.max(1.0);
        }
        self
    }

    /// Guias verticais em cada nível de indentação (padrão: sim).
    pub fn indent_guides(mut self, on: bool) -> Self {
        if let Some(d) = self.code() {
            d.indent_guides = on;
        }
        self
    }

    /// Mostra espaços (pontos) e tabs (setas) (padrão: não).
    pub fn show_whitespace(mut self, on: bool) -> Self {
        if let Some(d) = self.code() {
            d.show_whitespace = on;
        }
        self
    }

    /// Réguas verticais nas colunas dadas (ex.: `vec![80, 120]`).
    pub fn rulers(mut self, cols: Vec<usize>) -> Self {
        if let Some(d) = self.code() {
            d.rulers = cols;
        }
        self
    }

    /// Marcas coloridas no gutter: `(linha 0-based, cor)`; a última de uma linha vence.
    pub fn line_markers(mut self, mut marks: Vec<(usize, Color)>) -> Self {
        if let Some(d) = self.code() {
            marks.sort_by_key(|m| m.0);
            d.line_markers = marks;
        }
        self
    }

    /// Rolagem até o cursor com easing (padrão: não; o componente já desliga com `reduce_motion`).
    pub fn smooth_scroll(mut self, on: bool) -> Self {
        if let Some(d) = self.code() {
            d.smooth = on;
        }
        self
    }

    /// Cursor desenhado em `(coluna, linha)` fracionários (animado pelo componente).
    pub fn smooth_caret(mut self, pos: Option<(f32, f32)>) -> Self {
        if let Some(d) = self.code() {
            d.smooth_caret = pos;
        }
        self
    }

    /// Quebra as linhas longas na largura de um `code_view`, em vez de rolar para o lado
    /// (padrão: não).
    pub fn wrap_lines(mut self, on: bool) -> Self {
        if let Some(d) = self.code() {
            d.wrap = on;
        }
        self
    }

    /// Margem interna do texto (padrão 8).
    pub fn code_padding(mut self, p: f32) -> Self {
        if let Some(d) = self.code() {
            d.padding = p.max(0.0);
        }
        self
    }
}

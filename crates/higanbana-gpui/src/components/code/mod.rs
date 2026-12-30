//! CodeEditor: editor de código completo sobre o `code_view` — realce, gutter,
//! autocompletar com snippets, dica do mouse, assinatura, diagnósticos sublinhados,
//! par de parênteses, busca/substituição e atalhos. Tudo configurável.
//!
//! Além do teclado do `code_view`: Ctrl+Espaço (lista), Ctrl+F / Ctrl+H (busca),
//! F3 / Shift+F3 ou, no campo, Enter / Shift+Enter (próxima/anterior), Ctrl+G (ir para linha), Ctrl+D (seleciona a
//! palavra, depois a próxima ocorrência), Shift+Alt+F (`formatter`), Ctrl+= / Ctrl+- /
//! Ctrl+0 (zoom). Clique no gutter seleciona a linha; arrastar nele, várias.
//!
//! ```ignore
//! CodeEditor::new("sql", &self.sql, |v: &mut App| &mut v.sql)
//!     .completion(|app, req| app.completar(req))
//!     .hover(|app, texto, i| app.explicar(texto, i))
//!     .diagnostics(self.erros.clone())
//!     .on_change(|app, cx| app.salvar_rascunho())
//!     .on_key(|app, ev, cx| ev.mods.ctrl && ev.key == Key::Enter && { app.executar(cx); true })
//!     .render(cx) // ocupa o pai; `.h(360.0)` fixa a altura
//! ```
mod find_bar;
mod goto_bar;
mod handlers;
mod popup;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_input;

pub use popup::default_kind_style;

use crate::code::{CodeEditorState, Completion, CompletionItem, CompletionKind, CompletionRequest, Diagnostic, HoverInfo, Severity, Signature, SyntaxTheme};
use crate::color::Color;
use crate::components::basic::Component;
use crate::cx::{EventCx, RenderCx};
use crate::element::{code_view, div, CodeColors, Decoration, Element, ElementId};
use crate::input::KeyEvent;
use crate::style::Styled;
use crate::theme::Theme;
use handlers::{attach, page_lines, Hooks, Shared};
use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;

/// Letra/cor do tipo de item no popup (substitui `default_kind_style`).
pub type KindStyleFn = Rc<dyn Fn(CompletionKind) -> (&'static str, Color)>;

/// Cores dos tipos de item do autocompletar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KindColors {
    pub keyword: Color,
    pub function: Color,
    pub ty: Color,
    pub table: Color,
    pub column: Color,
    pub schema: Color,
    pub variable: Color,
    pub constant: Color,
    pub snippet: Color,
    pub text: Color,
}

/// Cores do componente além das do `code_view`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CodeEditorColors {
    pub code: CodeColors,
    pub find_match: Color,
    pub find_current: Color,
    pub bracket: Color,
    /// Outras ocorrências da palavra sob o cursor.
    pub occurrence: Color,
    pub error: Color,
    pub warning: Color,
    pub info: Color,
    pub popup_selected: Color,
    pub popup_hover: Color,
    /// Parte digitada do item e parâmetro atual da assinatura.
    pub match_prefix: Color,
    pub kinds: KindColors,
}

impl CodeEditorColors {
    pub fn from_theme(t: &Theme) -> Self {
        let b = &t.base;
        let pick = |dark: Color, light: Color| if t.dark { dark } else { light };
        Self {
            code: CodeColors::from_theme(t),
            find_match: t.warning.alpha(0.28),
            find_current: t.primary.alpha(0.45),
            bracket: t.foreground.alpha(0.16),
            occurrence: t.foreground.alpha(0.1),
            error: t.destructive,
            warning: t.warning,
            info: t.info,
            popup_selected: t.primary.alpha(0.22),
            popup_hover: t.list_hover,
            match_prefix: t.primary,
            kinds: KindColors {
                keyword: pick(b.magenta_light, b.magenta),
                function: pick(b.blue_light, b.blue),
                ty: pick(b.cyan_light, b.cyan),
                table: t.primary,
                column: pick(b.green_light, b.green),
                schema: t.warning,
                variable: pick(b.red_light, b.red),
                constant: pick(b.cyan_light, b.cyan),
                snippet: t.muted_foreground,
                text: t.muted_foreground,
            },
        }
    }
}

/// Editor de código estilizado. O `CodeEditorState` mora na view; `lens` diz onde.
pub struct CodeEditor<'a, V, L> {
    id: ElementId,
    state: &'a CodeEditorState,
    lens: L,
    syntax: Option<Rc<SyntaxTheme>>,
    colors: Option<CodeEditorColors>,
    font: Option<Cow<'static, str>>,
    font_size: f32,
    line_height: f32,
    padding: f32,
    gutter: bool,
    find: bool,
    brackets: bool,
    occurrences: bool,
    indent_guides: bool,
    whitespace: bool,
    rulers: Vec<usize>,
    goto: bool,
    border: bool,
    triggers: Vec<char>,
    diagnostics: Vec<Diagnostic>,
    decorations: Vec<Decoration>,
    kind_style: Option<KindStyleFn>,
    popup_width: f32,
    smooth: bool,
    hooks: Hooks<V>,
}

impl<'a, V: 'static, L> CodeEditor<'a, V, L>
where
    L: Fn(&mut V) -> &mut CodeEditorState + Clone + 'static,
{
    pub fn new(id: impl Into<ElementId>, state: &'a CodeEditorState, lens: L) -> Self {
        Self {
            id: id.into(),
            state,
            lens,
            syntax: None,
            colors: None,
            font: None,
            font_size: 13.0,
            line_height: 1.5,
            padding: 8.0,
            gutter: true,
            find: true,
            brackets: true,
            occurrences: true,
            indent_guides: true,
            whitespace: false,
            rulers: Vec::new(),
            goto: true,
            border: true,
            triggers: vec!['.'],
            diagnostics: Vec::new(),
            decorations: Vec::new(),
            kind_style: None,
            popup_width: 420.0,
            smooth: false,
            hooks: Hooks::default(),
        }
    }

    /// Cursor e rolagem suaves: o cursor desliza até a nova célula (`animate_value<Point>`) e a
    /// rolagem até ele usa easing. Padrão: desligado. Com `reduce_motion` vai direto, sem animar.
    pub fn smooth(mut self, on: bool) -> Self {
        self.smooth = on;
        self
    }

    /// Cores do realce (padrão: tiradas do tema).
    pub fn syntax(mut self, t: impl Into<Rc<SyntaxTheme>>) -> Self {
        self.syntax = Some(t.into());
        self
    }

    /// Cores do editor, da busca, dos diagnósticos e do popup (padrão: do tema).
    pub fn colors(mut self, c: CodeEditorColors) -> Self {
        self.colors = Some(c);
        self
    }

    /// Família monoespaçada (padrão `CODE_FONT`).
    pub fn font(mut self, family: impl Into<Cow<'static, str>>) -> Self {
        self.font = Some(family.into());
        self
    }

    pub fn font_size(mut self, px: f32) -> Self {
        self.font_size = px;
        self
    }

    /// Altura da linha em múltiplos da fonte (padrão 1.5).
    pub fn line_height(mut self, k: f32) -> Self {
        self.line_height = k;
        self
    }

    /// Margem interna do texto (padrão 8).
    pub fn padding(mut self, p: f32) -> Self {
        self.padding = p;
        self
    }

    /// Números de linha (padrão: sim).
    pub fn gutter(mut self, on: bool) -> Self {
        self.gutter = on;
        self
    }

    /// Ctrl+F/Ctrl+H abrem a barra de busca (padrão: sim).
    pub fn find_bar(mut self, on: bool) -> Self {
        self.find = on;
        self
    }

    /// Destaca o par do parêntese ao lado do cursor (padrão: sim).
    pub fn bracket_matching(mut self, on: bool) -> Self {
        self.brackets = on;
        self
    }

    /// Destaca as outras ocorrências da palavra sob o cursor (padrão: sim).
    pub fn highlight_occurrences(mut self, on: bool) -> Self {
        self.occurrences = on;
        self
    }

    /// Guias verticais de indentação (padrão: sim).
    pub fn indent_guides(mut self, on: bool) -> Self {
        self.indent_guides = on;
        self
    }

    /// Mostra espaços e tabs (padrão: não).
    pub fn show_whitespace(mut self, on: bool) -> Self {
        self.whitespace = on;
        self
    }

    /// Réguas verticais nas colunas dadas (ex.: `vec![80, 120]`).
    pub fn rulers(mut self, cols: Vec<usize>) -> Self {
        self.rulers = cols;
        self
    }

    /// Ctrl+G abre a barra "ir para linha" (padrão: sim).
    pub fn goto_bar(mut self, on: bool) -> Self {
        self.goto = on;
        self
    }

    /// Borda e cantos arredondados em volta (padrão: sim).
    pub fn bordered(mut self, on: bool) -> Self {
        self.border = on;
        self
    }

    /// Caracteres que abrem a lista além das letras da palavra (padrão `.`).
    pub fn completion_triggers(mut self, chars: impl IntoIterator<Item = char>) -> Self {
        self.triggers = chars.into_iter().collect();
        self
    }

    /// Problemas sublinhados na cor da gravidade; a mensagem (e o `detail`) aparece com o mouse,
    /// junto da dica de `hover`.
    pub fn diagnostics(mut self, list: Vec<Diagnostic>) -> Self {
        self.diagnostics = list;
        self
    }

    /// Marcas extras do app (fundo ou sublinhado).
    pub fn decorations(mut self, list: Vec<Decoration>) -> Self {
        self.decorations = list;
        self
    }

    /// Letra/ícone e cor por tipo de item no popup.
    pub fn kind_style(mut self, f: impl Fn(CompletionKind) -> (&'static str, Color) + 'static) -> Self {
        self.kind_style = Some(Rc::new(f));
        self
    }

    /// Largura do popup de autocompletar (padrão 420).
    pub fn popup_width(mut self, w: f32) -> Self {
        self.popup_width = w;
        self
    }

    /// Provedor do autocompletar: chamado ao digitar uma palavra, um gatilho (`.`),
    /// com Ctrl+Espaço e enquanto a lista está aberta. `None` fecha a lista.
    pub fn completion(mut self, f: impl Fn(&V, &CompletionRequest) -> Option<Completion> + 'static) -> Self {
        self.hooks.completion = Some(Rc::new(move |v: &mut V, r| f(v, r)));
        self
    }

    /// Como `completion`, com a view mutável: o provedor pode pedir ao backend o que falta e
    /// guardar os itens originais. Devolva `loading` e, quando os dados chegarem, chame
    /// `CodeEditorState::refresh_completion`. Vale o último dos dois métodos chamado.
    pub fn completion_mut(mut self, f: impl Fn(&mut V, &CompletionRequest) -> Option<Completion> + 'static) -> Self {
        self.hooks.completion = Some(Rc::new(f));
        self
    }

    /// Dica do mouse: `(view, texto, byte sob o mouse)`. Aparece abaixo dos
    /// problemas do mesmo ponto; se só repete a mensagem de um deles, é omitida.
    pub fn hover(mut self, f: impl Fn(&V, &str, usize) -> Option<HoverInfo> + 'static) -> Self {
        self.hooks.hover = Some(Rc::new(f));
        self
    }

    /// Assinatura sob o cursor: `(view, texto, cursor)`; atualizada ao editar e mover.
    pub fn signature(mut self, f: impl Fn(&V, &str, usize) -> Option<Signature> + 'static) -> Self {
        self.hooks.signature = Some(Rc::new(f));
        self
    }

    /// Formatador (Shift+Alt+F): recebe o texto e devolve o novo, ou `None` para não
    /// mexer. Troca tudo num passo só de desfazer; o cursor fica na mesma linha/coluna.
    pub fn formatter(mut self, f: impl Fn(&V, &str) -> Option<String> + 'static) -> Self {
        self.hooks.format = Some(Rc::new(f));
        self
    }

    /// Chamado a cada mudança do texto.
    pub fn on_change(mut self, f: impl Fn(&mut V, &mut EventCx) + 'static) -> Self {
        self.hooks.change = Some(Rc::new(f));
        self
    }

    /// Chamado com o item aceito (ranking por uso, por exemplo); `CompletionItem::key` diz qual
    /// é nos dados do app.
    pub fn on_accept(mut self, f: impl Fn(&mut V, &CompletionItem, &mut EventCx) + 'static) -> Self {
        self.hooks.accept = Some(Rc::new(f));
        self
    }

    /// Atalhos do app, antes dos do editor; devolva `true` quando tratou a tecla.
    pub fn on_key(mut self, f: impl Fn(&mut V, &KeyEvent, &mut EventCx) -> bool + 'static) -> Self {
        self.hooks.key = Some(Rc::new(f));
        self
    }
}

/// Fora do `impl` genérico para `CodeEditor::find_id("sql")` não pedir os tipos da view.
impl CodeEditor<'static, (), ()> {
    /// Id do campo de busca do editor `id`: `st.open_find(false); cx.focus(CodeEditor::find_id("sql"))`
    /// abre a busca por um atalho do app.
    pub fn find_id(id: impl Into<ElementId>) -> ElementId {
        ElementId::from(("code-find", id.into().0 as usize))
    }

    /// Id do campo da barra "ir para linha" (com `CodeEditorState::open_goto`).
    pub fn goto_id(id: impl Into<ElementId>) -> ElementId {
        ElementId::from(("code-goto", id.into().0 as usize))
    }
}

/// Decorações do frame: ocorrências da busca, par de parênteses, diagnósticos e as do app.
fn decorations(st: &CodeEditorState, c: &CodeEditorColors, diags: &[Diagnostic], brackets: bool, occurrences: bool, extra: Vec<Decoration>) -> Vec<Decoration> {
    let matches = st.find_matches();
    let current = st.find().current();
    let occ = if occurrences && matches.is_empty() { st.word_occurrences() } else { Rc::from(Vec::new()) };
    let mut out = Vec::with_capacity(occ.len() + matches.len() + diags.len() + extra.len() + 2);
    out.extend(occ.iter().map(|r| Decoration::background(r.clone(), c.occurrence)));
    out.extend(matches.iter().enumerate().map(|(k, r)| Decoration::background(r.clone(), if current == Some(k) { c.find_current } else { c.find_match })));
    if brackets
        && let Some((a, b)) = st.bracket_pair()
    {
        out.push(Decoration::background(a..a + 1, c.bracket));
        out.push(Decoration::background(b..b + 1, c.bracket));
    }
    let len = st.text().len();
    out.extend(diags.iter().map(|d| Decoration::underline(d.range.start.min(len)..d.range.end.min(len), severity_color(c, d.severity))));
    out.extend(extra);
    out
}

/// Tempo do cursor deslizando até a nova célula.
const CARET_GLIDE_MS: u64 = 90;

/// `(linha, coluna visual)` do cursor (tabs expandidos), as mesmas do pintor.
fn caret_cell(st: &CodeEditorState) -> (usize, usize) {
    let snap = st.snapshot();
    let i = st.caret().min(snap.text().len());
    let line = snap.line_of(i);
    let r = snap.line_range(line);
    (line, crate::code::lines::col_of(&snap.text()[r.clone()], i - r.start, st.editor_config().tab_size))
}

fn severity_color(c: &CodeEditorColors, s: Severity) -> Color {
    match s {
        Severity::Error => c.error,
        Severity::Warning => c.warning,
        Severity::Info => c.info,
    }
}

/// Marcas do gutter: uma por linha com diagnóstico; a mais grave fica por último (vence).
fn gutter_marks(st: &CodeEditorState, c: &CodeEditorColors, diags: &[Diagnostic]) -> Vec<(usize, Color)> {
    if diags.is_empty() {
        return Vec::new();
    }
    let rank = |s: Severity| match s {
        Severity::Info => 0,
        Severity::Warning => 1,
        Severity::Error => 2,
    };
    let snap = st.snapshot();
    let len = snap.text().len();
    let mut marks: Vec<(usize, u8, Color)> = diags.iter().map(|d| (snap.line_of(d.range.start.min(len)), rank(d.severity), severity_color(c, d.severity))).collect();
    marks.sort_by_key(|m| (m.0, m.1));
    marks.into_iter().map(|(l, _, c)| (l, c)).collect()
}

impl<V: 'static, L> Component<V> for CodeEditor<'_, V, L>
where
    L: Fn(&mut V) -> &mut CodeEditorState + Clone + 'static,
{
    fn render(self, cx: &mut RenderCx<'_, V>) -> Element<V> {
        let t = cx.theme();
        let colors = self.colors.unwrap_or_else(|| CodeEditorColors::from_theme(t));
        let syntax = self.syntax.unwrap_or_else(|| Rc::new(SyntaxTheme::from_theme(t)));
        let st = self.state;
        let font_size = st.font_size().unwrap_or(self.font_size);
        let line_h = font_size * self.line_height;
        let page = page_lines(cx.bounds(self.id).map(|r| r.size.height), line_h);
        let diags: Rc<[Diagnostic]> = self.diagnostics.into();
        let sh = Rc::new(Shared {
            lens: self.lens.clone(),
            hooks: self.hooks,
            id: self.id,
            find_id: CodeEditor::find_id(self.id),
            triggers: self.triggers,
            diagnostics: diags.clone(),
            page,
            find_enabled: self.find,
            goto_id: CodeEditor::goto_id(self.id),
            goto_enabled: self.goto,
            base_font: self.font_size,
            eat_char: Cell::new(false),
        });
        if st.take_refresh() && sh.hooks.completion.is_some() {
            // O provedor precisa da view, que o render só tem emprestada para leitura.
            let sh = sh.clone();
            cx.defer(move |v: &mut V, cx| sh.refresh(v, cx));
        }
        let decs = decorations(st, &colors, &diags, self.brackets, self.occurrences, self.decorations);
        let marks = gutter_marks(st, &colors, &diags);
        let view = code_view(self.id, st, self.lens)
            .flex_1()
            .min_h(0.0)
            .w_full()
            .track_bounds()
            .text_size(font_size)
            .when_some(self.font, |e, f| e.font_family(&f))
            .code_colors(colors.code)
            .syntax(syntax)
            .decorations(decs)
            .gutter(self.gutter)
            .line_markers(marks)
            .indent_guides(self.indent_guides)
            .show_whitespace(self.whitespace)
            .rulers(self.rulers)
            .line_height(self.line_height)
            .code_padding(self.padding);
        let focused = cx.is_focused(self.id);
        // Sem o foco a lista não recebe teclas: fecha junto com ele.
        let lost_focus = st.had_focus.replace(focused) && !focused;
        if lost_focus && st.completion_open() {
            let lens = sh.lens.clone();
            cx.defer(move |v: &mut V, _| lens(v).close_completion());
        }
        let smooth = self.smooth && !cx.reduce_motion();
        let view = if smooth {
            let (line, col) = caret_cell(st);
            let to = crate::point(col as f32, line as f32);
            let p = cx.animate_value(("code-caret", self.id.0 as usize), to, crate::anim::Transition::ms(CARET_GLIDE_MS));
            view.smooth_scroll(true).smooth_caret(Some((p.x, p.y)))
        } else {
            view
        };
        let view = attach(view, sh.clone());
        let ring = t.ring;
        let mut root = div()
            .flex_col()
            // Preenche o pai como `DataGrid` e `TreeView`; `.h(..)` ou `.flex_1()` do app vencem.
            .size_full()
            .min_h(0.0)
            .overflow_hidden()
            .bg(t.background)
            .when(self.border, |e| e.border(1.0, if focused { ring } else { t.border }).rounded(t.radius));
        if self.find && st.find().is_open() {
            root = root.child(find_bar::find_bar(cx, st, &sh));
        }
        if self.goto && st.goto_open() {
            root = root.child(goto_bar::goto_bar(cx, st, &sh));
        }
        root = root.child(view);
        if !lost_focus
            && let Some(list) = popup::completion_list(cx, st, &sh, &colors, &self.kind_style, self.popup_width) {
            root = root.child(list);
        }
        if let Some(card) = popup::hover_card(cx, st, self.id) {
            root = root.child(card);
        }
        if focused
            && let Some(card) = popup::signature_card(cx, st, self.id, &colors)
        {
            root = root.child(card);
        }
        root
    }
}

#[cfg(test)]
mod tests_smooth {
    use super::*;
    use crate::anim::Animator;

    fn render_com(smooth: bool, reduce: bool) -> (bool, bool) {
        let mut anim = Animator::default();
        anim.set_reduce_motion(reduce);
        let theme = crate::Theme::dark();
        let st = CodeEditorState::with_text("a\n\tb");
        let mut cx: RenderCx<'_, ()> = RenderCx::new(&theme, crate::BackendKind::Auto, &[], crate::Stats::default(), &mut anim);
        let _ = CodeEditor::new("ed", &st, |_: &mut ()| -> &mut CodeEditorState { unreachable!() }).smooth(smooth).render(&mut cx);
        drop(cx);
        (anim.is_active(), true)
    }

    #[test]
    fn celula_do_cursor_expande_tab() {
        let mut st = CodeEditorState::with_text("a\n\tb");
        st.set_caret(4, false);
        let tab = st.editor_config().tab_size;
        assert_eq!(caret_cell(&st), (1, tab + 1));
    }

    #[test]
    fn suave_desligado_ou_com_reduce_motion_nao_anima() {
        assert!(!render_com(false, false).0);
        assert!(!render_com(true, true).0);
        // Ligado, a primeira consulta já devolve o alvo: também sem animação em repouso.
        assert!(!render_com(true, false).0);
    }
}

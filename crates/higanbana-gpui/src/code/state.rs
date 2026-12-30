//! Estado do editor guardado na view: texto, cursor/seleção, histórico de desfazer,
//! linguagem e o retrato pintado (refeito só quando o texto muda).
use super::completion::{Popup, SnippetStops};
use super::extras::ExtrasState;
use super::find::FindState;
use super::highlight::{Highlighter, PlainText};
use super::lines::{col_of, Snapshot};
use super::wrap::{WrapCols, WrapMap};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Máximo de passos guardados para desfazer.
const HISTORY_LIMIT: usize = 500;
/// Digitação contínua dentro desta janela vira um passo só de desfazer.
const MERGE_WINDOW: Duration = Duration::from_millis(1200);

/// Regras de edição.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorConfig {
    /// Colunas por nível de indentação (e por tab na tela).
    pub tab_size: usize,
    /// Tab insere espaços.
    pub insert_spaces: bool,
    /// Fecha `(`, `[`, aspas... ao digitar a abertura.
    pub auto_close: bool,
    /// Enter repete a indentação da linha (e abre um nível depois de `(`/`{`/`[`).
    pub auto_indent: bool,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self { tab_size: 4, insert_spaces: true, auto_close: true, auto_indent: true }
    }
}

/// Que tipo de edição (decide se junta com a anterior no desfazer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditKind {
    Typing,
    Deleting,
    Other,
}

/// Uma troca reversível: em `at`, `removed` virou `inserted`.
#[derive(Debug, Clone)]
struct Change {
    at: usize,
    removed: String,
    inserted: String,
    /// (cursor, âncora) antes e depois.
    before: (usize, usize),
    after: (usize, usize),
    kind: EditKind,
    time: Instant,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct History {
    undo: Vec<Change>,
    redo: Vec<Change>,
}

impl History {
    /// Junta digitação/apagamento contínuos num passo só.
    fn push(&mut self, c: Change) {
        self.redo.clear();
        if let Some(last) = self.undo.last_mut().filter(|l| l.kind == c.kind && c.time.duration_since(l.time) < MERGE_WINDOW) {
            let typing = c.kind == EditKind::Typing
                && c.removed.is_empty()
                && last.removed.is_empty()
                && c.at == last.at + last.inserted.len()
                && !c.inserted.contains('\n')
                && !(c.inserted.starts_with(char::is_whitespace) && !last.inserted.ends_with(char::is_whitespace));
            if typing {
                last.inserted.push_str(&c.inserted);
                last.after = c.after;
                last.time = c.time;
                return;
            }
            let deleting = c.kind == EditKind::Deleting && c.inserted.is_empty() && last.inserted.is_empty();
            if deleting && c.at + c.removed.len() == last.at {
                // Backspace: o trecho novo vem antes.
                last.removed.insert_str(0, &c.removed);
                last.at = c.at;
                last.after = c.after;
                last.time = c.time;
                return;
            }
            if deleting && c.at == last.at {
                // Delete: o trecho novo vem depois.
                last.removed.push_str(&c.removed);
                last.after = c.after;
                last.time = c.time;
                return;
            }
        }
        if self.undo.len() >= HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(c);
    }

    /// Fecha o passo atual: a próxima digitação começa outro.
    pub(crate) fn seal(&mut self) {
        if let Some(last) = self.undo.last_mut() {
            last.kind = EditKind::Other;
        }
    }
}

/// Dica ao passar o mouse sobre uma palavra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverInfo {
    /// Trecho (bytes) explicado.
    pub range: Range<usize>,
    pub title: String,
    pub detail: String,
}

/// Assinatura do comando/função sob o cursor; `active` = parâmetro atual (bytes de `label`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub label: String,
    pub active: Option<Range<usize>>,
}

/// Gravidade de um diagnóstico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// Problema num trecho (bytes): sublinhado na cor da gravidade, mensagem ao passar o mouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub range: Range<usize>,
    pub severity: Severity,
    pub message: String,
    /// Explicação discreta abaixo da mensagem (tipo do problema, como corrigir). Vazio = nada.
    pub detail: String,
}

impl Diagnostic {
    pub fn new(range: Range<usize>, severity: Severity, message: impl Into<String>) -> Self {
        Self { range, severity, message: message.into(), detail: String::new() }
    }

    pub fn error(range: Range<usize>, message: impl Into<String>) -> Self {
        Self::new(range, Severity::Error, message)
    }

    pub fn warning(range: Range<usize>, message: impl Into<String>) -> Self {
        Self::new(range, Severity::Warning, message)
    }

    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = d.into();
        self
    }
}

/// Problemas mostrados de uma vez no cartão do mouse.
const MAX_HOVER_PROBLEMS: usize = 4;

/// Cartão do mouse: os problemas do ponto e a dica do app, juntos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HoverCard {
    /// Onde o cartão continua valendo: fora daqui a consulta é refeita.
    pub range: Range<usize>,
    pub problems: Vec<Diagnostic>,
    pub info: Option<HoverInfo>,
}

impl HoverCard {
    /// O que mostrar no byte `i`; `None` se não há nada. A dica que só repete a mensagem de um
    /// problema fica de fora (apps que respondiam pelo problema no `.hover`).
    pub fn at(i: usize, diagnostics: &[Diagnostic], info: Option<HoverInfo>) -> Option<Self> {
        let on = |r: &Range<usize>| r.contains(&i) || (r.is_empty() && r.start == i);
        let problems: Vec<Diagnostic> = diagnostics.iter().filter(|d| on(&d.range)).take(MAX_HOVER_PROBLEMS).cloned().collect();
        let info = info.filter(|h| (h.range.contains(&i) || h.range.start == i) && !problems.iter().any(|d| d.message == h.title));
        // A interseção: o problema pode cobrir o comando todo e a dica, uma palavra dele.
        let range = problems.iter().map(|d| &d.range).chain(info.iter().map(|h| &h.range)).cloned().reduce(|a, b| a.start.max(b.start)..a.end.min(b.end))?;
        Some(Self { range, problems, info })
    }
}

/// Estado de um editor de código. Índices são bytes UTF-8 em fronteira de caractere.
#[derive(Clone)]
pub struct CodeEditorState {
    pub(crate) text: String,
    pub(crate) caret: usize,
    pub(crate) anchor: usize,
    /// Coluna lembrada ao subir/descer por linhas mais curtas.
    pub(crate) goal_col: Option<usize>,
    pub(crate) epoch: Instant,
    pub(crate) version: u64,
    pub(crate) config: EditorConfig,
    pub(crate) language: Rc<dyn Highlighter>,
    pub(crate) snapshot: RefCell<Option<Rc<Snapshot>>>,
    pub(crate) history: History,
    pub(crate) placeholder: Cow<'static, str>,
    pub(crate) read_only: bool,
    pub(crate) snippet: Option<SnippetStops>,
    pub(crate) popup: Option<Popup>,
    /// Pedido de `refresh_completion` esperando o próximo render.
    pub(crate) refresh: Cell<bool>,
    /// O editor tinha o foco no último render (perdê-lo fecha a lista).
    pub(crate) had_focus: Cell<bool>,
    pub(crate) hover: Option<HoverCard>,
    /// Posição (byte) sob o mouse esperando o atraso da dica.
    pub(crate) hover_probe: Option<usize>,
    pub(crate) signature: Option<Signature>,
    pub(crate) find: FindState,
    pub(crate) extras: ExtrasState,
    /// Largura da quebra de linha no último layout.
    pub(crate) wrap_cols: WrapCols,
}

impl fmt::Debug for CodeEditorState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodeEditorState")
            .field("len", &self.text.len())
            .field("caret", &self.caret)
            .field("anchor", &self.anchor)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

impl Default for CodeEditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl CodeEditorState {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            caret: 0,
            anchor: 0,
            goal_col: None,
            epoch: Instant::now(),
            version: 0,
            config: EditorConfig::default(),
            language: Rc::new(PlainText),
            snapshot: RefCell::new(None),
            history: History::default(),
            placeholder: Cow::Borrowed(""),
            read_only: false,
            snippet: None,
            popup: None,
            refresh: Cell::new(false),
            had_focus: Cell::new(false),
            hover: None,
            hover_probe: None,
            signature: None,
            find: FindState::default(),
            extras: ExtrasState::default(),
            wrap_cols: WrapCols::default(),
        }
    }

    /// Estado com texto inicial e o cursor no começo.
    pub fn with_text(text: impl Into<String>) -> Self {
        let mut s = Self::new();
        s.set_text(text);
        s
    }

    /// Linguagem (realce, comentário de linha, pares automáticos).
    pub fn language(mut self, lang: impl Highlighter + 'static) -> Self {
        self.set_language(lang);
        self
    }

    pub fn set_language(&mut self, lang: impl Highlighter + 'static) {
        self.language = Rc::new(lang);
        self.snapshot.replace(None);
    }

    pub fn config(mut self, config: EditorConfig) -> Self {
        self.set_config(config);
        self
    }

    pub fn set_config(&mut self, config: EditorConfig) {
        assert!(config.tab_size > 0, "tab_size precisa ser > 0");
        self.config = config;
        self.snapshot.replace(None);
    }

    pub fn editor_config(&self) -> EditorConfig {
        self.config
    }

    /// Texto em cinza com o editor vazio.
    pub fn placeholder(mut self, text: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn set_placeholder(&mut self, text: impl Into<Cow<'static, str>>) {
        self.placeholder = text.into();
    }

    /// Só leitura: navega, seleciona e copia, mas não edita.
    pub fn read_only(mut self, on: bool) -> Self {
        self.read_only = on;
        self
    }

    pub fn set_read_only(&mut self, on: bool) {
        self.read_only = on;
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Muda a cada edição (detectar mudanças sem comparar o texto).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Troca o texto todo, zera o histórico e põe o cursor no começo.
    pub fn set_text(&mut self, text: impl Into<String>) {
        let t: String = text.into();
        self.text = if t.contains('\r') { t.replace("\r\n", "\n").replace('\r', "\n") } else { t };
        self.caret = 0;
        self.anchor = 0;
        self.goal_col = None;
        self.history = History::default();
        self.snippet = None;
        self.popup = None;
        self.hover = None;
        self.signature = None;
        self.bump();
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// Seleção ordenada (vazia se não há).
    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    pub fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Instante da última mudança de texto ou cursor (piscar e rolagem até o cursor).
    pub fn epoch(&self) -> Instant {
        self.epoch
    }

    pub(crate) fn boundary(&self, i: usize) -> usize {
        let mut i = i.min(self.text.len());
        while !self.text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    /// Põe o cursor em `index`; `extend` mantém a âncora (Shift+clique, arraste).
    pub fn set_caret(&mut self, index: usize, extend: bool) {
        let i = self.boundary(index);
        self.caret = i;
        if !extend {
            self.anchor = i;
        }
        self.goal_col = None;
        self.touch();
    }

    /// Seleciona `range` (bytes); o cursor fica no fim.
    pub fn set_selection(&mut self, range: Range<usize>) {
        self.anchor = self.boundary(range.start);
        self.caret = self.boundary(range.end);
        self.goal_col = None;
        self.touch();
    }

    pub fn select_all(&mut self) {
        self.set_selection(0..self.text.len());
    }

    /// Linha e coluna (0-based; coluna em caracteres) do byte `index`.
    pub fn line_col(&self, index: usize) -> (usize, usize) {
        let i = self.boundary(index);
        let start = self.line_start(i);
        let line = self.text[..start].bytes().filter(|b| *b == b'\n').count();
        (line, self.text[start..i].chars().count())
    }

    /// Byte do início da linha `line` com coluna `col` (caracteres), preso ao texto.
    pub fn offset_of(&self, line: usize, col: usize) -> usize {
        let start = if line == 0 { 0 } else { self.text.match_indices('\n').nth(line - 1).map_or(self.text.len(), |(i, _)| i + 1) };
        let end = self.line_end(start);
        self.text[start..end].char_indices().nth(col).map_or(end, |(b, _)| start + b)
    }

    pub(crate) fn line_start(&self, i: usize) -> usize {
        self.text[..i].rfind('\n').map_or(0, |k| k + 1)
    }

    pub(crate) fn line_end(&self, i: usize) -> usize {
        self.text[i..].find('\n').map_or(self.text.len(), |k| i + k)
    }

    /// Coluna visual (tabs expandidos) do byte `i`.
    pub(crate) fn visual_col(&self, i: usize) -> usize {
        let s = self.line_start(i);
        col_of(&self.text[s..i], i - s, self.config.tab_size)
    }

    /// Retrato para pintar; refeito só se o texto ou a linguagem mudaram.
    pub fn snapshot(&self) -> Rc<Snapshot> {
        let mut cache = self.snapshot.borrow_mut();
        if let Some(s) = cache.as_ref().filter(|s| s.version == self.version) {
            return s.clone();
        }
        let s = Rc::new(Snapshot::new(&self.text, &*self.language, self.config.tab_size, self.version));
        *cache = Some(s.clone());
        s
    }

    /// Linhas de tela, se o editor quebra linhas.
    pub(crate) fn wrap_map(&self) -> Option<Rc<WrapMap>> {
        let cols = self.wrap_cols.get();
        (cols > 0).then(|| self.snapshot().wrap(cols))
    }

    /// (linha de tela, coluna) do cursor, as mesmas do pintor.
    pub(crate) fn caret_cell(&self) -> (usize, usize) {
        self.snapshot().rows(self.wrap_map().as_deref()).cell_of(self.caret)
    }

    pub fn highlighter(&self) -> &dyn Highlighter {
        &*self.language
    }

    pub(crate) fn touch(&mut self) {
        self.epoch = Instant::now();
    }

    fn bump(&mut self) {
        self.version = self.version.wrapping_add(1);
        self.touch();
    }

    /// Única porta de escrita: troca `range` por `with`, grava no histórico, move os
    /// marcos do snippet e põe o cursor/âncora em `sel` (posições no texto novo).
    pub(crate) fn replace(&mut self, range: Range<usize>, with: &str, kind: EditKind, sel: (usize, usize)) {
        debug_assert!(self.text.is_char_boundary(range.start) && self.text.is_char_boundary(range.end));
        let removed = self.text[range.clone()].to_owned();
        if removed == with && sel == (self.caret, self.anchor) {
            return;
        }
        let before = (self.caret, self.anchor);
        self.text.replace_range(range.clone(), with);
        if let Some(s) = &mut self.snippet {
            s.follow(range.clone(), with.len());
        }
        self.history.push(Change { at: range.start, removed, inserted: with.to_owned(), before, after: sel, kind, time: Instant::now() });
        self.caret = self.boundary(sel.0);
        self.anchor = self.boundary(sel.1);
        self.goal_col = None;
        self.bump();
    }

    /// Troca `range` por `with` (edição de fora: busca, comandos do app). Desfazível.
    pub fn replace_range(&mut self, range: Range<usize>, with: &str) {
        let r = self.boundary(range.start)..self.boundary(range.end.max(range.start));
        let end = r.start + with.len();
        let shift = |p: usize| if p >= r.end { p - r.len() + with.len() } else if p > r.start { end } else { p };
        let sel = (shift(self.caret), shift(self.anchor));
        self.history.seal();
        self.replace(r, with, EditKind::Other, sel);
    }

    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    /// Ctrl+Z. `false` se não havia o que desfazer.
    pub fn undo(&mut self) -> bool {
        let Some(c) = self.history.undo.pop() else { return false };
        self.text.replace_range(c.at..c.at + c.inserted.len(), &c.removed);
        (self.caret, self.anchor) = (self.boundary(c.before.0), self.boundary(c.before.1));
        self.history.redo.push(c);
        self.after_history();
        true
    }

    /// Ctrl+Shift+Z / Ctrl+Y.
    pub fn redo(&mut self) -> bool {
        let Some(c) = self.history.redo.pop() else { return false };
        self.text.replace_range(c.at..c.at + c.removed.len(), &c.inserted);
        (self.caret, self.anchor) = (self.boundary(c.after.0), self.boundary(c.after.1));
        let mut c = c;
        c.kind = EditKind::Other;
        self.history.undo.push(c);
        self.after_history();
        true
    }

    fn after_history(&mut self) {
        self.goal_col = None;
        self.snippet = None;
        self.popup = None;
        self.bump();
    }
}

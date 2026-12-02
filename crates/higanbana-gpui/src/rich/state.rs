//! Estado de um editor de texto com quebra de linha (text area ou editor rico):
//! documento, cursor, seleção, estilo pendente da digitação e histórico.
use super::doc::{Align, Attrs, Block, BlockKind, Doc, Fragment, Mark, MAX_INDENT};
use super::layout::FlowLayout;
use crate::color::Color;
use std::borrow::Cow;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Edições do mesmo tipo dentro desta janela viram um passo só de desfazer.
const MERGE_WINDOW: Duration = Duration::from_millis(1200);
const HISTORY_LIMIT: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditKind {
    Typing,
    Deleting,
    Other,
}

#[derive(Clone)]
struct Snap {
    doc: Rc<Doc>,
    caret: usize,
    anchor: usize,
}

#[derive(Default)]
struct History {
    undo: Vec<Snap>,
    redo: Vec<Snap>,
    last: Option<(EditKind, Instant)>,
}

/// O que a árvore sabe do editor depois do layout: usado pelas teclas que dependem
/// das linhas visuais (↑/↓, Home/End, PageUp) e pelo mouse.
#[derive(Default)]
pub(crate) struct FlowView {
    pub layout: Option<Rc<FlowLayout>>,
    /// Canto (janela) da área do texto, sem a rolagem.
    pub origin: crate::geometry::Point,
    pub scale: f32,
    pub scroll: f32,
    /// Altura visível (layout).
    pub view_h: f32,
}

/// Estado de uma `TextArea` ou de um `RichEditor`. Mora na view; o componente edita
/// pela lente. Em modo simples (text area) a formatação é ignorada.
pub struct RichTextState {
    pub(crate) doc: Rc<Doc>,
    caret: usize,
    anchor: usize,
    /// x desejado ao subir/descer linhas (layout).
    pub(crate) goal_x: Option<f32>,
    epoch: Instant,
    /// Estilo escolhido sem seleção (Ctrl+B com o cursor parado): vale para a próxima digitação.
    pending: Option<Attrs>,
    history: History,
    pub(crate) placeholder: Cow<'static, str>,
    read_only: bool,
    max_chars: Option<usize>,
    pub(crate) view: Rc<RefCell<FlowView>>,
    /// Edição de link aberta (Ctrl+K): trecho que recebe o link.
    pub(crate) link_range: Option<Range<usize>>,
    /// Campo da URL na edição de link.
    pub(crate) link_input: crate::text_input::TextInputState,
    /// Paleta aberta na barra: `Some(false)` cor do texto, `Some(true)` marca-texto.
    pub(crate) palette: Option<bool>,
    /// Link clicado com Ctrl na última descida do mouse (o componente entrega ao app).
    pub(crate) link_click: Option<Rc<str>>,
}

impl Default for RichTextState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for RichTextState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RichTextState").field("text", &self.doc.text).field("caret", &self.caret).field("anchor", &self.anchor).finish()
    }
}

/// Estado de uma `TextArea` (o mesmo tipo; a área só não aplica formatação).
pub type TextAreaState = RichTextState;

impl RichTextState {
    pub fn new() -> Self {
        Self {
            doc: Rc::new(Doc::default()),
            caret: 0,
            anchor: 0,
            goal_x: None,
            epoch: Instant::now(),
            pending: None,
            history: History::default(),
            placeholder: Cow::Borrowed(""),
            read_only: false,
            max_chars: None,
            view: Rc::default(),
            link_range: None,
            link_input: crate::text_input::TextInputState::default(),
            palette: None,
            link_click: None,
        }
    }

    /// Texto simples (sem formatação); cursor no começo.
    pub fn with_text(text: &str) -> Self {
        let mut s = Self::new();
        s.doc = Rc::new(Doc::plain(text));
        s
    }

    pub fn placeholder(mut self, p: impl Into<Cow<'static, str>>) -> Self {
        self.placeholder = p.into();
        self
    }

    pub fn set_placeholder(&mut self, p: impl Into<Cow<'static, str>>) {
        self.placeholder = p.into();
    }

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

    /// Limite de caracteres: o que passar é cortado ao digitar/colar.
    pub fn max_chars(mut self, n: Option<usize>) -> Self {
        self.max_chars = n;
        self
    }

    pub fn set_max_chars(&mut self, n: Option<usize>) {
        self.max_chars = n;
    }

    pub fn max_chars_limit(&self) -> Option<usize> {
        self.max_chars
    }

    /// Texto simples (parágrafos separados por `\n`).
    pub fn text(&self) -> &str {
        &self.doc.text
    }

    pub fn char_count(&self) -> usize {
        self.doc.text.chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.doc.text.is_empty()
    }

    /// Muda a cada edição.
    pub fn version(&self) -> u64 {
        self.doc.version
    }

    /// Troca o texto inteiro (sem formatação) e zera o histórico.
    pub fn set_text(&mut self, text: &str) {
        let v = self.doc.version + 1;
        let mut d = Doc::plain(text);
        d.version = v;
        self.reset(d);
    }

    pub(crate) fn reset(&mut self, d: Doc) {
        self.doc = Rc::new(d);
        self.caret = self.caret.min(self.doc.text.len());
        while !self.doc.text.is_char_boundary(self.caret) {
            self.caret -= 1;
        }
        self.anchor = self.caret;
        self.history = History::default();
        self.pending = None;
        self.touch();
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    pub fn selected_text(&self) -> &str {
        &self.doc.text[self.selection()]
    }

    /// Instante da última mudança do cursor (pisca e rolagem até ele).
    pub fn epoch(&self) -> Instant {
        self.epoch
    }

    pub(crate) fn touch(&mut self) {
        self.epoch = Instant::now();
    }

    /// Põe o cursor em `i` (preso a uma fronteira de caractere); `extend` mantém a âncora.
    pub fn set_caret(&mut self, i: usize, extend: bool) {
        let mut i = i.min(self.doc.text.len());
        while !self.doc.text.is_char_boundary(i) {
            i -= 1;
        }
        self.caret = i;
        if !extend {
            self.anchor = i;
        }
        self.pending = None;
        self.goal_x = None;
        self.touch();
    }

    pub fn set_selection(&mut self, r: Range<usize>) {
        self.set_caret(r.start, false);
        self.set_caret(r.end, true);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.doc.text.len();
        self.touch();
    }

    // ---- edição ----

    /// Único caminho de escrita: troca `range` por `with`, registra o desfazer e põe o
    /// cursor no fim do texto novo. `false` se nada mudou (somente leitura, limite).
    pub(crate) fn replace(&mut self, range: Range<usize>, with: &str, kind: EditKind) -> bool {
        if self.read_only {
            return false;
        }
        let mut with = Cow::Borrowed(with);
        if let Some(max) = self.max_chars {
            let keep = self.doc.text.chars().count() - self.doc.text[range.clone()].chars().count();
            let room = max.saturating_sub(keep);
            if with.chars().count() > room {
                with = Cow::Owned(with.chars().take(room).collect());
            }
        }
        if range.is_empty() && with.is_empty() {
            return false;
        }
        let attrs = self.typing_attrs(&range);
        self.record(kind);
        let doc = Rc::make_mut(&mut self.doc);
        doc.replace(range.clone(), &with, &attrs);
        self.caret = range.start + with.len();
        self.anchor = self.caret;
        self.pending = None;
        self.goal_x = None;
        self.touch();
        true
    }

    /// Estilo do texto que entra em `range`: o pendente, ou o do que está ali/antes.
    /// Link só continua se o caractere seguinte também for do link.
    fn typing_attrs(&self, range: &Range<usize>) -> Attrs {
        if let Some(p) = &self.pending {
            return p.clone();
        }
        let d = &self.doc;
        let mut a = if !range.is_empty() {
            d.runs_in(range.start..range.start + 1).next().map(|(_, a)| (**a).clone()).unwrap_or_default()
        } else {
            d.attrs_at(range.start)
        };
        if a.link.is_some() {
            let next = d.runs_in(range.end..range.end + 1).next().and_then(|(_, n)| n.link.clone());
            if next != a.link || range.end >= d.para_range(d.para_of(range.end)).end {
                a.link = None;
            }
        }
        a
    }

    /// Guarda o estado atual para desfazer (junta digitações seguidas).
    pub(crate) fn record(&mut self, kind: EditKind) {
        let now = Instant::now();
        let merge = kind != EditKind::Other
            && self.history.last.is_some_and(|(k, t)| k == kind && now.duration_since(t) < MERGE_WINDOW)
            && !self.history.undo.is_empty();
        if !merge {
            self.history.undo.push(Snap { doc: self.doc.clone(), caret: self.caret, anchor: self.anchor });
            if self.history.undo.len() > HISTORY_LIMIT {
                self.history.undo.remove(0);
            }
        }
        self.history.redo.clear();
        self.history.last = Some((kind, now));
    }

    /// Fecha o grupo atual de desfazer (o próximo passo não se junta a ele).
    pub(crate) fn seal(&mut self) {
        self.history.last = None;
    }

    /// Muda o documento sem mexer no cursor (formatação, blocos), como um passo de desfazer.
    pub(crate) fn mutate(&mut self, f: impl FnOnce(&mut Doc)) -> bool {
        if self.read_only {
            return false;
        }
        let before = self.doc.version;
        let snap = Snap { doc: self.doc.clone(), caret: self.caret, anchor: self.anchor };
        f(Rc::make_mut(&mut self.doc));
        if self.doc.version == before {
            return false;
        }
        self.history.undo.push(snap);
        self.history.redo.clear();
        self.history.last = None;
        self.touch();
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(s) = self.history.undo.pop() else { return false };
        let cur = Snap { doc: self.doc.clone(), caret: self.caret, anchor: self.anchor };
        self.history.redo.push(cur);
        self.restore(s);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(s) = self.history.redo.pop() else { return false };
        let cur = Snap { doc: self.doc.clone(), caret: self.caret, anchor: self.anchor };
        self.history.undo.push(cur);
        self.restore(s);
        true
    }

    fn restore(&mut self, s: Snap) {
        // A versão só cresce: o cache de layout não confunde estados.
        let v = self.doc.version.max(s.doc.version) + 1;
        self.doc = s.doc;
        Rc::make_mut(&mut self.doc).version = v;
        self.caret = s.caret.min(self.doc.text.len());
        self.anchor = s.anchor.min(self.doc.text.len());
        self.history.last = None;
        self.pending = None;
        self.goal_x = None;
        self.touch();
    }

    /// Troca um trecho por texto, como um passo de desfazer (para apps e provedores).
    pub fn replace_range(&mut self, range: Range<usize>, with: &str) -> bool {
        let end = range.end.min(self.doc.text.len());
        let ok = self.replace(range.start.min(end)..end, with, EditKind::Other);
        self.seal();
        ok
    }

    pub(crate) fn fragment(&self, r: Range<usize>) -> Fragment {
        self.doc.fragment(r)
    }

    pub(crate) fn insert_fragment(&mut self, f: &Fragment) -> bool {
        if self.read_only {
            return false;
        }
        if let Some(max) = self.max_chars {
            let keep = self.doc.text.chars().count() - self.selected_text().chars().count();
            if keep + f.text.chars().count() > max {
                let t = f.text.clone();
                return self.replace(self.selection(), &t, EditKind::Other);
            }
        }
        let sel = self.selection();
        self.record(EditKind::Other);
        let d = Rc::make_mut(&mut self.doc);
        if !sel.is_empty() {
            d.replace(sel.clone(), "", &Attrs::default());
        }
        d.insert_fragment(sel.start, f);
        self.caret = sel.start + f.text.len();
        self.anchor = self.caret;
        self.seal();
        self.touch();
        true
    }

    // ---- formatação ----

    /// Estilo efetivo no cursor (o pendente, ou o do texto) — para a barra de ferramentas.
    pub fn current_attrs(&self) -> Attrs {
        if let Some(p) = &self.pending {
            return p.clone();
        }
        let sel = self.selection();
        if sel.is_empty() {
            return self.doc.attrs_at(self.caret);
        }
        let d = &self.doc;
        let mut a = d.runs_in(sel.start..sel.start + 1).next().map(|(_, a)| (**a).clone()).unwrap_or_default();
        for m in [Mark::Bold, Mark::Italic, Mark::Underline, Mark::Strike, Mark::Code] {
            m.set(&mut a, d.all(sel.clone(), |x| m.get(x)));
        }
        a
    }

    /// Estilo da próxima digitação (some ao mover o cursor).
    pub(crate) fn set_pending(&mut self, a: Option<Attrs>) {
        self.pending = a;
    }

    pub fn mark_active(&self, m: Mark) -> bool {
        m.get(&self.current_attrs())
    }

    /// Liga/desliga a marca na seleção (ligada em tudo = desliga). Sem seleção, vale
    /// para o que for digitado a seguir.
    pub fn toggle_mark(&mut self, m: Mark) -> bool {
        let sel = self.selection();
        if sel.is_empty() {
            let mut a = self.current_attrs();
            let on = !m.get(&a);
            m.set(&mut a, on);
            self.pending = Some(a);
            self.touch();
            return true;
        }
        let on = !self.doc.all(sel.clone(), |x| m.get(x));
        self.mutate(|d| d.set_attrs(sel, |a| m.set(a, on)))
    }

    fn style_selection(&mut self, f: impl Fn(&mut Attrs) + Clone) -> bool {
        let sel = self.selection();
        if sel.is_empty() {
            let mut a = self.current_attrs();
            f(&mut a);
            self.pending = Some(a);
            self.touch();
            return true;
        }
        self.mutate(|d| d.set_attrs(sel, f))
    }

    /// Cor do texto (`None` = a padrão).
    pub fn set_color(&mut self, c: Option<Color>) -> bool {
        self.style_selection(move |a| a.color = c)
    }

    /// Marca-texto (`None` tira).
    pub fn set_background(&mut self, c: Option<Color>) -> bool {
        self.style_selection(move |a| a.background = c)
    }

    /// Tira toda a formatação de texto da seleção.
    pub fn clear_formatting(&mut self) -> bool {
        self.style_selection(|a| *a = Attrs::default())
    }

    /// Link sob `i` (trecho inteiro e URL).
    pub fn link_at(&self, i: usize) -> Option<(Range<usize>, Rc<str>)> {
        let d = &self.doc;
        let probe = |k: usize| d.runs_in(k..k + 1).next().and_then(|(_, a)| a.link.clone());
        let url = probe(i).or_else(|| (i > 0).then(|| probe(i - 1)).flatten())?;
        let mut start = i.min(d.text.len());
        while start > 0 && probe(start - 1).as_ref() == Some(&url) {
            start -= 1;
        }
        let mut end = start;
        while end < d.text.len() && probe(end).as_ref() == Some(&url) {
            end += 1;
        }
        Some((start..end, url))
    }

    /// Põe (ou tira, com `None`) o link em `range`. Sem trecho e com URL, insere a
    /// própria URL como texto do link.
    pub fn set_link(&mut self, range: Range<usize>, url: Option<&str>) -> bool {
        let url: Option<Rc<str>> = url.map(str::trim).filter(|u| !u.is_empty()).map(Rc::from);
        if range.is_empty() {
            let Some(u) = url else { return false };
            let prev = self.pending.take();
            let mut a = prev.unwrap_or_else(|| self.doc.attrs_at(range.start));
            a.link = Some(u.clone());
            self.pending = Some(a);
            let ok = self.replace(range, &u, EditKind::Other);
            self.seal();
            return ok;
        }
        self.mutate(|d| d.set_attrs(range, |a| a.link = url.clone()))
    }

    // ---- blocos ----

    pub fn para_count(&self) -> usize {
        self.doc.para_count()
    }

    /// Bloco do parágrafo do cursor.
    pub fn block(&self) -> Block {
        self.doc.blocks[self.doc.para_of(self.caret)]
    }

    pub fn block_at(&self, para: usize) -> Option<Block> {
        self.doc.blocks.get(para).copied()
    }

    /// Bytes do parágrafo `p` (sem o `\n`).
    pub fn para_range(&self, p: usize) -> Range<usize> {
        self.doc.para_range(p)
    }

    pub(crate) fn selected_paras(&self) -> Range<usize> {
        self.doc.paras_in(&self.selection())
    }

    fn edit_blocks(&mut self, f: impl Fn(Block) -> Block) -> bool {
        let ps = self.selected_paras();
        self.mutate(|d| {
            for p in ps {
                let b = f(d.blocks[p]);
                d.set_block(p, b);
            }
        })
    }

    /// Põe os parágrafos da seleção no tipo `kind`; se já estão todos nele, volta a parágrafo.
    pub fn toggle_block(&mut self, kind: BlockKind) -> bool {
        let all = self.selected_paras().all(|p| self.doc.blocks[p].kind.same(kind));
        let target = if all { BlockKind::Paragraph } else { kind };
        self.edit_blocks(|b| Block { kind: target, ..b })
    }

    pub fn set_block_kind(&mut self, kind: BlockKind) -> bool {
        self.edit_blocks(|b| Block { kind, ..b })
    }

    pub fn set_align(&mut self, align: Align) -> bool {
        self.edit_blocks(|b| Block { align, ..b })
    }

    pub fn indent(&mut self) -> bool {
        self.edit_blocks(|b| Block { indent: (b.indent + 1).min(MAX_INDENT), ..b })
    }

    pub fn outdent(&mut self) -> bool {
        self.edit_blocks(|b| Block { indent: b.indent.saturating_sub(1), ..b })
    }

    /// Parágrafo de tarefa cuja caixa está sob `pos` (janela), pelo último layout.
    pub(crate) fn todo_box_at(&self, pos: crate::geometry::Point) -> Option<usize> {
        let v = self.view.borrow();
        let l = v.layout.as_ref().filter(|l| l.version == self.doc.version)?;
        let k = v.scale.max(1e-6);
        let (x, y) = ((pos.x - v.origin.x) / k, (pos.y - v.origin.y) / k + v.scroll);
        let p = l.paras.partition_point(|pl| pl.box_y <= y).checked_sub(1)?;
        let pl = &l.paras[p];
        let first = pl.layout.lines.first()?;
        let hit_x = x >= pl.x - super::layout::INDENT_W && x < pl.x;
        let hit_y = y >= pl.y + first.y && y < pl.y + first.y + first.h;
        (matches!(pl.block.kind, BlockKind::Todo(_)) && hit_x && hit_y).then_some(p)
    }

    /// Link clicado com Ctrl desde a última chamada.
    pub fn take_clicked_link(&mut self) -> Option<Rc<str>> {
        self.link_click.take()
    }

    /// Abre a edição de link na seleção (ou no link sob o cursor).
    pub fn open_link_editor(&mut self) {
        let sel = self.selection();
        let (range, url) = match self.link_at(self.caret) {
            Some((r, u)) if sel.is_empty() || (r.start <= sel.start && sel.end <= r.end) => (r, u.to_string()),
            _ => (sel, String::new()),
        };
        self.link_input.set_text(&url);
        self.link_input.select_all();
        self.link_range = Some(range);
        self.palette = None;
    }

    pub fn close_link_editor(&mut self) {
        self.link_range = None;
    }

    pub fn link_editor_open(&self) -> bool {
        self.link_range.is_some()
    }

    /// Aplica a URL digitada (vazia = tira o link) e fecha.
    pub fn apply_link_editor(&mut self) -> bool {
        let Some(r) = self.link_range.take() else { return false };
        let url = self.link_input.text().to_owned();
        let end = r.end.min(self.doc.text.len());
        let r = r.start.min(end)..end;
        let url = url.trim();
        if url.is_empty() {
            return self.set_link(r, None);
        }
        let ok = self.set_link(r.clone(), Some(url));
        if !r.is_empty() {
            self.set_caret(r.end, false);
        }
        ok
    }

    /// Marca/desmarca a tarefa do parágrafo `p`.
    pub fn toggle_todo(&mut self, p: usize) -> bool {
        let Some(b) = self.doc.blocks.get(p).copied() else { return false };
        let BlockKind::Todo(done) = b.kind else { return false };
        self.mutate(|d| d.set_block(p, Block { kind: BlockKind::Todo(!done), ..b }))
    }
}

//! Estado da `TreeView` guardado na view e a lógica pura (testável sem árvore):
//! achatamento com cache, filtro, seleção sobre a lista achatada e teclado.
//!
//! A árvore em si é do app: ele dá as raízes, os filhos de cada nó (`Children`) e o
//! rótulo. `flatten` percorre só o que está expandido (ou, com filtro, o que casa e os
//! ancestrais) e devolve as linhas na ordem da tela, com linhas sintéticas de
//! carregando, erro e "carregar mais".
use crate::components::overlay::SelectState;
use crate::cx::{EventCx, TimerId};
use crate::input::{Key, KeyEvent};
use super::selection::Mode;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Janela do duplo clique (a mesma do despacho de ponteiro).
const DOUBLE_TIME: Duration = Duration::from_millis(500);

/// Id de um nó. Para derivar de uma chave do app, use [`NodeIds`](super::NodeIds).
pub type NodeId = u64;

/// Filhos de um nó, como o app os conhece agora.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Children<'a> {
    /// Folha: sem chevron.
    Leaf,
    /// Expansível, filhos ainda chegando (ou nunca pedidos): linha "Carregando".
    Loading,
    /// A carga falhou: linha de erro com "Tentar de novo".
    Error(&'a str),
    /// Todos os filhos. Com a lista vazia o nó continua expansível e abre sem mostrar nada
    /// (sem linha "Vazio"): serve para o que só carrega ao abrir, como uma conexão offline.
    Nodes(&'a [NodeId]),
    /// Uma página dos filhos e quantos faltam: linha "Carregar mais (n)".
    Partial(&'a [NodeId], usize),
}

impl Children<'_> {
    /// Tem chevron.
    pub fn expandable(&self) -> bool {
        !matches!(self, Children::Leaf)
    }

    fn nodes(&self) -> &[NodeId] {
        match self {
            Children::Nodes(n) | Children::Partial(n, _) => n,
            _ => &[],
        }
    }
}

/// Estado mostrado junto dos filhos: `Children` diz o que há para listar e `ChildState`, o
/// que está acontecendo ao mesmo tempo (uma conexão que falhou mas tem scripts salvos).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildState<'a> {
    /// Linha "Carregando" acima dos filhos.
    Loading,
    /// Linha de erro com "Tentar de novo" acima dos filhos.
    Error(&'a str),
}

impl ChildState<'_> {
    fn row(&self) -> RowKind {
        match self {
            ChildState::Loading => RowKind::Loading,
            ChildState::Error(_) => RowKind::Error,
        }
    }
}

/// Extras do achatamento (`flatten_with`, `TreeState::rows_with`).
#[derive(Clone, Copy, Default)]
pub struct FlattenOpts<'f, 'a> {
    /// Estado junto dos filhos. Um nó com estado é expansível mesmo sendo `Leaf`.
    pub child_state: Option<&'f dyn Fn(NodeId) -> Option<ChildState<'a>>>,
    /// Se o nó casa o filtro (no lugar de `matches_filter` sobre o rótulo).
    pub matches: Option<&'f dyn Fn(NodeId, &str) -> bool>,
}

/// Tipo de uma linha achatada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// Um nó. `expanded` é o que a tela mostra (com filtro, os ancestrais de um acerto
    /// aparecem abertos mesmo fora de `expanded`); `matched` = o rótulo casa o filtro.
    Node { expandable: bool, expanded: bool, matched: bool },
    /// Sintética: filhos de `id` carregando.
    Loading,
    /// Sintética: a carga dos filhos de `id` falhou.
    Error,
    /// Sintética: faltam `n` filhos de `id`.
    LoadMore(usize),
}

/// Uma linha na ordem da tela. Nas sintéticas, `id` é o do pai.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatRow {
    pub id: NodeId,
    pub depth: u16,
    pub kind: RowKind,
    /// Primeira letra do rótulo em minúscula (type-ahead sem consultar o app).
    pub initial: char,
}

impl FlatRow {
    pub fn is_node(&self) -> bool {
        matches!(self.kind, RowKind::Node { .. })
    }
}

/// Se `name` contém `filter` sem diferenciar maiúsculas (port do `matches_filter` do
/// Violet). Filtros ASCII comparam no lugar, sem alocar.
pub fn matches_filter(name: &str, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    if filter.is_ascii() {
        let needle = filter.as_bytes();
        name.as_bytes().windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle))
    } else {
        match_span(name, filter).is_some()
    }
}

/// Trecho (bytes de `name`) do primeiro acerto de `filter`, sem diferenciar
/// maiúsculas, para destacar no rótulo. `None` sem acerto ou com filtro vazio.
pub fn match_span(name: &str, filter: &str) -> Option<std::ops::Range<usize>> {
    if filter.is_empty() {
        return None;
    }
    if filter.is_ascii() && name.is_ascii() {
        let needle = filter.as_bytes();
        let at = name.as_bytes().windows(needle.len()).position(|w| w.eq_ignore_ascii_case(needle))?;
        return Some(at..at + needle.len());
    }
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let needle: Vec<char> = filter.chars().map(lower).collect();
    for (start, _) in name.char_indices() {
        let mut it = name[start..].char_indices();
        let mut end = start;
        let mut ok = true;
        for &n in &needle {
            match it.next() {
                Some((i, c)) if lower(c) == n => end = start + i + c.len_utf8(),
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            return Some(start..end);
        }
    }
    None
}

fn initial(label: &str) -> char {
    label.chars().next().and_then(|c| c.to_lowercase().next()).unwrap_or('\0')
}

/// Achata a árvore na ordem da tela.
///
/// Sem filtro, desce só pelos nós em `expanded`; um expandido com `Loading`, `Error` ou
/// `Partial` ganha a linha sintética correspondente. Com filtro (já em minúsculas ou
/// não: a comparação ignora caixa), um nó aparece se casa ou se algum descendente
/// carregado casa; os ancestrais de um acerto aparecem abertos, e um acerto expandido
/// mostra os filhos dele sem filtro. Linhas sintéticas só aparecem fora do filtro.
pub fn flatten<'a, S: AsRef<str>>(
    roots: &[NodeId],
    children: impl Fn(NodeId) -> Children<'a>,
    label: impl Fn(NodeId) -> S,
    expanded: &HashSet<NodeId>,
    filter: &str,
) -> Vec<FlatRow> {
    flatten_with(roots, children, label, expanded, filter, FlattenOpts::default())
}

/// `flatten` com estado junto dos filhos e filtro do app.
pub fn flatten_with<'a, S: AsRef<str>>(
    roots: &[NodeId],
    children: impl Fn(NodeId) -> Children<'a>,
    label: impl Fn(NodeId) -> S,
    expanded: &HashSet<NodeId>,
    filter: &str,
    opts: FlattenOpts<'_, 'a>,
) -> Vec<FlatRow> {
    let mut out = Vec::new();
    let f = Flat { children: &children, label: &label, expanded, opts };
    for &r in roots {
        if filter.is_empty() {
            f.plain(r, 0, &mut out);
        } else {
            f.filtered(r, 0, filter, &mut out);
        }
    }
    out
}

struct Flat<'f, 'a, C, L> {
    children: &'f C,
    label: &'f L,
    expanded: &'f HashSet<NodeId>,
    opts: FlattenOpts<'f, 'a>,
}

impl<'a, S: AsRef<str>, C: Fn(NodeId) -> Children<'a>, L: Fn(NodeId) -> S> Flat<'_, 'a, C, L> {
    fn state(&self, id: NodeId) -> Option<ChildState<'a>> {
        self.opts.child_state.and_then(|f| f(id))
    }

    fn expandable(&self, id: NodeId, kids: &Children<'a>) -> bool {
        kids.expandable() || self.state(id).is_some()
    }

    fn plain(&self, id: NodeId, depth: u16, out: &mut Vec<FlatRow>) {
        let kids = (self.children)(id);
        let expandable = self.expandable(id, &kids);
        let open = expandable && self.expanded.contains(&id);
        let init = initial((self.label)(id).as_ref());
        out.push(FlatRow { id, depth, kind: RowKind::Node { expandable, expanded: open, matched: false }, initial: init });
        if open {
            self.kids(id, kids, depth + 1, out);
        }
    }

    /// Filhos de um nó aberto (sem filtro) e a linha sintética.
    fn kids(&self, id: NodeId, kids: Children<'a>, depth: u16, out: &mut Vec<FlatRow>) {
        let synth = |kind| FlatRow { id, depth, kind, initial: '\0' };
        // Em cima, para aparecer ao abrir mesmo com muitos filhos. `Loading`/`Error` já têm
        // a linha deles: a mesma não sai duas vezes.
        match self.state(id) {
            Some(ChildState::Loading) if matches!(kids, Children::Loading) => {}
            Some(ChildState::Error(_)) if matches!(kids, Children::Error(_)) => {}
            Some(s) => out.push(synth(s.row())),
            None => {}
        }
        match kids {
            Children::Leaf => {}
            Children::Loading => out.push(synth(RowKind::Loading)),
            Children::Error(_) => out.push(synth(RowKind::Error)),
            Children::Nodes(n) => n.iter().for_each(|&c| self.plain(c, depth, out)),
            Children::Partial(n, more) => {
                n.iter().for_each(|&c| self.plain(c, depth, out));
                if more > 0 {
                    out.push(synth(RowKind::LoadMore(more)));
                }
            }
        }
    }

    /// Devolve se algo foi emitido.
    fn filtered(&self, id: NodeId, depth: u16, filter: &str, out: &mut Vec<FlatRow>) -> bool {
        let kids = (self.children)(id);
        let label = (self.label)(id);
        let label = label.as_ref();
        let matched = self.opts.matches.map_or_else(|| matches_filter(label, filter), |f| f(id, filter));
        let expandable = self.expandable(id, &kids);
        let at = out.len();
        let row = |expanded| FlatRow { id, depth, kind: RowKind::Node { expandable, expanded, matched }, initial: initial(label) };
        out.push(row(true));
        let mut any = false;
        for &c in kids.nodes() {
            any |= self.filtered(c, depth + 1, filter, out);
        }
        if any {
            return true;
        }
        out.truncate(at);
        if !matched {
            return false;
        }
        let open = expandable && self.expanded.contains(&id);
        out.push(row(open));
        if open {
            self.kids(id, kids, depth + 1, out);
        }
        true
    }
}

/// O que uma tecla fez.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKey {
    Ignored,
    /// O foco foi para a linha `index` (rolar até ela).
    Moved(usize),
    /// O nó foi aberto (o app pode começar a carregar os filhos).
    Expanded(NodeId),
    Collapsed(NodeId),
    /// Enter no nó focado.
    Activate(NodeId),
    SelectAll,
}

/// Chave do cache: revisão de `expanded`/filtro e a geração do app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CacheKey {
    rev: u64,
    generation: u64,
}

#[derive(Clone, Debug, Default)]
struct Cache {
    key: Option<CacheKey>,
    rows: Option<Rc<[FlatRow]>>,
    /// Quantas vezes achatou (testes e bench).
    builds: u64,
}

/// Nó recém-aberto: os filhos entram com opacidade e deslocamento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entering {
    pub parent: NodeId,
    pub serial: u64,
}

/// Estado de uma [`TreeView`](super::TreeView).
#[derive(Clone, Debug, Default)]
pub struct TreeState {
    expanded: HashSet<NodeId>,
    /// Nós escolhidos.
    pub selected: BTreeSet<NodeId>,
    /// De onde o Shift estende.
    pub anchor: Option<NodeId>,
    /// Nó com o cursor do teclado.
    pub focus: Option<NodeId>,
    /// Última letra do type-ahead (a próxima igual cicla entre os nós com essa inicial).
    pub typeahead: Option<char>,
    filter: String,
    /// Sobe a cada mudança em `expanded` ou no filtro (invalida o cache).
    rev: u64,
    cache: RefCell<Cache>,
    pub(crate) entering: Option<Entering>,
    /// Último clique simples que alternou um nó (ver `click_toggles`).
    last_click: Option<(NodeId, Instant)>,
    /// Dica da linha: o nó à mostra e o timer do que está sob o mouse.
    pub(crate) tip: Option<NodeId>,
    pub(crate) tip_timer: Option<(NodeId, TimerId)>,
}

impl TreeState {
    pub fn new() -> Self {
        Self::default()
    }

    // ---- expansão ----

    pub fn is_expanded(&self, id: NodeId) -> bool {
        self.expanded.contains(&id)
    }

    pub fn expanded(&self) -> &HashSet<NodeId> {
        &self.expanded
    }

    /// Abre `id`; devolve se mudou. Os filhos entram animados.
    pub fn expand(&mut self, id: NodeId) -> bool {
        let changed = self.expanded.insert(id);
        if changed {
            self.rev += 1;
            let serial = self.entering.map_or(0, |e| e.serial + 1);
            self.entering = Some(Entering { parent: id, serial });
        }
        changed
    }

    /// Fecha `id`; devolve se mudou.
    pub fn collapse(&mut self, id: NodeId) -> bool {
        let changed = self.expanded.remove(&id);
        if changed {
            self.rev += 1;
        }
        changed
    }

    /// Abre ou fecha; devolve o novo estado (`true` = aberto).
    pub fn toggle(&mut self, id: NodeId) -> bool {
        if self.is_expanded(id) {
            self.collapse(id);
            false
        } else {
            self.expand(id);
            true
        }
    }

    /// Tira a dica de `id` (de qualquer nó com `None`), à mostra ou esperando. Devolve se havia
    /// uma à mostra.
    pub(crate) fn hide_tip(&mut self, id: Option<NodeId>, cx: &mut EventCx) -> bool {
        let is = |n: NodeId| id.is_none_or(|i| i == n);
        if let Some((_, t)) = self.tip_timer.take_if(|(n, _)| is(*n)) {
            cx.cancel_timer(t);
        }
        self.tip.take_if(|n| is(*n)).is_some()
    }

    /// Se este clique simples em `id` conta (`toggle_on_click`, `on_click`). O segundo de um duplo
    /// clique não conta, senão desfaria ou repetiria o primeiro.
    pub(crate) fn single_click(&mut self, id: NodeId, now: Instant) -> bool {
        let double = self.last_click.is_some_and(|(n, t)| n == id && now.saturating_duration_since(t) <= DOUBLE_TIME);
        self.last_click = (!double).then_some((id, now));
        !double
    }

    /// Troca o conjunto aberto de uma vez (restaurar sessão), sem animar.
    pub fn set_expanded(&mut self, ids: impl IntoIterator<Item = NodeId>) {
        self.expanded = ids.into_iter().collect();
        self.rev += 1;
    }

    // ---- filtro ----

    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// Troca o filtro (sem diferenciar maiúsculas); devolve se mudou. Ele casa com o rótulo,
    /// ou com o que `TreeView::filter_by` decidir.
    pub fn set_filter(&mut self, filter: impl Into<String>) -> bool {
        let f = filter.into().to_lowercase();
        if f == self.filter {
            return false;
        }
        self.filter = f;
        self.rev += 1;
        true
    }

    // ---- achatamento com cache ----

    /// Linhas achatadas. Só refaz o achatamento quando `expanded`, o filtro ou
    /// `generation` (que o app sobe quando a árvore dele muda) mudaram desde a última
    /// chamada; senão devolve o mesmo `Rc`.
    pub fn rows<'a, S: AsRef<str>>(&self, generation: u64, roots: &[NodeId], children: impl Fn(NodeId) -> Children<'a>, label: impl Fn(NodeId) -> S) -> Rc<[FlatRow]> {
        self.rows_with(generation, roots, children, label, FlattenOpts::default())
    }

    /// `rows` com os extras de `flatten_with`. Eles também entram no cache: suba `generation`
    /// quando a resposta deles mudar.
    pub fn rows_with<'a, S: AsRef<str>>(
        &self,
        generation: u64,
        roots: &[NodeId],
        children: impl Fn(NodeId) -> Children<'a>,
        label: impl Fn(NodeId) -> S,
        opts: FlattenOpts<'_, 'a>,
    ) -> Rc<[FlatRow]> {
        let key = CacheKey { rev: self.rev, generation };
        let mut c = self.cache.borrow_mut();
        if c.key == Some(key)
            && let Some(r) = &c.rows
        {
            return r.clone();
        }
        let rows: Rc<[FlatRow]> = flatten_with(roots, children, label, &self.expanded, &self.filter, opts).into();
        c.key = Some(key);
        c.rows = Some(rows.clone());
        c.builds += 1;
        rows
    }

    /// As linhas do último `rows` (o que a tela mostra), se houver.
    pub fn cached_rows(&self) -> Option<Rc<[FlatRow]>> {
        self.cache.borrow().rows.clone()
    }

    /// Quantas vezes o achatamento rodou (para medir o cache).
    pub fn flatten_count(&self) -> u64 {
        self.cache.borrow().builds
    }

    // ---- seleção ----

    pub fn is_selected(&self, id: NodeId) -> bool {
        self.selected.contains(&id)
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Clique em `id` (um nó de `rows`): `Replace` escolhe só ele, `Toggle` põe ou tira,
    /// `Extend` escolhe a faixa da âncora até ele e `AddExtend` soma essa faixa.
    pub fn click(&mut self, id: NodeId, mode: Mode, rows: &[FlatRow]) {
        match mode {
            Mode::Replace => {
                self.selected.clear();
                self.selected.insert(id);
                self.anchor = Some(id);
            }
            Mode::Toggle => {
                if !self.selected.remove(&id) {
                    self.selected.insert(id);
                }
                self.anchor = Some(id);
            }
            Mode::Extend | Mode::AddExtend => {
                let anchor = self.anchor.unwrap_or(id);
                let (a, b) = (index_of(rows, anchor), index_of(rows, id));
                if mode == Mode::Extend {
                    self.selected.clear();
                }
                match (a, b) {
                    (Some(a), Some(b)) => {
                        let (lo, hi) = (a.min(b), a.max(b));
                        self.selected.extend(rows[lo..=hi].iter().filter(|r| r.is_node()).map(|r| r.id));
                    }
                    _ => {
                        self.selected.insert(id);
                    }
                }
                self.anchor = Some(anchor);
            }
        }
        self.focus = Some(id);
    }

    /// Escolhe todos os nós de `rows`.
    pub fn select_all(&mut self, rows: &[FlatRow]) {
        self.selected = rows.iter().filter(|r| r.is_node()).map(|r| r.id).collect();
    }

    // ---- teclado ----

    /// Teclado na árvore focada: ↑↓ (Shift estende), PgUp/PgDn, Home/End, → abre ou vai
    /// ao primeiro filho, ← fecha ou vai ao pai, Enter ativa, `command()`+A escolhe tudo
    /// e letras fazem type-ahead. `page` = linhas visíveis.
    pub fn key(&mut self, ev: &KeyEvent, rows: &[FlatRow], page: usize) -> TreeKey {
        if rows.is_empty() {
            return TreeKey::Ignored;
        }
        if ev.command('a') {
            self.select_all(rows);
            return TreeKey::SelectAll;
        }
        let cur = self.focus.and_then(|f| index_of(rows, f));
        let page = page.max(1);
        let shift = ev.mods.shift;
        let target = match (ev.key, cur) {
            (Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End, None) => first_node(rows, 0, true),
            (Key::Up, Some(i)) => prev_node(rows, i),
            (Key::Down, Some(i)) => next_node(rows, i),
            (Key::PageUp, Some(i)) => first_node(rows, i.saturating_sub(page), true).or(Some(i)),
            (Key::PageDown, Some(i)) => first_node(rows, (i + page).min(rows.len() - 1), false).or(Some(i)),
            (Key::Home, Some(_)) => first_node(rows, 0, true),
            (Key::End, Some(_)) => first_node(rows, rows.len() - 1, false),
            (Key::Right, Some(i)) => match rows[i].kind {
                RowKind::Node { expandable: true, expanded: false, .. } => {
                    self.expand(rows[i].id);
                    return TreeKey::Expanded(rows[i].id);
                }
                RowKind::Node { expanded: true, .. } => match (i + 1..rows.len()).take_while(|&k| rows[k].depth > rows[i].depth).find(|&k| rows[k].is_node()) {
                    Some(k) => Some(k),
                    None => return TreeKey::Ignored,
                },
                _ => return TreeKey::Ignored,
            },
            (Key::Left, Some(i)) => {
                if let RowKind::Node { expanded: true, .. } = rows[i].kind
                    && self.collapse(rows[i].id)
                {
                    return TreeKey::Collapsed(rows[i].id);
                }
                match parent_index(rows, i) {
                    Some(p) => Some(p),
                    None => return TreeKey::Ignored,
                }
            }
            (Key::Enter, Some(i)) => return TreeKey::Activate(rows[i].id),
            (Key::Char(c), _) if !ev.mods.command() && !ev.mods.ctrl && !ev.mods.alt => {
                return match self.type_ahead(c, rows) {
                    Some(i) => {
                        self.click(rows[i].id, Mode::Replace, rows);
                        TreeKey::Moved(i)
                    }
                    None => TreeKey::Ignored,
                };
            }
            _ => return TreeKey::Ignored,
        };
        let Some(to) = target else { return TreeKey::Ignored };
        let id = rows[to].id;
        if shift {
            if self.anchor.is_none() {
                self.anchor = self.focus.or(Some(id));
            }
            self.click(id, Mode::Extend, rows);
        } else {
            self.click(id, Mode::Replace, rows);
        }
        TreeKey::Moved(to)
    }

    /// Próximo nó (depois do foco, cíclico) cuja inicial é `c` (reusa
    /// `SelectState::type_ahead`; linhas sintéticas não casam).
    fn type_ahead(&mut self, c: char, rows: &[FlatRow]) -> Option<usize> {
        let mut bufs = vec![[0u8; 4]; rows.len()];
        let labels = rows.iter().zip(bufs.iter_mut()).map(|(r, b)| if r.is_node() && r.initial != '\0' { &*r.initial.encode_utf8(b) } else { "" });
        let mut sel = match self.focus.and_then(|f| index_of(rows, f)) {
            Some(h) => SelectState { open: true, selected: None, highlighted: h },
            None => SelectState::default(),
        };
        self.typeahead = Some(c);
        sel.type_ahead(c, labels).then_some(sel.highlighted)
    }
}

/// Índice da linha do nó `id` (linhas sintéticas não contam).
pub fn index_of(rows: &[FlatRow], id: NodeId) -> Option<usize> {
    rows.iter().position(|r| r.id == id && r.is_node())
}

/// Índice do pai da linha `i` (a linha anterior mais rasa).
pub fn parent_index(rows: &[FlatRow], i: usize) -> Option<usize> {
    let d = rows.get(i)?.depth;
    (0..i).rev().find(|&k| rows[k].depth < d && rows[k].is_node())
}

fn next_node(rows: &[FlatRow], i: usize) -> Option<usize> {
    (i + 1..rows.len()).find(|&k| rows[k].is_node()).or(Some(i))
}

fn prev_node(rows: &[FlatRow], i: usize) -> Option<usize> {
    (0..i).rev().find(|&k| rows[k].is_node()).or(Some(i))
}

/// Primeiro nó a partir de `i` indo para frente (`forward`) ou para trás.
fn first_node(rows: &[FlatRow], i: usize, forward: bool) -> Option<usize> {
    if forward {
        (i..rows.len()).find(|&k| rows[k].is_node()).or_else(|| (0..i).rev().find(|&k| rows[k].is_node()))
    } else {
        (0..=i).rev().find(|&k| rows[k].is_node()).or_else(|| (i + 1..rows.len()).find(|&k| rows[k].is_node()))
    }
}

/// Onde os nós arrastados caem em relação à linha alvo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropPosition {
    Before,
    Inside,
    After,
}

impl DropPosition {
    /// Por terços da altura da linha: `y` é a fração 0..1 dentro dela.
    pub fn from_fraction(y: f32) -> Self {
        if y < 1.0 / 3.0 {
            DropPosition::Before
        } else if y > 2.0 / 3.0 {
            DropPosition::After
        } else {
            DropPosition::Inside
        }
    }
}

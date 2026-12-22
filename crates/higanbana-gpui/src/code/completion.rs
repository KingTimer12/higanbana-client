//! Autocompletar: itens dados pelo app, filtrados e ordenados pelo que já foi
//! digitado, e snippets com paradas (`${1:valor}`, `$0`) visitadas com Tab.
use super::state::{CodeEditorState, EditKind};
use crate::color::Color;
use std::ops::Range;

/// Tipo do item: escolhe o ícone/cor no popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompletionKind {
    Keyword,
    Function,
    Type,
    Table,
    View,
    Column,
    Schema,
    Variable,
    Constant,
    Snippet,
    Key,
    Text,
}

/// Texto a inserir com paradas de Tab dadas como intervalos (bytes de `text`), sem escapar nada.
/// São visitadas na ordem do vetor, a primeira já selecionada ao inserir; na última o snippet
/// acaba. Sem paradas, o cursor vai para o fim.
///
/// ```ignore
/// Snippet::new("count(expr)").stop(6..10).stop(11..11) // seleciona `expr`, Tab sai do `)`
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snippet {
    pub text: String,
    pub stops: Vec<Range<usize>>,
}

impl Snippet {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), stops: Vec::new() }
    }

    pub fn stop(mut self, r: Range<usize>) -> Self {
        self.stops.push(r);
        self
    }

    /// Lê a forma marcada: `${1:valor}`, `$1`, `$0` (`\$` é um `$` comum). Sem `$0`, a saída é o
    /// fim do texto.
    pub fn parse(marked: &str) -> Self {
        let (text, mut stops) = parse_snippet(marked);
        if !stops.is_empty() && !marked.contains("$0") && !marked.contains("${0") {
            stops.push(text.len()..text.len());
        }
        Self { text, stops }
    }
}

/// Item da lista.
#[derive(Debug, Clone, PartialEq)]
pub struct CompletionItem {
    pub label: String,
    /// Texto inserido (padrão: `label`). Aceita paradas de snippet: `${1:nome}`, `$1`, `$0`.
    pub insert: Option<String>,
    /// Texto inserido com paradas em intervalos; vence `insert`.
    pub snippet: Option<Snippet>,
    /// Chave do app (índice, hash...), devolvida com o item em `on_accept`.
    pub key: Option<u64>,
    /// Texto à direita, discreto (tipo da coluna, assinatura...).
    pub detail: String,
    pub kind: CompletionKind,
    /// Ícone registrado no lugar da letra do tipo.
    pub icon: Option<&'static str>,
    /// Cor do ícone/letra no lugar da cor do tipo.
    pub color: Option<Color>,
}

impl CompletionItem {
    pub fn new(label: impl Into<String>, kind: CompletionKind) -> Self {
        Self { label: label.into(), insert: None, snippet: None, key: None, detail: String::new(), kind, icon: None, color: None }
    }

    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = d.into();
        self
    }

    pub fn insert(mut self, s: impl Into<String>) -> Self {
        self.insert = Some(s.into());
        self
    }

    pub fn snippet(mut self, s: Snippet) -> Self {
        self.snippet = Some(s);
        self
    }

    /// Chave do app para achar o item original em `on_accept`.
    pub fn key(mut self, k: u64) -> Self {
        self.key = Some(k);
        self
    }

    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }
}

/// O que abriu o pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionTrigger {
    /// Caractere digitado.
    Typed(char),
    /// Ctrl+Espaço.
    Invoked,
    /// Lista aberta e o texto mudou (atualizar).
    Refresh,
}

/// Pedido ao provedor do app.
#[derive(Debug, Clone)]
pub struct CompletionRequest<'a> {
    pub text: &'a str,
    pub cursor: usize,
    /// Palavra antes do cursor (o que será trocado, por padrão).
    pub word: Range<usize>,
    pub trigger: CompletionTrigger,
}

impl CompletionRequest<'_> {
    pub fn prefix(&self) -> &str {
        &self.text[self.word.clone()]
    }
}

/// Resposta do provedor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Completion {
    pub items: Vec<CompletionItem>,
    /// Trecho trocado ao aceitar (padrão: a palavra antes do cursor).
    pub range: Option<Range<usize>>,
    /// Filtra e ordena pelo prefixo digitado (desligue se o app já fez isso).
    pub filter: bool,
    /// Mostra "carregando" no rodapé; quando os dados chegam, o app chama
    /// `CodeEditorState::refresh_completion`.
    pub loading: bool,
}

impl Completion {
    pub fn new(items: Vec<CompletionItem>) -> Self {
        Self { items, range: None, filter: true, loading: false }
    }
}

/// Lista aberta: itens, os visíveis depois do filtro e o escolhido.
#[derive(Debug, Clone)]
pub(crate) struct Popup {
    pub items: Vec<CompletionItem>,
    /// `(índice em items, bytes do label que casaram com o prefixo)`.
    pub shown: Vec<(u32, u32)>,
    pub selected: usize,
    pub range: Range<usize>,
    pub filter: bool,
    pub loading: bool,
    /// O que estava digitado quando a lista foi montada.
    pub prefix: String,
}

/// Qualidade do casamento de `label` com `prefix` (menor é melhor) e quantos bytes
/// do começo realçar. `None` = não casa.
pub(crate) fn rank(label: &str, prefix: &str) -> Option<(u8, usize)> {
    if prefix.is_empty() {
        return Some((3, 0));
    }
    if label.starts_with(prefix) {
        return Some((0, prefix.len()));
    }
    let n = prefix.len();
    if label.len() >= n && label.is_char_boundary(n) && label[..n].eq_ignore_ascii_case(prefix) {
        return Some((1, n));
    }
    let lower = label.to_lowercase();
    let p = prefix.to_lowercase();
    if lower.contains(&p) {
        return Some((2, 0));
    }
    // Subsequência ("slct" casa "select").
    let mut it = lower.chars();
    p.chars().all(|c| it.any(|d| d == c)).then_some((4, 0))
}

impl Popup {
    fn refilter(&mut self, prefix: &str) {
        self.shown.clear();
        if !self.filter {
            self.shown.extend((0..self.items.len() as u32).map(|i| (i, 0)));
        } else {
            let mut ranked: Vec<(u8, u32, u32)> =
                self.items.iter().enumerate().filter_map(|(i, it)| rank(&it.label, prefix).map(|(r, m)| (r, i as u32, m as u32))).collect();
            // Estável: dentro da mesma qualidade, a ordem do app.
            ranked.sort_by_key(|(r, i, _)| (*r, *i));
            self.shown.extend(ranked.into_iter().map(|(_, i, m)| (i, m)));
        }
    }

    fn chosen(&self) -> Option<&CompletionItem> {
        self.shown.get(self.selected).map(|&(i, _)| &self.items[i as usize])
    }

    /// Escolhe o mesmo item de `old` (as listas podem ter mudado de ordem); sem ele, a mesma
    /// posição.
    fn keep_choice(&mut self, old: &Popup) {
        let Some(want) = old.chosen().filter(|_| old.selected > 0) else { return };
        let same = |it: &CompletionItem| it.label == want.label && it.kind == want.kind && it.key == want.key;
        let at = self.shown.iter().position(|&(i, _)| same(&self.items[i as usize]));
        self.selected = at.unwrap_or(old.selected).min(self.shown.len().saturating_sub(1));
    }
}

/// Paradas de Tab de um snippet inserido, em bytes do texto (seguem as edições).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SnippetStops {
    /// Começo do texto inserido (limite esquerdo da área do snippet).
    start: usize,
    stops: Vec<Range<usize>>,
}

impl SnippetStops {
    /// Acompanha a troca de `r` por `len` bytes: paradas depois andam, a parada que
    /// contém (ou encosta na) edição cresce.
    pub fn follow(&mut self, r: Range<usize>, len: usize) {
        let delta = len as isize - r.len() as isize;
        let mv = |p: usize| (p as isize + delta).max(0) as usize;
        if r.end <= self.start && r.start < self.start {
            self.start = mv(self.start);
        }
        for s in &mut self.stops {
            if r.end < s.start || (r.end == s.start && r.start < r.end) {
                *s = mv(s.start)..mv(s.end);
            } else if r.start <= s.end {
                s.start = s.start.min(r.start);
                s.end = mv(s.end.max(r.end)).max(s.start);
            }
        }
    }

    /// Próxima parada (remove-a da fila).
    pub fn next(&mut self) -> Option<Range<usize>> {
        (!self.stops.is_empty()).then(|| self.stops.remove(0))
    }

    pub fn is_empty(&self) -> bool {
        self.stops.is_empty()
    }

    /// `p` ainda está dentro da área do snippet (do começo até a última parada)?
    fn contains(&self, p: usize) -> bool {
        p >= self.start && self.stops.iter().any(|r| p <= r.end)
    }
}

/// Texto do snippet sem as marcações e as paradas (relativas): `$1..$n` em ordem e
/// `$0` (ou o fim) por último.
pub(crate) fn parse_snippet(s: &str) -> (String, Vec<Range<usize>>) {
    let mut out = String::with_capacity(s.len());
    let mut stops: Vec<(u32, Range<usize>)> = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < s.len() {
        if b[i] == b'\\' && i + 1 < s.len() && b[i + 1] == b'$' {
            out.push('$');
            i += 2;
            continue;
        }
        if b[i] == b'$' {
            let rest = &s[i + 1..];
            let n_digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if n_digits > 0 {
                let n: u32 = rest[..n_digits].parse().unwrap_or(0);
                stops.push((n, out.len()..out.len()));
                i += 1 + n_digits;
                continue;
            }
            if let Some(body) = rest.strip_prefix('{') {
                let n_digits = body.bytes().take_while(u8::is_ascii_digit).count();
                if let (true, Some(close)) = (n_digits > 0, body.find('}')) {
                    let n: u32 = body[..n_digits].parse().unwrap_or(0);
                    let value = body[n_digits..close].strip_prefix(':').unwrap_or("");
                    let start = out.len();
                    out.push_str(value);
                    stops.push((n, start..out.len()));
                    i += 2 + close + 1;
                    continue;
                }
            }
        }
        let c = s[i..].chars().next().expect("fronteira");
        out.push(c);
        i += c.len_utf8();
    }
    // $0 é a saída: depois de todas.
    stops.sort_by_key(|(n, _)| if *n == 0 { u32::MAX } else { *n });
    (out, stops.into_iter().map(|(_, r)| r).collect())
}

impl CodeEditorState {
    /// A lista está aberta (com itens ou carregando)?
    pub fn completion_open(&self) -> bool {
        self.popup.as_ref().is_some_and(|p| !p.shown.is_empty() || p.loading)
    }

    /// Itens visíveis: `(item, bytes realçados do label, escolhido?)`.
    pub fn completion_items(&self) -> impl Iterator<Item = (&CompletionItem, usize, bool)> {
        let p = self.popup.as_ref();
        let sel = p.map_or(0, |p| p.selected);
        p.into_iter().flat_map(|p| p.shown.iter()).enumerate().map(move |(k, (i, m))| {
            let p = self.popup.as_ref().expect("iterando a lista");
            (&p.items[*i as usize], *m as usize, k == sel)
        })
    }

    pub fn completion_selected(&self) -> Option<usize> {
        self.popup.as_ref().filter(|p| !p.shown.is_empty()).map(|p| p.selected)
    }

    pub fn completion_loading(&self) -> bool {
        self.popup.as_ref().is_some_and(|p| p.loading)
    }

    /// Onde a lista se ancora (começo do trecho que será trocado).
    pub fn completion_anchor(&self) -> Option<usize> {
        self.popup.as_ref().map(|p| p.range.start)
    }

    /// Abre/atualiza a lista com a resposta do provedor (`None` fecha). Com a mesma palavra
    /// (dados novos chegaram) mantém o item escolhido; se a palavra mudou, volta ao primeiro,
    /// que é o melhor resultado.
    pub fn set_completion(&mut self, c: Option<Completion>) {
        let Some(c) = c.filter(|c| !c.items.is_empty() || c.loading) else {
            self.popup = None;
            return;
        };
        let word = self.word_before_caret();
        let range = c.range.clone().unwrap_or(word);
        let range = range.start.min(self.caret)..range.end.clamp(self.caret, self.text.len());
        let prefix = self.text[range.start..self.caret].to_owned();
        let mut p = Popup { items: c.items, shown: Vec::new(), selected: 0, range, filter: c.filter, loading: c.loading, prefix: prefix.clone() };
        p.refilter(&prefix);
        if let Some(old) = self.popup.as_ref().filter(|o| o.prefix == prefix) {
            p.keep_choice(old);
        }
        if p.shown.is_empty() && !p.loading {
            self.popup = None;
            return;
        }
        self.popup = Some(p);
    }

    /// Os dados da lista mudaram (o catálogo chegou): o `CodeEditor` pergunta de novo ao provedor
    /// no cursor atual, no próximo quadro, com `CompletionTrigger::Refresh`. Sem lista aberta
    /// não faz nada. Chame `cx.notify()` depois. Devolve se havia lista.
    pub fn refresh_completion(&mut self) -> bool {
        self.refresh.set(self.completion_open());
        self.refresh.get()
    }

    /// Consome o pedido de `refresh_completion` (a lista pode ter fechado nesse meio tempo).
    pub(crate) fn take_refresh(&self) -> bool {
        self.refresh.replace(false) && self.completion_open()
    }

    pub fn close_completion(&mut self) {
        self.popup = None;
    }

    /// ↑/↓ na lista (dá a volta).
    pub fn completion_move(&mut self, delta: isize) {
        if let Some(p) = self.popup.as_mut().filter(|p| !p.shown.is_empty()) {
            let n = p.shown.len() as isize;
            p.selected = (p.selected as isize + delta).rem_euclid(n) as usize;
        }
    }

    pub fn completion_select(&mut self, k: usize) {
        if let Some(p) = self.popup.as_mut().filter(|p| k < p.shown.len()) {
            p.selected = k;
        }
    }

    /// Aceita o item escolhido: troca o trecho, entra no snippet (seleciona a primeira
    /// parada). Devolve o item aceito.
    pub fn accept_completion(&mut self) -> Option<CompletionItem> {
        let p = self.popup.take()?;
        let &(i, _) = p.shown.get(p.selected)?;
        let item = p.items.into_iter().nth(i as usize)?;
        if self.read_only {
            return Some(item);
        }
        let r = p.range.start..p.range.end.max(self.caret).min(self.text.len());
        match &item.snippet {
            Some(s) => self.insert_snippet(r, s),
            None => self.insert_snippet(r, &Snippet::parse(item.insert.as_deref().unwrap_or(&item.label))),
        }
        Some(item)
    }

    /// Troca `range` pelo snippet (um passo de desfazer) e seleciona a primeira parada; Tab visita
    /// as outras. Intervalos fora do texto ou no meio de um caractere são ajustados.
    pub fn insert_snippet(&mut self, range: Range<usize>, s: &Snippet) {
        if self.read_only {
            return;
        }
        let r = self.boundary(range.start)..self.boundary(range.end.max(range.start));
        let base = r.start;
        let end = base + s.text.len();
        self.history.seal();
        self.snippet = None;
        self.replace(r, &s.text, EditKind::Other, (end, end));
        self.history.seal();
        let mut stops: Vec<Range<usize>> = s
            .stops
            .iter()
            .map(|s| {
                let a = self.boundary((base + s.start).min(end));
                a..self.boundary((base + s.end).min(end)).max(a)
            })
            .collect();
        if !stops.is_empty() {
            let first = stops.remove(0);
            self.set_selection(first);
            self.snippet = (!stops.is_empty()).then_some(SnippetStops { start: base, stops });
        }
    }

    /// Há paradas de snippet pela frente (Tab vai para a próxima)?
    pub fn in_snippet(&self) -> bool {
        self.snippet.as_ref().is_some_and(|s| !s.is_empty())
    }

    /// Tab dentro do snippet: seleciona a próxima parada.
    pub fn next_snippet_stop(&mut self) -> bool {
        let Some(s) = self.snippet.as_mut() else { return false };
        let Some(r) = s.next() else {
            self.snippet = None;
            return false;
        };
        if s.is_empty() {
            self.snippet = None;
        }
        let r = r.start.min(self.text.len())..r.end.min(self.text.len());
        self.set_selection(r);
        true
    }

    /// Sai do snippet quando o cursor deixa a área dele (clique, setas para longe).
    pub fn check_snippet(&mut self) {
        if self.snippet.as_ref().is_some_and(|s| !s.contains(self.caret) || !s.contains(self.anchor)) {
            self.snippet = None;
        }
    }
}

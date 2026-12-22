//! Estado puro do `DiffView`: textos, blocos do diff de linhas, linhas visíveis (com os
//! trechos iguais recolhidos) para o modo atual e segmentos de pintura de uma linha.
use super::diff::{diff, diff_words, DiffTag};
use crate::code::Token;
use crate::code::TokenKind;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// Unificado (uma coluna, `-`/`+`) ou lado a lado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiffMode {
    #[default]
    Unified,
    Split,
}

/// Tipo de uma linha visível.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Equal,
    /// Unificado: linha apagada (`old`); `new` é a inserida emparelhada, se houver.
    Delete,
    /// Unificado: linha inserida (`new`); `old` é a apagada emparelhada, se houver.
    Insert,
    /// Lado a lado: par apagada/inserida; um lado `None` vira espaço vazio.
    Change,
    /// `hidden` linhas iguais do bloco `block` recolhidas (clique expande).
    Fold { block: usize, hidden: usize },
}

/// Linha visível: índices (base 0) nas linhas antigas e novas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffRow {
    pub kind: RowKind,
    pub old: Option<usize>,
    pub new: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Block {
    Equal { old: usize, new: usize, len: usize },
    Change { old: Range<usize>, new: Range<usize> },
}

/// Faixas de linha de um texto (`\n` separa, `\r` final ignorado).
fn line_ranges(s: &str) -> Vec<Range<usize>> {
    if s.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut start = 0;
    for (i, _) in s.match_indices('\n').chain(std::iter::once((s.len(), ""))) {
        let end = if s[start..i].ends_with('\r') { i - 1 } else { i };
        out.push(start..end);
        start = i + 1;
    }
    // `"a\n"`: a última linha vazia depois do `\n` final não conta.
    if s.ends_with('\n') {
        out.pop();
    }
    out
}

#[derive(Debug, Clone)]
pub struct DiffState {
    old: String,
    new: String,
    old_lines: Vec<Range<usize>>,
    new_lines: Vec<Range<usize>>,
    blocks: Vec<Block>,
    mode: DiffMode,
    context: usize,
    expanded: HashSet<usize>,
    rows: Vec<DiffRow>,
    stats: (usize, usize),
    max_columns: usize,
}

impl Default for DiffState {
    fn default() -> Self {
        Self::new("", "")
    }
}

impl DiffState {
    pub fn new(old: &str, new: &str) -> Self {
        let mut s = Self {
            old: String::new(),
            new: String::new(),
            old_lines: Vec::new(),
            new_lines: Vec::new(),
            blocks: Vec::new(),
            mode: DiffMode::Unified,
            context: 3,
            expanded: HashSet::new(),
            rows: Vec::new(),
            stats: (0, 0),
            max_columns: 0,
        };
        s.set_texts(old, new);
        s
    }

    /// Linhas iguais mostradas em volta de cada mudança (padrão 3).
    pub fn context(mut self, n: usize) -> Self {
        self.set_context(n);
        self
    }

    pub fn mode(mut self, m: DiffMode) -> Self {
        self.set_mode(m);
        self
    }

    pub fn set_context(&mut self, n: usize) {
        self.context = n;
        self.rebuild_rows();
    }

    pub fn set_mode(&mut self, m: DiffMode) {
        if self.mode != m {
            self.mode = m;
            self.rebuild_rows();
        }
    }

    pub fn current_mode(&self) -> DiffMode {
        self.mode
    }

    pub fn toggle_mode(&mut self) {
        self.set_mode(match self.mode {
            DiffMode::Unified => DiffMode::Split,
            DiffMode::Split => DiffMode::Unified,
        });
    }

    /// Troca os textos e refaz o diff (os blocos expandidos voltam a recolher).
    pub fn set_texts(&mut self, old: &str, new: &str) {
        self.old = old.to_owned();
        self.new = new.to_owned();
        self.old_lines = line_ranges(&self.old);
        self.new_lines = line_ranges(&self.new);
        // Linhas viram ids: o Myers compara inteiros, não strings.
        let mut ids: HashMap<&str, u32> = HashMap::new();
        let mut a = Vec::with_capacity(self.old_lines.len());
        let mut b = Vec::with_capacity(self.new_lines.len());
        for (text, lines, out) in [(&self.old, &self.old_lines, &mut a), (&self.new, &self.new_lines, &mut b)] {
            for r in lines {
                let n = ids.len() as u32;
                out.push(*ids.entry(&text[r.clone()]).or_insert(n));
            }
        }
        self.blocks.clear();
        self.stats = (0, 0);
        for op in diff(&a, &b) {
            match op.tag {
                DiffTag::Equal => self.blocks.push(Block::Equal { old: op.old.start, new: op.new.start, len: op.old.len() }),
                _ => {
                    self.stats.0 += op.new.len();
                    self.stats.1 += op.old.len();
                    match self.blocks.last_mut() {
                        Some(Block::Change { old, new }) => {
                            old.end = op.old.end;
                            new.end = op.new.end;
                        }
                        _ => self.blocks.push(Block::Change { old: op.old, new: op.new }),
                    }
                }
            }
        }
        let cols = |t: &str, ls: &[Range<usize>]| ls.iter().map(|r| t[r.clone()].chars().count()).max().unwrap_or(0);
        self.max_columns = cols(&self.old, &self.old_lines).max(cols(&self.new, &self.new_lines));
        self.expanded.clear();
        self.rebuild_rows();
    }

    fn rebuild_rows(&mut self) {
        let mut rows = Vec::new();
        let last = self.blocks.len().saturating_sub(1);
        for (bi, b) in self.blocks.iter().enumerate() {
            match b {
                Block::Equal { old, new, len } => {
                    let eq = |i: usize| DiffRow { kind: RowKind::Equal, old: Some(old + i), new: Some(new + i) };
                    let c = self.context;
                    let (head, tail) = match (bi == 0, bi == last) {
                        (true, true) => (*len, 0),
                        (true, false) => (0, c),
                        (false, true) => (c, 0),
                        (false, false) => (c, c),
                    };
                    let hidden = len.saturating_sub(head + tail);
                    if hidden < 2 || self.expanded.contains(&bi) {
                        rows.extend((0..*len).map(eq));
                    } else {
                        rows.extend((0..head).map(eq));
                        rows.push(DiffRow { kind: RowKind::Fold { block: bi, hidden }, old: Some(old + head), new: Some(new + head) });
                        rows.extend((len - tail..*len).map(eq));
                    }
                }
                Block::Change { old, new } => {
                    let pair = |i: usize, r: &Range<usize>| (r.start + i < r.end).then_some(r.start + i);
                    match self.mode {
                        DiffMode::Unified => {
                            rows.extend(old.clone().enumerate().map(|(i, o)| DiffRow { kind: RowKind::Delete, old: Some(o), new: pair(i, new) }));
                            rows.extend(new.clone().enumerate().map(|(i, n)| DiffRow { kind: RowKind::Insert, old: pair(i, old), new: Some(n) }));
                        }
                        DiffMode::Split => {
                            let n = old.len().max(new.len());
                            rows.extend((0..n).map(|i| DiffRow { kind: RowKind::Change, old: pair(i, old), new: pair(i, new) }));
                        }
                    }
                }
            }
        }
        self.rows = rows;
    }

    /// Linhas visíveis no modo atual.
    pub fn rows(&self) -> &[DiffRow] {
        &self.rows
    }

    /// Os dois textos vazios.
    pub fn is_empty(&self) -> bool {
        self.old_lines.is_empty() && self.new_lines.is_empty()
    }

    /// Sem diferenças (nem linhas inseridas nem apagadas).
    pub fn is_identical(&self) -> bool {
        self.stats == (0, 0)
    }

    /// `(inseridas, apagadas)`.
    pub fn stats(&self) -> (usize, usize) {
        self.stats
    }

    /// Caracteres da linha mais longa (dos dois lados): largura do conteúdo.
    pub fn max_columns(&self) -> usize {
        self.max_columns
    }

    pub fn old_text(&self) -> &str {
        &self.old
    }

    pub fn new_text(&self) -> &str {
        &self.new
    }

    pub fn old_line(&self, i: usize) -> &str {
        self.old_lines.get(i).map_or("", |r| &self.old[r.clone()])
    }

    pub fn new_line(&self, i: usize) -> &str {
        self.new_lines.get(i).map_or("", |r| &self.new[r.clone()])
    }

    pub fn old_len(&self) -> usize {
        self.old_lines.len()
    }

    pub fn new_len(&self) -> usize {
        self.new_lines.len()
    }

    /// Mostra todas as linhas do bloco recolhido `block`.
    pub fn expand(&mut self, block: usize) {
        if self.expanded.insert(block) {
            self.rebuild_rows();
        }
    }

    /// Recolhe de novo o bloco `block` (o de `RowKind::Fold`).
    pub fn collapse(&mut self, block: usize) {
        if self.expanded.remove(&block) {
            self.rebuild_rows();
        }
    }

    pub fn is_expanded(&self, block: usize) -> bool {
        self.expanded.contains(&block)
    }

    pub fn expand_all(&mut self) {
        self.expanded = (0..self.blocks.len()).collect();
        self.rebuild_rows();
    }

    pub fn collapse_all(&mut self) {
        self.expanded.clear();
        self.rebuild_rows();
    }

    /// Faixas que mudaram, por palavras, entre a linha antiga `old` e a nova `new`
    /// (vazio para linhas longas demais: aí a linha inteira já está pintada).
    pub fn word_changes(&self, old: usize, new: usize) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
        const MAX: usize = 2000;
        let (a, b) = (self.old_line(old), self.new_line(new));
        if a.len() > MAX || b.len() > MAX {
            return (Vec::new(), Vec::new());
        }
        diff_words(a, b)
    }
}

/// Corta `0..len` nas fronteiras das fichas e das faixas mudadas: `(faixa, tipo da ficha,
/// dentro de uma mudança)`. Fichas e mudanças em ordem e sem sobreposição.
pub fn segments(len: usize, tokens: &[Token], changes: &[Range<usize>]) -> Vec<(Range<usize>, Option<TokenKind>, bool)> {
    let mut cuts: Vec<usize> = vec![0, len];
    for t in tokens {
        cuts.extend([t.start as usize, t.end as usize]);
    }
    for c in changes {
        cuts.extend([c.start, c.end]);
    }
    cuts.retain(|&c| c <= len);
    cuts.sort_unstable();
    cuts.dedup();
    let (mut ti, mut ci) = (0, 0);
    let mut out = Vec::new();
    for w in cuts.windows(2) {
        let (s, e) = (w[0], w[1]);
        while ti < tokens.len() && (tokens[ti].end as usize) <= s {
            ti += 1;
        }
        while ci < changes.len() && changes[ci].end <= s {
            ci += 1;
        }
        let kind = tokens.get(ti).filter(|t| (t.start as usize) <= s).map(|t| t.kind);
        let changed = changes.get(ci).is_some_and(|c| c.start <= s);
        out.push((s..e, kind, changed));
    }
    out
}

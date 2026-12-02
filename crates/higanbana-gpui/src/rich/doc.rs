//! Documento de texto rico: o texto (parágrafos separados por `\n`), trechos de estilo
//! que cobrem o texto inteiro e um bloco por parágrafo (título, lista, citação...).
//! Toda edição passa por `replace`, que mantém os três coerentes.
use crate::color::Color;
use std::ops::Range;
use std::rc::Rc;

/// Estilo de um trecho de texto.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Attrs {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Código em linha: fonte monoespaçada e fundo.
    pub code: bool,
    pub color: Option<Color>,
    /// Marca-texto.
    pub background: Option<Color>,
    pub link: Option<Rc<str>>,
}

impl Attrs {
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// Liga/desliga de uma marca simples (o que os botões da barra alternam).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
}

impl Mark {
    pub(crate) fn get(self, a: &Attrs) -> bool {
        match self {
            Mark::Bold => a.bold,
            Mark::Italic => a.italic,
            Mark::Underline => a.underline,
            Mark::Strike => a.strike,
            Mark::Code => a.code,
        }
    }

    pub(crate) fn set(self, a: &mut Attrs, on: bool) {
        match self {
            Mark::Bold => a.bold = on,
            Mark::Italic => a.italic = on,
            Mark::Underline => a.underline = on,
            Mark::Strike => a.strike = on,
            Mark::Code => a.code = on,
        }
    }
}

/// Tipo de um parágrafo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BlockKind {
    #[default]
    Paragraph,
    /// Título de nível 1 a 3.
    Heading(u8),
    Bullet,
    Numbered,
    /// Item de tarefa (marcado ou não).
    Todo(bool),
    Quote,
    CodeBlock,
}

impl BlockKind {
    pub fn is_list(self) -> bool {
        matches!(self, BlockKind::Bullet | BlockKind::Numbered | BlockKind::Todo(_))
    }

    /// Mesmo tipo, ignorando o "marcado" da tarefa.
    pub(crate) fn same(self, other: BlockKind) -> bool {
        match (self, other) {
            (BlockKind::Todo(_), BlockKind::Todo(_)) => true,
            _ => self == other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// Formato de um parágrafo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Block {
    pub kind: BlockKind,
    pub align: Align,
    /// Nível de recuo (listas aninhadas), 0..=6.
    pub indent: u8,
}

impl Block {
    pub const fn new(kind: BlockKind) -> Self {
        Self { kind, align: Align::Left, indent: 0 }
    }

    /// Bloco que um parágrafo novo (quebrado deste) herda.
    pub(crate) fn continued(self) -> Self {
        let kind = match self.kind {
            BlockKind::Heading(_) => BlockKind::Paragraph,
            BlockKind::Todo(_) => BlockKind::Todo(false),
            k => k,
        };
        Self { kind, ..self }
    }
}

pub(crate) const MAX_INDENT: u8 = 6;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Run {
    pub len: usize,
    pub attrs: Rc<Attrs>,
}

/// Pedaço copiado (texto, estilos e blocos), para colar com formatação.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fragment {
    pub(crate) text: String,
    pub(crate) runs: Vec<Run>,
    /// Blocos dos parágrafos tocados (o primeiro só vale se o pedaço começa no início dele).
    pub(crate) blocks: Vec<Block>,
}

impl Fragment {
    pub fn text(&self) -> &str {
        &self.text
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Doc {
    pub text: String,
    pub runs: Vec<Run>,
    pub blocks: Vec<Block>,
    /// Início (byte) de cada parágrafo.
    pub starts: Vec<usize>,
    /// Muda a cada edição (chave de cache).
    pub version: u64,
}

impl Default for Doc {
    fn default() -> Self {
        Self { text: String::new(), runs: Vec::new(), blocks: vec![Block::default()], starts: vec![0], version: 0 }
    }
}

fn starts_of(text: &str) -> Vec<usize> {
    std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect()
}

impl Doc {
    pub fn plain(text: &str) -> Self {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let starts = starts_of(&text);
        let runs = if text.is_empty() { Vec::new() } else { vec![Run { len: text.len(), attrs: Rc::default() }] };
        Self { blocks: vec![Block::default(); starts.len()], runs, starts, text, version: 0 }
    }

    pub fn para_count(&self) -> usize {
        self.starts.len()
    }

    /// Bytes do parágrafo `p`, sem o `\n`.
    pub fn para_range(&self, p: usize) -> Range<usize> {
        let s = self.starts[p];
        let e = self.starts.get(p + 1).map_or(self.text.len(), |n| n - 1);
        s..e
    }

    pub fn para_of(&self, i: usize) -> usize {
        self.starts.partition_point(|&s| s <= i).saturating_sub(1)
    }

    /// Parágrafos tocados por `r` (o último inclusive).
    pub fn paras_in(&self, r: &Range<usize>) -> Range<usize> {
        self.para_of(r.start)..self.para_of(r.end) + 1
    }

    /// Trechos (bytes absolutos e estilo) que cruzam `r`, recortados a ele.
    pub fn runs_in(&self, r: Range<usize>) -> impl Iterator<Item = (Range<usize>, &Rc<Attrs>)> + '_ {
        let mut at = 0usize;
        self.runs.iter().filter_map(move |run| {
            let (s, e) = (at, at + run.len);
            at = e;
            let (a, b) = (s.max(r.start), e.min(r.end));
            (a < b).then_some((a..b, &run.attrs))
        })
    }

    /// Estilo do caractere antes de `i` no mesmo parágrafo (o que a digitação herda);
    /// no começo do parágrafo, o do caractere seguinte.
    pub fn attrs_at(&self, i: usize) -> Attrs {
        let p = self.para_range(self.para_of(i));
        let probe = if i > p.start { i - 1 } else if i < p.end { i } else { return Attrs::default() };
        self.runs_in(probe..probe + 1).next().map(|(_, a)| (**a).clone()).unwrap_or_default()
    }

    /// Garante uma fronteira de trecho em `at`; devolve o índice do trecho que começa lá.
    fn split(&mut self, at: usize) -> usize {
        let mut pos = 0;
        for k in 0..self.runs.len() {
            if pos == at {
                return k;
            }
            let len = self.runs[k].len;
            if at < pos + len {
                let attrs = self.runs[k].attrs.clone();
                self.runs[k].len = at - pos;
                self.runs.insert(k + 1, Run { len: pos + len - at, attrs });
                return k + 1;
            }
            pos += len;
        }
        self.runs.len()
    }

    /// Junta trechos vizinhos iguais e tira os vazios.
    fn merge(&mut self) {
        let mut out: Vec<Run> = Vec::with_capacity(self.runs.len());
        for r in self.runs.drain(..) {
            if r.len == 0 {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.attrs == r.attrs => last.len += r.len,
                _ => out.push(r),
            }
        }
        self.runs = out;
    }

    /// Troca `range` por `with` no estilo `attrs`. Parágrafos apagados se fundem no
    /// primeiro; cada `\n` novo abre um parágrafo que herda o bloco do primeiro.
    pub fn replace(&mut self, range: Range<usize>, with: &str, attrs: &Attrs) {
        let (pa, pb) = (self.para_of(range.start), self.para_of(range.end));
        let cont = self.blocks[pa].continued();
        let added = with.matches('\n').count();
        self.blocks.splice(pa + 1..=pb, std::iter::repeat_n(cont, added));
        let i0 = self.split(range.start);
        let i1 = self.split(range.end);
        let new = (!with.is_empty()).then(|| Run { len: with.len(), attrs: Rc::new(attrs.clone()) });
        self.runs.splice(i0..i1, new);
        self.text.replace_range(range, with);
        self.merge();
        self.starts = starts_of(&self.text);
        self.version += 1;
        debug_assert_eq!(self.blocks.len(), self.starts.len());
    }

    /// Insere um pedaço copiado em `at` (texto, estilos e, se começar no início de um
    /// parágrafo, os blocos).
    pub fn insert_fragment(&mut self, at: usize, f: &Fragment) {
        let p0 = self.para_of(at);
        let at_start = self.starts[p0] == at;
        self.replace(at..at, &f.text, &Attrs::default());
        let mut pos = at;
        let mut fixed: Vec<Run> = Vec::new();
        for r in &f.runs {
            fixed.push(Run { len: r.len, attrs: r.attrs.clone() });
        }
        for r in fixed {
            let (a, b) = (pos, pos + r.len);
            self.set_attrs(a..b, |x| *x = (*r.attrs).clone());
            pos = b;
        }
        for (k, b) in f.blocks.iter().enumerate() {
            if k == 0 && !at_start {
                continue;
            }
            if let Some(slot) = self.blocks.get_mut(p0 + k) {
                *slot = *b;
            }
        }
        self.version += 1;
    }

    pub fn fragment(&self, r: Range<usize>) -> Fragment {
        let runs = self.runs_in(r.clone()).map(|(x, a)| Run { len: x.len(), attrs: a.clone() }).collect();
        let blocks = self.paras_in(&r).map(|p| self.blocks[p]).collect();
        Fragment { text: self.text[r].to_owned(), runs, blocks }
    }

    /// Aplica `f` ao estilo de tudo em `r`.
    pub fn set_attrs(&mut self, r: Range<usize>, f: impl Fn(&mut Attrs)) {
        if r.is_empty() {
            return;
        }
        let i0 = self.split(r.start);
        let i1 = self.split(r.end);
        for run in &mut self.runs[i0..i1] {
            let mut a = (*run.attrs).clone();
            f(&mut a);
            run.attrs = Rc::new(a);
        }
        self.merge();
        self.version += 1;
    }

    /// Todo o texto de `r` tem `pred`? (vazio = não).
    pub fn all(&self, r: Range<usize>, pred: impl Fn(&Attrs) -> bool) -> bool {
        let mut any = false;
        for (_, a) in self.runs_in(r) {
            if !pred(a) {
                return false;
            }
            any = true;
        }
        any
    }

    pub fn set_block(&mut self, p: usize, b: Block) {
        if self.blocks[p] != b {
            self.blocks[p] = b;
            self.version += 1;
        }
    }
}

//! Linhas e colunas: início de cada linha, coluna visual numa grade monoespaçada
//! (tab até a próxima parada, CJK/emoji ocupam duas) e o retrato pintado do buffer.
use super::highlight::{Highlighter, Token};
use super::wrap::{Rows, WrapMap};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// Colunas que `c` ocupa na grade: 0 para marcas combinantes e seletores,
/// 2 para ideogramas, hangul, kana de largura cheia e emoji; 1 para o resto.
pub(crate) fn char_cols(c: char) -> usize {
    let u = c as u32;
    if u < 0x300 {
        return 1;
    }
    match u {
        0x300..=0x36F | 0x200B..=0x200F | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF => 0,
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// Coluna depois de `c`, partindo de `col` (tab pula para a próxima parada).
#[inline]
pub(crate) fn advance(col: usize, c: char, tab: usize) -> usize {
    if c == '\t' {
        (col / tab + 1) * tab
    } else {
        col + char_cols(c)
    }
}

/// Coluna visual do byte `byte` dentro de `line` (sem a quebra).
pub(crate) fn col_of(line: &str, byte: usize, tab: usize) -> usize {
    line[..byte.min(line.len())].chars().fold(0, |col, c| advance(col, c, tab))
}

/// Largura da linha em colunas.
pub(crate) fn line_cols(line: &str, tab: usize) -> usize {
    col_of(line, line.len(), tab)
}

/// Byte da fronteira de caractere mais perto da coluna `col` (fracionária).
pub(crate) fn byte_at_col(line: &str, col: f32, tab: usize) -> usize {
    let mut at = 0usize;
    for (b, c) in line.char_indices() {
        let next = advance(at, c, tab);
        if col < (at + next) as f32 / 2.0 {
            return b;
        }
        at = next;
    }
    line.len()
}

/// Início (byte) de cada linha de `text`; sempre tem ao menos uma.
pub(crate) fn line_starts(text: &str, out: &mut Vec<u32>) {
    assert!(text.len() < u32::MAX as usize, "texto do editor passa de 4 GiB");
    out.clear();
    out.push(0);
    out.extend(text.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i as u32 + 1));
}

/// Retrato imutável do texto para pintar: linhas, fichas de realce e a linha mais
/// larga. Feito uma vez por versão do texto, não a cada quadro.
#[derive(Debug)]
pub struct Snapshot {
    pub(crate) text: String,
    pub(crate) starts: Vec<u32>,
    pub(crate) tokens: Vec<Token>,
    /// Colunas da linha mais larga (rolagem horizontal).
    pub(crate) max_cols: usize,
    pub(crate) version: u64,
    /// Colunas por tab.
    pub(crate) tab: usize,
    /// Última quebra calculada: (colunas, linhas de tela).
    wrap: RefCell<Option<(usize, Rc<WrapMap>)>>,
}

impl Snapshot {
    pub(crate) fn new(text: &str, highlighter: &dyn Highlighter, tab: usize, version: u64) -> Self {
        let mut starts = Vec::new();
        line_starts(text, &mut starts);
        let mut tokens = Vec::new();
        highlighter.highlight(text, &mut tokens);
        // Ordem e limites garantidos para o pintor poder fazer busca binária.
        tokens.retain(|t| t.start < t.end && (t.end as usize) <= text.len());
        tokens.sort_by_key(|t| t.start);
        let mut s = Self { text: text.to_owned(), starts, tokens, max_cols: 0, version, tab, wrap: RefCell::new(None) };
        s.max_cols = (0..s.line_count()).map(|i| line_cols(s.line(i), tab)).max().unwrap_or(0);
        s
    }

    /// Linhas de tela na largura `cols`; refeitas só quando ela muda.
    pub(crate) fn wrap(&self, cols: usize) -> Rc<WrapMap> {
        let mut cache = self.wrap.borrow_mut();
        if let Some((_, m)) = cache.as_ref().filter(|(c, _)| *c == cols) {
            return m.clone();
        }
        let m = Rc::new(WrapMap::new(self, cols));
        *cache = Some((cols, m.clone()));
        m
    }

    /// As linhas do texto, sem quebra.
    pub(crate) fn rows<'a>(&'a self, map: Option<&'a WrapMap>) -> Rows<'a> {
        Rows { snap: self, map }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// Bytes da linha `i`, sem a quebra.
    pub fn line_range(&self, i: usize) -> Range<usize> {
        let start = self.starts[i] as usize;
        let end = self.starts.get(i + 1).map_or(self.text.len(), |n| *n as usize - 1);
        start..end
    }

    pub fn line(&self, i: usize) -> &str {
        &self.text[self.line_range(i)]
    }

    /// Linha que contém o byte `byte`.
    pub fn line_of(&self, byte: usize) -> usize {
        self.starts.partition_point(|s| *s as usize <= byte).saturating_sub(1)
    }

    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    pub fn version(&self) -> u64 {
        self.version
    }
}

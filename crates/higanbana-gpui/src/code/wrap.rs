//! Quebra de linha: divide cada linha do texto em linhas de tela de até `cols` colunas. Sem
//! quebra, linha de tela e linha do texto são a mesma coisa; [`Rows`] esconde a diferença.
use super::lines::{advance, byte_at_col, col_of, Snapshot};
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// Menor largura de quebra: abaixo disso o editor é estreito demais para ler.
pub(crate) const MIN_COLS: usize = 4;

/// Onde começa cada linha de tela, para um texto e uma largura.
#[derive(Debug)]
pub(crate) struct WrapMap {
    /// Byte inicial de cada linha de tela.
    starts: Vec<u32>,
    /// Primeira linha de tela de cada linha do texto.
    first: Vec<u32>,
}

impl WrapMap {
    pub fn new(snap: &Snapshot, cols: usize) -> Self {
        let cols = cols.max(MIN_COLS);
        let mut m = Self { starts: Vec::with_capacity(snap.line_count()), first: Vec::with_capacity(snap.line_count()) };
        for i in 0..snap.line_count() {
            m.first.push(m.starts.len() as u32);
            let r = snap.line_range(i);
            m.starts.push(r.start as u32);
            let line = &snap.text()[r.clone()];
            // Nenhum caractere além do tab ocupa mais colunas que bytes: a linha curta cabe.
            if line.len() > cols || line.contains('\t') {
                breaks(line, cols, snap.tab, |b| m.starts.push((r.start + b) as u32));
            }
        }
        m
    }
}

/// Chama `at` com o byte de cada quebra de `line`: depois do último espaço ou vírgula que cabe,
/// ou no meio de uma palavra maior que a largura. Colunas (e tabs) contam do começo de cada
/// linha de tela.
fn breaks(line: &str, cols: usize, tab: usize, mut at: impl FnMut(usize)) {
    let (mut start, mut col) = (0, 0);
    // Última oportunidade de quebra: (byte, coluna).
    let mut soft = None;
    for (b, c) in line.char_indices() {
        let mut next = advance(col, c, tab);
        if next > cols && b > start {
            start = soft.take().unwrap_or(b);
            at(start);
            col = col_of(&line[start..], b - start, tab);
            next = advance(col, c, tab);
            if next > cols && b > start {
                // O que veio depois da quebra suave já enche a linha.
                start = b;
                at(start);
                next = advance(0, c, tab);
            }
        }
        col = next;
        if matches!(c, ' ' | '\t' | ',') {
            soft = Some(b + c.len_utf8());
        }
    }
}

/// As linhas de tela de um retrato, com ou sem quebra.
#[derive(Clone, Copy)]
pub(crate) struct Rows<'a> {
    pub snap: &'a Snapshot,
    pub map: Option<&'a WrapMap>,
}

impl<'a> Rows<'a> {
    pub fn len(&self) -> usize {
        self.map.map_or(self.snap.line_count(), |m| m.starts.len())
    }

    /// Linha do texto a que `row` pertence.
    pub fn line_of(&self, row: usize) -> usize {
        self.map.map_or(row, |m| m.first.partition_point(|f| *f as usize <= row).saturating_sub(1))
    }

    /// Linha de tela que contém `byte`. Na quebra, vale o começo da linha seguinte.
    pub fn row_of(&self, byte: usize) -> usize {
        match self.map {
            Some(m) => m.starts.partition_point(|s| *s as usize <= byte).saturating_sub(1),
            None => self.snap.line_of(byte),
        }
    }

    /// É a primeira linha de tela da linha `line_of(row)`?
    pub fn is_first(&self, row: usize) -> bool {
        self.map.is_none_or(|m| m.first[self.line_of(row)] as usize == row)
    }

    /// É a última (a linha do texto acaba nela)?
    pub fn is_last(&self, row: usize) -> bool {
        self.map.is_none_or(|m| m.first.get(self.line_of(row) + 1).map_or(m.starts.len(), |f| *f as usize) == row + 1)
    }

    /// Bytes de `row`, sem a quebra do texto.
    pub fn range(&self, row: usize) -> Range<usize> {
        match self.map {
            None => self.snap.line_range(row),
            Some(m) => {
                let end = if self.is_last(row) { self.snap.line_range(self.line_of(row)).end } else { m.starts[row + 1] as usize };
                m.starts[row] as usize..end
            }
        }
    }

    pub fn text(&self, row: usize) -> &'a str {
        &self.snap.text()[self.range(row)]
    }

    /// (linha de tela, coluna) do byte `index`.
    pub fn cell_of(&self, index: usize) -> (usize, usize) {
        let i = index.min(self.snap.text().len());
        let row = self.row_of(i);
        let r = self.range(row);
        (row, col_of(&self.snap.text()[r.clone()], i - r.start, self.snap.tab))
    }

    /// Byte mais perto da coluna `col` de `row`.
    pub fn index_at(&self, row: usize, col: f32) -> usize {
        let r = self.range(row);
        (r.start + byte_at_col(self.text(row), col, self.snap.tab)).min(self.end(row))
    }

    /// Último lugar do cursor em `row`. Numa linha quebrada é antes do último caractere: o byte
    /// seguinte já é o começo da linha de baixo.
    pub fn end(&self, row: usize) -> usize {
        let r = self.range(row);
        if self.is_last(row) {
            return r.end;
        }
        r.start + self.text(row).char_indices().next_back().map_or(0, |(b, _)| b)
    }
}

/// Largura da quebra em colunas, escrita pela árvore a cada layout e lida pelas teclas (↑/↓, Home
/// e End andam por linhas de tela). 0 = sem quebra.
#[derive(Debug, Default)]
pub(crate) struct WrapCols(Rc<Cell<usize>>);

impl WrapCols {
    pub fn share(&self) -> Rc<Cell<usize>> {
        self.0.clone()
    }

    pub fn get(&self) -> usize {
        self.0.get()
    }
}

/// Um estado clonado vai para outro editor, com outra largura: não divide a célula.
impl Clone for WrapCols {
    fn clone(&self) -> Self {
        Self(Rc::new(Cell::new(self.0.get())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::PlainText;

    fn rows(text: &str, cols: usize) -> Vec<String> {
        let snap = Snapshot::new(text, &PlainText, 4, 0);
        let map = WrapMap::new(&snap, cols);
        let r = Rows { snap: &snap, map: Some(&map) };
        (0..r.len()).map(|i| r.text(i).to_owned()).collect()
    }

    #[test]
    fn quebra_depois_de_espaco_ou_virgula_e_corta_palavra_longa() {
        assert_eq!(rows("select a from b", 9), ["select a ", "from b"]);
        assert_eq!(rows("aa,bb,cc", 6), ["aa,bb,", "cc"]);
        assert_eq!(rows("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(rows("a abcdefghij", 4), ["a ", "abcd", "efgh", "ij"]);
        assert_eq!(rows("curta\n\noutra", 10), ["curta", "", "outra"]);
        assert_eq!(rows("", 10), [""]);
    }

    #[test]
    fn linhas_de_tela_cobrem_o_texto_e_cabem_na_largura() {
        let mut seed = 7u64;
        let mut rnd = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for _ in 0..400 {
            let text: String = (0..rnd(80)).map(|_| ['a', 'b', ' ', ',', '\t', '\n', 'é', '漢', '😀', '\u{301}'][rnd(10)]).collect();
            let cols = MIN_COLS + rnd(12);
            let snap = Snapshot::new(&text, &PlainText, 4, 0);
            let map = WrapMap::new(&snap, cols);
            let r = Rows { snap: &snap, map: Some(&map) };
            let mut at = 0;
            for i in 0..r.len() {
                let g = r.range(i);
                assert_eq!(g.start, at, "sem buraco nem sobreposição: {text:?} em {cols}");
                at = g.end + usize::from(r.is_last(i));
                assert!(col_of(r.text(i), g.len(), 4) <= cols, "{:?} passa de {cols}", r.text(i));
                assert_eq!(r.is_first(i), g.start == snap.line_range(r.line_of(i)).start);
                // Ida e volta: todo lugar que o cursor alcança pelo mouse fica na linha clicada.
                for c in 0..=cols {
                    let b = r.index_at(i, c as f32);
                    assert!(text.is_char_boundary(b));
                    assert_eq!(r.row_of(b), i, "{text:?} linha {i} coluna {c}");
                }
            }
            assert_eq!(at, text.len() + 1);
        }
    }
}

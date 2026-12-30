//! Células escolhidas numa grade, como o DBeaver escolhe: um clique escolhe uma
//! célula, Ctrl (⌘ no macOS) põe ou tira uma, Shift escolhe o bloco desde o último
//! clique e Ctrl+Shift soma esse bloco. Os números de linha escolhem linhas inteiras
//! do mesmo jeito.
//!
//! Port de `violet/src/ui/selection.rs` com a mesma API e o mesmo comportamento, mas a
//! seleção é guardada como retângulos disjuntos (`Vec<Block>`) em vez de um conjunto de
//! células: Ctrl+A em 1M × 50 vira um bloco só, não 50M entradas. Tirar algo da
//! seleção subtrai o retângulo de cada bloco (cada um vira até quatro pedaços).
use super::row_order::RowOrder;
use crate::gfx::Modifiers;
use crate::text_input::ClipboardItem;

/// Uma linha e uma coluna.
pub type CellPos = (usize, usize);

/// Como um clique muda a seleção.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Escolhe só o que foi clicado.
    Replace,
    /// Soma o clicado, ou tira se já estava escolhido.
    Toggle,
    /// Escolhe o bloco da âncora até o clicado.
    Extend,
    /// Soma o bloco da âncora até o clicado.
    AddExtend,
}

impl Mode {
    /// `command()` (⌘ no macOS, Ctrl no resto) e Shift.
    pub fn from_modifiers(modifiers: Modifiers) -> Self {
        match (modifiers.command(), modifiers.shift) {
            (false, false) => Self::Replace,
            (true, false) => Self::Toggle,
            (false, true) => Self::Extend,
            (true, true) => Self::AddExtend,
        }
    }
}

/// Retângulo inclusivo de células: linhas `r0..=r1`, colunas `c0..=c1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub r0: usize,
    pub r1: usize,
    pub c0: usize,
    pub c1: usize,
}

impl Block {
    /// Bloco entre dois cantos quaisquer.
    pub fn corners(a: CellPos, b: CellPos) -> Self {
        Block { r0: a.0.min(b.0), r1: a.0.max(b.0), c0: a.1.min(b.1), c1: a.1.max(b.1) }
    }

    pub fn contains(&self, (r, c): CellPos) -> bool {
        (self.r0..=self.r1).contains(&r) && (self.c0..=self.c1).contains(&c)
    }

    /// Número de células.
    pub fn area(&self) -> usize {
        (self.r1 - self.r0 + 1) * (self.c1 - self.c0 + 1)
    }

    fn intersects(&self, o: &Block) -> bool {
        self.r0 <= o.r1 && o.r0 <= self.r1 && self.c0 <= o.c1 && o.c0 <= self.c1
    }

    /// `self − cut`: até quatro blocos disjuntos (acima, abaixo, esquerda, direita).
    fn subtract(self, cut: &Block, out: &mut Vec<Block>) {
        if !self.intersects(cut) {
            out.push(self);
            return;
        }
        if self.r0 < cut.r0 {
            out.push(Block { r1: cut.r0 - 1, ..self });
        }
        if self.r1 > cut.r1 {
            out.push(Block { r0: cut.r1 + 1, ..self });
        }
        let (r0, r1) = (self.r0.max(cut.r0), self.r1.min(cut.r1));
        if self.c0 < cut.c0 {
            out.push(Block { r0, r1, c0: self.c0, c1: cut.c0 - 1 });
        }
        if self.c1 > cut.c1 {
            out.push(Block { r0, r1, c0: cut.c1 + 1, c1: self.c1 });
        }
    }
}

/// Faixa de linhas em que o conjunto de colunas escolhidas é o mesmo.
struct Band {
    r0: usize,
    r1: usize,
    /// Intervalos de colunas, ordenados e sem sobreposição.
    cols: Vec<(usize, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Retângulos disjuntos.
    blocks: Vec<Block>,
    /// A célula clicada por último, que a edição segue. `None` depois de escolher
    /// linhas inteiras.
    pub focus: Option<CellPos>,
    /// De onde o Shift estende.
    anchor: Option<CellPos>,
}

impl Selection {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Número de células escolhidas (O(blocos)).
    pub fn len(&self) -> usize {
        self.blocks.iter().map(Block::area).sum()
    }

    pub fn contains(&self, cell: CellPos) -> bool {
        self.blocks.iter().any(|b| b.contains(cell))
    }

    /// Se alguma célula de `row` está escolhida.
    pub fn has_row(&self, row: usize) -> bool {
        self.blocks.iter().any(|b| (b.r0..=b.r1).contains(&row))
    }

    /// Os retângulos guardados (disjuntos, sem ordem definida).
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// De onde o Shift estende.
    pub fn anchor(&self) -> Option<CellPos> {
        self.anchor
    }

    /// A linha ativa: a da última célula clicada, ou a da última linha escolhida pelo
    /// número. `None` sem seleção.
    pub fn active_row(&self) -> Option<usize> {
        self.focus.or(self.anchor).filter(|_| !self.is_empty()).map(|(r, _)| r)
    }

    /// A mesma seleção com cada linha levada a `f(linha)`; as que derem `None` saem. `f` não
    /// pode levar duas linhas à mesma. É como uma seleção acompanha outra ordem (ver
    /// `DataGridState::reorder`).
    pub fn map_rows(&self, f: impl Fn(usize) -> Option<usize>) -> Selection {
        let at = |p: Option<CellPos>| p.and_then(|(r, c)| Some((f(r)?, c)));
        let mut out = Selection { blocks: Vec::new(), focus: at(self.focus), anchor: at(self.anchor) };
        for b in &self.blocks {
            let mut rows: Vec<usize> = (b.r0..=b.r1).filter_map(&f).collect();
            rows.sort_unstable();
            // Junta linhas seguidas num retângulo só.
            for run in rows.chunk_by(|a, b| a + 1 == *b) {
                out.blocks.push(Block { r0: run[0], r1: run[run.len() - 1], ..*b });
            }
        }
        out
    }

    /// Faixas de linhas com o mesmo conjunto de colunas, em ordem.
    fn bands(&self) -> Vec<Band> {
        let mut cuts: Vec<usize> = self.blocks.iter().flat_map(|b| [b.r0, b.r1 + 1]).collect();
        cuts.sort_unstable();
        cuts.dedup();
        let mut out = Vec::new();
        for w in cuts.windows(2) {
            let (r0, r1) = (w[0], w[1] - 1);
            let mut cols: Vec<(usize, usize)> = self.blocks.iter().filter(|b| b.r0 <= r0 && r0 <= b.r1).map(|b| (b.c0, b.c1)).collect();
            if cols.is_empty() {
                continue;
            }
            cols.sort_unstable();
            out.push(Band { r0, r1, cols });
        }
        out
    }

    /// Células escolhidas, por linha e depois coluna.
    pub fn cells(&self) -> impl Iterator<Item = CellPos> + '_ {
        self.bands().into_iter().flat_map(|b| {
            (b.r0..=b.r1).flat_map(move |r| {
                let cols = b.cols.clone();
                cols.into_iter().flat_map(move |(c0, c1)| (c0..=c1).map(move |c| (r, c)))
            })
        })
    }

    /// Linhas com alguma célula escolhida, em ordem.
    pub fn rows(&self) -> Vec<usize> {
        self.bands().iter().flat_map(|b| b.r0..=b.r1).collect()
    }

    /// Colunas com alguma célula escolhida, em ordem.
    pub fn columns(&self) -> Vec<usize> {
        let mut iv: Vec<(usize, usize)> = self.blocks.iter().map(|b| (b.c0, b.c1)).collect();
        iv.sort_unstable();
        let mut out: Vec<usize> = Vec::new();
        for (c0, c1) in iv {
            let from = out.last().map_or(c0, |&l| c0.max(l + 1));
            out.extend(from..=c1);
        }
        out
    }

    /// Um clique numa célula.
    pub fn click(&mut self, cell: CellPos, mode: Mode) {
        let anchor = self.anchor.unwrap_or(cell);
        match mode {
            Mode::Replace => {
                self.blocks.clear();
                self.blocks.push(Block::corners(cell, cell));
                self.anchor = Some(cell);
            }
            Mode::Toggle => {
                if self.contains(cell) {
                    self.remove_block(Block::corners(cell, cell));
                } else {
                    self.blocks.push(Block::corners(cell, cell));
                }
                self.anchor = Some(cell);
            }
            Mode::Extend => {
                self.blocks.clear();
                self.add_block(anchor, cell);
            }
            Mode::AddExtend => self.add_block(anchor, cell),
        }
        self.focus = self.contains(cell).then_some(cell);
    }

    /// Um clique num número de linha: o mesmo, para linhas inteiras de `columns`
    /// células.
    pub fn click_row(&mut self, row: usize, columns: usize, mode: Mode) {
        if columns == 0 {
            return;
        }
        let last = columns - 1;
        let anchor = self.anchor.map_or(row, |(row, _)| row);
        match mode {
            Mode::Replace => {
                self.blocks.clear();
                self.add_block((row, 0), (row, last));
                self.anchor = Some((row, 0));
            }
            Mode::Toggle => {
                let covered: usize = self
                    .blocks
                    .iter()
                    .filter(|b| (b.r0..=b.r1).contains(&row) && b.c0 <= last)
                    .map(|b| b.c1.min(last) - b.c0 + 1)
                    .sum();
                if covered == columns {
                    self.remove_block(Block { r0: row, r1: row, c0: 0, c1: usize::MAX });
                } else {
                    self.add_block((row, 0), (row, last));
                }
                self.anchor = Some((row, 0));
            }
            Mode::Extend => {
                self.blocks.clear();
                self.add_block((anchor, 0), (row, last));
            }
            Mode::AddExtend => self.add_block((anchor, 0), (row, last)),
        }
        self.focus = None;
    }

    /// Um clique num cabeçalho de coluna: colunas inteiras de `rows` células
    /// (simétrico a `click_row`).
    pub fn click_column(&mut self, column: usize, rows: usize, mode: Mode) {
        if rows == 0 {
            return;
        }
        let last = rows - 1;
        let anchor = self.anchor.map_or(column, |(_, c)| c);
        match mode {
            Mode::Replace => {
                self.blocks.clear();
                self.add_block((0, column), (last, column));
                self.anchor = Some((0, column));
            }
            Mode::Toggle => {
                let covered: usize = self
                    .blocks
                    .iter()
                    .filter(|b| (b.c0..=b.c1).contains(&column) && b.r0 <= last)
                    .map(|b| b.r1.min(last) - b.r0 + 1)
                    .sum();
                if covered == rows {
                    self.remove_block(Block { r0: 0, r1: usize::MAX, c0: column, c1: column });
                } else {
                    self.add_block((0, column), (last, column));
                }
                self.anchor = Some((0, column));
            }
            Mode::Extend => {
                self.blocks.clear();
                self.add_block((0, anchor), (last, column));
            }
            Mode::AddExtend => self.add_block((0, anchor), (last, column)),
        }
        self.focus = None;
    }

    /// Arraste com o botão segurado: o retângulo da âncora até `cell` (a âncora fica).
    /// Devolve `true` se a seleção mudou.
    pub fn drag_to(&mut self, cell: CellPos) -> bool {
        let anchor = self.anchor.unwrap_or(cell);
        let want = Block::corners(anchor, cell);
        if self.blocks == [want] && self.focus == Some(cell) {
            return false;
        }
        self.blocks.clear();
        self.blocks.push(want);
        self.anchor = Some(anchor);
        self.focus = Some(cell);
        true
    }

    /// Todas as células de uma grade `rows` × `columns` (um bloco só).
    pub fn select_all(&mut self, rows: usize, columns: usize) {
        if rows == 0 || columns == 0 {
            return;
        }
        self.blocks.clear();
        self.add_block((0, 0), (rows - 1, columns - 1));
        self.anchor = Some((0, 0));
    }

    /// Soma o bloco entre dois cantos, inclusivo; a âncora fica.
    pub fn add_block(&mut self, from: CellPos, to: CellPos) {
        let b = Block::corners(from, to);
        self.remove_block(b);
        self.blocks.push(b);
        if self.anchor.is_none() {
            self.anchor = Some(from);
        }
    }

    /// Tira o retângulo `cut` de todos os blocos.
    fn remove_block(&mut self, cut: Block) {
        let mut out = Vec::with_capacity(self.blocks.len() + 3);
        for b in self.blocks.drain(..) {
            b.subtract(&cut, &mut out);
        }
        self.blocks = out;
    }

    /// Texto das células escolhidas, separadas por `sep`, uma linha por linha da grade
    /// (como o "copiar" do Violet). Com `headers` (nomes por índice de coluna), sai uma
    /// tabela com as colunas usadas e vazio onde a célula não foi escolhida. Uma célula
    /// só sai crua, sem aspas.
    pub fn to_delimited<S: AsRef<str>>(&self, sep: char, headers: Option<&[&str]>, mut cell: impl FnMut(CellPos) -> Option<S>) -> String {
        let mut out = String::new();
        if let Some(names) = headers {
            let columns = self.columns();
            write_row(&mut out, columns.iter().map(|c| Some(names.get(*c).copied().unwrap_or(""))), sep);
            for row in self.rows() {
                out.push('\n');
                let cells: Vec<Option<S>> = columns.iter().map(|&c| if self.contains((row, c)) { cell((row, c)) } else { None }).collect();
                write_row(&mut out, cells.iter().map(|s| s.as_ref().map(|s| s.as_ref())), sep);
            }
            return out;
        }
        if self.len() == 1
            && let Some(pos) = self.cells().next()
        {
            return cell(pos).map(|s| s.as_ref().to_owned()).unwrap_or_default();
        }
        let mut current = None;
        let mut line: Vec<Option<S>> = Vec::new();
        let flush = |out: &mut String, line: &mut Vec<Option<S>>| {
            if !out.is_empty() {
                out.push('\n');
            }
            write_row(out, line.iter().map(|s| s.as_ref().map(|s| s.as_ref())), sep);
            line.clear();
        };
        for (row, column) in self.cells() {
            if current.is_some_and(|c| c != row) {
                flush(&mut out, &mut line);
            }
            current = Some(row);
            line.push(cell((row, column)));
        }
        if current.is_some() {
            flush(&mut out, &mut line);
        }
        out
    }
}

/// Linhas inteiras (`columns` colunas) separadas por `sep`, opcionalmente sob os nomes.
pub fn rows_to_delimited<S: AsRef<str>>(rows: &[usize], columns: usize, sep: char, headers: Option<&[&str]>, mut cell: impl FnMut(CellPos) -> Option<S>) -> String {
    let mut out = String::new();
    if let Some(names) = headers {
        write_row(&mut out, (0..columns).map(|c| Some(names.get(c).copied().unwrap_or(""))), sep);
    }
    for &row in rows {
        if !out.is_empty() {
            out.push('\n');
        }
        let cells: Vec<Option<S>> = (0..columns).map(|c| cell((row, c))).collect();
        write_row(&mut out, cells.iter().map(|s| s.as_ref().map(|s| s.as_ref())), sep);
    }
    out
}

/// A seleção como tabela HTML (`<table>` com `<thead>` se houver `headers`), para colar com
/// formatação no Excel/Word/e-mail junto do TSV: `ClipboardItem::text(tsv).html(grid_html(..))`.
/// Mesmas linhas e colunas de `to_delimited` com nomes: células fora da seleção e `None`
/// saem vazias. Texto escapado (`& < > " '`); quebras de linha viram `<br>`.
pub fn grid_html<S: AsRef<str>>(selection: &Selection, headers: Option<&[&str]>, mut cell: impl FnMut(CellPos) -> Option<S>) -> String {
    let columns = selection.columns();
    let mut out = String::from("<table>");
    if let Some(names) = headers {
        out.push_str("<thead><tr>");
        for &c in &columns {
            out.push_str("<th>");
            escape_html(&mut out, names.get(c).copied().unwrap_or(""));
            out.push_str("</th>");
        }
        out.push_str("</tr></thead>");
    }
    out.push_str("<tbody>");
    for row in selection.rows() {
        out.push_str("<tr>");
        for &c in &columns {
            out.push_str("<td>");
            if selection.contains((row, c))
                && let Some(v) = cell((row, c))
            {
                escape_html(&mut out, v.as_ref());
            }
            out.push_str("</td>");
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table>");
    out
}

/// A seleção pronta para `cx.clipboard_write`: texto e tabela (TSV) mais HTML, com os nomes
/// das colunas se houver `headers`. `selection` vem em linhas da tela, como a grade a dá;
/// `cell` recebe a célula de **origem** segundo `order` (`&RowOrder::default()` sem ordenação)
/// e devolve `None` para nulo. É o que `DataGrid::default_copy` usa no teclado; chame no menu
/// para "copiar com cabeçalho":
///
/// ```ignore
/// let item = grid_clipboard(&v.grid.selection, &v.order, Some(&nomes), |(r, c)| v.valor(r, c));
/// cx.clipboard_write(&item);
/// ```
pub fn grid_clipboard<S: AsRef<str>>(selection: &Selection, order: &RowOrder, headers: Option<&[&str]>, mut cell: impl FnMut(CellPos) -> Option<S>) -> ClipboardItem {
    let tsv = selection.to_delimited('\t', headers, |c| cell(order.cell(c)));
    let html = grid_html(selection, headers, |c| cell(order.cell(c)));
    ClipboardItem::text(tsv.clone()).tsv(tsv).html(html)
}

fn escape_html(out: &mut String, s: &str) {
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("<br>");
            }
            '\n' => out.push_str("<br>"),
            c => out.push(c),
        }
    }
}

fn write_row<'a>(out: &mut String, cells: impl Iterator<Item = Option<&'a str>>, sep: char) {
    for (i, value) in cells.enumerate() {
        if i > 0 {
            out.push(sep);
        }
        write_field(out, value.unwrap_or_default(), sep);
    }
}

/// Campo entre aspas quando tem o separador, aspas ou quebra de linha.
fn write_field(out: &mut String, value: &str, sep: char) {
    if value.chars().any(|c| c == sep || matches!(c, '"' | '\n' | '\r')) {
        out.push('"');
        out.push_str(&value.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_html_escapa_e_deixa_vazio_fora_da_selecao() {
        let mut selection = Selection::default();
        selection.click((0, 0), Mode::Replace);
        selection.click((1, 1), Mode::Toggle);
        let cell = |(r, c): CellPos| match (r, c) {
            (0, 0) => Some("<b>a & \"b\"</b>".to_string()),
            (1, 1) => Some("O'Neil\r\nçã 日本".to_string()),
            _ => Some("nunca".to_string()),
        };
        let html = grid_html(&selection, Some(&["id", "nome <x>"]), cell);
        assert_eq!(
            html,
            "<table><thead><tr><th>id</th><th>nome &lt;x&gt;</th></tr></thead><tbody>\
             <tr><td>&lt;b&gt;a &amp; &quot;b&quot;&lt;/b&gt;</td><td></td></tr>\
             <tr><td></td><td>O&#39;Neil<br>çã 日本</td></tr></tbody></table>"
        );
        let plain = grid_html(&selection, None, |_| None::<&str>);
        assert_eq!(plain, "<table><tbody><tr><td></td><td></td></tr><tr><td></td><td></td></tr></tbody></table>");
    }

    #[test]
    fn copia_pronta_segue_a_ordem_da_tela() {
        let mut s = Selection::default();
        s.click((0, 0), Mode::Replace);
        s.click((1, 1), Mode::Extend);
        let order = RowOrder::from(vec![2, 0, 1]);
        let cell = |(r, c): CellPos| (c == 0).then(|| format!("{r}<"));
        let item = grid_clipboard(&s, &order, Some(&["a", "b"]), cell);
        assert_eq!(item.as_text(), Some("a\tb\n2<\t\n0<\t"));
        assert_eq!(item.as_tsv(), item.as_text());
        assert_eq!(item.as_html(), Some("<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>2&lt;</td><td></td></tr><tr><td>0&lt;</td><td></td></tr></tbody></table>"));
        assert_eq!(grid_clipboard(&s, &order, None, cell).as_text(), Some("2<\t\n0<\t"));
    }

    #[test]
    fn mapear_linhas_reagrupa_os_blocos() {
        let mut s = Selection::default();
        s.click((0, 1), Mode::Replace);
        s.click((2, 2), Mode::Extend);
        // 0 → 5, 1 → 4, 2 sai.
        let m = s.map_rows(|r| [Some(5), Some(4), None][r]);
        assert_eq!(m.blocks(), [Block { r0: 4, r1: 5, c0: 1, c1: 2 }]);
        assert_eq!((m.focus, m.anchor()), (None, Some((5, 1))));
        assert_eq!(s.active_row(), Some(2));
        assert_eq!(Selection::default().active_row(), None);
        s.click_row(1, 3, Mode::Replace);
        assert_eq!((s.focus, s.active_row()), (None, Some(1)));
    }

    #[test]
    fn a_click_picks_one_cell() {
        let mut selection = Selection::default();
        selection.click((1, 1), Mode::Replace);
        selection.click((2, 0), Mode::Replace);
        assert_eq!(selection.cells().collect::<Vec<_>>(), [(2, 0)]);
        assert_eq!(selection.focus, Some((2, 0)));
    }

    #[test]
    fn ctrl_adds_and_removes_cells() {
        let mut selection = Selection::default();
        selection.click((0, 0), Mode::Replace);
        selection.click((3, 2), Mode::Toggle);
        assert_eq!(selection.len(), 2);
        selection.click((0, 0), Mode::Toggle);
        assert_eq!(selection.cells().collect::<Vec<_>>(), [(3, 2)]);
        assert_eq!(selection.focus, None);
    }

    #[test]
    fn shift_picks_the_block_from_the_anchor() {
        let mut selection = Selection::default();
        selection.click((3, 2), Mode::Replace);
        selection.click((1, 1), Mode::Extend);
        assert_eq!(selection.len(), 6);
        assert_eq!(selection.rows(), [1, 2, 3]);
        assert_eq!(selection.columns(), [1, 2]);
        // The anchor stays: a second Shift click picks another block.
        selection.click((3, 3), Mode::Extend);
        assert_eq!(selection.cells().collect::<Vec<_>>(), [(3, 2), (3, 3)]);
    }

    #[test]
    fn ctrl_shift_adds_a_block() {
        let mut selection = Selection::default();
        selection.click((0, 0), Mode::Replace);
        selection.click((5, 5), Mode::Toggle);
        selection.click((6, 5), Mode::AddExtend);
        assert_eq!(
            selection.cells().collect::<Vec<_>>(),
            [(0, 0), (5, 5), (6, 5)]
        );
    }

    #[test]
    fn row_numbers_pick_whole_rows() {
        let mut selection = Selection::default();
        selection.click_row(2, 3, Mode::Replace);
        assert_eq!(selection.len(), 3);
        selection.click_row(4, 3, Mode::Extend);
        assert_eq!(selection.rows(), [2, 3, 4]);
        selection.click_row(3, 3, Mode::Toggle);
        assert_eq!(selection.rows(), [2, 4]);
        assert!(selection.has_row(2) && !selection.has_row(3));
    }
}

//! Estado da `DataGrid` guardado na view e a lógica de teclado (pura, testável sem
//! árvore): seleção, larguras, ordenação, edição, arraste de borda e flashes.
use super::row_order::RowOrder;
use super::selection::{CellPos, Mode, Selection};
use crate::input::{Key, KeyEvent};
use crate::text_input::TextInputState;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Duração do flash de linha inserida.
pub const FLASH: Duration = Duration::from_millis(600);

/// Pedaços que uma seleção reordenada pode ter. Cada célula visível consulta todos, então uma
/// seleção enorme espalhada pela ordenação travaria a tela.
const MAX_BLOCKS: usize = 4096;

/// Direção da ordenação.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

/// Movimento do cursor pelo teclado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    /// Primeira coluna da linha.
    Home,
    /// Última coluna da linha.
    End,
    /// Primeira célula da grade (Ctrl+Home).
    First,
    /// Última célula da grade (Ctrl+End).
    Last,
}

/// O que uma tecla fez.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridKey {
    Ignored,
    /// O cursor foi para a célula (rolar até ela).
    Moved(CellPos),
    SelectAll,
    Copy,
    /// Ctrl/⌘+Shift+C.
    CopyAdvanced,
    /// Abrir a edição nesta célula (Enter ou F2).
    Edit(CellPos),
}

/// Edição inline aberta.
#[derive(Clone, Debug)]
pub struct EditState {
    /// Em coordenadas da tela (ver `RowOrder`).
    pub cell: CellPos,
    pub input: TextInputState,
}

/// Arraste da borda de uma coluna.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ResizeDrag {
    pub col: usize,
    pub start_x: f32,
    pub start_w: f32,
}

/// Estado de uma [`DataGrid`](super::DataGrid).
#[derive(Clone, Debug, Default)]
pub struct DataGridState {
    /// Em coordenadas da tela (ver `RowOrder`).
    pub selection: Selection,
    /// Larguras guardadas (vazio = padrão de cada coluna).
    widths: Vec<f32>,
    /// Coluna ordenada e direção.
    pub sort: Option<(usize, SortDir)>,
    pub(crate) edit: Option<EditState>,
    pub(crate) resize: Option<ResizeDrag>,
    /// `row_count` em que `on_reach_end` já disparou.
    pub(crate) reached_end: Option<usize>,
    pub(crate) flashes: HashMap<usize, Instant>,
    /// Célula sob o mouse (para o tooltip de texto cortado).
    pub(crate) hover: Option<CellPos>,
    /// Botão segurado sobre as células (arraste de seleção).
    pub(crate) dragging: bool,
    /// A tecla em curso veio de dentro da linha extra (`DataGrid::detail`): não é da grade.
    pub(crate) key_in_detail: bool,
}

impl Selection {
    /// Move o cursor (foco, ou âncora depois de escolher linhas) em `rows` × `cols`.
    /// Com `extend` estende o bloco pela âncora, como Shift+clique. `page` = linhas
    /// visíveis. Devolve a célula de destino.
    pub fn move_by(&mut self, nav: Nav, extend: bool, rows: usize, cols: usize, page: usize) -> Option<CellPos> {
        if rows == 0 || cols == 0 {
            return None;
        }
        let (r, c) = self.focus.or(self.anchor()).unwrap_or((0, 0));
        let (lr, lc) = (rows - 1, cols - 1);
        let page = page.max(1);
        let to = match nav {
            Nav::Up => (r.saturating_sub(1), c),
            Nav::Down => ((r + 1).min(lr), c),
            Nav::Left => (r, c.saturating_sub(1)),
            Nav::Right => (r, (c + 1).min(lc)),
            Nav::PageUp => (r.saturating_sub(page), c),
            Nav::PageDown => ((r + page).min(lr), c),
            Nav::Home => (r, 0),
            Nav::End => (r, lc),
            Nav::First => (0, 0),
            Nav::Last => (lr, lc),
        };
        let to = (to.0.min(lr), to.1.min(lc));
        self.click(to, if extend { Mode::Extend } else { Mode::Replace });
        Some(to)
    }
}

impl DataGridState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Larguras guardadas (para o app persistir). Vazio até o usuário mexer.
    pub fn widths(&self) -> &[f32] {
        &self.widths
    }

    pub fn set_widths(&mut self, widths: Vec<f32>) {
        self.widths = widths;
    }

    /// Troca a largura de `col`, materializando as outras de `current`.
    pub fn set_width(&mut self, col: usize, w: f32, current: &[f32]) {
        if self.widths.len() < current.len() {
            self.widths = current.to_vec();
        }
        if let Some(x) = self.widths.get_mut(col) {
            *x = w;
        }
    }

    /// Edição aberta.
    pub fn editing(&self) -> Option<&EditState> {
        self.edit.as_ref()
    }

    /// Abre a edição em `cell` com `text`.
    pub fn begin_edit(&mut self, cell: CellPos, text: impl Into<String>) {
        let mut input = TextInputState::with_text(text);
        input.select_all();
        self.edit = Some(EditState { cell, input });
    }

    /// Fecha a edição; devolve a célula e o texto.
    pub fn end_edit(&mut self) -> Option<(CellPos, String)> {
        self.edit.take().map(|e| (e.cell, e.input.text().to_owned()))
    }

    /// Leva a seleção e a edição aberta da ordem `from` para a ordem `to`: ficam nos mesmos
    /// dados, agora em outras linhas da tela. Chame ao trocar a ordem (em `on_sort`), com
    /// `rows` linhas na tela depois da troca. O que saiu da tela sai da seleção.
    ///
    /// Devolve `false` se a seleção se espalharia em pedaços demais (milhares de linhas
    /// soltas); aí sobra só a célula ativa.
    ///
    /// ```ignore
    /// .on_sort(|v, sort, _| {
    ///     let nova = v.ordenar(sort); // RowOrder; o padrão desfaz a ordenação
    ///     v.grid.reorder(&v.order, &nova, v.linhas.len());
    ///     v.order = nova;
    /// })
    /// ```
    pub fn reorder(&mut self, from: &RowOrder, to: &RowOrder, rows: usize) -> bool {
        let at = |r: usize| to.screen(from.source(r)).filter(|&r| r < rows);
        self.hover = None;
        self.edit = self.edit.take().and_then(|e| Some(EditState { cell: (at(e.cell.0)?, e.cell.1), ..e }));
        self.selection = self.selection.map_rows(at);
        let fits = self.selection.blocks().len() <= MAX_BLOCKS;
        if !fits {
            let focus = self.selection.focus;
            self.selection.clear();
            if let Some(c) = focus {
                self.selection.click(c, Mode::Replace);
            }
        }
        fits
    }

    /// Faz a linha piscar em verde (linha inserida) por 600 ms. `row` é a linha de origem.
    pub fn flash_row(&mut self, row: usize, now: Instant) {
        self.flashes.retain(|_, t| now.saturating_duration_since(*t) < FLASH);
        self.flashes.insert(row, now);
    }

    /// Força do flash da linha em `now` (1 → 0), `None` se não pisca.
    pub fn flash(&self, row: usize, now: Instant) -> Option<f32> {
        let t = *self.flashes.get(&row)?;
        let e = now.saturating_duration_since(t);
        (e < FLASH).then(|| 1.0 - e.as_secs_f32() / FLASH.as_secs_f32())
    }

    /// Próximo ciclo de ordenação de `col`: asc → desc → nenhuma.
    pub fn cycle_sort(&mut self, col: usize) -> Option<(usize, SortDir)> {
        self.sort = match self.sort {
            Some((c, SortDir::Asc)) if c == col => Some((col, SortDir::Desc)),
            Some((c, SortDir::Desc)) if c == col => None,
            _ => Some((col, SortDir::Asc)),
        };
        self.sort
    }

    /// Teclado na grade focada com `rows` × `cols` e `page` linhas visíveis.
    pub fn key(&mut self, ev: &KeyEvent, rows: usize, cols: usize, page: usize) -> GridKey {
        if self.edit.is_some() || rows == 0 || cols == 0 {
            return GridKey::Ignored;
        }
        if ev.command('a') {
            self.selection.select_all(rows, cols);
            return GridKey::SelectAll;
        }
        if ev.command('c') {
            return if ev.mods.shift { GridKey::CopyAdvanced } else { GridKey::Copy };
        }
        let cmd = ev.mods.command();
        let nav = match ev.key {
            Key::Up => Nav::Up,
            Key::Down => Nav::Down,
            Key::Left => Nav::Left,
            Key::Right => Nav::Right,
            Key::PageUp => Nav::PageUp,
            Key::PageDown => Nav::PageDown,
            Key::Home if cmd => Nav::First,
            Key::End if cmd => Nav::Last,
            Key::Home => Nav::Home,
            Key::End => Nav::End,
            Key::Enter | Key::F(2) => {
                return match self.selection.focus {
                    Some(c) => GridKey::Edit(c),
                    None => GridKey::Ignored,
                };
            }
            _ => return GridKey::Ignored,
        };
        match self.selection.move_by(nav, ev.mods.shift, rows, cols, page) {
            Some(c) => GridKey::Moved(c),
            None => GridKey::Ignored,
        }
    }
}

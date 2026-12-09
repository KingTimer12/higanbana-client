//! Estado do `Combobox`: o `SelectState` (aberto, valor escolhido e linha destacada),
//! o texto da busca e o rótulo do escolhido (o filtro do app pode tirá-lo da lista).
use super::select_state::SelectState;
use crate::text_input::TextInputState;

/// Mora na view. Em `select`, `selected` é o **valor** do item (`ComboItem::value`) e
/// `highlighted` é a posição na lista visível (já filtrada pelo app).
#[derive(Debug, Default)]
pub struct ComboboxState {
    pub select: SelectState,
    pub search: TextInputState,
    label: String,
}

impl ComboboxState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Começa com `value` escolhido, mostrado como `label`.
    pub fn with_selected(value: usize, label: impl Into<String>) -> Self {
        Self { select: SelectState::with_selected(Some(value)), search: TextInputState::new(), label: label.into() }
    }

    pub fn is_open(&self) -> bool {
        self.select.open
    }

    /// Valor escolhido.
    pub fn selected(&self) -> Option<usize> {
        self.select.selected
    }

    /// Rótulo do escolhido (vazio sem escolha).
    pub fn selected_label(&self) -> &str {
        &self.label
    }

    /// Troca a escolha por código.
    pub fn set_selected(&mut self, value: Option<usize>, label: impl Into<String>) {
        self.select.selected = value;
        self.label = if value.is_some() { label.into() } else { String::new() };
    }

    /// Texto da busca.
    pub fn query(&self) -> &str {
        self.search.text()
    }

    /// Abre com a busca limpa e a primeira linha destacada.
    pub fn open(&mut self) {
        self.search.set_text("");
        self.select.open = true;
        self.select.highlighted = 0;
    }

    pub fn close(&mut self) {
        self.select.open = false;
    }

    /// Escolhe `value` (rótulo `label`) e fecha.
    pub(crate) fn choose(&mut self, value: usize, label: &str) {
        self.set_selected(Some(value), label);
        self.select.open = false;
    }

    /// Move o destaque `delta` linhas, parando nas pontas (`n` linhas visíveis).
    pub(crate) fn move_highlight(&mut self, delta: isize, n: usize) {
        if n == 0 {
            self.select.highlighted = 0;
            return;
        }
        let h = self.select.highlighted.min(n - 1) as isize + delta;
        self.select.highlighted = h.clamp(0, n as isize - 1) as usize;
    }
}

/// A linha "criar" aparece? Só com busca não vazia e sem item de rótulo igual (sem caixa).
pub fn show_create<'a>(query: &str, labels: impl IntoIterator<Item = &'a str>) -> bool {
    let q = query.trim().to_lowercase();
    !q.is_empty() && !labels.into_iter().any(|l| l.trim().to_lowercase() == q)
}

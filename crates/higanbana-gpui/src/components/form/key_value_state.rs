//! Estado do `KeyValueList`: linhas com id estável (foco e arraste sobrevivem à
//! reordenação) e a lógica pura de adicionar, remover e mover.
use crate::text_input::TextInputState;

/// Uma linha: chave e valor editáveis.
#[derive(Debug)]
pub struct KeyValueRow {
    id: u64,
    pub key: TextInputState,
    pub value: TextInputState,
}

impl KeyValueRow {
    /// Id estável da linha (não muda ao reordenar).
    pub fn id(&self) -> u64 {
        self.id
    }
}

/// Mora na view. `KeyValueState::from_pairs([("Host", "db"), ("Port", "5432")])`.
#[derive(Debug, Default)]
pub struct KeyValueState {
    rows: Vec<KeyValueRow>,
    next: u64,
    /// Alvo das lentes quando a linha pedida já não existe.
    scratch: TextInputState,
}

/// Índice final de uma linha arrastada de `from` e solta sobre `over`
/// (`after` = metade de baixo), já descontando a remoção da origem.
pub fn reorder_index(from: usize, over: usize, after: bool) -> usize {
    let pos = over + after as usize;
    if from < pos { pos - 1 } else { pos }
}

impl KeyValueState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_pairs<K: Into<String>, W: Into<String>>(pairs: impl IntoIterator<Item = (K, W)>) -> Self {
        let mut s = Self::new();
        for (k, v) in pairs {
            s.push(k, v);
        }
        s
    }

    pub fn rows(&self) -> &[KeyValueRow] {
        &self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Acrescenta uma linha no fim e devolve o id dela.
    pub fn push(&mut self, key: impl Into<String>, value: impl Into<String>) -> u64 {
        let id = self.next;
        self.next += 1;
        self.rows.push(KeyValueRow { id, key: TextInputState::with_text(key), value: TextInputState::with_text(value) });
        id
    }

    /// Remove a linha `i` (fora do intervalo: nada).
    pub fn remove(&mut self, i: usize) -> Option<KeyValueRow> {
        (i < self.rows.len()).then(|| self.rows.remove(i))
    }

    /// Move a linha `from` para a posição final `to` (limitada ao fim).
    pub fn move_row(&mut self, from: usize, to: usize) {
        if from >= self.rows.len() {
            return;
        }
        let r = self.rows.remove(from);
        let to = to.min(self.rows.len());
        self.rows.insert(to, r);
    }

    /// Posição atual da linha de id `id`.
    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.rows.iter().position(|r| r.id == id)
    }

    /// Pares (chave, valor) na ordem atual. Linhas com chave e valor vazios ficam de fora.
    pub fn pairs(&self) -> Vec<(String, String)> {
        self.rows
            .iter()
            .filter(|r| !(r.key.is_empty() && r.value.is_empty()))
            .map(|r| (r.key.text().to_owned(), r.value.text().to_owned()))
            .collect()
    }

    /// Campo da linha `id` (`value` = o do valor). Linha sumida cai num campo descartável.
    pub(crate) fn field_mut(&mut self, id: u64, value: bool) -> &mut TextInputState {
        match self.rows.iter_mut().find(|r| r.id == id) {
            Some(r) if value => &mut r.value,
            Some(r) => &mut r.key,
            None => &mut self.scratch,
        }
    }
}

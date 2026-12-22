//! Estado das abas de documento (`DocumentTabs`): ordem, ativa, fixadas, renomeação e
//! arraste. As operações são puras e testáveis sem árvore; o componente só as chama.
//!
//! As fixadas ficam sempre no começo de `order` (grupo das fixadas) e as operações em
//! lote (`close_others`, `close_right`) não as fecham.
use crate::components::overlay::{ComboboxState, MenuState};
use crate::text_input::TextInputState;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// Identidade estável de uma aba (o app escolhe; ex.: id do documento).
pub type TabId = u64;

/// Onde `DocTabsState::open` põe uma aba nova.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TabPlacement {
    /// Logo depois da ativa (no fim, sem ativa).
    #[default]
    AfterActive,
    /// No fim.
    End,
}

/// Aba fechada que ainda colapsa na tela e a posição em que estava.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ghost {
    pub id: TabId,
    pub index: usize,
}

/// `DocTabsState` mora na view; o `DocumentTabs` recebe uma referência e uma lente.
#[derive(Default)]
pub struct DocTabsState {
    /// Ordem das abas, fixadas primeiro.
    pub order: Vec<TabId>,
    /// Aba ativa (`None` sem abas).
    pub active: Option<TabId>,
    /// Abas fixadas (sempre no começo de `order`, na mesma ordem).
    pub pinned: Vec<TabId>,
    /// Onde `open` põe as abas novas.
    pub placement: TabPlacement,
    /// Aba em renomeação e o campo com o texto editado.
    pub renaming: Option<(TabId, TextInputState)>,
    /// Aba sob o botão esquerdo (candidata a arraste); limpa ao soltar.
    pub drag: Option<TabId>,
    /// Menu de contexto das abas e a aba em que ele abriu.
    pub menu: MenuState,
    pub menu_tab: Option<TabId>,
    /// Combobox "todas as abas".
    pub all: ComboboxState,
    /// Busca atual do "todas as abas" (minúsculas).
    pub all_query: String,
    /// Campo de sobra para eventos que chegam depois de a renomeação terminar.
    pub(crate) spare: TextInputState,
    // ---- caches do render (não fazem parte da lógica) ----
    pub(crate) ghosts: RefCell<Vec<Ghost>>,
    pub(crate) widths: RefCell<HashMap<TabId, f32>>,
    pub(crate) seen: RefCell<Vec<TabId>>,
    pub(crate) rendered: Cell<bool>,
    pub(crate) revealed: Cell<Option<TabId>>,
}

impl DocTabsState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Estado com `ids` nessa ordem e a primeira ativa.
    pub fn with_tabs(ids: impl IntoIterator<Item = TabId>) -> Self {
        let order: Vec<TabId> = ids.into_iter().collect();
        Self { active: order.first().copied(), order, ..Self::default() }
    }

    /// Troca onde `open` põe as abas novas (padrão: depois da ativa).
    pub fn with_placement(mut self, p: TabPlacement) -> Self {
        self.placement = p;
        self
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.order.iter().position(|&t| t == id)
    }

    pub fn is_pinned(&self, id: TabId) -> bool {
        self.pinned.contains(&id)
    }

    /// Quantas fixadas (o grupo delas é `order[..n]`).
    pub fn pinned_count(&self) -> usize {
        self.order.iter().take_while(|t| self.pinned.contains(t)).count()
    }

    /// Põe `items` (os documentos do app) na ordem das abas; os que não têm aba vão para o
    /// fim. Só faz falta depois de `open`, `on_pin` e de restaurar uma sessão: no arraste,
    /// `on_reorder` já diz o que mover.
    pub fn sort_items<T>(&self, items: &mut [T], id: impl Fn(&T) -> TabId) {
        let at: HashMap<TabId, usize> = self.order.iter().enumerate().map(|(i, &t)| (t, i)).collect();
        items.sort_by_key(|t| at.get(&id(t)).copied().unwrap_or(usize::MAX));
    }

    /// Abre `id` onde `placement` manda e ativa; se já existe, só ativa.
    pub fn open(&mut self, id: TabId) {
        if self.index_of(id).is_none() {
            let after = self.active.filter(|_| self.placement == TabPlacement::AfterActive).and_then(|a| self.index_of(a));
            let at = after.map_or(self.order.len(), |i| i + 1).max(self.pinned_count());
            self.order.insert(at, id);
        }
        self.active = Some(id);
    }

    /// Acrescenta `id` no fim sem ativar (ativa se for a primeira).
    pub fn push(&mut self, id: TabId) {
        if self.index_of(id).is_none() {
            self.order.push(id);
            self.active.get_or_insert(id);
        }
    }

    /// Ativa `id`, se existe. Devolve se mudou.
    pub fn select(&mut self, id: TabId) -> bool {
        if self.index_of(id).is_some() && self.active != Some(id) {
            self.active = Some(id);
            return true;
        }
        false
    }

    /// Próxima aba (dá a volta no fim). Devolve a nova ativa.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<TabId> {
        self.step(1)
    }

    /// Aba anterior (dá a volta no começo). Devolve a nova ativa.
    pub fn prev(&mut self) -> Option<TabId> {
        self.step(-1)
    }

    fn step(&mut self, d: isize) -> Option<TabId> {
        let n = self.order.len() as isize;
        if n == 0 {
            return None;
        }
        let cur = self.active.and_then(|a| self.index_of(a)).map_or(if d > 0 { -1 } else { 0 }, |i| i as isize);
        let i = (cur + d).rem_euclid(n) as usize;
        self.active = Some(self.order[i]);
        self.active
    }

    /// Ativa a aba na posição `n` (0 = primeira). Fora do intervalo não faz nada.
    pub fn select_index(&mut self, n: usize) -> Option<TabId> {
        let id = *self.order.get(n)?;
        self.active = Some(id);
        Some(id)
    }

    /// Ativa a última aba (o Cmd+9 dos navegadores).
    pub fn select_last(&mut self) -> Option<TabId> {
        let id = *self.order.last()?;
        self.active = Some(id);
        Some(id)
    }

    /// Fecha `id`. Se era a ativa, a nova ativa é a vizinha da direita (ou da esquerda
    /// na última). Devolve se fechou.
    pub fn close(&mut self, id: TabId) -> bool {
        let Some(i) = self.index_of(id) else { return false };
        self.order.remove(i);
        self.pinned.retain(|&p| p != id);
        if self.active == Some(id) {
            self.active = self.order.get(i).or_else(|| self.order.last()).copied();
        }
        if self.renaming.as_ref().is_some_and(|r| r.0 == id) {
            self.renaming = None;
        }
        if self.menu_tab == Some(id) {
            self.menu_tab = None;
        }
        self.ghosts.borrow_mut().push(Ghost { id, index: i });
        true
    }

    /// Abas que `close_others(id)` fecharia: todas as não fixadas menos `id`.
    pub fn others_of(&self, id: TabId) -> Vec<TabId> {
        self.order.iter().copied().filter(|&t| t != id && !self.is_pinned(t)).collect()
    }

    /// Abas que `close_right(id)` fecharia: as não fixadas à direita de `id`.
    pub fn right_of(&self, id: TabId) -> Vec<TabId> {
        let Some(i) = self.index_of(id) else { return Vec::new() };
        self.order[i + 1..].iter().copied().filter(|&t| !self.is_pinned(t)).collect()
    }

    /// Fecha todas as não fixadas menos `id`, que fica ativa. Devolve as fechadas.
    pub fn close_others(&mut self, id: TabId) -> Vec<TabId> {
        if self.index_of(id).is_none() {
            return Vec::new();
        }
        let gone = self.others_of(id);
        for &t in &gone {
            self.close(t);
        }
        self.active = Some(id);
        gone
    }

    /// Fecha as não fixadas à direita de `id`. Se a ativa estava entre elas, `id` vira a
    /// ativa. Devolve as fechadas.
    pub fn close_right(&mut self, id: TabId) -> Vec<TabId> {
        let gone = self.right_of(id);
        let lost_active = self.active.is_some_and(|a| gone.contains(&a));
        for &t in &gone {
            self.close(t);
        }
        if lost_active {
            self.active = Some(id);
        }
        gone
    }

    /// Faixa de posições válidas para a aba em `i`: o grupo das fixadas ou o das demais.
    fn group_range(&self, i: usize) -> (usize, usize) {
        let p = self.pinned_count();
        if i < p { (0, p - 1) } else { (p, self.order.len().saturating_sub(1)) }
    }

    /// Move a aba da posição `from` para `to`, presa ao próprio grupo (fixadas não saem
    /// do começo e as outras não entram nele). Devolve a posição final, ou `None` se nada mudou.
    pub fn move_tab(&mut self, from: usize, to: usize) -> Option<usize> {
        if from >= self.order.len() {
            return None;
        }
        let (lo, hi) = self.group_range(from);
        let to = to.clamp(lo, hi);
        if to == from {
            return None;
        }
        let id = self.order.remove(from);
        self.order.insert(to, id);
        Some(to)
    }

    /// Fixa ou solta `id`. Fixar leva ao fim do grupo das fixadas; soltar, ao começo das
    /// demais. Devolve se mudou.
    pub fn set_pinned(&mut self, id: TabId, pin: bool) -> bool {
        let Some(i) = self.index_of(id) else { return false };
        if self.is_pinned(id) == pin {
            return false;
        }
        self.order.remove(i);
        if pin {
            let at = self.pinned_count();
            self.pinned.push(id);
            self.order.insert(at, id);
        } else {
            self.pinned.retain(|&p| p != id);
            let at = self.pinned_count();
            self.order.insert(at, id);
        }
        true
    }

    /// Começa a renomear `id` com o texto atual `title` (todo selecionado).
    pub fn start_rename(&mut self, id: TabId, title: &str) {
        if self.index_of(id).is_none() {
            return;
        }
        let mut st = TextInputState::with_text(title);
        st.select_all();
        self.renaming = Some((id, st));
    }

    /// Termina a renomeação e devolve a aba e o nome novo (aparado; vazio = cancelada).
    pub fn commit_rename(&mut self) -> Option<(TabId, String)> {
        let (id, st) = self.renaming.take()?;
        let name = st.text().trim().to_owned();
        (!name.is_empty()).then_some((id, name))
    }

    pub fn cancel_rename(&mut self) {
        self.renaming = None;
    }

    pub fn renaming_id(&self) -> Option<TabId> {
        self.renaming.as_ref().map(|r| r.0)
    }

    /// Posição de soltura ao arrastar `from` sobre a aba `over` (metade direita = depois).
    pub fn drop_index(&self, from: usize, over: usize, after: bool) -> usize {
        let to = if after { over + 1 } else { over };
        if to > from { to - 1 } else { to }
    }
}

/// Deslocamento em x da aba em `i` enquanto a aba `from` (largura `w`) é arrastada para
/// a posição final `to`: as vizinhas abrem espaço para ela.
pub fn drag_shift(i: usize, from: usize, to: usize, w: f32) -> f32 {
    if from < to && i > from && i <= to {
        -w
    } else if to < from && i >= to && i < from {
        w
    } else {
        0.0
    }
}

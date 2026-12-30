//! `RenderCx::memo`: pula a descrição de uma parte da view quando nada do que ela usa mudou.
use super::{FocusInfo, RenderCx};
use crate::element::{memo_element, Element, ElementId};
use crate::geometry::{Point, Rect, Size};
use crate::gfx::WindowState;
use crate::tree::memo::{MemoEntry, MemoSpec, Plan};
use std::hash::{Hash, Hasher};

/// Uma leitura do contexto feita dentro de um memo, com o valor visto. Se o valor de agora é
/// outro, o memo é refeito.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Read {
    Focus(FocusInfo),
    Focused(ElementId, bool),
    Hovered(ElementId, bool),
    Scroll(ElementId, f32),
    ScrollMax(ElementId, f32),
    ScrollView(ElementId, Option<(f32, Size)>),
    ScrollXy(ElementId, (Point, Point)),
    Bounds(ElementId, Option<Rect>),
    Viewport(Size),
    Window(WindowState),
    /// Animação que já tinha parado.
    Tween(ElementId),
}

/// Leituras do memo sendo montado.
#[derive(Default)]
pub(crate) struct Recording {
    reads: Vec<Read>,
    /// Usou algo que muda sozinho (relógio, animação em curso, pedido ao app).
    volatile: bool,
}

/// Resume dependências num número: útil quando elas vêm emprestadas da mesma view que a
/// closure de `cx.memo` usa. `let key = memo_key(&(&v.path, v.open)); cx.memo("barra", key, |cx| barra(v, cx))`.
pub fn memo_key(deps: &impl Hash) -> u64 {
    let mut h = crate::hash::key_hasher();
    deps.hash(&mut h);
    h.finish()
}

impl<V: ?Sized> RenderCx<'_, V> {
    /// Anota uma leitura no memo em montagem (se houver).
    pub(crate) fn read(&self, r: impl FnOnce() -> Read) {
        if let Some(top) = self.recordings.borrow_mut().last_mut()
            && !top.volatile
        {
            top.reads.push(r());
        }
    }

    /// O memo em montagem não pode ser reaproveitado.
    pub(crate) fn volatile(&self) {
        if let Some(top) = self.recordings.borrow_mut().last_mut() {
            top.volatile = true;
            top.reads.clear();
        }
    }

    pub(crate) fn recording(&self) -> bool {
        !self.recordings.borrow().is_empty()
    }

    /// A animação `key` acabou de ser consultada: parada, basta lembrar dela.
    pub(crate) fn read_tween(&mut self, key: ElementId) {
        if self.recording() {
            if self.animator.keep(key, self.now) { self.read(|| Read::Tween(key)) } else { self.volatile() }
        }
    }

    fn holds(&mut self, r: &Read) -> bool {
        match *r {
            Read::Focus(f) => self.focus == f,
            Read::Focused(id, v) => (self.focus.focused == Some(id)) == v,
            Read::Hovered(id, v) => self.hovered.contains(&id) == v,
            Read::Scroll(id, v) => self.raw_scroll(id).0 == v,
            Read::ScrollMax(id, v) => self.raw_scroll(id).1 == v,
            Read::ScrollView(id, v) => self.raw_scroll_view(id) == v,
            Read::ScrollXy(id, v) => self.raw_scroll_xy(id) == v,
            Read::Bounds(id, v) => self.raw_bounds(id) == v,
            Read::Viewport(v) => self.viewport == v,
            Read::Window(v) => self.window == v,
            Read::Tween(id) => self.animator.keep(id, self.now),
        }
    }

    /// Chave das dependências mais o que vale para a janela toda (tema, textos, escala, backend).
    fn memo_env(&self, deps: impl Hash) -> u64 {
        // Cada `labels::set` guarda um conjunto novo, que não sai mais do lugar.
        let labels = std::ptr::from_ref(crate::labels::labels()) as usize;
        memo_key(&(memo_key(&deps), labels, self.theme_rev, self.scale.to_bits(), self.backend as u32, self.system_dark, self.animator.reduce_motion()))
    }
}

impl<V> RenderCx<'_, V> {
    /// Descreve uma parte da view só quando preciso. `f` roda na primeira vez e quando `deps`
    /// muda; nas outras, os elementos, os handlers e o layout da última vez são reaproveitados.
    ///
    /// `deps` tem de cobrir **tudo da view que `f` lê** (campos, listas, versões): o que ficar
    /// de fora aparece desatualizado. O que vem do `cx` é acompanhado sozinho: tema, foco, hover
    /// (`is_hovered`), rolagem, `bounds`, tamanho e estado da janela. Enquanto `f` consulta algo
    /// que muda sozinho (animação em curso, `cx.now()`, `request_redraw_in`...) ou abre overlays,
    /// é refeito a cada render. Dentro de um memo, prefira o que se atualiza na pintura
    /// (`hover_transition`, `enter`, `bind`).
    ///
    /// `id` é único na janela. O elemento devolvido vai direto para o pai: envolva-o num `div()`
    /// se precisar de estilo ou filhos a mais.
    pub fn memo(&mut self, id: impl Into<ElementId>, deps: impl Hash, f: impl FnOnce(&mut Self) -> Element<V>) -> Element<V> {
        let (id, key) = (id.into(), self.memo_env(deps));
        // Id repetido no mesmo render: só o primeiro usa os nós guardados.
        let first = !self.memo_used.contains(&id);
        if first {
            self.memo_used.push(id);
        }
        let table = self.memos.clone();
        // Um id de dentro já usado fora daqui levou os nós dele: não dá para trazer o trecho todo.
        let whole = |e: &&MemoEntry| !e.nested.iter().any(|n| self.memo_used.contains(n));
        if let Some(e) = table.get(&id).filter(|e| first && e.key == key).filter(whole)
            && e.reads.iter().all(|r| self.holds(r))
        {
            for r in e.reads.iter() {
                self.read(|| r.clone());
            }
            self.memo_used.extend(e.nested.iter());
            return memo_element(MemoSpec { id, key, plan: Plan::Reuse }, None);
        }
        self.recordings.borrow_mut().push(Recording::default());
        let content = f(self);
        let rec = self.recordings.borrow_mut().pop().unwrap_or_default();
        if rec.volatile {
            self.volatile();
        } else {
            for r in &rec.reads {
                self.read(|| r.clone());
            }
        }
        let plan = if first && !rec.volatile { Plan::Keep(rec.reads.into()) } else { Plan::Once };
        memo_element(MemoSpec { id, key, plan }, Some(content))
    }
}

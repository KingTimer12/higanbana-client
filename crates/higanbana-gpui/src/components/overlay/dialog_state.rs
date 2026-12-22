//! Estado de um diálogo que só existe enquanto ele está aberto, com lentes que não falham.

/// Para o que seria `Option<Form>`: as lentes dos componentes são `Fn(&mut V) -> &mut S` e não
/// podem falhar, então um `Option` pede `unwrap` ou `get_or_insert_with` (que reabriria o
/// diálogo). Aqui há sempre um `S`; fechado, é o `S::default()`.
///
/// ```ignore
/// struct Shell { conn: DialogState<ConnForm> }
/// shell.conn.open(ConnForm::from(&salva));
/// Dialog::new("conn", self.conn.is_open())
///     .child(Input::new("host", &self.conn.get().host, |v: &mut Shell| &mut v.conn.get_mut().host).render(cx))
///     .on_open_change(|v, _, _| v.conn.close());
/// ```
#[derive(Clone, Debug, Default)]
pub struct DialogState<S> {
    open: bool,
    state: S,
}

impl<S: Default> DialogState<S> {
    /// Abre com `state` (no lugar do que houvesse).
    pub fn open(&mut self, state: S) {
        *self = Self { open: true, state };
    }

    /// Fecha e zera o estado (nenhuma senha digitada sobra na memória da view). O `Dialog` some
    /// com o último conteúdo mesmo assim.
    pub fn close(&mut self) {
        self.take();
    }

    /// Fecha e devolve o estado; `None` se já estava fechado. Para o "Salvar".
    pub fn take(&mut self) -> Option<S> {
        let state = std::mem::take(&mut self.state);
        std::mem::take(&mut self.open).then_some(state)
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn get(&self) -> &S {
        &self.state
    }

    /// A lente. Com o diálogo fechado escreve num estado vazio, sem reabrir.
    pub fn get_mut(&mut self) -> &mut S {
        &mut self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_resets_and_a_late_write_does_not_reopen() {
        let mut d = DialogState::<String>::default();
        assert!(!d.is_open() && d.take().is_none());
        d.open("senha".into());
        d.get_mut().push('!');
        assert_eq!(d.get(), "senha!");
        d.close();
        assert_eq!((d.is_open(), d.get().as_str()), (false, ""));
        d.get_mut().push('x');
        assert!(!d.is_open());
        d.open("a".into());
        assert_eq!(d.get(), "a", "abrir troca o que sobrou");
        assert_eq!(d.take().as_deref(), Some("a"));
    }
}

//! Dados de uma aba do `DocumentTabs`.
use super::doc_tabs_state::TabId;
use crate::color::Color;
use std::borrow::Cow;

/// Uma aba: `DocTab::new(id, "main.rs").icon("code").unsaved(true)`.
#[derive(Clone)]
pub struct DocTab {
    pub id: TabId,
    pub title: Cow<'static, str>,
    pub icon: Option<&'static str>,
    pub unsaved: bool,
    pub loading: bool,
    pub color: Option<Color>,
}

impl DocTab {
    pub fn new(id: TabId, title: impl Into<Cow<'static, str>>) -> Self {
        DocTab { id, title: title.into(), icon: None, unsaved: false, loading: false, color: None }
    }

    /// Ícone Lucide antes do título.
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// Ponto de "não salvo" no lugar do fechar (o fechar volta no hover).
    pub fn unsaved(mut self, on: bool) -> Self {
        self.unsaved = on;
        self
    }

    /// Spinner no lugar do ícone.
    pub fn loading(mut self, on: bool) -> Self {
        self.loading = on;
        self
    }

    /// Faixa colorida no topo da aba (a conexão, o projeto ou o ambiente do documento) e o ícone
    /// na mesma cor.
    pub fn color(mut self, c: impl Into<Option<Color>>) -> Self {
        self.color = c.into();
        self
    }
}

//! Abrir URL no app padrão e mostrar arquivo no Explorer/Finder.
use crate::error::{check, Error, Result};
use higanbana_gpui_sys as sys;
use std::ffi::CString;
use std::path::Path;

/// Abre `url` no app padrão (navegador, e-mail...). Exige esquema (`https:`, `mailto:`...);
/// caminho solto e `file:` são recusados, para nunca abrir nem executar arquivo local.
pub fn open_url(url: &str) -> Result<()> {
    let c = CString::new(url).map_err(|_| Error::invalid("open_url: URL com NUL"))?;
    check(unsafe { sys::hg_open_url(c.as_ptr()) })
}

/// Abre a pasta de `path` com ele selecionado (Explorer no Windows, Finder no macOS).
/// Caminho inexistente dá erro.
pub fn reveal_path(path: &Path) -> Result<()> {
    let s = path.to_str().ok_or_else(|| Error::invalid("reveal_path: caminho não é Unicode"))?;
    let c = CString::new(s).map_err(|_| Error::invalid("reveal_path: caminho com NUL"))?;
    check(unsafe { sys::hg_reveal_path(c.as_ptr()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Só os erros que saem antes de chamar o SO: nada abre na área de trabalho.
    #[test]
    fn recusa_sem_efeito_colateral() {
        assert!(open_url("com\0nul").is_err());
        assert!(open_url("/usr/bin/true").is_err());
        assert!(open_url("C:\\Windows\\notepad.exe").is_err());
        assert!(open_url("file:///etc/hosts").is_err());
        assert!(reveal_path(Path::new("")).is_err());
        assert!(reveal_path(&std::env::temp_dir().join("higanbana-não-existe, ç.txt")).is_err());
    }
}

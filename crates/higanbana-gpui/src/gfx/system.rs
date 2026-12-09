//! Preferências do sistema operacional consultadas pelo app (movimento reduzido, tema).
use higanbana_gpui_sys as sys;

/// O usuário pediu menos movimento: "Mostrar animações no Windows" desligado
/// (Acessibilidade › Efeitos visuais) ou "Reduzir movimento" ligado no macOS.
/// O `App` segue esta preferência por padrão (ver `App::reduce_motion`).
pub fn system_reduce_motion() -> bool {
    unsafe { sys::hg_system_reduce_motion() != 0 }
}

/// Tema escuro do sistema: `AppsUseLightTheme == 0` no Windows, aparência escura no macOS.
/// Mudanças chegam como `Event::Appearance`; `App::system_theme` acompanha sozinho.
pub fn system_dark() -> bool {
    unsafe { sys::hg_system_dark() != 0 }
}

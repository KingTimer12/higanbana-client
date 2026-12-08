//! Preferências do sistema operacional consultadas pelo app (movimento reduzido, tema).
use higanbana_gpui_sys as sys;

/// O usuário pediu menos movimento: "Mostrar animações no Windows" desligado
/// (Acessibilidade › Efeitos visuais) ou "Reduzir movimento" ligado no macOS.
/// O `App` segue esta preferência por padrão (ver `App::reduce_motion`).
pub fn system_reduce_motion() -> bool {
    unsafe { sys::hg_system_reduce_motion() != 0 }
}

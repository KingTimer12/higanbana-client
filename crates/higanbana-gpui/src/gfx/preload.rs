//! Contexto D3D11 criado noutra thread enquanto o app prepara o resto: ligar o driver da GPU é a
//! maior parte da partida (~50 ms) e não depende de janela nem da view.
use super::backend::{install_rust_backends, BackendKind};
use higanbana_gpui_sys as sys;
use std::ptr::NonNull;
use std::sync::{Mutex, MutexGuard};
use std::thread::JoinHandle;

/// Contexto recém-criado, ainda sem janela, fonte ou imagem.
struct Fresh(NonNull<sys::hg_context>);

// SAFETY: um contexto D3D11 vazio não é preso à thread que o criou (o device é criado sem
// `SINGLETHREADED`); ele muda de dono uma vez, no `join`, e daí em diante só a UI o usa.
unsafe impl Send for Fresh {}

static PENDING: Mutex<Option<JoinHandle<Option<Fresh>>>> = Mutex::new(None);

fn pending() -> MutexGuard<'static, Option<JoinHandle<Option<Fresh>>>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Começa a ligar a GPU agora, em segundo plano. Chame no início do `main`: o próximo
/// [`Context::new`](super::Context::new) (e o `App::run`) usa o que ficou pronto, esperando se
/// preciso. Só adianta no Windows com o backend padrão; no resto não faz nada.
pub fn preload_gpu() {
    if !cfg!(windows) {
        return;
    }
    install_rust_backends();
    let mut slot = pending();
    if slot.is_none() {
        // Sem thread, o contexto é criado na hora de usar, como sempre.
        *slot = std::thread::Builder::new().name("gpu-preload".into()).spawn(create).ok();
    }
}

fn create() -> Option<Fresh> {
    let d3d11 = BackendKind::D3D11.to_raw();
    let mut raw = std::ptr::null_mut();
    // SAFETY: `raw` recebe um contexto novo ou fica nulo.
    unsafe { sys::hg_context_create(d3d11, &mut raw) };
    let ctx = Fresh(NonNull::new(raw)?);
    // Caiu para outro backend (o OpenGL é preso a esta thread): solta aqui mesmo.
    if unsafe { sys::hg_context_backend(raw) } != d3d11 {
        unsafe { sys::hg_context_destroy(raw) };
        return None;
    }
    Some(ctx)
}

/// O contexto adiantado, se serve para `kind`. Outro backend: solta o que foi criado.
pub(super) fn take(kind: BackendKind) -> Option<NonNull<sys::hg_context>> {
    let ctx = pending().take()?.join().ok()??.0;
    if matches!(kind, BackendKind::Auto | BackendKind::D3D11) {
        return Some(ctx);
    }
    // SAFETY: ninguém mais tem este contexto.
    unsafe { sys::hg_context_destroy(ctx.as_ptr()) };
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::gfx::Context;

    /// Um teste só: o contexto pendente é do processo.
    #[test]
    fn contexto_adiantado_e_usado_uma_vez_e_so_no_backend_certo() {
        preload_gpu();
        preload_gpu();
        let ctx = Context::new(BackendKind::Auto).expect("contexto");
        assert_eq!(ctx.backend(), BackendKind::D3D11);
        assert!(take(BackendKind::Auto).is_none(), "já foi adotado");
        assert!(ctx.has_font_family("Segoe UI"), "funciona nesta thread");

        preload_gpu();
        assert!(take(BackendKind::OpenGL).is_none());
        assert!(pending().is_none(), "o que não serve não fica guardado");
    }
}

//! Memória do próprio processo, para os logs de diagnóstico.

/// Memória privada (a "Memória" do Gerenciador de Tarefas), em MB.
#[cfg(windows)]
pub fn private_mb() -> u64 {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX},
        Threading::GetCurrentProcess,
    };
    let mut c: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: estrutura do tamanho informado em `cb`, processo atual.
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb) };
    if ok == 0 { 0 } else { c.PrivateUsage as u64 / (1024 * 1024) }
}

/// Pegada física (`phys_footprint`, a "Memória" do Monitor de Atividade), em MB.
#[cfg(target_os = "macos")]
pub fn private_mb() -> u64 {
    /// `rusage_info_v0` de `<sys/resource.h>`.
    #[repr(C)]
    #[derive(Default)]
    struct RusageInfoV0 {
        uuid: [u8; 16],
        user_time: u64,
        system_time: u64,
        pkg_idle_wkups: u64,
        interrupt_wkups: u64,
        pageins: u64,
        wired_size: u64,
        resident_size: u64,
        phys_footprint: u64,
        proc_start_abstime: u64,
        proc_exit_abstime: u64,
    }
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut RusageInfoV0) -> i32;
    }
    const RUSAGE_INFO_V0: i32 = 0;
    let mut info = RusageInfoV0::default();
    // SAFETY: processo atual; buffer do tamanho do sabor pedido (v0).
    let ok = unsafe { proc_pid_rusage(std::process::id() as i32, RUSAGE_INFO_V0, &mut info) };
    if ok != 0 { 0 } else { info.phys_footprint / (1024 * 1024) }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn private_mb() -> u64 {
    0
}

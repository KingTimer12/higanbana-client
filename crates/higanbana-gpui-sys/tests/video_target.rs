//! Alvo de vídeo: OpenGL (outra thread) escreve numa textura D3D11 que a UI desenha.
mod common;
use common::*;
use higanbana_gpui_sys::*;
use std::ffi::{c_void, CStr};
use std::ptr;

struct Ptr(*mut hg_video_target);
unsafe impl Send for Ptr {}

type ClearColor = unsafe extern "system" fn(f32, f32, f32, f32);
type Clear = unsafe extern "system" fn(u32);
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;

fn proc(t: *mut hg_video_target, name: &CStr) -> *mut c_void {
    let p = unsafe { hg_video_target_gl_proc(t, name.as_ptr()) };
    assert!(!p.is_null(), "sem {name:?}");
    p
}

/// Numa thread nova: inicia o GL, limpa o alvo w×h com `rgb` e publica. `Err` = sem interop.
fn paint(t: *mut hg_video_target, w: u32, h: u32, rgb: [f32; 3]) -> Result<(), String> {
    let tp = Ptr(t);
    std::thread::spawn(move || unsafe {
        let tp = tp;
        let t = tp.0;
        if hg_video_target_gl_init(t) != OK {
            return Err(CStr::from_ptr(hg_last_error()).to_string_lossy().into_owned());
        }
        let clear_color: ClearColor = std::mem::transmute(proc(t, c"glClearColor"));
        let clear: Clear = std::mem::transmute(proc(t, c"glClear"));
        let mut fbo = 0;
        assert_eq!(hg_video_target_begin(t, w, h, &mut fbo), OK, "{:?}", CStr::from_ptr(hg_last_error()));
        assert_ne!(fbo, 0);
        clear_color(rgb[0], rgb[1], rgb[2], 1.0);
        clear(GL_COLOR_BUFFER_BIT);
        assert_eq!(hg_video_target_end(t), OK);
        hg_video_target_gl_release(t);
        Ok(())
    })
    .join()
    .unwrap()
}

fn pixel(f: &Fixture, x: u32, y: u32) -> u32 {
    let clear = hg_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    let mut px = 0;
    unsafe {
        assert_eq!(hg_frame_begin(f.win, clear), OK);
        assert_eq!(hg_frame_submit(f.win, f.dl), OK, "{:?}", CStr::from_ptr(hg_last_error()));
        assert_eq!(hg__window_read_pixel(f.win, x, y, &mut px), OK);
        assert_eq!(hg_frame_end(f.win, 0), OK);
    }
    px & 0x00ff_ffff
}

fn draw(f: &Fixture, img: *mut hg_image) {
    let d = hg_image_draw {
        rect: hg_rect { x: 0.0, y: 0.0, w: 40.0, h: 40.0 },
        uv: hg_rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 },
        tint: hg_color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
        radius: [0.0; 4],
    };
    unsafe { assert_eq!(hg_draw_image(f.dl, img, &d), OK) };
}

#[test]
fn gl_limpa_vermelho_e_d3d11_ve() {
    let f = Fixture::new();
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(f.ctx, &mut t) }, OK, "{:?}", unsafe { CStr::from_ptr(hg_last_error()) });
    let (mut img, mut fresh) = (ptr::null_mut(), 0);
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    assert!(img.is_null(), "nada publicado ainda");
    if let Err(e) = paint(t, 64, 48, [1.0, 0.0, 0.0]) {
        eprintln!("SKIP: sem interop OpenGL→D3D11 nesta máquina: {e}");
        unsafe { hg_video_target_destroy(t) };
        return;
    }
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    assert!(!img.is_null() && fresh == 1);
    let (mut w, mut h) = (0, 0);
    unsafe { hg_image_size(img, &mut w, &mut h) };
    assert_eq!((w, h), (64, 48));
    draw(&f, img);
    assert_eq!(pixel(&f, 20, 20), 0x00ff_0000, "vermelho do GL na tela D3D11");
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    assert_eq!(fresh, 0, "sem quadro novo");
    unsafe { hg_video_target_destroy(t) };
}

#[test]
fn quadro_novo_troca_a_textura_e_o_tamanho() {
    let f = Fixture::new();
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(f.ctx, &mut t) }, OK);
    if paint(t, 64, 48, [1.0, 0.0, 0.0]).is_err() {
        unsafe { hg_video_target_destroy(t) };
        return;
    }
    paint(t, 32, 32, [0.0, 0.0, 1.0]).unwrap();
    let (mut img, mut fresh) = (ptr::null_mut(), 0);
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    let (mut w, mut h) = (0, 0);
    unsafe { hg_image_size(img, &mut w, &mut h) };
    assert_eq!((w, h), (32, 32));
    draw(&f, img);
    assert_eq!(pixel(&f, 20, 20), 0x0000_00ff, "azul do segundo quadro");
    unsafe { hg_video_target_destroy(t) };
}

#[test]
fn destroy_libera_gpu_bytes() {
    let f = Fixture::new();
    let stats = || {
        f.frame();
        let mut s = unsafe { std::mem::zeroed::<hg_stats>() };
        unsafe { hg_context_stats(f.ctx, &mut s) };
        s.gpu_bytes
    };
    let before = stats();
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(f.ctx, &mut t) }, OK);
    if paint(t, 256, 256, [0.0, 1.0, 0.0]).is_err() {
        unsafe { hg_video_target_destroy(t) };
        return;
    }
    let (mut img, mut fresh) = (ptr::null_mut(), 0);
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    unsafe { hg_video_target_destroy(t) };
    assert_eq!(stats(), before, "texturas do alvo liberadas");
}

#[test]
fn sem_d3d11_fica_indisponivel() {
    let mut ctx = ptr::null_mut();
    if unsafe { hg_context_create(hg_backend_kind_HG_BACKEND_OPENGL, &mut ctx) } != OK {
        return;
    }
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(ctx, &mut t) }, HG_ERR_UNAVAILABLE as i32);
    assert!(t.is_null());
    unsafe { hg_context_destroy(ctx) };
}

// ---- Correções da revisão final ----------------------------------------

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumThreadWindows(thread: u32, f: unsafe extern "system" fn(*mut c_void, isize) -> i32, l: isize) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

unsafe extern "system" fn count_window(_: *mut c_void, l: isize) -> i32 {
    unsafe { *(l as *mut u32) += 1 };
    1
}

enum Cmd {
    Paint(u32, u32, [f32; 3]),
    /// Só começa o quadro (limpa com a cor) e fica dentro dele até `End`.
    Begin(u32, u32, [f32; 3]),
    End,
    Windows,
    Stop,
}

/// Thread de render que mantém o GL entre quadros (como a do mpv).
struct GlThread {
    tx: std::sync::mpsc::Sender<Cmd>,
    rx: std::sync::mpsc::Receiver<u32>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl GlThread {
    fn start(t: *mut hg_video_target) -> Option<GlThread> {
        let (tx, crx) = std::sync::mpsc::channel::<Cmd>();
        let (ctx_, rx) = std::sync::mpsc::channel::<u32>();
        let tp = Ptr(t);
        let join = std::thread::spawn(move || unsafe {
            let tp = tp;
            let t = tp.0;
            if hg_video_target_gl_init(t) != OK {
                let _ = ctx_.send(0);
                return;
            }
            let _ = ctx_.send(1);
            let clear_color: ClearColor = std::mem::transmute(proc(t, c"glClearColor"));
            let clear: Clear = std::mem::transmute(proc(t, c"glClear"));
            for cmd in crx {
                match cmd {
                    Cmd::Paint(w, h, rgb) => {
                        let mut fbo = 0;
                        assert_eq!(hg_video_target_begin(t, w, h, &mut fbo), OK);
                        clear_color(rgb[0], rgb[1], rgb[2], 1.0);
                        clear(GL_COLOR_BUFFER_BIT);
                        assert_eq!(hg_video_target_end(t), OK);
                        let _ = ctx_.send(1);
                    }
                    Cmd::Begin(w, h, rgb) => {
                        let mut fbo = 0;
                        assert_eq!(hg_video_target_begin(t, w, h, &mut fbo), OK);
                        clear_color(rgb[0], rgb[1], rgb[2], 1.0);
                        clear(GL_COLOR_BUFFER_BIT);
                        let _ = ctx_.send(1);
                    }
                    Cmd::End => {
                        assert_eq!(hg_video_target_end(t), OK);
                        let _ = ctx_.send(1);
                    }
                    Cmd::Windows => {
                        let mut n = 0u32;
                        EnumThreadWindows(GetCurrentThreadId(), count_window, &mut n as *mut u32 as isize);
                        let _ = ctx_.send(n);
                    }
                    Cmd::Stop => break,
                }
            }
            hg_video_target_gl_release(t);
        });
        let g = GlThread { tx, rx, join: Some(join) };
        (g.rx.recv().ok()? == 1).then_some(g)
    }

    fn ask(&self, c: Cmd) -> u32 {
        self.tx.send(c).unwrap();
        self.rx.recv().unwrap()
    }
}

impl Drop for GlThread {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[test]
fn thread_de_render_sem_janela_que_recebe_broadcast() {
    let f = Fixture::new();
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(f.ctx, &mut t) }, OK);
    let Some(g) = GlThread::start(t) else { return };
    // Janela de topo numa thread que não processa mensagens trava quem faz broadcast.
    assert_eq!(g.ask(Cmd::Windows), 0, "janela escondida deve ser só de mensagens");
    drop(g);
    unsafe { hg_video_target_destroy(t) };
}

#[test]
fn slot_que_a_ui_mostra_nao_e_reescrito() {
    let f = Fixture::new();
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(f.ctx, &mut t) }, OK);
    let Some(g) = GlThread::start(t) else { return };
    let (mut img, mut fresh) = (ptr::null_mut(), 0);
    g.ask(Cmd::Paint(64, 48, [1.0, 0.0, 0.0]));
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    // Dois quadros sem a UI pegar nenhum: o que ela mostra (vermelho) fica intacto.
    g.ask(Cmd::Paint(64, 48, [0.0, 0.0, 1.0]));
    g.ask(Cmd::Paint(64, 48, [0.0, 1.0, 0.0]));
    draw(&f, img);
    assert_eq!(pixel(&f, 20, 20), 0x00ff_0000, "UI redesenha o quadro que já tinha");
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    assert_eq!(fresh, 1);
    draw(&f, img);
    assert_eq!(pixel(&f, 20, 20), 0x0000_ff00, "e depois pega o último");
    drop(g);
    unsafe { hg_video_target_destroy(t) };
}

#[test]
fn quadro_publicado_continua_visivel_enquanto_o_proximo_e_desenhado() {
    let f = Fixture::new();
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(f.ctx, &mut t) }, OK);
    let Some(g) = GlThread::start(t) else { return };
    let (mut img, mut fresh) = (ptr::null_mut(), 0);
    g.ask(Cmd::Paint(64, 48, [1.0, 0.0, 0.0]));
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    g.ask(Cmd::Paint(64, 48, [0.0, 0.0, 1.0]));
    // O mpv passa quase todo o tempo dentro do quadro: a UI que olha nesse meio tempo
    // tem que achar o último publicado (azul), não perder ele para o quadro em curso.
    g.ask(Cmd::Begin(64, 48, [0.0, 1.0, 0.0]));
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    assert_eq!(fresh, 1, "quadro publicado sumiu enquanto o próximo era desenhado");
    draw(&f, img);
    assert_eq!(pixel(&f, 20, 20), 0x0000_00ff, "UI mostra o azul publicado");
    g.ask(Cmd::End);
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    assert_eq!(fresh, 1);
    draw(&f, img);
    assert_eq!(pixel(&f, 20, 20), 0x0000_ff00, "e depois o verde");
    drop(g);
    unsafe { hg_video_target_destroy(t) };
}

#[test]
fn troca_de_backend_acusa_erro_em_vez_de_usar_o_device_velho() {
    let f = Fixture::new();
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(f.ctx, &mut t) }, OK);
    let Some(g) = GlThread::start(t) else { return };
    let (mut img, mut fresh) = (ptr::null_mut(), 0);
    g.ask(Cmd::Paint(64, 48, [1.0, 0.0, 0.0]));
    assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
    if unsafe { hg_context_switch_backend(f.ctx, hg_backend_kind_HG_BACKEND_OPENGL) } != OK {
        return;
    }
    // Pausado (sem quadro novo): mesmo assim a UI fica sabendo.
    assert_ne!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK, "imagem sem textura no backend novo");
    assert_eq!(unsafe { hg_context_switch_backend(f.ctx, hg_backend_kind_HG_BACKEND_D3D11) }, OK);
    g.ask(Cmd::Paint(64, 48, [0.0, 0.0, 1.0]));
    assert_ne!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK, "textura do device D3D11 antigo");
    drop(g);
    unsafe { hg_video_target_destroy(t) };
}

// ---- Sincronização GL → D3D11 -------------------------------------------

type Scissor = unsafe extern "system" fn(i32, i32, i32, i32);
type Enable = unsafe extern "system" fn(u32);
const GL_SCISSOR_TEST: u32 = 0x0C11;

/// Cor do quadro `n` (dois canais, sem arredondar).
fn frame_rgb(n: u32) -> [f32; 3] {
    [(n % 251) as f32 / 255.0, (n / 251) as f32 / 255.0, 1.0]
}

/// Quadro publicado tem que estar pronto na GPU: com desenho pesado, ler antes de o GL
/// terminar mostra o que o slot tinha antes (o vídeo "volta" uns quadros).
#[test]
fn quadro_pesado_publicado_nunca_e_o_antigo() {
    const FRAMES: u32 = 240;
    let f = Fixture::new();
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(f.ctx, &mut t) }, OK);
    let (go, wait) = std::sync::mpsc::channel::<u32>();
    let (done, ready) = std::sync::mpsc::channel::<bool>();
    let tp = Ptr(t);
    let gl = std::thread::spawn(move || unsafe {
        let tp = tp;
        let t = tp.0;
        let ok = hg_video_target_gl_init(t) == OK;
        done.send(ok).unwrap();
        if !ok {
            return;
        }
        let clear_color: ClearColor = std::mem::transmute(proc(t, c"glClearColor"));
        let clear: Clear = std::mem::transmute(proc(t, c"glClear"));
        let scissor: Scissor = std::mem::transmute(proc(t, c"glScissor"));
        let enable: Enable = std::mem::transmute(proc(t, c"glEnable"));
        for n in wait {
            let mut fbo = 0;
            assert_eq!(hg_video_target_begin(t, 2560, 1440, &mut fbo), OK);
            // Recorte: impede o "fast clear", cada limpeza custa a tela inteira.
            enable(GL_SCISSOR_TEST);
            scissor(1, 1, 2558, 1438);
            for i in 0..150 {
                clear_color(0.0, 0.0, (i % 2) as f32 * 0.5, 1.0);
                clear(GL_COLOR_BUFFER_BIT);
            }
            let c = frame_rgb(n);
            clear_color(c[0], c[1], c[2], 1.0);
            clear(GL_COLOR_BUFFER_BIT);
            assert_eq!(hg_video_target_end(t), OK);
            done.send(true).unwrap();
        }
        hg_video_target_gl_release(t);
    });
    let mut stale = Vec::new();
    if ready.recv().unwrap() {
        for n in 1..=FRAMES {
            go.send(n).unwrap();
            ready.recv().unwrap();
            let (mut img, mut fresh) = (ptr::null_mut(), 0);
            assert_eq!(unsafe { hg_video_target_image(t, &mut img, &mut fresh) }, OK);
            unsafe { hg_draw_list_reset(f.dl) };
            draw(&f, img);
            let px = pixel(&f, 20, 20);
            let want = ((n % 251) << 16) | ((n / 251) << 8) | 0xff;
            if px != want {
                stale.push((n, format!("{px:06x}")));
            }
        }
    }
    drop(go);
    gl.join().unwrap();
    unsafe { hg_video_target_destroy(t) };
    assert!(stale.is_empty(), "{} de {FRAMES} quadros errados: {:?}", stale.len(), &stale[..stale.len().min(8)]);
}

/// Desenho da UI ainda na fila da GPU quando o slot fica livre: o GL não pode escrever
/// nele antes de a UI terminar de ler (a tela mostraria um quadro adiantado e depois
/// "voltaria"). `layers` pesa o desenho da UI.
fn ui_le_antes_do_gl_reescrever(layers: usize) {
    let f = Fixture::new();
    let mut t = ptr::null_mut();
    assert_eq!(unsafe { hg_video_target_create(f.ctx, &mut t) }, OK);
    let Some(g) = GlThread::start(t) else { return };
    let (w, h) = (1920, 1080);
    let (red, green, blue) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let clear = hg_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    let mut wrong = Vec::new();
    for round in 0..60 {
        let (mut img, mut fresh, mut px) = (ptr::null_mut(), 0, 0);
        g.ask(Cmd::Paint(w, h, red));
        unsafe {
            assert_eq!(hg_video_target_image(t, &mut img, &mut fresh), OK);
            hg_draw_list_reset(f.dl);
            for _ in 0..layers {
                draw(&f, img);
            }
            assert_eq!(hg_frame_begin(f.win, clear), OK);
            assert_eq!(hg_frame_submit(f.win, f.dl), OK);
            // A UI passa para o verde; o slot do vermelho fica livre e o azul cai nele.
            g.ask(Cmd::Paint(w, h, green));
            assert_eq!(hg_video_target_image(t, &mut img, &mut fresh), OK);
            g.ask(Cmd::Paint(w, h, blue));
            assert_eq!(hg__window_read_pixel(f.win, 20, 20, &mut px), OK);
            assert_eq!(hg_frame_end(f.win, 0), OK);
            assert_eq!(hg_video_target_image(t, &mut img, &mut fresh), OK);
        }
        if px & 0x00ff_ffff != 0x00ff_0000 {
            wrong.push((round, format!("{:06x}", px & 0x00ff_ffff)));
        }
    }
    drop(g);
    unsafe { hg_video_target_destroy(t) };
    assert!(wrong.is_empty(), "{} de 60 quadros reescritos antes de a UI ler: {:?}", wrong.len(), &wrong[..wrong.len().min(6)]);
}

#[test]
fn slot_na_fila_da_ui_nao_e_reescrito() {
    ui_le_antes_do_gl_reescrever(1);
}

#[test]
fn slot_na_fila_pesada_da_ui_nao_e_reescrito() {
    ui_le_antes_do_gl_reescrever(20_000);
}

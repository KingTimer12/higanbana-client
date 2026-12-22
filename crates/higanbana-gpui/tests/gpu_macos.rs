//! macOS: os casos de `gpu.rs` e `dynamic_image.rs` (árvore -> layout -> draw list -> pixels,
//! imagem dinâmica, Waker entre threads) no backend Metal. Sem o harness do libtest
//! (`harness = false`): o AppKit só cria janelas na thread principal.
//! Rodar: `cargo test -p higanbana-gpui --test gpu_macos` (filtro opcional por nome).

#[cfg(target_os = "macos")]
mod cases {
    use higanbana_gpui::app::GpuMeasurer;
    use higanbana_gpui::paint::{GpuCanvas, ImageCache};
    use higanbana_gpui::prelude::*;
    use higanbana_gpui::{size, Context, DrawList, Event, FontSpec, HitRegion, Rect, TextStyle, Tree, Window, NATIVE_BUTTONS_WIDTH};
    use std::time::{Duration, Instant};

    struct V;

    const RED: u32 = 0xff0000;
    const GREEN: u32 = 0x00ff00;
    const BLUE: u32 = 0x0000ff;

    fn setup() -> Context {
        let ctx = Context::new(BackendKind::Metal).expect("contexto");
        assert_eq!(ctx.backend(), BackendKind::Metal);
        ctx
    }

    fn window(ctx: &Context) -> Window<'_> {
        let opts = WindowOptions { title: "teste".into(), size: size(320.0, 240.0), resizable: false, ..Default::default() };
        Window::new(ctx, &opts).expect("janela")
    }

    /// Rebuild + paint + present; devolve os pixels nos pontos LÓGICOS pedidos.
    fn render(ctx: &Context, win: &Window<'_>, root: Element<V>, points: &[(f32, f32)]) -> Vec<u32> {
        let scale = win.scale();
        let mut tree = Tree::new();
        let base = TextStyle { font: FontSpec::default(), size: 14.0, color: Color::WHITE, wrap: true, max_lines: None };
        tree.rebuild(root, &base, win.logical_size(), &mut GpuMeasurer { ctx, scale });
        let mut images = ImageCache::new(ctx);
        images.prepare(&tree);
        let mut list = DrawList::new();
        let mut canvas = GpuCanvas::new(&mut list, ctx, &images, scale);
        tree.paint(&mut canvas);
        assert!(canvas.error.is_none(), "{:?}", canvas.error);
        let phys: Vec<_> = points.iter().map(|&(x, y)| ((x * scale) as u32, (y * scale) as u32)).collect();
        win.present_and_read(Color::BLACK, &list, &phys).expect("present")
    }

    fn boxes() -> Element<V> {
        div()
            .bg(rgb(0x0000ff))
            .p(10.0)
            .gap(10.0)
            .child(div().w(40.0).h(40.0).bg(rgb(0xff0000)))
            .child(div().w(40.0).h(40.0).bg(rgb(0x00ff00)).rounded(4.0))
    }

    pub fn layout_is_drawn_at_logical_positions() {
        let ctx = setup();
        let win = window(&ctx);
        let px = render(&ctx, &win, boxes(), &[(30.0, 30.0), (80.0, 30.0), (5.0, 5.0), (200.0, 200.0)]);
        assert_eq!(px, vec![RED, GREEN, BLUE, BLUE]);
    }

    pub fn image_element_and_overflow_clip() {
        let ctx = setup();
        let win = window(&ctx);
        let green = ImageData::from_rgba8(4, 4, [0u8, 255, 0, 255].repeat(16));
        let root = div()
            .child(img(green).w(40.0).h(40.0))
            .child(div().w(30.0).h(30.0).overflow_hidden().child(div().w(80.0).h(80.0).flex_shrink_0().bg(rgb(0xff0000))));
        let px = render(&ctx, &win, root, &[(20.0, 20.0), (50.0, 10.0), (90.0, 10.0)]);
        assert_eq!(px, vec![GREEN, RED, 0x000000]);
    }

    pub fn quad_covers_parent_text_via_layer() {
        let ctx = setup();
        let win = window(&ctx);
        let root = div()
            .child(text("█").text_size(96.0))
            .child(div().absolute().top(0.0).left(0.0).w(120.0).h(120.0).bg(rgb(0x0000ff)));
        let px = render(&ctx, &win, root, &[(30.0, 60.0)]);
        assert_eq!(px, vec![BLUE]);
    }

    pub fn text_is_drawn() {
        let ctx = setup();
        let win = window(&ctx);
        let root = div().child(text("█").text_size(96.0).text_color(rgb(0xffffff)));
        let px = render(&ctx, &win, root, &[(30.0, 60.0), (300.0, 230.0)]);
        assert_eq!(px, vec![0xffffff, 0x000000], "bloco cheio desenhado pelo atlas de glyphs");
    }

    /// Metal -> WGPU -> Metal: o WGPU só desenha com a janela visível (o wgpu-hal pula quadros de
    /// janela oculta), então o trecho WGPU confere só que a troca e a volta funcionam.
    pub fn switch_backend_at_runtime_keeps_drawing() {
        let ctx = setup();
        let win = window(&ctx);
        assert_eq!(render(&ctx, &win, boxes(), &[(30.0, 30.0), (80.0, 30.0)]), vec![RED, GREEN]);
        if ctx.switch_backend(BackendKind::Wgpu).is_ok() {
            assert_eq!(ctx.backend(), BackendKind::Wgpu);
            if !win.occluded() {
                let _ = render(&ctx, &win, boxes(), &[(30.0, 30.0)]);
            }
            ctx.switch_backend(BackendKind::Metal).expect("volta ao Metal");
        }
        assert_eq!(ctx.backend(), BackendKind::Metal);
        assert_eq!(render(&ctx, &win, boxes(), &[(30.0, 30.0), (80.0, 30.0)]), vec![RED, GREEN], "depois da troca");
    }

    pub fn janela_tem_handle_nativo_e_aceita_minimo() {
        let ctx = Context::new(BackendKind::Auto).expect("contexto");
        assert_eq!(ctx.backend(), BackendKind::Metal, "Auto no macOS começa pelo Metal");
        let opts = WindowOptions { title: "mínimo".into(), size: size(1000.0, 700.0), min_size: Some(size(960.0, 600.0)), ..Default::default() };
        let win = Window::new(&ctx, &opts).expect("janela");
        assert_ne!(win.native_handle(), 0, "NSView no macOS");
    }

    /// Tema/movimento do sistema injetados chegam como `Event::Appearance`.
    pub fn appearance_injetada_vira_evento() {
        let ctx = setup();
        let win = window(&ctx);
        while win.poll_event().is_some() {}
        win.inject_appearance(true, false);
        assert_eq!(win.poll_event(), Some(Event::Appearance { dark: true, reduce_motion: false }));
        win.inject_appearance(false, true);
        assert_eq!(win.poll_event(), Some(Event::Appearance { dark: false, reduce_motion: true }));
        let _ = (higanbana_gpui::system_dark(), higanbana_gpui::system_reduce_motion());
    }

    /// Arquivos arrastados injetados: hover (fundido na fila), saída e soltura com
    /// caminhos não ASCII, lidos de volta da janela.
    pub fn arquivos_soltos_viram_evento() {
        use std::path::PathBuf;
        let ctx = setup();
        let win = window(&ctx);
        while win.poll_event().is_some() {}
        let paths = vec![PathBuf::from("/tmp/relatório ç 日本 😀.txt"), PathBuf::from("/tmp/a,b c.csv")];
        let hover = |x: f32, y: f32| Event::FileHover { paths: paths.clone(), position: higanbana_gpui::point(x, y) };
        win.inject_file_event(&hover(10.0, 20.0)).unwrap();
        win.inject_file_event(&hover(30.0, 40.0)).unwrap();
        assert_eq!(win.poll_event(), Some(hover(30.0, 40.0)), "hovers seguidos viram um");
        win.inject_file_event(&Event::FileLeave).unwrap();
        assert_eq!(win.poll_event(), Some(Event::FileLeave));
        let drop = Event::FileDrop { paths: paths.clone(), position: higanbana_gpui::point(5.0, 6.0) };
        win.inject_file_event(&drop).unwrap();
        assert_eq!(win.poll_event(), Some(drop));
        assert!(win.inject_file_event(&Event::Close).is_err());
    }

    /// Ícone e app id na criação; título trocado depois.
    pub fn icone_app_id_e_titulo() {
        let ctx = setup();
        let icon = higanbana_gpui::WindowIcon::from_rgba(16, 16, (0..16 * 16).flat_map(|_| [200u8, 40, 40, 255]).collect()).unwrap();
        let opts = WindowOptions { title: "ícone".into(), size: size(200.0, 120.0), icon: Some(icon), app_id: Some("Higanbana.Teste".into()), ..Default::default() };
        let win = Window::new(&ctx, &opts).expect("janela");
        win.set_title("título novo 日本").expect("set_title");
        assert!(win.set_title("com\0nul").is_err());
    }

    /// Posição salva aplicada na criação, lida de volta, trocada e com zoom.
    pub fn placement_ida_e_volta() {
        use higanbana_gpui::WindowPlacement;
        let ctx = setup();
        let want = WindowPlacement { x: 60, y: 80, width: 420, height: 300, maximized: false };
        let opts = WindowOptions { title: "posição".into(), placement: Some(want), ..Default::default() };
        let win = Window::new(&ctx, &opts).expect("janela");
        let got = win.placement().expect("placement");
        assert_eq!((got.width, got.height, got.maximized), (420, 300, false), "{got:?}");
        assert!((got.x - 60).abs() <= 1 && (got.y - 80).abs() <= 40, "dentro da tela (barra de menus pode empurrar): {got:?}");
        let moved = WindowPlacement { x: 100, y: 120, width: 500, height: 360, maximized: false };
        win.set_placement(moved).expect("set");
        let got = win.placement().unwrap();
        assert_eq!((got.x, got.width, got.height), (100, 500, 360), "{got:?}");
        win.set_placement(WindowPlacement { maximized: true, ..moved }).expect("zoom");
        let z = win.placement().unwrap();
        assert!(z.maximized, "{z:?}");
        assert_eq!((z.width, z.height), (500, 360), "o tamanho salvo é o normal, não o do zoom");
        assert!(win.set_placement(WindowPlacement { width: 0, ..moved }).is_err());
        // Tela que não existe mais: volta para uma visível.
        win.set_placement(WindowPlacement { x: -90000, y: -90000, width: 400, height: 300, maximized: false }).unwrap();
        let back = win.placement().unwrap();
        assert!(back.x > -10000 && back.y > -10000, "{back:?}");
    }

    /// Texto moldado em cache (2º frame) e deslocado: os mesmos pixels do primeiro frame.
    pub fn cached_text_draws_same_pixels() {
        let ctx = setup();
        let win = window(&ctx);
        let scene = |dx: f32| -> Element<V> {
            div().p(8.0).child(
                div().ml(dx).w(200.0).text_size(18.0).text_color(rgb(0xffffff)).child(text("Ag café 葬送 quebra de linha com várias palavras")),
            )
        };
        let points: Vec<(f32, f32)> = (0..12).flat_map(|y| (0..40).map(move |x| (10.0 + x as f32 * 5.0, 10.0 + y as f32 * 6.0))).collect();
        let shifted: Vec<(f32, f32)> = points.iter().map(|&(x, y)| (x + 40.0, y)).collect();
        let first = render(&ctx, &win, scene(0.0), &points);
        assert!(first.iter().any(|p| p & 0xffffff != 0), "o texto apareceu");
        assert_eq!(render(&ctx, &win, scene(0.0), &points), first, "frame com cache");
        assert_eq!(render(&ctx, &win, scene(40.0), &shifted), first, "deslocado 40 px");
    }

    fn solid(rgba: [u8; 4], w: u32, h: u32) -> Vec<u8> {
        (0..w * h).flat_map(|_| rgba).collect()
    }

    fn frame(ctx: &Context, win: &Window<'_>, cache: &mut ImageCache<'_>, src: &ImageSource) -> u32 {
        let scale = win.scale();
        let mut tree = Tree::<V>::new();
        let base = TextStyle { font: FontSpec::default(), size: 14.0, color: Color::WHITE, wrap: true, max_lines: None };
        tree.rebuild(img(src.clone()).w(40.0).h(40.0), &base, win.logical_size(), &mut GpuMeasurer { ctx, scale });
        cache.prepare(&tree);
        let mut list = DrawList::new();
        let mut canvas = GpuCanvas::new(&mut list, ctx, cache, scale);
        tree.paint(&mut canvas);
        let p = ((20.0 * scale) as u32, (20.0 * scale) as u32);
        win.present_and_read(Color::BLACK, &list, &[p]).expect("present")[0] & 0xffffff
    }

    pub fn dynamic_image_update_in_place() {
        let ctx = setup();
        let win = window(&ctx);
        let mut cache = ImageCache::new(&ctx);
        let src = ImageData::dynamic(4, 4);
        src.set_frame(4, 4, solid([255, 0, 0, 255], 4, 4));
        assert_eq!(frame(&ctx, &win, &mut cache, &src), 0xff0000);
        let before = cache.get(&src).unwrap().raw_ptr();
        src.set_frame(4, 4, solid([0, 0, 255, 255], 4, 4));
        assert_eq!(frame(&ctx, &win, &mut cache, &src), 0x0000ff);
        assert_eq!(cache.get(&src).unwrap().raw_ptr(), before, "mesma imagem do core, atualizada");
    }

    pub fn dynamic_image_resize_recreates() {
        let ctx = setup();
        let win = window(&ctx);
        let mut cache = ImageCache::new(&ctx);
        let src = ImageData::dynamic(4, 4);
        src.set_frame(4, 4, solid([255, 0, 0, 255], 4, 4));
        frame(&ctx, &win, &mut cache, &src);
        src.set_frame(8, 2, solid([0, 255, 0, 255], 8, 2));
        assert_eq!(frame(&ctx, &win, &mut cache, &src), 0x00ff00);
        assert_eq!(cache.get(&src).unwrap().size(), (8, 2));
    }

    pub fn waker_wakes_window_from_thread() {
        let ctx = setup();
        let win = window(&ctx);
        while win.poll_event().is_some() {}
        let w = win.waker();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            w.wake();
        });
        let end = Instant::now() + Duration::from_secs(3);
        let mut got = false;
        while Instant::now() < end && !got {
            got = matches!(win.wait_event_timeout(Duration::from_millis(200)).unwrap(), Some(Event::Wake));
        }
        assert!(got);
    }

    pub fn waker_noop_after_window_drop() {
        let ctx = setup();
        let w = {
            let win = window(&ctx);
            win.waker()
        };
        w.wake();
        std::thread::spawn(move || w.wake()).join().unwrap();
    }

    pub fn wait_timeout_returns_none_when_idle() {
        let ctx = setup();
        let win = window(&ctx);
        while win.poll_event().is_some() {}
        let t = Instant::now();
        let ev = win.wait_event_timeout(Duration::from_millis(100)).unwrap();
        assert!(ev.is_none() || t.elapsed() < Duration::from_millis(100), "{ev:?}");
        assert!(t.elapsed() < Duration::from_secs(1), "prazo respeitado: {:?}", t.elapsed());
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
        fn sel_registerName(name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
        fn objc_msgSend();
    }

    type Id = *mut std::ffi::c_void;

    /// `[obj sel]` sem argumentos, devolvendo um ponteiro.
    fn send(obj: Id, sel: &std::ffi::CStr) -> Id {
        // SAFETY: só seletores sem argumento que devolvem objeto, na thread principal; `nil`
        // como receptor é válido e devolve `nil`.
        unsafe {
            let f: extern "C" fn(Id, Id) -> Id = std::mem::transmute(objc_msgSend as *const ());
            f(obj, sel_registerName(sel.as_ptr()))
        }
    }

    /// `[obj sel:arg]` sem retorno.
    fn send1(obj: Id, sel: &std::ffi::CStr, arg: Id) {
        // SAFETY: como em `send`, com um argumento de objeto.
        unsafe {
            let f: extern "C" fn(Id, Id, Id) = std::mem::transmute(objc_msgSend as *const ());
            f(obj, sel_registerName(sel.as_ptr()), arg)
        }
    }

    /// O seletor assíncrono do `rfd` abre como folha da janela, com o laço livre; antes ele via
    /// `NSApp.isRunning` falso e bloqueava dentro do handler.
    pub fn seletor_assincrono_nao_trava_o_laco() {
        let ctx = setup();
        let win = window(&ctx);
        while win.poll_event().is_some() {}
        // Se cair no modo que bloqueia, `pick_file` não volta: melhor falhar que ficar preso.
        let opened = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = opened.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(20));
            if !seen.load(std::sync::atomic::Ordering::SeqCst) {
                eprintln!("o seletor travou o laço");
                std::process::exit(1);
            }
        });
        let picked = rfd::AsyncFileDialog::new().pick_file();
        opened.store(true, std::sync::atomic::Ordering::SeqCst);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(pollster::block_on(picked).map(|f| f.path().to_owned())));
        // SAFETY: a classe existe, o AppKit está carregado.
        let app = send(unsafe { objc_getClass(c"NSApplication".as_ptr()) }, c"sharedApplication");
        let sheet = || {
            let windows = send(app, c"windows");
            // Só a janela do teste tem folha.
            let e = send(windows, c"objectEnumerator");
            std::iter::from_fn(|| Some(send(e, c"nextObject")).filter(|w| !w.is_null())).map(|w| send(w, c"attachedSheet")).find(|s| !s.is_null())
        };
        let end = Instant::now() + Duration::from_secs(15);
        let (mut turns, mut answer) = (0, None);
        while answer.is_none() && Instant::now() < end {
            let _ = win.wait_event_timeout(Duration::from_millis(20)).unwrap();
            turns += 1;
            if turns >= 10
                && let Some(s) = sheet()
            {
                send1(s, c"cancel:", std::ptr::null_mut());
            }
            answer = rx.try_recv().ok();
        }
        assert_eq!(answer, Some(None), "cancelar responde `None`");
        assert!(turns >= 10, "o laço andou com o seletor aberto");
    }

    /// `Decorations::Overlay`: botões nativos à mostra, centrados na área de arrastar do topo e
    /// ali depois de um resize; `Custom` continua sem eles.
    pub fn overlay_mostra_e_centra_os_botoes_nativos() {
        #[repr(C)]
        #[derive(Clone, Copy, Debug)]
        struct R(f64, f64, f64, f64);
        let ctx = setup();
        let open = |decorations| Window::new(&ctx, &WindowOptions { size: size(600.0, 300.0), decorations, ..Default::default() }).expect("janela");
        let button = |win: &Window<'_>, i: usize| -> Id {
            let w = send(win.native_handle() as Id, c"window");
            // SAFETY: `NSWindowButton` é um NSUInteger; a janela está viva.
            unsafe {
                let f: extern "C" fn(Id, Id, usize) -> Id = std::mem::transmute(objc_msgSend as *const ());
                f(w, sel_registerName(c"standardWindowButton:".as_ptr()), i)
            }
        };
        let hidden = |b: Id| send(b, c"isHidden") as usize & 0xff != 0;
        let win = open(Decorations::Custom);
        assert!((0..3).all(|i| hidden(button(&win, i))) && !win.state().native_buttons);
        drop(win);

        let win = open(Decorations::Overlay);
        assert!((0..3).all(|i| !hidden(button(&win, i))) && win.state().native_buttons);
        let bar = 48.0;
        win.set_hit_regions(&[HitRegion { rect: Rect::new(0.0, 0.0, 600.0, bar), kind: HitKind::Caption }]);
        // `frame` devolve quatro doubles em registradores só no arm64.
        #[cfg(target_arch = "aarch64")]
        {
            let check = |when: &str| {
                for i in 0..3 {
                    // SAFETY: NSRect é um agregado de quatro doubles (HFA) no arm64.
                    let r = unsafe {
                        let f: extern "C" fn(Id, Id) -> R = std::mem::transmute(objc_msgSend as *const ());
                        f(button(&win, i), sel_registerName(c"frame".as_ptr()))
                    };
                    assert!((r.1 + r.3 / 2.0 - bar as f64 / 2.0).abs() < 0.51, "{when}: {r:?}");
                    assert!(r.0 + r.2 <= NATIVE_BUTTONS_WIDTH as f64, "{when}: {r:?}");
                }
            };
            let drain = || while win.wait_event_timeout(Duration::from_millis(50)).unwrap().is_some() {};
            check("ao publicar a barra");
            // O AppKit refaz a barra dele no próximo ciclo e quando o título muda.
            drain();
            check("depois do layout do sistema");
            win.set_title("outro título").unwrap();
            drain();
            check("depois do título");
            let mut p = win.placement().unwrap();
            p.width += 120;
            win.set_placement(p).unwrap();
            drain();
            check("depois do resize");
        }
    }

    pub const ALL: &[(&str, fn())] = &[
        ("overlay_mostra_e_centra_os_botoes_nativos", overlay_mostra_e_centra_os_botoes_nativos),
        ("seletor_assincrono_nao_trava_o_laco", seletor_assincrono_nao_trava_o_laco),
        ("layout_is_drawn_at_logical_positions", layout_is_drawn_at_logical_positions),
        ("image_element_and_overflow_clip", image_element_and_overflow_clip),
        ("quad_covers_parent_text_via_layer", quad_covers_parent_text_via_layer),
        ("text_is_drawn", text_is_drawn),
        ("cached_text_draws_same_pixels", cached_text_draws_same_pixels),
        ("switch_backend_at_runtime_keeps_drawing", switch_backend_at_runtime_keeps_drawing),
        ("janela_tem_handle_nativo_e_aceita_minimo", janela_tem_handle_nativo_e_aceita_minimo),
        ("appearance_injetada_vira_evento", appearance_injetada_vira_evento),
        ("arquivos_soltos_viram_evento", arquivos_soltos_viram_evento),
        ("icone_app_id_e_titulo", icone_app_id_e_titulo),
        ("placement_ida_e_volta", placement_ida_e_volta),
        ("dynamic_image_update_in_place", dynamic_image_update_in_place),
        ("dynamic_image_resize_recreates", dynamic_image_resize_recreates),
        ("waker_wakes_window_from_thread", waker_wakes_window_from_thread),
        ("waker_noop_after_window_drop", waker_noop_after_window_drop),
        ("wait_timeout_returns_none_when_idle", wait_timeout_returns_none_when_idle),
    ];
}

#[cfg(target_os = "macos")]
fn main() {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    let filter: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let (mut passed, mut failed) = (0, Vec::new());
    for &(name, run) in cases::ALL.iter().filter(|(n, _)| filter.is_empty() || filter.iter().any(|f| n.contains(f.as_str()))) {
        match catch_unwind(AssertUnwindSafe(run)) {
            Ok(()) => { passed += 1; println!("test {name} ... ok") }
            Err(_) => { failed.push(name); println!("test {name} ... FALHOU") }
        }
    }
    println!("\n{passed} ok; {} falharam", failed.len());
    if !failed.is_empty() {
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}

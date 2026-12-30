//! Janela nativa presa ao tempo de vida do `Context`.
use super::context::Context;
use super::draw::DrawList;
use super::decor::{Decorations, HitKind, HitRegion, WindowCommand, WindowState};
use super::event::Event;
use crate::color::Color;
use crate::error::{check, Error, Result};
use crate::geometry::{size, Size};
use higanbana_gpui_sys as sys;
use std::ffi::CString;
use std::ptr::NonNull;

/// Opções de criação da janela.
#[derive(Debug, Clone)]
pub struct WindowOptions {
    pub title: String,
    /// Tamanho inicial em pixels lógicos.
    pub size: Size,
    pub resizable: bool,
    /// Barra nativa ou desenhada pelo app.
    pub decorations: Decorations,
    /// Tamanho mínimo da área cliente em pixels lógicos.
    pub min_size: Option<Size>,
    /// Ícone da janela (Win32: barra de título e de tarefas; macOS: ícone do app no Dock).
    pub icon: Option<WindowIcon>,
    /// Win32: AppUserModelID do processo (agrupa as janelas na barra de tarefas, ex.:
    /// `"Empresa.App"`). macOS: ignorado (o bundle id vem do Info.plist).
    pub app_id: Option<String>,
    /// Posição salva de uma sessão anterior (`cx.window_placement()`), aplicada antes de
    /// mostrar a janela. `None` = posição padrão do sistema.
    pub placement: Option<WindowPlacement>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: "higanbana".into(),
            size: size(960.0, 640.0),
            resizable: true,
            decorations: Decorations::Native,
            min_size: None,
            icon: None,
            app_id: None,
            placement: None,
        }
    }
}

/// Posição e tamanho da janela para salvar e restaurar entre sessões. As coordenadas são
/// as nativas da tela (Win32: pixels físicos da área de trabalho; macOS: pontos a partir do
/// canto superior esquerdo da tela principal): servem para devolver ao mesmo sistema, não
/// para cálculo de layout. `x/y/width/height` são sempre os da janela restaurada, mesmo
/// maximizada ou em tela cheia. Se a tela salva sumiu, o SO puxa a janela para uma visível.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowPlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Maximizada (Win32) ou com zoom (macOS).
    pub maximized: bool,
}

impl WindowPlacement {
    /// Texto curto para gravar em arquivo/configuração: `"x,y,largura,altura,0|1"`.
    pub fn encode(&self) -> String {
        format!("{},{},{},{},{}", self.x, self.y, self.width, self.height, self.maximized as u8)
    }

    /// Lê o texto de `encode`; `None` se malformado ou com tamanho zero.
    pub fn decode(s: &str) -> Option<Self> {
        let mut it = s.trim().split(',');
        let mut next = || it.next().map(str::trim);
        let p = WindowPlacement {
            x: next()?.parse().ok()?,
            y: next()?.parse().ok()?,
            width: next()?.parse().ok()?,
            height: next()?.parse().ok()?,
            maximized: match next()? {
                "0" => false,
                "1" => true,
                _ => return None,
            },
        };
        (next().is_none() && p.width > 0 && p.height > 0).then_some(p)
    }

    fn to_raw(self) -> sys::hg_window_placement {
        sys::hg_window_placement { x: self.x, y: self.y, width: self.width, height: self.height, maximized: self.maximized as i32 }
    }

    fn from_raw(p: &sys::hg_window_placement) -> Self {
        Self { x: p.x, y: p.y, width: p.width, height: p.height, maximized: p.maximized != 0 }
    }
}

/// Lê a posição de uma janela crua (para `cx.window_placement()` via serviços).
///
/// # Safety
/// `raw` tem de ser uma janela viva do core.
pub(crate) unsafe fn placement_of(raw: *mut sys::hg_window) -> Option<WindowPlacement> {
    let mut p: sys::hg_window_placement = unsafe { std::mem::zeroed() };
    (unsafe { sys::hg_window_get_placement(raw, &mut p) } == sys::HG_OK as i32).then(|| WindowPlacement::from_raw(&p))
}

/// Ícone RGBA8 sem alfa pré-multiplicado, linhas contíguas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowIcon {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl WindowIcon {
    /// `rgba` tem de ter `width * height * 4` bytes e o tamanho não pode ser zero.
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self> {
        if width == 0 || height == 0 || rgba.len() as u64 != u64::from(width) * u64::from(height) * 4 {
            return Err(Error::invalid("ícone: tamanho não bate com os pixels RGBA"));
        }
        Ok(Self { width, height, rgba })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

/// Janela que empresta o contexto: não pode sobreviver a ele.
pub struct Window<'c> {
    raw: NonNull<sys::hg_window>,
    ctx: &'c Context,
    waker: super::waker::Waker,
    wake_target: std::sync::Arc<super::waker::WakeTarget>,
}

impl<'c> Window<'c> {
    pub fn new(ctx: &'c Context, options: &WindowOptions) -> Result<Self> {
        let title = CString::new(options.title.as_str()).map_err(|_| Error::invalid("título com NUL"))?;
        let app_id = options.app_id.as_deref().map(CString::new).transpose().map_err(|_| Error::invalid("app_id com NUL"))?;
        let icon = options.icon.as_ref();
        let placement = options.placement.filter(|p| p.width > 0 && p.height > 0).map(WindowPlacement::to_raw);
        let desc = sys::hg_window_desc {
            title_utf8: title.as_ptr(),
            width: options.size.width.max(1.0) as u32,
            height: options.size.height.max(1.0) as u32,
            resizable: options.resizable as i32,
            icon_rgba: icon.map_or(std::ptr::null(), |i| i.rgba.as_ptr()),
            icon_width: icon.map_or(0, |i| i.width),
            icon_height: icon.map_or(0, |i| i.height),
            app_id: app_id.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            placement: placement.as_ref().map_or(std::ptr::null(), |p| p as *const _),
        };
        let mut raw = std::ptr::null_mut();
        check(unsafe { sys::hg_window_create(ctx.raw(), &desc, &mut raw) })?;
        let raw = NonNull::new(raw).ok_or_else(|| Error::invalid("hg_window_create devolveu nulo"))?;
        let (waker, wake_target) = super::waker::Waker::new(raw.as_ptr());
        let win = Self { raw, ctx, waker, wake_target };
        if options.decorations != Decorations::Native {
            check(unsafe { sys::hg_window_set_decorations(win.raw.as_ptr(), options.decorations.raw()) })?;
        }
        if let Some(m) = options.min_size {
            check(unsafe { sys::hg_window_set_min_size(win.raw.as_ptr(), m.width, m.height) })?;
        }
        Ok(win)
    }

    /// Handle nativo (HWND no Windows) para integrações do app: teclas de mídia,
    /// atributos do DWM. Pode mudar se o backend trocar para OpenGL.
    pub fn native_handle(&self) -> usize {
        unsafe { sys::hg__window_hwnd(self.raw.as_ptr()) as usize }
    }

    /// Posição atual para salvar (ver `WindowPlacement`).
    pub fn placement(&self) -> Option<WindowPlacement> {
        unsafe { placement_of(self.raw.as_ptr()) }
    }

    /// Restaura uma posição salva (em tela cheia, vale ao sair dela).
    pub fn set_placement(&self, placement: WindowPlacement) -> Result<()> {
        check(unsafe { sys::hg_window_set_placement(self.raw.as_ptr(), &placement.to_raw()) })
    }

    /// Ponteiro cru do core (serviços do app).
    pub(crate) fn raw(&self) -> *mut sys::hg_window {
        self.raw.as_ptr()
    }

    /// Troca o título da janela (barra nativa, barra de tarefas, Exposé).
    pub fn set_title(&self, title: &str) -> Result<()> {
        let t = CString::new(title).map_err(|_| Error::invalid("título com NUL"))?;
        check(unsafe { sys::hg_window_set_title(self.raw.as_ptr(), t.as_ptr()) })
    }

    /// Publica as regiões de hit test (arrastar, maximizar, cliente).
    pub fn set_hit_regions(&self, regions: &[HitRegion]) {
        let raw: Vec<sys::hg_hit_region> = regions
            .iter()
            .map(|r| sys::hg_hit_region {
                x: r.rect.origin.x,
                y: r.rect.origin.y,
                w: r.rect.size.width,
                h: r.rect.size.height,
                kind: match r.kind {
                    HitKind::Client => sys::hg_hit_HG_HIT_CLIENT,
                    HitKind::Caption => sys::hg_hit_HG_HIT_CAPTION,
                    HitKind::Maximize => sys::hg_hit_HG_HIT_MAXIMIZE,
                },
            })
            .collect();
        unsafe { sys::hg_window_set_hit_regions(self.raw.as_ptr(), raw.as_ptr(), raw.len() as u32) };
    }

    /// Minimizar, maximizar, fechar, fullscreen...
    pub fn command(&self, cmd: WindowCommand) {
        use WindowCommand::*;
        let c = match cmd {
            Minimize => sys::hg_window_cmd_HG_WINDOW_MINIMIZE,
            Maximize => sys::hg_window_cmd_HG_WINDOW_MAXIMIZE,
            Restore => sys::hg_window_cmd_HG_WINDOW_RESTORE,
            ToggleMaximize => sys::hg_window_cmd_HG_WINDOW_TOGGLE_MAXIMIZE,
            Close => sys::hg_window_cmd_HG_WINDOW_CLOSE,
            EnterFullscreen => sys::hg_window_cmd_HG_WINDOW_ENTER_FULLSCREEN,
            ExitFullscreen => sys::hg_window_cmd_HG_WINDOW_EXIT_FULLSCREEN,
            ToggleFullscreen if self.state().fullscreen => sys::hg_window_cmd_HG_WINDOW_EXIT_FULLSCREEN,
            ToggleFullscreen => sys::hg_window_cmd_HG_WINDOW_ENTER_FULLSCREEN,
        };
        unsafe { sys::hg_window_command(self.raw.as_ptr(), c) };
    }

    /// O último `present` não chegou à tela (tela bloqueada, monitor desligado; só D3D11/D3D12/
    /// WGPU informam). Aí o present volta na hora mesmo com vsync e não freia o laço.
    pub fn occluded(&self) -> bool {
        unsafe { sys::hg_window_occluded(self.raw.as_ptr()) != 0 }
    }

    pub fn state(&self) -> WindowState {
        WindowState::from_flags(unsafe { sys::hg_window_state(self.raw.as_ptr()) })
    }

    /// Acorda o laço desta janela de qualquer thread (vira no-op depois do drop).
    pub fn waker(&self) -> super::waker::Waker {
        self.waker.clone()
    }

    pub fn context(&self) -> &'c Context {
        self.ctx
    }

    /// Escala de DPI (físico = lógico * escala).
    pub fn scale(&self) -> f32 {
        let s = unsafe { sys::hg_window_dpi_scale(self.raw.as_ptr()) };
        if s > 0.0 { s } else { 1.0 }
    }

    /// Tamanho da área cliente em pixels físicos.
    pub fn physical_size(&self) -> (u32, u32) {
        let (mut w, mut h) = (0, 0);
        unsafe { sys::hg__window_size(self.raw.as_ptr(), &mut w, &mut h) };
        (w, h)
    }

    /// Tamanho da área cliente em pixels lógicos.
    pub fn logical_size(&self) -> Size {
        let (w, h) = self.physical_size();
        let s = self.scale();
        size(w as f32 / s, h as f32 / s)
    }

    /// Próximo evento sem bloquear.
    pub fn poll_event(&self) -> Option<Event> {
        let mut ev: sys::hg_event = unsafe { std::mem::zeroed() };
        while unsafe { sys::hg_window_poll_event(self.raw.as_ptr(), &mut ev) } != 0 {
            if let Some(e) = Event::from_raw_in(&ev, self.raw.as_ptr()) {
                return Some(e);
            }
        }
        None
    }

    /// Bloqueia até chegar um evento (ocioso não gasta CPU).
    pub fn wait_event(&self) -> Result<Event> {
        loop {
            let mut ev: sys::hg_event = unsafe { std::mem::zeroed() };
            check(unsafe { sys::hg_window_wait_event(self.raw.as_ptr(), &mut ev) })?;
            if let Some(e) = Event::from_raw_in(&ev, self.raw.as_ptr()) {
                return Ok(e);
            }
        }
    }

    /// Espera um evento por até `timeout`. `Ok(None)` = prazo esgotado.
    pub fn wait_event_timeout(&self, timeout: std::time::Duration) -> Result<Option<Event>> {
        let ms = timeout.as_millis().min(u32::MAX as u128) as u32;
        let mut ev: sys::hg_event = unsafe { std::mem::zeroed() };
        check(unsafe { sys::hg_window_wait_event_timeout(self.raw.as_ptr(), ms, &mut ev) })?;
        Ok(Event::from_raw_in(&ev, self.raw.as_ptr()).or_else(|| self.poll_event()))
    }

    /// Modo secreto de entrada de texto (campo de senha focado): sem IME no Win32,
    /// `EnableSecureEventInput` no macOS. Destruir a janela sempre volta ao normal.
    pub fn set_text_input_secret(&self, secret: bool) {
        let mode = if secret { sys::hg_text_input_HG_TEXT_INPUT_SECRET } else { sys::hg_text_input_HG_TEXT_INPUT_NORMAL };
        unsafe { sys::hg_window_set_text_input(self.raw.as_ptr(), mode) };
    }

    /// O modo secreto está ligado?
    pub fn text_input_secret(&self) -> bool {
        unsafe { sys::hg_window_text_input(self.raw.as_ptr()) == sys::hg_text_input_HG_TEXT_INPUT_SECRET }
    }

    /// Cursor do mouse sobre a área cliente.
    pub fn set_cursor(&self, cursor: super::cursor::CursorStyle) {
        unsafe { sys::hg_window_set_cursor(self.raw.as_ptr(), cursor.raw()) };
    }

    /// Desenha `list` sobre `clear` comparando com o quadro que está na tela. Igual: não desenha
    /// nem apresenta (devolve 0, e o vsync não segura o laço). No D3D11, pouca mudança redesenha
    /// só os retângulos que mudaram. Devolve a fração da janela redesenhada.
    pub fn draw(&self, clear: Color, list: &DrawList<'_>, vsync: bool) -> Result<f32> {
        let mut drawn = 0.0;
        check(unsafe { sys::hg_frame_draw(self.raw.as_ptr(), clear.to_hg(), list.raw(), vsync as i32, &mut drawn) })?;
        Ok(drawn)
    }

    /// O próximo `draw` desenha e apresenta tudo (a janela pode ter perdido o quadro mostrado).
    pub fn invalidate(&self) {
        unsafe { sys::hg__window_invalidate(self.raw.as_ptr()) };
    }

    /// Alguém chamou `Waker::wake` desde a última consulta (e não só uma fila com mensagens)?
    pub(crate) fn take_wake(&self) -> bool {
        self.wake_target.take()
    }

    /// Como `present`, devolvendo os pixels do quadro.
    pub fn present_and_capture(&self, clear: Color, list: &DrawList<'_>, vsync: bool) -> Result<super::FrameImage> {
        let (w, h) = self.physical_size();
        let mut px = vec![0u32; w as usize * h as usize];
        self.present_with(clear, list, vsync, |win| check(unsafe { sys::hg__window_read_all(win, px.as_mut_ptr(), px.len()) }))?;
        Ok(super::FrameImage::from_bgra(w, h, &px))
    }

    /// Desenha um frame inteiro: limpa com `clear`, envia `list` e apresenta.
    pub fn present(&self, clear: Color, list: &DrawList<'_>, vsync: bool) -> Result<()> {
        self.present_with(clear, list, vsync, |_| Ok(()))
    }

    /// Gancho de teste: aplica um novo tamanho físico como se o sistema tivesse redimensionado.
    #[doc(hidden)]
    pub fn inject_resize(&self, width: u32, height: u32) {
        unsafe { sys::hg__window_inject_resize(self.raw.as_ptr(), width, height) };
    }

    /// Gancho de teste: enfileira `Event::FileHover`/`FileDrop`/`FileLeave` (pelo tipo de
    /// `event`; os campos vêm dele) como se o SO tivesse arrastado arquivos.
    #[doc(hidden)]
    pub fn inject_file_event(&self, event: &Event) -> Result<()> {
        let (kind, paths, p) = match event {
            Event::FileHover { paths, position } => (sys::hg_event_kind_HG_EVENT_FILE_HOVER, paths.as_slice(), *position),
            Event::FileDrop { paths, position } => (sys::hg_event_kind_HG_EVENT_FILE_DROP, paths.as_slice(), *position),
            Event::FileLeave => (sys::hg_event_kind_HG_EVENT_FILE_LEAVE, &[][..], crate::geometry::Point::default()),
            _ => return Err(crate::error::Error::invalid("inject_file_event: não é evento de arquivo")),
        };
        let owned: Vec<std::ffi::CString> = paths
            .iter()
            .map(|p| std::ffi::CString::new(p.to_string_lossy().into_owned()))
            .collect::<std::result::Result<_, _>>()
            .map_err(|_| crate::error::Error::invalid("inject_file_event: caminho com \\0"))?;
        let ptrs: Vec<*const std::os::raw::c_char> = owned.iter().map(|c| c.as_ptr()).collect();
        check(unsafe { sys::hg__window_inject_file(self.raw.as_ptr(), kind, p.x, p.y, ptrs.as_ptr(), ptrs.len() as u32) })
    }

    /// Gancho de teste: enfileira `Event::Appearance` como se o sistema tivesse mudado.
    #[doc(hidden)]
    pub fn inject_appearance(&self, dark: bool, reduce_motion: bool) {
        unsafe { sys::hg__window_inject_appearance(self.raw.as_ptr(), dark as i32, reduce_motion as i32) };
    }

    /// Gancho de teste: desenha e lê pixels físicos (0x00RRGGBB) antes de apresentar.
    #[doc(hidden)]
    pub fn present_and_read(&self, clear: Color, list: &DrawList<'_>, points: &[(u32, u32)]) -> Result<Vec<u32>> {
        let mut out = Vec::with_capacity(points.len());
        self.present_with(clear, list, false, |win| {
            for &(x, y) in points {
                let mut px = 0u32;
                check(unsafe { sys::hg__window_read_pixel(win, x, y, &mut px) })?;
                out.push(px & 0x00ff_ffff);
            }
            Ok(())
        })?;
        Ok(out)
    }

    fn present_with(
        &self,
        clear: Color,
        list: &DrawList<'_>,
        vsync: bool,
        between: impl FnOnce(*mut sys::hg_window) -> Result<()>,
    ) -> Result<()> {
        let win = self.raw.as_ptr();
        check(unsafe { sys::hg_frame_begin(win, clear.to_hg()) })?;
        let submitted = check(unsafe { sys::hg_frame_submit(win, list.raw()) }).and_then(|_| between(win));
        let ended = check(unsafe { sys::hg_frame_end(win, vsync as i32) });
        submitted.and(ended)
    }
}

impl Drop for Window<'_> {
    fn drop(&mut self) {
        self.wake_target.clear();
        // O destroy já desliga; explícito aqui para não depender só do core.
        self.set_text_input_secret(false);
        unsafe { sys::hg_window_destroy(self.raw.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_encode_decode() {
        let p = WindowPlacement { x: -1200, y: 40, width: 1280, height: 800, maximized: true };
        assert_eq!(p.encode(), "-1200,40,1280,800,1");
        assert_eq!(WindowPlacement::decode(&p.encode()), Some(p));
        assert_eq!(WindowPlacement::decode(" 1, 2, 3, 4, 0\n"), Some(WindowPlacement { x: 1, y: 2, width: 3, height: 4, maximized: false }));
        for bad in ["", "1,2,3,4", "1,2,3,4,2", "1,2,0,4,0", "1,2,3,4,0,9", "a,2,3,4,0", "1,2,-3,4,0"] {
            assert_eq!(WindowPlacement::decode(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn icone_valida_tamanho() {
        let ok = WindowIcon::from_rgba(2, 3, vec![0; 24]).unwrap();
        assert_eq!((ok.width(), ok.height(), ok.rgba().len()), (2, 3, 24));
        assert!(WindowIcon::from_rgba(2, 3, vec![0; 23]).is_err());
        assert!(WindowIcon::from_rgba(0, 0, Vec::new()).is_err());
    }
}

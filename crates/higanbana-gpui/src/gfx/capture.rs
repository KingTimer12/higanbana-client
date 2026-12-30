//! Pixels de um quadro da janela (`cx.capture_frame`) e a gravação em PNG.
use crate::error::{Error, Result};
use std::path::Path;

/// Um quadro da janela em pixels físicos: RGBA8 opaco, linhas contíguas de cima para baixo.
/// Pode ir para outra thread (`cx.spawn(move || img.save_png(..), ..)`): codificar um quadro
/// grande leva dezenas de ms.
#[derive(Clone, PartialEq, Eq)]
pub struct FrameImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl std::fmt::Debug for FrameImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FrameImage({}x{})", self.width, self.height)
    }
}

impl FrameImage {
    /// `px` como o core devolve: BGRA8 com B no byte baixo. O alfa do backbuffer não vale nada.
    pub(crate) fn from_bgra(width: u32, height: u32, px: &[u32]) -> Self {
        let rgba = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
        Self { width, height, rgba }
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

    /// Cor do pixel `(x, y)`, `None` fora do quadro.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        let i = (x < self.width && y < self.height).then(|| (y as usize * self.width as usize + x as usize) * 4)?;
        self.rgba[i..i + 4].try_into().ok()
    }

    pub fn encode_png(&self) -> Result<Vec<u8>> {
        use resvg::tiny_skia::{IntSize, Pixmap};
        IntSize::from_wh(self.width, self.height)
            .and_then(|s| Pixmap::from_vec(self.rgba.clone(), s))
            .and_then(|p| p.encode_png().ok())
            .ok_or_else(|| Error::invalid("PNG do quadro: codificação falhou"))
    }

    /// Grava em `path` (a pasta precisa existir; um arquivo que já esteja lá é substituído).
    pub fn save_png(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        std::fs::write(path, self.encode_png()?).map_err(|e| Error::invalid(format!("gravar {}: {e}", path.display())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn troca_os_canais_ignora_o_alfa_e_vira_png() {
        let img = FrameImage::from_bgra(2, 1, &[0x00112233, 0x80ff0000]);
        assert_eq!((img.pixel(0, 0), img.pixel(1, 0), img.pixel(2, 0)), (Some([0x11, 0x22, 0x33, 255]), Some([255, 0, 0, 255]), None));
        let png = img.encode_png().unwrap();
        let back = resvg::tiny_skia::Pixmap::decode_png(&png).unwrap();
        assert_eq!((back.width(), back.height(), back.data()), (2, 1, img.rgba()));
        assert!(img.save_png("pasta/que/nao/existe/q.png").is_err());
    }
}

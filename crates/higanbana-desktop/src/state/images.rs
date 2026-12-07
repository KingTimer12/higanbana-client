//! Imagens da interface (capas, avatares): baixadas e decodificadas no núcleo,
//! guardadas num LRU com teto de memória. Soltar o `ImageSource` libera a textura.

use higanbana_gpui::{ImageData, ImageSource};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::AppState;
use crate::image_cache::{decode, Decoded, ImageCache, IMAGE_BUDGET, LANDSCAPE_MAX, PORTRAIT_MAX};

#[derive(Clone)]
pub enum Img {
    Loading,
    Ready(ImageSource),
    Failed,
}

pub(super) struct Images {
    cache: ImageCache<Img>,
    /// Quando cada imagem ficou pronta, só enquanto o fade de chegada pode estar rodando.
    /// Sem isso, uma capa que sai da faixa de uma `VirtualList` e volta repetia o fade.
    arrived: HashMap<String, Instant>,
}

/// Quanto tempo uma chegada fica registrada (mais que qualquer fade de entrada).
const ARRIVAL_WINDOW: Duration = Duration::from_secs(1);

impl Default for Images {
    fn default() -> Self {
        Images { cache: ImageCache::new(IMAGE_BUDGET), arrived: HashMap::new() }
    }
}

/// Chave de imagem de um arquivo local.
pub(crate) fn file_key(path: &std::path::Path) -> String {
    format!("file:{}", path.display())
}

/// Caminho de uma chave `file:`; `None` para URLs.
pub(crate) fn file_key_path(key: &str) -> Option<std::path::PathBuf> {
    key.strip_prefix("file:").map(std::path::PathBuf::from)
}

fn to_source(d: Decoded) -> ImageSource {
    ImageData::from_rgba8(d.width, d.height, d.rgba)
}

impl AppState {
    /// Imagem de uma URL pública ou de um arquivo local (`file:<caminho>`);
    /// começa a carregar na primeira vez (pode ser chamada no render).
    pub fn image(&mut self, url: &str) -> Img {
        let core = self.core.clone();
        let (owned, local) = (url.to_owned(), file_key_path(url));
        self.image_from(url, async move {
            match local {
                Some(path) => tokio::fs::read(path).await.ok(),
                None => core.fetch_public(&owned).await.ok(),
            }
        })
    }

    /// Imagem guardada sob `key`, com os bytes vindos de `fetch` (capa de álbum, etc.);
    /// começa a carregar na primeira vez.
    pub fn image_from(&mut self, key: &str, fetch: impl std::future::Future<Output = Option<Vec<u8>>> + Send + 'static) -> Img {
        if let Some(i) = self.images.cache.get(key) {
            return i;
        }
        self.images.cache.insert(key.to_owned(), Img::Loading, 0);
        let fut = async move {
            let bytes = fetch.await?;
            tokio::task::spawn_blocking(move || decode(&bytes, PORTRAIT_MAX, LANDSCAPE_MAX)).await.ok().flatten()
        };
        let key = key.to_owned();
        self.run(fut, move |s, result, _| {
            let (img, weight) = match result {
                Some((d, weight)) => (Img::Ready(to_source(d)), weight),
                None => (Img::Failed, 0),
            };
            let now = Instant::now();
            s.images.arrived.retain(|_, t| now.duration_since(*t) < ARRIVAL_WINDOW);
            s.images.arrived.insert(key.clone(), now);
            s.images.cache.insert(key, img, weight);
            tracing::trace!(total_mb = s.images.cache.total_mb(), n = s.images.cache.len(), "cache de imagens");
        });
        Img::Loading
    }

    pub fn cached_image(&self, key: &str) -> Option<Img> {
        self.images.cache.get(key)
    }

    /// Quando a imagem `key` ficou pronta, se foi há menos de um segundo (fade de chegada).
    pub fn image_arrived(&self, key: &str) -> Option<Instant> {
        self.images.arrived.get(key).copied().filter(|t| t.elapsed() < ARRIVAL_WINDOW)
    }

    /// Solta as imagens da interface (ao abrir o player, por exemplo).
    pub fn release_all_images(&mut self) {
        let n = self.images.cache.drain_weighted().len();
        tracing::debug!(n, "imagens soltas");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_keys_roundtrip() {
        let p = std::path::PathBuf::from("covers").join("a b.jpg");
        let key = file_key(&p);
        assert!(key.starts_with("file:"));
        assert_eq!(file_key_path(&key), Some(p));
        assert_eq!(file_key_path("https://x/y.jpg"), None);
    }
}

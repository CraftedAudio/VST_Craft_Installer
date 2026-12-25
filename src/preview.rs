//! Decodes WebP plug-in previews on worker threads and caches a small number of textures.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui::{self, ColorImage};

use crate::plugin_previews;

/// Maximum number of decoded preview textures kept alive. Each 1200×900 image costs about
/// 4.3 MB in GPU memory, so caching all 57 would be needlessly expensive.
const CACHE_LIMIT: usize = 6;
/// Do not spin up an unbounded number of decoders when the user arrows through the list.
const MAX_PENDING: usize = 2;

/// A bounded, asynchronous cache of plug-in preview textures.
///
/// Decoding and resizing happen off the UI thread. The texture is uploaded only after the
/// worker reports back, so selecting a plug-in never blocks on WebP decoding.
#[derive(Default)]
pub struct PreviewCache {
    textures: HashMap<String, egui::TextureHandle>,
    order: VecDeque<String>,
    pending: HashMap<String, Receiver<Result<ColorImage, String>>>,
    errors: HashMap<String, String>,
}

impl PreviewCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ask for a preview if it is not already cached, loading, or known to have failed.
    pub fn request(&mut self, ctx: &egui::Context, file: &str) {
        if self.textures.contains_key(file)
            || self.pending.contains_key(file)
            || self.errors.contains_key(file)
            || self.pending.len() >= MAX_PENDING
        {
            return;
        }

        let Some(bytes) = plugin_previews::bytes(file) else {
            self.errors.insert(
                file.to_owned(),
                "The bundled preview image is missing.".to_owned(),
            );
            return;
        };

        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let name = file.to_owned();
        std::thread::spawn(move || {
            let result = decode_webp(bytes);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.pending.insert(name, rx);
    }

    /// Collect finished decodes. Call once per frame before reading the textures.
    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut finished = Vec::new();
        self.pending.retain(|name, rx| match rx.try_recv() {
            Ok(result) => {
                finished.push((name.clone(), result));
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => {
                finished.push((
                    name.clone(),
                    Err("The preview decoder stopped before returning an image.".to_owned()),
                ));
                false
            }
        });

        for (name, result) in finished {
            match result {
                Ok(image) => {
                    let texture = ctx.load_texture(
                        format!("plugin-preview-{name}"),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.insert(name, texture);
                }
                Err(error) => {
                    self.errors.insert(name, error);
                }
            }
        }
    }

    pub fn texture(&self, file: &str) -> Option<&egui::TextureHandle> {
        self.textures.get(file)
    }

    pub fn error(&self, file: &str) -> Option<&str> {
        self.errors.get(file).map(String::as_str)
    }

    fn insert(&mut self, name: String, texture: egui::TextureHandle) {
        self.textures.insert(name.clone(), texture);
        self.order.retain(|existing| existing != &name);
        self.order.push_back(name);

        while self.order.len() > CACHE_LIMIT {
            if let Some(oldest) = self.order.pop_front() {
                self.textures.remove(&oldest);
            }
        }
    }
}

/// Decode an embedded WebP into an egui-ready RGBA image.
///
/// Kept public so the asset test can verify every preview is decodable without starting the UI.
pub fn decode_webp(bytes: &[u8]) -> Result<ColorImage, String> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP)
        .map_err(|error| format!("Could not decode the preview image: {error}"))?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        rgba.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_preview_decodes_to_rgba() {
        let metadata: serde_json::Value =
            serde_json::from_str(include_str!("../assets/plugins.json")).unwrap();
        for plugin in metadata["plugins"].as_array().unwrap() {
            let file = plugin["preview"].as_str().unwrap();
            let bytes = plugin_previews::bytes(file).unwrap();
            let image = decode_webp(bytes).unwrap_or_else(|error| panic!("{file}: {error}"));
            assert!(image.size[0] > 100 && image.size[1] > 100, "{file}");
            assert_eq!(image.pixels.len(), image.size[0] * image.size[1]);
        }
    }

    #[test]
    fn bad_data_is_an_error_not_a_panic() {
        assert!(decode_webp(b"not a webp").is_err());
    }

    #[test]
    fn missing_preview_is_none() {
        assert!(plugin_previews::bytes("does-not-exist.webp").is_none());
    }
}

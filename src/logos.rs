//! Logos embedded in the binary: the app's own (VST_Craft, under the Crafted Audio brand) and
//! the suites'.
//!
//! Suite logos are copied from VST_Craft's `Manuals/Images` (the same "Primary logo" / "Suite logo" files the
//! user guides use) into `assets/logos/<suite id>-dark.png` and `-light.png`. Each file is a
//! logo on its own solid background (brand colour for dark, white for light) with wide margins;
//! [`decode`] crops the margins and scales it down for the list.
//!
//! A suite without a logo here (e.g. one added after this installer was built) shows its name
//! as text instead.

use image::{RgbaImage, imageops::FilterType};

/// The VST_Craft banner (VST_Craft's README header: the mark, "VST_Craft" and "Crafted Audio ·
/// Audio plug-in suites"), the app's own logo at the top of the window.
pub const VST_CRAFT_PNG: &[u8] = include_bytes!("../assets/brand/vst-craft-header.png");

/// The Crafted Audio primary logo, the company brand: `dark` for dark UI themes (light text on
/// the brand's dark background), otherwise dark text on white. Crop with [`decode`].
pub fn crafted_audio_png(dark: bool) -> &'static [u8] {
    if dark {
        include_bytes!("../assets/brand/crafted-audio-dark.png")
    } else {
        include_bytes!("../assets/brand/crafted-audio-light-alpha.png")
    }
}

/// The app icon (the waveform mark VST_Craft and Crafted Audio share), 512 x 512 with transparent
/// rounded corners.
pub const APP_ICON_PNG: &[u8] = include_bytes!("../assets/brand/app-icon.png");

/// Decodes the VST_Craft banner, scaled to at most `max_height` pixels high. Its white
/// page-coloured corners are made transparent, and the empty space on its right is cropped off
/// (keeping the same margin as on the left) so "Installer" can sit next to it.
pub fn decode_vst_craft(max_height: u32) -> Option<Logo> {
    let img = crop_banner(&vst_craft_banner()?);
    Some(scale(img, max_height))
}

/// The full-size VST_Craft banner with transparent corners (also written to
/// `assets/brand/vst-craft-banner.png` for the README by `examples/make_brand_images.rs`).
pub fn vst_craft_banner() -> Option<RgbaImage> {
    let mut img = image::load_from_memory_with_format(VST_CRAFT_PNG, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    clear_corners(&mut img, 48);
    Some(img)
}

/// Crops a banner (content on a plain background) to its content plus the left margin on the
/// right, and rounds the new right-hand corners like the original ones.
fn crop_banner(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let bg = img.get_pixel(w / 2, 2).0; // inside the banner, on the top edge
    let differs = |p: [u8; 4]| p.iter().take(3).zip(bg).any(|(a, b)| a.abs_diff(b) > 12);
    let inner = h / 8..h - h / 8;
    let has_content = |x: u32| inner.clone().any(|y| differs(img.get_pixel(x, y).0));
    let (Some(left), Some(right)) = (
        (h / 8..w).find(|&x| has_content(x)),
        (h / 8..w - h / 8).rev().find(|&x| has_content(x)),
    ) else {
        return img.clone();
    };
    let width = (right + 1 + left).min(w);
    let mut out = image::imageops::crop_imm(img, 0, 0, width, h).to_image();

    // Round the right-hand corners (radius as in the original: 24 px of 320).
    let radius = h as f32 * 0.075;
    for (x, y, p) in out.enumerate_pixels_mut() {
        let dx = x as f32 + 0.5 - (width as f32 - radius);
        let dy = if (y as f32) < radius {
            radius - (y as f32 + 0.5)
        } else {
            y as f32 + 0.5 - (h as f32 - radius)
        };
        if dx > 0.0 && dy > 0.0 {
            let coverage = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            p[3] = (p[3] as f32 * coverage).round() as u8;
        }
    }
    out
}

/// The banner's rounded corners sit on opaque white (it was drawn for a white page). Within
/// `size` px of each corner, turns that white into transparency: a pixel's alpha comes from how
/// far it is from white towards the banner colour, so the anti-aliased edge stays smooth.
fn clear_corners(img: &mut RgbaImage, size: u32) {
    let (w, h) = img.dimensions();
    if w < size * 2 || h < size * 2 {
        return;
    }
    let bg = img.get_pixel(size, size).0;
    let bg_lum = (bg[0] as f32 + bg[1] as f32 + bg[2] as f32) / 3.0;
    for y in (0..size).chain(h - size..h) {
        for x in (0..size).chain(w - size..w) {
            let p = img.get_pixel_mut(x, y);
            let lum = (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0;
            let white = ((lum - bg_lum) / (255.0 - bg_lum)).clamp(0.0, 1.0);
            if white > 0.0 {
                *p = image::Rgba([bg[0], bg[1], bg[2], ((1.0 - white) * 255.0).round() as u8]);
            }
        }
    }
}

/// Decodes a PNG as-is (no cropping), scaled to at most `max_height` pixels high.
pub fn decode_plain(png: &[u8], max_height: u32) -> Option<Logo> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    Some(scale(img, max_height))
}

/// PNG bytes for a suite's logo: `dark` for dark UI themes.
pub fn png(suite_id: &str, dark: bool) -> Option<&'static [u8]> {
    macro_rules! logos {
        ($($id:literal),*) => {
            match (suite_id, dark) {
                $(
                    ($id, true) => Some(include_bytes!(concat!("../assets/logos/", $id, "-dark.png")).as_slice()),
                    ($id, false) => Some(include_bytes!(concat!("../assets/logos/", $id, "-light.png")).as_slice()),
                )*
                _ => None,
            }
        };
    }
    logos!(
        "aldebaran",
        "audiocrew",
        "breakers",
        "fantastic",
        "folkvang",
        "nucleon"
    )
}

/// PNG bytes for a suite's square emblem, used in the compact side bar and suite header.
pub fn emblem_png(suite_id: &str, dark: bool) -> Option<&'static [u8]> {
    macro_rules! emblems {
        ($($id:literal),*) => {
            match (suite_id, dark) {
                $(
                    ($id, true) => Some(include_bytes!(concat!("../assets/emblems/", $id, "-dark.png")).as_slice()),
                    ($id, false) => Some(include_bytes!(concat!("../assets/emblems/", $id, "-light.png")).as_slice()),
                )*
                _ => None,
            }
        };
    }
    emblems!(
        "aldebaran",
        "audiocrew",
        "breakers",
        "fantastic",
        "folkvang",
        "nucleon"
    )
}

/// A decoded logo, ready to upload as a texture.
pub struct Logo {
    pub width: u32,
    pub height: u32,
    /// RGBA8, row-major.
    pub rgba: Vec<u8>,
}

/// Decodes, crops the background margin to a small border, and scales to at most `max_height`
/// pixels high.
pub fn decode(png: &[u8], max_height: u32) -> Option<Logo> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    Some(scale(trim(&img), max_height))
}

/// Scales with premultiplied alpha, so transparent pixels (often stored as white) don't bleed
/// a light fringe into rounded corners.
fn scale(img: RgbaImage, max_height: u32) -> Logo {
    let img = if img.height() > max_height {
        let w = (img.width() as u64 * max_height as u64 / img.height() as u64).max(1) as u32;
        let mut pre = img;
        for p in pre.pixels_mut() {
            let a = p[3] as u16;
            for c in 0..3 {
                p[c] = ((p[c] as u16 * a + 127) / 255) as u8;
            }
        }
        let mut out = image::imageops::resize(&pre, w, max_height, FilterType::Triangle);
        for p in out.pixels_mut() {
            let a = p[3] as u16;
            for c in 0..3 {
                if let Some(v) = (p[c] as u16 * 255 + a / 2).checked_div(a) {
                    p[c] = v.min(255) as u8;
                }
            }
        }
        out
    } else {
        img
    };
    Logo {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    }
}

/// Crops to the content (pixels that differ from the corner's background colour), keeping a
/// border of 12% of the content height so the logo still sits on its background.
pub fn trim(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return img.clone();
    }
    let bg = img.get_pixel(0, 0).0;
    let differs = |p: [u8; 4]| p.iter().zip(bg).any(|(a, b)| a.abs_diff(b) > 24);

    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if differs(p.0) {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x0 > x1 || y0 > y1 {
        return img.clone(); // plain background
    }
    let pad = ((y1 - y0 + 1) as f32 * 0.12).round() as u32;
    let (x0, y0) = (x0.saturating_sub(pad), y0.saturating_sub(pad));
    let (x1, y1) = ((x1 + pad).min(w - 1), (y1 + pad).min(h - 1));
    image::imageops::crop_imm(img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_embedded_logo_decodes_and_is_cropped() {
        for id in [
            "aldebaran",
            "audiocrew",
            "breakers",
            "fantastic",
            "folkvang",
            "nucleon",
        ] {
            for dark in [true, false] {
                let bytes = png(id, dark).unwrap();
                let full = image::load_from_memory(bytes).unwrap();
                let logo = decode(bytes, 10_000).unwrap();
                assert!(
                    logo.height < full.height() && logo.width <= full.width(),
                    "{id} dark={dark}: margins should be cropped"
                );
                assert_eq!(logo.rgba.len() as u32, logo.width * logo.height * 4);
                let small = decode(bytes, 120).unwrap();
                assert_eq!(small.height, 120);
            }
        }
        assert!(png("unknown", true).is_none());
    }

    #[test]
    fn brand_images_decode() {
        let icon = decode_plain(APP_ICON_PNG, 256).unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
        // Transparent rounded corners.
        assert_eq!(icon.rgba[3], 0);
        for dark in [true, false] {
            let full = image::load_from_memory(crafted_audio_png(dark)).unwrap();
            let logo = decode(crafted_audio_png(dark), 10_000).unwrap();
            assert!(logo.height < full.height(), "margins should be cropped");
            assert!(logo.width > logo.height * 2, "a wide wordmark");
            assert_eq!(decode(crafted_audio_png(dark), 120).unwrap().height, 120);
        }

        let banner = decode_vst_craft(320).unwrap();
        assert_eq!(banner.height, 320);
        assert!(banner.width > banner.height * 2, "still a wide banner");
        assert!(banner.width < 1100, "the empty right side is cropped");
        assert_eq!(banner.rgba[3], 0, "top-left corner is transparent");
        let top_right = ((banner.width - 1) * 4 + 3) as usize;
        assert_eq!(banner.rgba[top_right], 0, "top-right corner is transparent");
        let inside = ((160 * banner.width + 40) * 4 + 3) as usize;
        assert_eq!(banner.rgba[inside], 255, "the banner itself stays opaque");
    }

    #[test]
    fn trims_to_content_with_border() {
        let mut img = RgbaImage::from_pixel(100, 50, image::Rgba([10, 20, 30, 255]));
        for x in 40..60 {
            for y in 20..30 {
                img.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        let t = trim(&img);
        // 10 px tall content + 2 x 1 px border (12% of 10, rounded)
        assert_eq!(t.dimensions(), (22, 12));
    }
}

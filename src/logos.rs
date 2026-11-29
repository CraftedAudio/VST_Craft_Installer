//! Brand logos for the suites, embedded in the binary.
//!
//! Copied from VST_Craft's `Manuals/Images` (the same "Primary logo" / "Suite logo" files the
//! user guides use) into `assets/logos/<suite id>-dark.png` and `-light.png`. Each file is a
//! logo on its own solid background (brand colour for dark, white for light) with wide margins;
//! [`decode`] crops the margins and scales it down for the list.
//!
//! A suite without a logo here (e.g. one added after this installer was built) shows its name
//! as text instead.

use image::{RgbaImage, imageops::FilterType};

/// The VST_Craft banner (from VST_Craft's README header) for the top of the window.
pub const HEADER_PNG: &[u8] = include_bytes!("../assets/brand/vst-craft-header.png");

/// The app icon (the VST_Craft mark), 512 x 512 with transparent corners.
pub const APP_ICON_PNG: &[u8] = include_bytes!("../assets/brand/app-icon.png");

/// Decodes the banner, with its white page-coloured corners made transparent, scaled to at most
/// `max_height` pixels high.
pub fn decode_header(max_height: u32) -> Option<Logo> {
    let mut img = image::load_from_memory_with_format(HEADER_PNG, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    clear_corners(&mut img, 48);
    Some(scale(img, max_height))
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
        let header = decode_header(320).unwrap();
        assert_eq!(header.height, 320);
        assert!(header.width > header.height * 3);
        assert_eq!(header.rgba[3], 0, "top-left corner is transparent");
        let centre = ((160 * header.width + 40) * 4 + 3) as usize;
        assert_eq!(header.rgba[centre], 255, "the banner itself stays opaque");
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

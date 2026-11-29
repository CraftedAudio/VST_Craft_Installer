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
    let img = trim(&img);
    let img = if img.height() > max_height {
        let w = (img.width() as u64 * max_height as u64 / img.height() as u64).max(1) as u32;
        image::imageops::resize(&img, w, max_height, FilterType::Triangle)
    } else {
        img
    };
    Some(Logo {
        width: img.width(),
        height: img.height(),
        rgba: img.into_raw(),
    })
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

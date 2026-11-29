//! Makes the app icon from the VST_Craft README header (the rounded-square mark on its left).
//!
//! ```sh
//! cargo run --example make_app_icon
//! ```
//!
//! Reads `assets/brand/vst-craft-header.png` and writes:
//! - `assets/brand/app-icon.png`: 512 x 512 with transparent rounded corners (window icon, and
//!   the source for the macOS `.icns` the release workflow builds with `iconutil`)
//! - `assets/brand/app-icon.ico`: 16 to 256 px (embedded in the Windows `.exe` by build.rs)
//!
//! Run it again if the header changes. The mark in the header is about 170 px, so the larger
//! sizes are scaled up; swap in a bigger source here if one is made.

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::FilterType;
use image::{ExtendedColorType, Rgba, RgbaImage};

const SOURCE: &str = "assets/brand/vst-craft-header.png";
const PNG_OUT: &str = "assets/brand/app-icon.png";
const ICO_OUT: &str = "assets/brand/app-icon.ico";

fn main() {
    let header = image::open(SOURCE).expect("read the header").to_rgba8();
    let icon = extract_mark(&header);
    let icon = image::imageops::resize(&icon, 512, 512, FilterType::Lanczos3);
    icon.save(PNG_OUT).expect("write the png");

    let frames: Vec<IcoFrame> = [16u32, 24, 32, 48, 64, 128, 256]
        .iter()
        .map(|&s| {
            let img = image::imageops::resize(&icon, s, s, FilterType::Lanczos3);
            IcoFrame::as_png(img.as_raw(), s, s, ExtendedColorType::Rgba8).expect("ico frame")
        })
        .collect();
    let file = std::fs::File::create(ICO_OUT).expect("create the ico");
    IcoEncoder::new(file)
        .encode_images(&frames)
        .expect("write the ico");
    println!("Wrote {PNG_OUT} and {ICO_OUT}");
}

/// Finds the rounded square (lighter than the banner background) in the left part of the
/// header, and returns it with its corners made transparent.
fn extract_mark(header: &RgbaImage) -> RgbaImage {
    let (w, h) = header.dimensions();
    // Banner background: inside the banner, left of the mark, vertically centred.
    let bg = header.get_pixel(24, h / 2).0;
    let differs = |p: [u8; 4]| p.iter().take(3).zip(bg).any(|(a, b)| a.abs_diff(b) > 6);

    // The mark is the first thing from the left; it ends where a column is background again
    // (before the "VST_Craft" text starts).
    let column_has_mark = |x: u32| (8..h - 8).any(|y| differs(header.get_pixel(x, y).0));
    let x0 = (24..w / 2)
        .find(|&x| column_has_mark(x))
        .expect("no mark found");
    let x1 = (x0..w / 2)
        .find(|&x| !column_has_mark(x))
        .expect("mark has no end")
        - 1;
    let rows: Vec<u32> = (8..h - 8)
        .filter(|&y| (x0..=x1).any(|x| differs(header.get_pixel(x, y).0)))
        .collect();
    let (y0, y1) = (rows[0], *rows.last().unwrap());
    assert!(x1 > x0 && y1 > y0, "no mark found in the header");
    let side = (x1 - x0 + 1).max(y1 - y0 + 1);
    let crop = image::imageops::crop_imm(header, x0, y0, side, side).to_image();

    // Corner radius: on the top row, how far in the square's colour starts.
    let first = (0..side)
        .find(|&x| differs(crop.get_pixel(x, 0).0))
        .unwrap_or(0);
    let radius = (first as f32 * 1.7).max(side as f32 * 0.2);
    let fill = *crop.get_pixel(side / 2, 3);

    let mut out = RgbaImage::new(side, side);
    let half = side as f32 / 2.0;
    for (x, y, p) in crop.enumerate_pixels() {
        // Signed distance from the pixel centre to the rounded square's edge (negative inside).
        let (px, py) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
        let (qx, qy) = (px.abs() - (half - radius), py.abs() - (half - radius));
        let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        let dist = outside + qx.max(qy).min(0.0) - radius;
        let alpha = (0.5 - dist).clamp(0.0, 1.0);
        // Edge pixels are blended with the banner background; use the square's own fill there.
        let colour = if dist > -1.5 { fill } else { *p };
        out.put_pixel(
            x,
            y,
            Rgba([
                colour[0],
                colour[1],
                colour[2],
                (alpha * 255.0).round() as u8,
            ]),
        );
    }
    out
}

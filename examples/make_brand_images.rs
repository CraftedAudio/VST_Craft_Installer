//! Makes the generated brand images.
//!
//! ```sh
//! cargo run --example make_brand_images
//! ```
//!
//! From `assets/brand/crafted-audio-mark.png` (the waveform mark VST_Craft and Crafted Audio
//! share; the square "GitHub org avatar", 1000 px):
//! - `assets/brand/app-icon.png`: 512 x 512 with transparent rounded corners (window icon, and
//!   the source for the macOS `.icns` the release workflow builds with `iconutil`)
//! - `assets/brand/app-icon.ico`: 16 to 256 px (embedded in the Windows `.exe` by build.rs)
//!
//! From `assets/brand/vst-craft-header.png` (VST_Craft's README header):
//! - `assets/brand/vst-craft-banner.png`: the same with transparent corners, for this repo's
//!   README (the original's corners are white, which shows on GitHub's dark theme)
//!
//! Run it again if either source changes.

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::FilterType;
use image::{ExtendedColorType, RgbaImage};

const SOURCE: &str = "assets/brand/crafted-audio-mark.png";
const PNG_OUT: &str = "assets/brand/app-icon.png";
const ICO_OUT: &str = "assets/brand/app-icon.ico";
const BANNER_OUT: &str = "assets/brand/vst-craft-banner.png";

/// Corner radius as a share of the side (close to the rounded square in the primary logo).
const RADIUS: f32 = 0.2;

fn main() {
    let mark = image::open(SOURCE).expect("read the mark").to_rgba8();
    let icon = round_corners(mark);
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

    vst_craft_installer::logos::vst_craft_banner()
        .expect("decode the VST_Craft header")
        .save(BANNER_OUT)
        .expect("write the banner");
    println!("Wrote {BANNER_OUT}");
}

/// Makes the corners outside a rounded square transparent, anti-aliased.
fn round_corners(mut img: RgbaImage) -> RgbaImage {
    let side = img.width().min(img.height());
    let img_side = image::imageops::crop(&mut img, 0, 0, side, side).to_image();
    let mut out = img_side;
    let half = side as f32 / 2.0;
    let radius = side as f32 * RADIUS;
    for (x, y, p) in out.enumerate_pixels_mut() {
        // Signed distance from the pixel centre to the rounded square's edge (negative inside).
        let (px, py) = (x as f32 + 0.5 - half, y as f32 + 0.5 - half);
        let (qx, qy) = (px.abs() - (half - radius), py.abs() - (half - radius));
        let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        let dist = outside + qx.max(qy).min(0.0) - radius;
        let coverage = (0.5 - dist).clamp(0.0, 1.0);
        p[3] = (p[3] as f32 * coverage).round() as u8;
    }
    out
}

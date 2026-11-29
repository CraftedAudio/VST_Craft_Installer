//! On Windows, embeds:
//! - an application manifest. Release builds ask for administrator rights (installing to
//!   `C:\Program Files\Common Files\VST3` and `CLAP` needs them). Debug builds run as the current
//!   user so `cargo run` works from a normal terminal; run that terminal as administrator to
//!   test installs.
//! - the app icon (`assets/brand/app-icon.ico`, made by `cargo run --example make_brand_images`)
//!   and version details shown in the file's Properties.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/brand/app-icon.ico");
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            use embed_manifest::manifest::ExecutionLevel;
            use embed_manifest::{embed_manifest, new_manifest};

            let level = if std::env::var("PROFILE").as_deref() == Ok("release") {
                ExecutionLevel::RequireAdministrator
            } else {
                ExecutionLevel::AsInvoker
            };
            embed_manifest(
                new_manifest("CraftedAudio.VSTCraftInstaller").requested_execution_level(level),
            )
            .expect("unable to embed the Windows manifest");

            winresource::WindowsResource::new()
                .set_icon("assets/brand/app-icon.ico")
                .set("ProductName", "VST_Craft Installer")
                .set("FileDescription", "VST_Craft Installer")
                .set("CompanyName", "Crafted Audio")
                .set("OriginalFilename", "VST_Craft Installer.exe")
                .compile()
                .expect("unable to embed the Windows icon (needs the Windows SDK's rc.exe)");
        }
    }
}

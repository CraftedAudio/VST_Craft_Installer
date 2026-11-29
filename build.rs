//! On Windows, embeds an application manifest. Release builds ask for administrator rights
//! (installing to `C:\Program Files\Common Files\VST3` and `CLAP` needs them). Debug builds run
//! as the current user so `cargo run` works from a normal terminal; run that terminal as
//! administrator to test installs.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
            use embed_manifest::manifest::ExecutionLevel;
            use embed_manifest::{embed_manifest, new_manifest};

            let level = if std::env::var("PROFILE").as_deref() == Ok("release") {
                ExecutionLevel::RequireAdministrator
            } else {
                ExecutionLevel::AsInvoker
            };
            embed_manifest(new_manifest("CraftedAudio.Installer").requested_execution_level(level))
                .expect("unable to embed the Windows manifest");
        }
    }
}

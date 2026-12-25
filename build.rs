//! Embeds the icon and the application manifest into the executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/icons");
    println!("cargo:rerun-if-changed=assets/tackback.manifest");

    // The resource compiler only exists on a Windows host. `cargo check` from
    // another system still works, it just skips the icon and manifest.
    if cfg!(windows) {
        winresource::WindowsResource::new()
            // The ids are used in src/tray.rs. Explorer shows the lowest one.
            .set_icon_with_id("assets/icons/tackback.ico", "1")
            .set_icon_with_id("assets/icons/tackback-paused.ico", "2")
            .set_manifest_file("assets/tackback.manifest")
            .compile()
            .expect("could not embed the icon and manifest");
    }
}

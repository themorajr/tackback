//! Embeds the icon and the application manifest into the executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/tackback.ico");
    println!("cargo:rerun-if-changed=assets/tackback.manifest");

    // The resource compiler only exists on a Windows host. `cargo check` from
    // another system still works, it just skips the icon and manifest.
    if cfg!(windows) {
        winresource::WindowsResource::new()
            .set_icon("assets/icons/tackback.ico")
            .set_manifest_file("assets/tackback.manifest")
            .compile()
            .expect("could not embed the icon and manifest");
    }
}

fn main() {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        // Where `assets/linux/appimage.sh` puts the libraries that not every Linux has.
        // The older kind of search path, because those libraries also have to find each other.
        println!("cargo:rustc-link-arg-bins=-Wl,--disable-new-dtags,-rpath,$ORIGIN/lib");
        return;
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/icon.ico")
        .set("ProductName", "VidHoard")
        .set("FileDescription", "VidHoard");
    resource
        .compile()
        .expect("the icon can be added to the app");
}

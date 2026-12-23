fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/icon.ico")
        .set("ProductName", "Video Downloader")
        .set("FileDescription", "Video Downloader");
    resource
        .compile()
        .expect("the icon can be added to the app");
}

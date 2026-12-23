// Puts the icon and version details into the Windows .exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "Home Base")
            .set("FileDescription", "Home Base")
            .set("CompanyName", "Home Base");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Could not add the icon to the .exe: {e}");
        }
    }
}

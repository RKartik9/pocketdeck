fn main() {
    println!("cargo:rerun-if-changed=../web/dist");

    // Windows: give the .exe files the app icon and version details. Only with the MSVC
    // toolchain, which has a resource compiler; cross-checks from Linux skip this.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo:rerun-if-changed=../packaging/windows/pocketdeck.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../packaging/windows/pocketdeck.ico")
            .set("ProductName", "Pocketdeck")
            .set("FileDescription", "Pocketdeck - control this PC from your phone");
        res.compile().expect("embedding the Windows icon");
    }
}

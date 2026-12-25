fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("FileDescription", "KeyboardFix");
        println!("cargo:rerun-if-env-changed=KEYBOARDFIX_VERSION");
        if let Ok(v) = std::env::var("KEYBOARDFIX_VERSION") {
            res.set("FileVersion", &v);
            res.set("ProductVersion", &v);
        }
        res.set_manifest(include_str!("assets/app.manifest"));
        res.set("ProductName", "KeyboardFix");
        res.compile().expect("не удалось встроить ресурсы");
    }
}

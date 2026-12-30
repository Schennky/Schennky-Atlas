fn main() {
    println!("cargo:rerun-if-changed=assets/atlas.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/atlas.ico")
            .set("ProductName", "Schennky Atlas")
            .set("FileDescription", "Schennky Atlas")
            .set("LegalCopyright", "Copyright (C) 2026 Schennky — GPL-3.0-or-later");
        res.compile().expect("compilation des ressources Windows (icône)");
    }
}

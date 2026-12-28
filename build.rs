fn main() {
    println!("cargo:rerun-if-changed=assets/peatools.rc");
    println!("cargo:rerun-if-changed=assets/PeaTools.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/peatools.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}

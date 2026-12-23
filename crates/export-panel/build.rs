fn main() {
    #[cfg(target_os = "macos")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=panel.m");
        cc::Build::new().file("panel.m").flag("-fobjc-arc").compile("pdf_export_panel");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}

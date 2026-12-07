fn main() {
    // Capture IPC validates the running code signature. Ad-hoc signing also
    // supports local/Intel builds without requiring a developer certificate.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-adhoc_codesign");
    }
}

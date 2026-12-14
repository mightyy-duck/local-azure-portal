fn main() {
    // rust-embed needs the folder to exist even before the web app is built.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/dist");
    let _ = std::fs::create_dir_all(&dir);
    println!("cargo:rerun-if-changed=../../web/dist");
}

fn main() {
    for f in ["app.rc", "app.ico", "app.manifest"] {
        println!("cargo:rerun-if-changed={f}");
    }
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().unwrap();
}
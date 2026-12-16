// Runs before compiling: embeds assets/rustclip.ico as icon resource #1 in the .exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/rustclip.rc");
    println!("cargo:rerun-if-changed=assets/rustclip.ico");
    embed_resource::compile("assets/rustclip.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}

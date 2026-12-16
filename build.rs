// Runs before compiling: embeds the app icon (resource #1) and version info in the .exe.
// The version info is what Task Manager and Settings > Installed apps show.
fn main() {
    println!("cargo:rerun-if-changed=assets/rustclip.ico");
    let v = std::env::var("CARGO_PKG_VERSION").unwrap();
    let n = v.split(['.', '-']).take(3).collect::<Vec<_>>().join(",");
    let ico = format!("{}/assets/rustclip.ico", std::env::var("CARGO_MANIFEST_DIR").unwrap()).replace('\\', "/");
    let rc = format!(
        r#"1 ICON "{ico}"
1 VERSIONINFO
FILEVERSION {n},0
PRODUCTVERSION {n},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Rustclip"
      VALUE "ProductName", "Rustclip"
      VALUE "FileVersion", "{v}"
      VALUE "ProductVersion", "{v}"
      VALUE "OriginalFilename", "Rustclip.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("rustclip.rc");
    std::fs::write(&path, rc).unwrap();
    embed_resource::compile(&path, embed_resource::NONE).manifest_optional().unwrap();
}

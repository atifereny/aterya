fn main() {
    println!("cargo:rerun-if-changed=icons"); // the exe and tray icons are baked in; rebuild when they change
    tauri_build::build()
}

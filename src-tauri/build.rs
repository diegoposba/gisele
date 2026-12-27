fn main() {
    // Sans cela, changer l'icône ne reconstruit pas l'application.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build();
}

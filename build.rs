mod rooms;

fn main() {
    println!("cargo:rerun-if-changed=rooms.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("rooms.rs"), rooms::compile(&rooms::level())).unwrap();
}

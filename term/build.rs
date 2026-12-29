//! Ikona w pliku exe (tylko Windows).

fn main() {
    println!("cargo:rerun-if-changed=../app/icons/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("../app/icons/icon.ico").compile().expect("ikona exe");
}

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "PewPew Tracker")
            .set("FileDescription", "PewPew Tracker - quản lý tiến độ cắt talkshow")
            .set("LegalCopyright", "");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Không gắn được biểu tượng: {e}");
        }
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
}

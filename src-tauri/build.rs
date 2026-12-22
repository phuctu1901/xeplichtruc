fn main() {
    // Có tệp dữ liệu riêng thì bản build nhúng tệp đó thay cho dữ liệu mẫu (xem `model.rs`).
    // Chỉ theo dõi tệp khi nó tồn tại: Cargo chạy lại kịch bản này ở mọi lần build nếu được
    // dặn theo dõi một đường dẫn không có.
    println!("cargo:rustc-check-cfg=cfg(du_lieu_rieng)");
    let rieng = std::path::Path::new("../du-lieu-rieng/du-lieu-mac-dinh.json");
    if rieng.exists() {
        println!("cargo:rustc-cfg=du_lieu_rieng");
        println!("cargo:rerun-if-changed={}", rieng.display());
    }
    tauri_build::build()
}

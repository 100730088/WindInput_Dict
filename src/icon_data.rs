// 📚 程序图标：内嵌一张 256×256 PNG（约 15KB，无损压缩）。
// build.rs（写进 exe 资源）与运行时（窗口/任务栏图标）共用同一份数据。

/// 原始 PNG 字节（RGBA，256×256）。
pub const BOOK_PNG: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/book.png"));

/// 解码 PNG 并缩放成 size×size 的 RGBA 像素（未预乘 alpha），供 egui 窗口图标使用。
pub fn icon_rgba(size: usize) -> Vec<u8> {
    let img = image::load_from_memory_with_format(BOOK_PNG, image::ImageFormat::Png)
        .expect("内嵌的 book.png 解码失败")
        .to_rgba8();
    if size as u32 == img.width() && size as u32 == img.height() {
        return img.into_raw();
    }
    image::imageops::resize(
        &img,
        size as u32,
        size as u32,
        image::imageops::FilterType::Lanczos3,
    )
    .into_raw()
}

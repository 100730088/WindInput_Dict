//! 把 📚 图标编译进 exe 资源（资源管理器 / 任务栏显示）。
//! ico 的每个尺寸都用 PNG 条目（Vista+ 支持），比未压缩 BMP 小一个数量级。
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::{resize, FilterType};
use image::{ExtendedColorType, ImageEncoder, RgbaImage};

const BOOK_PNG: &[u8] = include_bytes!("src/book.png");

fn put_u16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

fn png_entry(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Vec::new();
    PngEncoder::new_with_quality(&mut buf, CompressionType::Best, PngFilter::Adaptive)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            ExtendedColorType::Rgba8,
        )
        .expect("编码图标 PNG");
    buf
}

fn make_ico(sizes: &[usize]) -> Vec<u8> {
    let base = image::load_from_memory_with_format(BOOK_PNG, image::ImageFormat::Png)
        .expect("解码 book.png")
        .to_rgba8();

    let mut images: Vec<Vec<u8>> = Vec::new();
    for &s in sizes {
        let img = if s as u32 == base.width() && s as u32 == base.height() {
            base.clone()
        } else {
            resize(&base, s as u32, s as u32, FilterType::Lanczos3)
        };
        images.push(png_entry(&img));
    }

    let mut ico = Vec::new();
    put_u16(&mut ico, 0); // reserved
    put_u16(&mut ico, 1); // type: icon
    put_u16(&mut ico, sizes.len() as u16);
    let mut off = 6 + 16 * sizes.len() as u32;
    for (&s, png) in sizes.iter().zip(&images) {
        let wh = if s >= 256 { 0 } else { s as u8 };
        ico.extend_from_slice(&[wh, wh, 0, 0]);
        put_u16(&mut ico, 1); // color planes
        put_u16(&mut ico, 32); // bits per pixel
        put_u32(&mut ico, png.len() as u32);
        put_u32(&mut ico, off);
        off += png.len() as u32;
    }
    for png in images {
        ico.extend_from_slice(&png);
    }
    ico
}

fn main() {
    println!("cargo:rerun-if-changed=src/book.png");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let ico = out.join("book.ico");
    fs::write(&ico, make_ico(&[16, 32, 48, 64, 128, 256])).expect("write icon");
    println!("cargo:warning=📚 ico 体积 {} bytes", fs::metadata(&ico).unwrap().len());

    let rc = out.join("icon.rc");
    let ico_s = ico.to_string_lossy().replace('\\', "/");
    fs::write(&rc, format!("1 ICON \"{}\"\n", ico_s)).expect("write rc");

    let obj = out.join("icon.res");
    let status = Command::new("windres")
        .args(["-O", "coff", "-i"])
        .arg(&rc)
        .arg("-o")
        .arg(&obj)
        .status();
    match status {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg={}", obj.display()),
        _ => println!("cargo:warning=windres 不可用，跳过 exe 图标嵌入（窗口图标仍生效）"),
    }
}

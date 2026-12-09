//! 字体注册。
//!
//! 界面正文、汉字、拼音统一用一套系统字体（默认「微软雅黑」`C:\Windows\Fonts\msyh.ttc`，
//! 它是 TTC，取第 0 号字面即雅黑常规）。这里把它插到 `Proportional` 与 `Monospace`
//! 两个族的首位，后面仍排着 egui 自带的字体和 `system_fonts` 的按需回退，
//! 所以缺的字（生僻字、emoji、符号）照样能显示。
//!
//! 用哪一套可以由「界面设置」里的字体下拉框换（`UI_FONTS`），换完重新 `install` 一次即可。
//!
//! 另外补一样系统里绝对没有的东西：码表自带的字根字体，它把字根画在私用区
//! （U+E000 段），系统字体不会覆盖这些码位。

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};

use crate::config::Config;

/// 界面可选的字体：key（存配置用）、显示名、候选文件名（按顺序找，第一个存在就用）。
pub struct UiFont {
    pub key: &'static str,
    pub label: &'static str,
    pub files: &'static [&'static str],
}

pub const UI_FONTS: &[UiFont] = &[
    UiFont { key: "msyh", label: "微软雅黑", files: &["msyh.ttc", "msyh.ttf"] },
    UiFont { key: "deng", label: "等线", files: &["Deng.ttf"] },
    UiFont { key: "simsun", label: "宋体", files: &["simsun.ttc", "simsun.ttf"] },
    UiFont { key: "simhei", label: "黑体", files: &["simhei.ttf"] },
    UiFont { key: "simkai", label: "楷体", files: &["simkai.ttf"] },
    UiFont { key: "segoe", label: "Segoe UI", files: &["segoeui.ttf"] },
];

/// 默认界面字体。
pub const DEFAULT_KEY: &str = "msyh";

fn entry(key: &str) -> &'static UiFont {
    UI_FONTS.iter().find(|f| f.key == key).unwrap_or(&UI_FONTS[0])
}

/// key → 下拉框里显示的名字（认不出就退回默认字体的名字）。
pub fn label_of(key: &str) -> &'static str {
    entry(key).label
}

fn family_key(name: &str) -> String {
    format!("roots:{name}")
}

/// 结果行里 `row.fonts[i]` 存的是配置里的字体家族名，这里映射到 egui 的族名。
pub fn roots_family(name: &str) -> FontFamily {
    if name.trim().is_empty() {
        FontFamily::Proportional
    } else {
        FontFamily::Name(Arc::from(family_key(name).as_str()))
    }
}

/// 从 Windows 字体目录里找第一个存在的文件。
fn system_font(names: &[&str]) -> Option<Vec<u8>> {
    let mut dirs = vec![std::path::PathBuf::from(r"C:\Windows\Fonts")];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        dirs.push(std::path::Path::new(&local).join(r"Microsoft\Windows\Fonts"));
    }
    for dir in dirs {
        for name in names {
            let path = dir.join(name);
            if let Ok(bytes) = std::fs::read(&path) {
                return Some(bytes);
            }
        }
    }
    None
}

pub fn install(ctx: &Context, cfg: &Config, ui_font: &str) {
    let mut fd = FontDefinitions::default();

    // 关掉了 eframe 的 default_fonts（省 660KB，内置那几套字体我们一个都用不上），
    // 此时 families 是空的：先给两个族占位，否则下面 get_mut 取不到，字体插不进去。
    fd.families.entry(FontFamily::Proportional).or_default();
    fd.families.entry(FontFamily::Monospace).or_default();

    // 界面字体：先按选中的找，找不到退回默认那套，别让中文整片变豆腐块。
    let font_key = format!("ui:{}", entry(ui_font).key);
    if let Some(bytes) =
        system_font(entry(ui_font).files).or_else(|| system_font(entry(DEFAULT_KEY).files))
    {
        fd.font_data.insert(font_key.clone(), Arc::new(FontData::from_owned(bytes)));
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fd.families.get_mut(&fam) {
                list.insert(0, font_key.clone());
            }
        }
    }

    let mut seen = BTreeSet::new();
    for sc in &cfg.schemas {
        let fam = sc.font_family.trim();
        if fam.is_empty() || !seen.insert(fam.to_owned()) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&sc.font_path) else {
            continue;
        };
        let key = family_key(fam);
        fd.font_data.insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
        // 字根字体只有私用区字形，兜底接界面字体，普通字不会变豆腐块。
        fd.families.insert(
            FontFamily::Name(Arc::from(key.as_str())),
            vec![key, font_key.clone()],
        );
    }

    ctx.set_fonts(fd);
}

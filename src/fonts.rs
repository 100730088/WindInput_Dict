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
    // 「宋体」优先用华文宋体（STSONG.TTF）：它按常规轮廓设计，egui 直接光栅化很清楚。
    // 系统的 simsun.ttc 轮廓是配内嵌点阵（EBDT 位图）用的极细轮廓，而 egui 不走位图，
    // 小字号下笔画会淡到几乎看不见（浅色主题里看着像「字变白了」）。
    // 没有华文宋体就退仿宋，最后才退系统宋体。
    UiFont {
        key: "simsun",
        label: "宋体",
        files: &["STSONG.TTF", "simfang.ttf", "simsun.ttc", "simsun.ttf"],
    },
    UiFont { key: "fangsong", label: "仿宋", files: &["simfang.ttf"] },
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

/// 从 Windows 字体目录里找第一个存在的文件（也接受绝对路径，方便指定自定义字体）。
fn system_font(names: &[&str]) -> Option<Vec<u8>> {
    // 绝对路径直接用。
    for name in names {
        let p = std::path::Path::new(name);
        if p.is_absolute() {
            if let Ok(bytes) = std::fs::read(p) {
                return Some(bytes);
            }
        }
    }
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
    let bytes =
        system_font(entry(ui_font).files).or_else(|| system_font(entry(DEFAULT_KEY).files));
    if let Some(bytes) = bytes {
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

    // 生僻字兜底：CJK 扩展区（U+20000 以上）的字，微软雅黑 / 宋体 / 黑体这些
    // **一个都不含**，只有「宋体-扩展」系列有。两个文件覆盖的区**完全不重叠**，
    // 必须都挂，少一个就有一大批字变成方块：
    //
    // - `simsunb.ttf`  宋体-扩展    21MB，ExtB/C/D/E/F 共 6 万字形（U+255D0 𥗐 在这里）
    // - `SimsunExtG.ttf` 宋体-扩展G 3.5MB，ExtG/H 共 9 千字形
    //
    // 都挂在两族字体链的**最末尾**：常用字仍走界面字体，碰到扩展区才轮到它们。
    for ext in ["simsunb.ttf", "SimSun-ExtB.ttf", "SimsunExtG.ttf", "SimSun-ExtG.ttf"] {
        let Some(bytes) = system_font(&[ext]) else {
            continue;
        };
        let key = format!("ui:ext:{ext}");
        if fd.font_data.contains_key(&key) {
            continue;
        }
        fd.font_data.insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fd.families.get_mut(&fam) {
                if !list.contains(&key) {
                    list.push(key.clone());
                }
            }
        }
    }

    ctx.set_fonts(fd);
}

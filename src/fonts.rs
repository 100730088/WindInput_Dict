//! 字体注册。
//!
//! 界面正文、汉字、拼音统一用一套系统字体（默认「微软雅黑」`C:\Windows\Fonts\msyh.ttc`，
//! 它是 TTC，取第 0 号字面即雅黑常规）。这里把它插到 `Proportional` 与 `Monospace`
//! 两个族的首位，后面仍排着 egui 自带的字体和 `system_fonts` 的按需回退，
//! 所以缺的字（生僻字、emoji、符号）照样能显示。
//!
//! 用哪一套可以由「界面设置」里的字体下拉框换（`UI_FONTS`），换完重新 `install` 一次即可。
//! 下拉框里没有满意的，可以把 `ui_font` 直接写成字体文件路径（绝对路径，或相对程序目录），
//! 常见用法是给没装华文宋体的机器指定一份自备的宋体。
//!
//! 另外补一样系统里绝对没有的东西：码表自带的字根字体，它把字根画在私用区
//! （U+E000 段），系统字体不会覆盖这些码位。

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};

use crate::config::{self, Config};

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
    preset(key).unwrap_or(&UI_FONTS[0])
}

/// 按 key 找预设（大小写不敏感，手改配置常敲成 `MSYH`）；
/// 认不出的返回 None，那串值就按字体文件路径处理。
fn preset(key: &str) -> Option<&'static UiFont> {
    let k = key.trim();
    UI_FONTS.iter().find(|f| f.key.eq_ignore_ascii_case(k))
}

/// `ui_font` 填的是不是预设 key；false 表示它被当成字体文件路径。
pub fn is_preset(spec: &str) -> bool {
    preset(spec).is_some()
}

/// key / 路径 → 下拉框里显示的名字（认不出就退回默认字体的名字）。
pub fn label_of(spec: &str) -> String {
    if let Some(f) = preset(spec) {
        return f.label.to_owned();
    }
    let s = spec.trim();
    if s.is_empty() {
        return entry(DEFAULT_KEY).label.to_owned();
    }
    let path = config::resolve_path(s);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| s.to_owned());
    format!("自定义：{name}")
}

/// 自定义字体路径读不到时给「界面设置」一句提示；预设缺文件是正常回退，不吵。
pub fn check(spec: &str) -> Option<String> {
    // 预设、空串（= 用默认字体）都不提示。
    if spec.trim().is_empty() || is_preset(spec) {
        return None;
    }
    let path = config::resolve_path(spec);
    if std::fs::read(&path).is_ok() {
        None
    } else {
        Some(format!("读不到字体：{}", path.display()))
    }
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

/// 把 `ui_font` 的取值解析成「字体键 + 字体字节」。
///
/// 预设 key 走候选文件名表；认不出的值当字体文件路径读（绝对路径，或相对程序目录，
/// 跟 config 里别的路径一个规矩）；空串 = 默认字体。读不到就是 `None`，交给调用方回退。
fn resolve_ui_font(spec: &str) -> (String, Option<Vec<u8>>) {
    let pick = spec.trim();
    match preset(pick) {
        Some(f) => (format!("ui:{}", f.key), system_font(f.files)),
        None if !pick.is_empty() => (
            "ui:custom".to_owned(),
            std::fs::read(config::resolve_path(pick)).ok(),
        ),
        None => (
            format!("ui:{}", DEFAULT_KEY),
            system_font(entry(DEFAULT_KEY).files),
        ),
    }
}

/// 在后台线程选字体、读文件并组装字体定义；不碰 egui 上下文，可以和创建窗口并行。
pub fn prepare(cfg: &Config, ui_font: &str) -> FontDefinitions {
    let mut fd = FontDefinitions::default();

    // 关掉了 eframe 的 default_fonts（省 660KB，内置那几套字体我们一个都用不上），
    // 此时 families 是空的：先给两个族占位，否则下面 get_mut 取不到，字体插不进去。
    fd.families.entry(FontFamily::Proportional).or_default();
    fd.families.entry(FontFamily::Monospace).or_default();

    // 界面字体：先按选中的找，找不到退回默认那套，别让中文整片变豆腐块。
    let (font_key, bytes) = resolve_ui_font(ui_font);
    let bytes = bytes.or_else(|| system_font(entry(DEFAULT_KEY).files));
    if let Some(bytes) = bytes {
        fd.font_data.insert(font_key.clone(), Arc::new(FontData::from_owned(bytes)));
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fd.families.get_mut(&fam) {
                list.insert(0, font_key.clone());
            }
        }
    }

    // 生僻字兜底：CJK 扩展区（U+20000 以上）的字，微软雅黑 / 宋体 / 黑体这些
    // **一个都不含**，只有「宋体-扩展」系列有。两个文件覆盖的区**完全不重叠**，
    // 必须都挂，少一个就有一大批字变成方块：
    //
    // - `simsunb.ttf`  宋体-扩展    21MB，ExtB/C/D/E/F 共 6 万字形（U+255D0 𥗐 在这里）
    // - `SimsunExtG.ttf` 宋体-扩展G 3.5MB，ExtG/H 共 9 千字形
    //
    // 都挂在两族字体链的**最末尾**：常用字仍走界面字体，碰到扩展区才轮到它们。
    //
    // 注意别把 `simsunb.ttf` 挪到前面当界面字体用（有人看名字以为是「宋体的加强版」）：
    // 它 6 万个字形全在 U+20000 以上，基本区 499 个常用字覆盖 **0** 个，放前面整屏豆腐块。
    let mut ext_keys: Vec<String> = Vec::new();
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
        ext_keys.push(key);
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
        // 勾了「字根字体回退」（`[roots] fallback = true`）就接上与汉字列**同一条**链：
        // 界面字体后面再挂扩展区那两套，扩展 A/B 区的字根字也能显示。
        let mut chain = vec![key.clone(), font_key.clone()];
        if cfg.roots_fallback {
            chain.extend(ext_keys.iter().cloned());
        }
        fd.families
            .insert(FontFamily::Name(Arc::from(key.as_str())), chain);
    }

    fd
}

/// 把后台准备好的字体定义装进 egui（只在 UI 线程调用）。
pub fn install_prepared(ctx: &Context, fd: FontDefinitions) {
    ctx.set_fonts(fd);
}

/// 同步准备并安装（改字体/改配置后的重载用）。
pub fn install(ctx: &Context, cfg: &Config, ui_font: &str) {
    install_prepared(ctx, prepare(cfg, ui_font));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_keys_are_recognized() {
        assert!(is_preset("msyh"));
        assert!(is_preset(" simsun "));
        // 手改配置常敲大写。
        assert!(is_preset("MSYH"));
        assert!(!is_preset("STSONG.TTF"));
        assert!(!is_preset(""));
    }

    #[test]
    fn label_of_preset_and_path() {
        assert_eq!(label_of("msyh"), "微软雅黑");
        assert_eq!(label_of(""), default_label());
        assert_eq!(
            label_of(r"C:\Windows\Fonts\simkai.ttf"),
            "自定义：simkai.ttf"
        );
        // 相对程序目录的写法也认，显示的是文件名。
        assert_eq!(label_of(r"\data\华文宋体.ttf"), "自定义：华文宋体.ttf");
    }

    fn default_label() -> String {
        entry(DEFAULT_KEY).label.to_owned()
    }

    #[test]
    fn check_flags_missing_file() {
        // 预设缺文件走静默回退，不提示。
        assert_eq!(check("simsun"), None);
        // 空串 = 用默认字体，也不提示。
        assert_eq!(check("  "), None);
        // 自定义路径读不到要说话。
        let warn = check(r"Z:\nope\不存在.ttf").expect("应当报读不到");
        assert!(warn.contains("不存在.ttf"), "提示里要有文件名：{warn}");
    }

    #[test]
    fn check_accepts_existing_file() {
        // 用系统里一定有的字体当样本，没有就跳过（非 Windows 环境）。
        let p = r"C:\Windows\Fonts\msyh.ttc";
        if std::path::Path::new(p).exists() {
            assert_eq!(check(p), None);
        }
    }

    #[test]
    fn custom_path_reads_whole_file() {
        // 楷体是裸 Windows 也带的，拿它当「自备宋体」的替身。
        let p = r"C:\Windows\Fonts\simkai.ttf";
        if !std::path::Path::new(p).exists() {
            return;
        }
        let (key, bytes) = resolve_ui_font(p);
        assert_eq!(key, "ui:custom");
        let bytes = bytes.expect("自定义路径应当读到字体数据");
        let size = std::fs::metadata(p).expect("stat").len() as usize;
        assert_eq!(bytes.len(), size, "读到的字节数应等于文件大小");
    }

    #[test]
    fn unknown_spec_falls_back_to_none() {
        // 既不是预设、文件也读不到 → 返回 None，由 install 退回默认字体。
        let (key, bytes) = resolve_ui_font(r"Z:\nope\不存在.ttf");
        assert_eq!(key, "ui:custom");
        assert!(bytes.is_none());
        // 预设 key 走候选表，键名带 `ui:` 前缀的仍是预设本身。
        let (key, _) = resolve_ui_font("simhei");
        assert_eq!(key, "ui:simhei");
    }
}

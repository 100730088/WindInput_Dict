//! 字体注册。
//!
//! 界面正文、汉字、拼音统一用一套系统字体（默认「微软雅黑」`C:\Windows\Fonts\msyh.ttc`，
//! 它是 TTC，取第 0 号字面即雅黑常规）。这里把它插到 `Proportional` 与 `Monospace`
//! 两个族的首位；CJK 扩展区（U+20000 以上）与 emoji 由 [`LazyFallbackFonts`]
//! 在真正遇到该字符时才按需映射，启动时不碰那几十 MB 的扩展字体。
//!
//! 用哪一套可以由「界面设置」里的字体下拉框换（`UI_FONTS`），换完重新 `install` 一次即可。
//! 下拉框里没有满意的，可以把 `ui_font` 直接写成字体文件路径（绝对路径，或相对程序目录），
//! 常见用法是给没装华文宋体的机器指定一份自备的宋体。
//!
//! 另外补一样系统里绝对没有的东西：码表自带的字根字体，它把字根画在私用区
//! （U+E000 段），系统字体不会覆盖这些码位。
//!
//! 所有字体文件都用 `memmap2::Mmap` 只读映射（不整份读进堆）：字形表由系统按需换页，
//! 工作集里只计入实际读到的字形页，余下几十 MB 的字体文件不占内存。

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui::epaint::text::{
    FallbackRequest, FontInsert, FontPriority, FontProvider, InsertFontFamily,
};
use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use skrifa::MetadataProvider as _;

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
    if std::fs::File::open(&path).is_ok() {
        None
    } else {
        Some(format!("读不到字体：{}", path.display()))
    }
}

/// 进程内字体映射缓存：同一路径只映射一次，复用同一个 `Arc<FontData>`。
///
/// 设置窗反复「应用 / 保存并重载」会重新 `prepare()`，若每次都新建 mmap，
/// `ctx.set_fonts` 比较 `FontDefinitions` 时 `Arc::ptr_eq` 不成立，就会逐字节扫整份
/// 字体（如 18.8 MB 的 msyh.ttc）并重建字形图集。复用同一 `Arc` 后直接短路。
/// Windows 上已映射文件无法被覆盖，所以缓存整个进程生命周期有效。
static MAPPED: OnceLock<Mutex<HashMap<(PathBuf, u32), Arc<FontData>>>> = OnceLock::new();

/// 只读映射字体文件（带缓存），交给 egui 的 `FontData::from_blob`。
///
/// 映射后不拷贝文件内容，只有光栅化真正访问到的字形页才会被换入并计入工作集；
/// TTC 的字面序号由 `index` 指定。
fn map_font(path: impl AsRef<std::path::Path>, index: u32) -> Option<Arc<FontData>> {
    let path = path.as_ref();
    let cache = MAPPED.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(font) = guard.get(&(path.to_path_buf(), index)) {
        return Some(Arc::clone(font));
    }
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: 只读映射；映射期间不修改字体文件，Windows 也禁止截断已映射的文件。
    let mapped = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    let font = Arc::new(FontData::from_blob(Arc::new(mapped), index));
    guard.insert((path.to_path_buf(), index), Arc::clone(&font));
    Some(font)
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

/// 从 Windows 字体目录里找第一个存在的文件路径（也接受绝对路径，方便指定自定义字体）。
fn system_font_path(names: &[&str]) -> Option<PathBuf> {
    for name in names {
        let p = std::path::Path::new(name);
        if p.is_absolute() && p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    let mut dirs = vec![PathBuf::from(r"C:\Windows\Fonts")];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        dirs.push(std::path::Path::new(&local).join(r"Microsoft\Windows\Fonts"));
    }
    for dir in dirs {
        for name in names {
            let path = dir.join(name);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

/// 找到候选字体文件并映射。
fn system_font(names: &[&str]) -> Option<Arc<FontData>> {
    map_font(system_font_path(names)?, 0)
}

/// 生僻字 / emoji 的按需回退字体提供者。
///
/// egui 只在已装字体都缺某个字符时才问到这里，此时按 `cmap` 挑出真正覆盖该字的
/// 那一份字体映射（由 `map_font` 缓存）；启动阶段完全不打开 `simsunb.ttf`（21 MB）等大文件。
pub struct LazyFallbackFonts {
    candidates: OnceLock<Vec<(&'static str, &'static str, PathBuf)>>,
}

impl Default for LazyFallbackFonts {
    fn default() -> Self {
        Self {
            candidates: OnceLock::new(),
        }
    }
}

impl LazyFallbackFonts {
    fn candidates(&self) -> &[(&'static str, &'static str, PathBuf)] {
        self.candidates.get_or_init(|| {
            // (文件名, 字体键, 实际路径)；按优先级排列。
            const LIST: &[(&str, &str)] = &[
                ("simsunb.ttf", "ui:ext:simsunb.ttf"),
                ("SimSun-ExtB.ttf", "ui:ext:SimSun-ExtB.ttf"),
                ("SimsunExtG.ttf", "ui:ext:SimsunExtG.ttf"),
                ("SimSun-ExtG.ttf", "ui:ext:SimSun-ExtG.ttf"),
                ("seguiemj.ttf", "ui:emoji:seguiemj.ttf"),
                ("seguisym.ttf", "ui:sym:seguisym.ttf"),
            ];
            LIST.iter()
                .filter_map(|&(file, key)| {
                    system_font_path(&[file]).map(|path| (file, key, path))
                })
                .collect()
        })
    }

}

impl FontProvider for LazyFallbackFonts {
    fn font_for(&self, request: &FallbackRequest<'_>) -> Option<FontInsert> {
        let ch = request.cluster.chars().next()?;
        let cp = ch as u32;
        // 基本汉字/拉丁/常用标点由界面字体覆盖；只为 CJK 扩展区与 emoji/符号区兜底。
        if cp < 0x20000 && !(0x1F000..=0x1FAFF).contains(&cp) && !(0x2600..=0x27BF).contains(&cp) {
            return None;
        }
        for &(_file, key, ref path) in self.candidates() {
            let Some(font) = map_font(path, 0) else {
                continue;
            };
            let Ok(face) = skrifa::FontRef::from_index(font.bytes(), 0) else {
                continue;
            };
            if face.charmap().map(ch).is_none() {
                continue;
            }
            return Some(FontInsert {
                name: key.to_owned(),
                data: (*font).clone(),
                families: vec![InsertFontFamily {
                    family: (*request.family).clone(),
                    priority: FontPriority::Lowest,
                }],
            });
        }
        None
    }
}

/// 安装按需回退字体提供者（只在启动时调一次；不会随 `set_fonts` 丢失）。
pub fn install_fallback_provider(ctx: &Context) {
    ctx.add_font_provider(Arc::new(LazyFallbackFonts::default()));
}

/// 把 `ui_font` 的取值解析成「字体键 + 映射好的字体」。
///
/// 预设 key 走候选文件名表；认不出的值当字体文件路径读（绝对路径，或相对程序目录，
/// 跟 config 里别的路径一个规矩）；空串 = 默认字体。读不到就是 `None`，交给调用方回退。
fn resolve_ui_font(spec: &str) -> (String, Option<Arc<FontData>>) {
    let pick = spec.trim();
    match preset(pick) {
        Some(f) => (format!("ui:{}", f.key), system_font(f.files)),
        None if !pick.is_empty() => {
            ("ui:custom".to_owned(), map_font(&config::resolve_path(pick), 0))
        }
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
    let (font_key, ui_data) = resolve_ui_font(ui_font);
    let font = ui_data.or_else(|| system_font(entry(DEFAULT_KEY).files));
    if let Some(font) = font {
        fd.font_data.insert(font_key.clone(), font);
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fd.families.get_mut(&fam) {
                list.insert(0, font_key.clone());
            }
        }
    }

    // 生僻字（CJK 扩展区 U+20000 以上）与 emoji 不在这里预挂：
    // 交给 LazyFallbackFonts 在真正遇到该字符时才按 cmap 映射对应的字体。
    // 注意别把 `simsunb.ttf` 当界面字体用：它 6 万个字形全在 U+20000 以上，
    // 基本区 499 个常用字覆盖 0 个，放前面整屏豆腐块。

    let mut seen = BTreeSet::new();
    for sc in &cfg.schemas {
        let fam = sc.font_family.trim();
        if fam.is_empty() || !seen.insert(fam.to_owned()) {
            continue;
        }
        let Some(font) = map_font(&sc.font_path, 0) else {
            continue;
        };
        let key = family_key(fam);
        fd.font_data.insert(key.clone(), font);
        // 字根字体只有私用区字形，兜底接界面字体，普通字不会变豆腐块。
        // 勾了「字根字体回退」（`[roots] fallback = true`）就接上与汉字列**同一条**链；
        // 扩展区缺字由 LazyFallbackFonts 按需补上。
        let chain = vec![key.clone(), font_key.clone()];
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
    fn custom_path_maps_whole_file() {
        // 楷体是裸 Windows 也带的，拿它当「自备宋体」的替身。
        let p = r"C:\Windows\Fonts\simkai.ttf";
        if !std::path::Path::new(p).exists() {
            return;
        }
        let (key, font) = resolve_ui_font(p);
        assert_eq!(key, "ui:custom");
        let font = font.expect("自定义路径应当映射到字体数据");
        let size = std::fs::metadata(p).expect("stat").len() as usize;
        let bytes = font.bytes();
        assert_eq!(bytes.len(), size, "映射长度应等于文件大小");
        assert_eq!(&bytes[0..4], b"\x00\x01\x00\x00", "应映射到 TTF 头");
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

    #[test]
    fn lazy_fallback_maps_only_for_ext_and_emoji() {
        let provider = LazyFallbackFonts::default();
        let ask = |c: char| {
            provider.font_for(&FallbackRequest {
                cluster: &c.to_string(),
                family: &FontFamily::Proportional,
            })
        };
        // 基本区汉字不触发扩展字体映射。
        assert!(ask('工').is_none());
        // CJK 扩展 B 的 𥗐（U+255D0）命中 simsunb.ttf。
        let ext = ask('\u{255D0}').expect("扩展区字应命中 simsunb");
        assert_eq!(ext.name, "ui:ext:simsunb.ttf");
        assert!(skrifa::FontRef::from_index(ext.data.bytes(), 0)
            .unwrap()
            .charmap()
            .map('\u{255D0}')
            .is_some());
        // emoji 命中 seguiemj.ttf（有该文件时）。
        if system_font_path(&["seguiemj.ttf"]).is_some() {
            let emoji = ask('😀').expect("emoji 应命中 seguiemj");
            assert_eq!(emoji.name, "ui:emoji:seguiemj.ttf");
        }
    }

    #[test]
    fn prepare_reuses_mapped_fonts() {
        let cfg = Config::default();
        let a = prepare(&cfg, "msyh");
        let b = prepare(&cfg, "msyh");
        assert_eq!(a, b, "相同配置应得到相等的 FontDefinitions");
        assert!(!a.font_data.is_empty());
        for (key, font) in &a.font_data {
            assert!(
                Arc::ptr_eq(font, &b.font_data[key]),
                "{key} 应复用同一个 Arc，让 set_fonts 的 Arc::ptr_eq 短路"
            );
        }
    }
}

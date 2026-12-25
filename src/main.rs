//! WindInput_Dict：五笔编码 / 汉字 / 拼音 / Unicode 反查小工具（egui 版）。
//!
//! 无边框透明窗 + 自绘标题栏（左汉堡菜单、中搜索框、右置顶键与关闭键）。
//! 标题栏、搜索框都是 `interact` + `painter` 手绘，输入框本体 `frame(false)`；
//! 配色用 slate 色板 + 固定 `#22262F` 深色标题栏，通过 `apply_look` 一次性写进 `Visuals`，
//! 让菜单/光标/选区这些原生细节也跟着走。
//!
//! 「界面设置」「路径设置」「帮助」都开独立的立即 viewport（真·另一个窗口，不受主窗宽度限制），
//! 里面同样自绘圆角卡片 + 标题条。

#![windows_subsystem = "windows"]

mod fonts;
mod icon_data;

// Windows 专用：去掉无边框窗顶部那 1px 深色非客户区（winit 为露投影留的）。
#[cfg(windows)]
mod win_edge;

mod config;
mod engine;

use std::path::PathBuf;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Event, FontFamily, FontId, Layout, RichText, Sense,
    Stroke, TextEdit, UiBuilder, Vec2, ViewportCommand, WindowLevel, pos2, vec2,
};
use engine::{Engine, ResultRow};

const PAD_X: f32 = 8.0;
/// 右内边距：0 = 最后一列直接顶到窗口右边（左边仍留 `PAD_X`）。
const PAD_R: f32 = 0.0;
/// 汉字/拼音块与码表列之间的间距：0 = 紧贴（拼音列右边就是五笔列）。
const GAP_W: f32 = 0.0;
/// 标题栏高度：搜索框 28 高，上下各留 3px。
const TITLE_H: f32 = 34.0;
const HEAD_H: f32 = 22.0;
/// 标题栏里三个控件（菜单键、搜索框、置顶键、关闭键）的高度：34 高的栏里上下各余 3。
const BAR_CTL_H: f32 = 28.0;
/// 搜索框与右侧置顶键之间的距离（20 → 30 → 40 → 50）。
const BAR_GAP: f32 = 50.0;
/// 搜索框与左侧菜单键之间的距离（20 → 30）。
const BAR_GAP_L: f32 = 30.0;
/// 置顶键的宽度，与菜单键/关闭键一致。
const TOP_BTN_W: f32 = 34.0;
/// 行高：40 → 42 → 44 → 46 → 48（字号 +1 后再加 2，字根底离分隔线仍有 3px）。
const ROW_H: f32 = 48.0;
const LINE_H: f32 = 1.0;
/// 主窗圆角（照 Symbol 那种小圆角）。
const WIN_RADIUS: u8 = 2;
const DIALOG_RADIUS: u8 = 6;
const DIALOG_TITLE_H: f32 = 34.0;
const DIALOG_PAD: f32 = 14.0;
const FIELD_LABEL_W: f32 = 104.0;
const FIELD_H: f32 = 26.0;
const BROWSE_W: f32 = 56.0;

/// 结果列表字号：汉字/拼音由「反查设置」决定（见 `App::hanzi_size` / `pinyin_size`）。
/// 汉字下面那行 U+XXXX：12 → 11（比汉字小一档，够看就行）。
const UNICODE_SIZE: f32 = 12.0;
const CODE_SIZE: f32 = 16.0;
const ROOTS_SIZE: f32 = 18.0;
/// 界面文字（搜索框、菜单、设置窗）：上一版 13 / 11.5，本版 +1。
const SEARCH_SIZE: f32 = 14.0;
const UI_SIZE: f32 = 14.0;
/// 表头（汉字/拼音/五笔86…那一行）：12 → 13。
const HEADER_SIZE: f32 = 13.0;
/// 菜单条目：图标格左边距、格宽、格与文字的间距。
const MENU_ICON_X: f32 = 10.0;
const MENU_ICON_W: f32 = 20.0;
const MENU_ICON_GAP: f32 = 6.0;
/// 汉字与 Unicode 之间、码与字根之间的行距。
const GLYPH_GAP: f32 = 1.0;
const CODE_GAP: f32 = 3.0;
/// 码单元格里：负数＝整块往下（正数往上）。字根底离下面的分隔线刚好 4px。
/// 编码与字根左对齐后再右移一个空格，位移量在 `table()` 里按字体实测。
const ROOTS_LIFT: f32 = -1.0;
/// 菜单展开时至少留 3 行，否则 1 行的小窗装不下菜单（菜单要 ~130px 高）。
const MENU_MIN_ROWS: i32 = 3;
/// 菜单展开时的窗口高度下限（含标题栏）。
///
/// 菜单本体实测约 165 点高、从标题栏下面开始铺，所以整个窗口至少 ~200 点；
/// 取 208 留一圈余量。**不能只靠「撑到 3 行」**：行高随字号走，字号调小或
/// 注释模式只查到一条结果时，3 行也才 100 点出头，菜单照样会被窗口下沿裁掉。
const MENU_MIN_H: f32 = 208.0;

/// 注释模式（点放大镜切换）：只显示两列——「字符/编码」与「注释」。
/// 行高不固定，按内容量出来（见 `measure_dict_rows`）。
const DICT_ROW_MIN_H: f32 = 40.0;
/// 第一列里的左右内边距。
const DICT_PAD_X: f32 = 8.0;
/// 同一个词条下、换一份词库时多留的空隙（来源分块）。
const DICT_FROM_GAP: f32 = 4.0;
/// 注释模式行内文字的上/下边距。
const DICT_TEXT_TOP: f32 = 7.0;
const DICT_TEXT_BOTTOM: f32 = 7.0;
/// 来源标签 `[词库名]` 的颜色（用户指定 #CD853F）。
const DICT_FROM_COLOR: Color32 = Color32::from_rgb(0xCD, 0x85, 0x3F);
/// 注释模式两列的字号不在这里写死：由「注释设置」窗（config.toml 的
/// `keyword_size` / `comment_size`）决定，见 `App::dict_word_size` / `dict_text_size`。
/// 只有关键字下面那行编码小字是固定比例（比关键字小 3px，太大会抢戏）。
const DICT_CODE_SIZE: f32 = 12.0;
/// 注释段内最多折几行（各来源块合计；超出的由「…」收尾）。
/// 行高会跟着实际行数长，这里只防极端长文本把窗口撑爆。
const DICT_TEXT_ROWS: usize = 12;
/// 一条结果最多占多高（超过就截断，保证一行不会顶满整屏）。
const DICT_ROW_MAX_H: f32 = 240.0;
/// 注释模式一屏最多显示几行（窗口高度有限，再多窗口会窜出屏幕）。
const DICT_MAX_ROWS: i32 = 8;
/// 注释模式一次最多取几条（够翻几页，多余靠 scroll 看）。
const DICT_FETCH_MAX: usize = 200;
/// 「注释列宽」写成 0 时用的默认宽度（窗口宽度 = 关键字列 + 注释列）。
const DICT_TEXT_DEFAULT_W: f32 = 380.0;
/// 注释模式一条结果里最多显示几份词库的释义（多了就滚动/翻页看）。
const DICT_MAX_FROM: usize = 6;

const UI_SETTINGS_W: f32 = 330.0;
/// 设置窗摆放时至少离屏幕上沿这么远（不是坐标，是留边）。
const DIALOG_EDGE: f32 = 32.0;
/// 字体下拉列表最多显示多高（8 项刚好放完，再多也滚）。
const FONT_POPUP_MAX_H: f32 = 214.0;
/// 选「自定义」时多出来的那行字体路径（窗口和卡片一起长这么高）。
const CUSTOM_FONT_ROW_H: f32 = 46.0;
const PATH_W: f32 = 700.0;
/// 「注释设置」窗：内容比「反查设置」少，窗口也小一些。
const DICT_SET_W: f32 = 700.0;
/// 卡片之间的竖直间距（与卡片区内 `item_spacing.y` 一致）。
const CARD_GAP: f32 = 6.0;
/// 卡片区高度 = 正好放下三张词库卡片（多出来的在里面滚）。
const DICT_CARDS_VISIBLE: f32 = 3.0;
/// 帮助窗：只讲怎么用，正文按小节排，内容超出就滚动（不放宽窗口）。
const HELP_W: f32 = 528.0;
const HELP_H: f32 = 556.0;

fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// 配色照 Dict 原本那一套（windui 的 slate 调色板），不是 egui 默认、也不是 Symbol 的。
/// 标题栏跟着主题走：深色下 `#22262F` 配白字，浅色下 `#F1F5F9` 配深字。
struct Pal {
    bg: Color32,
    surface: Color32,
    surface_alt: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    /// 强调色当前景用：暗色下 accent 向白提亮 35%，浅色下就是 accent 本身。
    accent_text: Color32,
    border: Color32,
    divider: Color32,
    danger: Color32,
    title: Color32,
    /// 标题栏上的字与线（深色白字、浅色深字）。
    on_title: Color32,
}

fn pal(dark: bool) -> Pal {
    if dark {
        Pal {
            bg: c(0x0F172A),
            surface: c(0x1E293B),
            surface_alt: c(0x273449),
            text: c(0xF1F5F9),
            muted: c(0x94A3B8),
            accent: c(0x2563EB),
            accent_text: c(0x859AF2),
            border: c(0x3B4A61),
            divider: c(0x2E3B50),
            danger: c(0xDC2626),
            title: c(0x22262F),
            on_title: Color32::WHITE,
        }
    } else {
        Pal {
            bg: c(0xF8FAFC),
            surface: c(0xFFFFFF),
            surface_alt: c(0xF1F5F9),
            text: c(0x0F172A),
            muted: c(0x475569),
            accent: c(0x2563EB),
            accent_text: c(0x2563EB),
            border: c(0xCBD5E1),
            divider: c(0xE2E8F0),
            danger: c(0xDC2626),
            // 浅色标题栏：比表头那条 surface_alt 再深一点，否则标题条和表头糊成一片。
            title: c(0xE9EFF6),
            on_title: c(0x0F172A),
        }
    }
}

/// 标题栏上的悬停叠层：深色加白 7%，浅色加黑 6%（否则白底上白叠层看不见）。
fn title_hover(dark: bool) -> Color32 {
    if dark {
        Color32::from_white_alpha(18)
    } else {
        Color32::from_black_alpha(15)
    }
}

/// 置顶键打开时的淡底：accent `#2563EB` 压到很低的不透明度，深色下更亮一点。
fn accent_soft(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgba_unmultiplied(0x3B, 0x82, 0xF6, 40)
    } else {
        Color32::from_rgba_unmultiplied(0x25, 0x63, 0xEB, 26)
    }
}

/// 深色主题下置顶键「已激活」的颜色（用户指定 `#D3D4D5`，不铺底）。
const ON_TOP_DARK: Color32 = Color32::from_rgb(0xD3, 0xD4, 0xD5);

struct Columns {
    names: Vec<String>,
    widths: Vec<f32>,
    /// 每列是否显示（反查设置里的「显示」勾选框，默认全勾）。
    show: Vec<bool>,
    /// 汉字列宽与是否显示（反查设置里可改）。
    hanzi_w: f32,
    hanzi_show: bool,
    /// 拼音列宽（反查设置里可改）。
    pinyin_w: f32,
    /// 拼音列是否显示。
    pinyin_show: bool,
}

impl Columns {
    fn from_config(cfg: &config::Config) -> Self {
        Self {
            names: cfg.column_names(),
            widths: cfg.column_widths().into_iter().map(|w| w as f32).collect(),
            show: cfg.schemas.iter().map(|s| s.show).collect(),
            hanzi_w: cfg.hanzi_width as f32,
            hanzi_show: cfg.hanzi_show,
            pinyin_w: cfg.pinyin_width as f32,
            pinyin_show: cfg.pinyin_show,
        }
    }

    fn visible(&self, i: usize) -> bool {
        self.show.get(i).copied().unwrap_or(false)
    }

    /// 汉字块占多宽：不显示就是 0。
    fn hanzi_block(&self) -> f32 {
        if self.hanzi_show { self.hanzi_w } else { 0.0 }
    }

    /// 拼音列左边界（汉字列藏了就跟左内边距对齐）。
    fn pinyin_x(&self) -> f32 {
        PAD_X + self.hanzi_block()
    }

    /// 汉字 + 拼音那一块占多宽（含与码表列之间的间距；两块都藏了就是 0）。
    fn front_block(&self) -> f32 {
        let mut w = self.hanzi_block();
        if self.pinyin_show {
            w += self.pinyin_w;
        }
        if w > 0.0 { w + GAP_W } else { 0.0 }
    }

    /// 右边距由 `PAD_R` 单独控制（当前 0，最后一列顶到窗口右边）。
    fn window_width(&self) -> f32 {
        let sum: f32 = self
            .widths
            .iter()
            .enumerate()
            .filter(|(i, _)| self.visible(*i))
            .map(|(_, w)| *w)
            .sum();
        PAD_X + self.front_block() + sum + PAD_R
    }

    /// 第 i 列的左边界：只把「显示中」的前列宽度算进来。
    fn x_of(&self, i: usize) -> f32 {
        let sum: f32 = self
            .widths
            .iter()
            .enumerate()
            .take(i)
            .filter(|(j, _)| self.visible(*j))
            .map(|(_, w)| *w)
            .sum();
        PAD_X + self.front_block() + sum
    }
}

/// 注释模式第一列（词条 / 编码）的排版：可折行，且**每一折行都居中**。
///
/// 用 `LayoutJob::halign = Center`：这时 galley 的 `rect.center().x == 0`，
/// 按列中心定位即可；单纯按 galley 宽度算 x 只会让整块居中，行内仍是左对齐。
fn dict_centered_job(text: &str, font: FontId, color: Color32, max_width: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat { font_id: font, color, ..Default::default() },
    );
    // 中文没有空格，不 break_anywhere 就整串不折行；英文按词折行即可。
    let has_cjk = text.chars().any(|c| !c.is_ascii());
    job.wrap = egui::text::TextWrapping {
        max_width,
        max_rows: usize::MAX,
        break_anywhere: has_cjk,
        overflow_character: None,
    };
    job.halign = Align::Center;
    job
}

/// 按「列中心 x」落一个居中的 galley（配合 `dict_centered_job`）。
fn draw_centered(painter: &egui::Painter, center_x: f32, top_y: f32, job: egui::text::LayoutJob) {
    let g = painter.layout_job(job);
    // halign=Center 时 galley 以 x=0 为中心向外展开。
    painter.galley(pos2(center_x, top_y), g, Color32::PLACEHOLDER);
}

/// 匹配方式下拉：「精确匹配 / 开头匹配 / 模糊匹配」。
///
/// 用 ComboBox 而不是手写弹层：三项都是文字选项，下拉原生控件最省事，
/// 主题色由 `apply_look` 统一写进 Visuals，样子跟其它控件一致。
fn match_mode_row(ui: &mut egui::Ui, label: &str, value: &mut config::MatchMode) -> bool {
    let muted = ui.visuals().weak_text_color();
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        label_cell(ui, label, muted);
        egui::ComboBox::from_id_salt(("match_mode", label))
            .selected_text(RichText::new(value.label()).size(UI_SIZE))
            .width(150.0)
            .show_ui(ui, |ui| {
                for m in [
                    config::MatchMode::Exact,
                    config::MatchMode::Prefix,
                    config::MatchMode::Fuzzy,
                ] {
                    if ui
                        .selectable_label(*value == m, RichText::new(m.label()).size(UI_SIZE))
                        .clicked()
                    {
                        *value = m;
                        changed = true;
                    }
                }
            });
    });
    changed
}

/// 一张词库卡片的高度：「词库名」行 + 「词库路径」行 + 上下内边距。
///
/// 卡片区「正好放三张」的高度、设置窗总高都靠它算，两边改一处就同步。
fn card_h() -> f32 {
    // 两行输入 + 行距 6 + 上下内边距 12 + 边框 2
    FIELD_H * 2.0 + 6.0 + 12.0 + 2.0
}



/// 码表卡片的高度：列名 / 字根路径 / 字体路径 / 字体家族名，四行。
fn card_h2() -> f32 {
    // 四行输入 + 三个行距 6 + 上下内边距 12 + 边框 2
    FIELD_H * 4.0 + 6.0 * 3.0 + 12.0 + 2.0
}

fn window_height(rows: i32, pitch: f32) -> f32 {
    TITLE_H + HEAD_H + rows.clamp(1, 10) as f32 * pitch + LINE_H
}

/// 注释模式的基准窗口高度（还没拿到实测行高时用，比如启动定位）。
///
/// 结构与字根模式一致：标题栏 + 表头 + 若干行（每行含底部分隔线）+ 最后一条分隔线。
fn dict_window_height(rows: i32) -> f32 {
    TITLE_H + HEAD_H + rows.clamp(1, 10) as f32 * (DICT_ROW_MIN_H + LINE_H) + LINE_H
}

/// 注释模式一块释义的排版：`[词库名]` 用 #CD853F，紧跟正文用正文色，
/// 整块按 `max_width` 折行、最多 `DICT_TEXT_ROWS` 行、超出补「…」。
///
/// 标签与正文放在同一个 `LayoutJob` 里（两段 section），这样标签换行也不会把正文挤到下一行开头。
fn dict_block_job(
    from: &str,
    text: &str,
    max_width: f32,
    size: f32,
    text_color: Color32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let font = FontId::proportional(size);
    job.append(
        &format!("[{from}]"),
        0.0,
        egui::TextFormat { font_id: font.clone(), color: DICT_FROM_COLOR, ..Default::default() },
    );
    if !text.trim().is_empty() {
        job.append(
            text,
            0.0,
            egui::TextFormat { font_id: font, color: text_color, ..Default::default() },
        );
    }
    job.wrap = egui::text::TextWrapping {
        max_width,
        max_rows: DICT_TEXT_ROWS,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    job
}

/// config.toml 优先取 exe 同目录（`target\release` 里已经有 data 与 config.toml，
/// 这样 data 的 `\data\…` 相对路径就能自己找到），没有就退回正式工程目录。
fn config_path() -> PathBuf {
    let local = config::base_dir().join("config.toml");
    if local.exists() {
        local
    } else {
        PathBuf::from(r"D:\CodeBuddy\WindInput_Dict\Releases\config.toml")
    }
}

/// 按文件原样读一份（路径还是 `\data\…` 这种相对写法），设置窗显示、保存都用它。
fn read_raw() -> config::Config {
    let text = std::fs::read_to_string(config_path()).unwrap_or_default();
    if text.trim().is_empty() {
        config::Config::default()
    } else {
        config::Config::parse(&text)
    }
}

/// 把相对路径按程序目录展开，得到引擎与字体真正要打开的那份。
fn resolved(raw: &config::Config) -> config::Config {
    let abs = |s: &str| config::resolve_path(s).to_string_lossy().into_owned();
    let mut cfg = raw.clone();
    cfg.pinyin_path = abs(&cfg.pinyin_path);
    for sc in &mut cfg.schemas {
        sc.spelling_path = abs(&sc.spelling_path);
        sc.font_path = abs(&sc.font_path);
    }
    for cc in &mut cfg.comments {
        cc.path = abs(&cc.path);
    }
    cfg.ensure_font_families();
    cfg
}

/// 启动模式：`--mode dict` 直接进注释模式（排障/截图用），其余一律字根模式。
/// 启动参数解析结果：查什么词、开在哪个模式。
struct BootArgs {
    query: String,
    mode: Mode,
}

/// 解析启动参数。
///
/// **位置参数：第一个是词，第二个是模式。**
/// ```text
/// WindInput_Dict.exe                    → 反查模式，空查询
/// WindInput_Dict.exe apple              → 反查模式，查 apple
/// WindInput_Dict.exe apple DICT         → 注释模式，查 apple
/// WindInput_Dict.exe apple roots        → 反查模式，查 apple
/// ```
/// 模式那一格只认 `DICT` / `roots`（不分大小写）；认不出来就按「词」处理，
/// 几个词会用空格拼起来查（兼容 `xxx kkkk` 这种老写法）。
///
/// 另外 `--query 词` 和 `--mode dict` 两种开关式写法继续支持（老的命令直通车里可能写了）。
fn parse_args(args: &[String]) -> BootArgs {
    let mut flag_query: Option<String> = None;
    let mut mode: Option<Mode> = None;
    let mut words: Vec<&str> = Vec::new();

    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--query" {
            if let Some(v) = it.next() {
                flag_query = Some(v.clone());
            }
        } else if a == "--mode" {
            if let Some(v) = it.next() {
                mode = parse_mode_word(v);
            }
        } else if !a.starts_with("--") {
            words.push(a);
        }
    }

    // 位置参数按「词、模式」读。两种情况：
    //   `apple DICT`  → 词 = apple，模式 = dict（第二个是模式词）
    //   `apple book`  → 两个都是词，拼起来查
    //   `DICT`        → 没有词，只指定模式
    let mut positional = words.first().map(|w| (*w).to_owned()).unwrap_or_default();
    match words.len() {
        1 => {
            if let Some(m) = parse_mode_word(words[0]) {
                // 唯一的位置参数是模式词：只改模式，没有查询词。
                mode = mode.or(Some(m));
                positional.clear();
            }
        }
        n if n >= 2 => {
            if let Some(m) = parse_mode_word(words[1]) {
                mode = mode.or(Some(m));
            } else {
                // 第二个不是模式词 → 全都是词，拼起来（兼容 `xxx kkkk` 老写法）。
                positional = words.join("");
            }
        }
        _ => {}
    }

    BootArgs {
        // `--query` 优先于位置参数（显式指定更可信）。
        query: flag_query.unwrap_or(positional),
        mode: mode.unwrap_or(Mode::Roots),
    }
}

/// 把 `dict` / `roots`（不分大小写）认成模式；别的词都不算。
fn parse_mode_word(w: &str) -> Option<Mode> {
    if w.eq_ignore_ascii_case("dict") {
        Some(Mode::Dict)
    } else if w.eq_ignore_ascii_case("roots") {
        Some(Mode::Roots)
    } else {
        None
    }
}

/// 界面设置窗「卡片」的高度：标题 + 上下内边距 + 字体行 + 分隔线 + 两行行数 + 底部按钮。
/// 以前是写死的 222，改成一格一格加起来：以后动 `FIELD_H`、加一行，高度自己跟着走。
fn ui_settings_card_h() -> f32 {
    TITLE_H
        + DIALOG_PAD * 2.0
        + FIELD_H
        + 12.0                  // 字体行与分隔线之间
        + 13.0                  // 分隔线占的高度
        + FIELD_H
        + 10.0                  // 最小行数与最大行数之间
        + FIELD_H
        + 8.0                   // 最大行数与底部按钮之间
        + FIELD_H               // 底部按钮那一行
}

/// 卡片里字体下拉框的下沿：列表从这里开始往下画。
fn font_popup_top() -> f32 {
    TITLE_H + DIALOG_PAD + FIELD_H + 12.0
}

/// 卡片之外还得再留多高：让整个下拉列表画得下。窗口比卡片高就高在这块**透明区**，
/// 列表浮在上面，卡片本身不跟着拉长（不然卡片下半截一片空白）。
/// 以前这个值写死 86，卡片高度一改列表就被裁掉几像素——现在按列表实际高度反推。
fn font_popup_room() -> f32 {
    (font_popup_top() + FONT_POPUP_MAX_H - ui_settings_card_h()).max(0.0)
}

/// 设置窗摆在哪：与主窗同心。设置窗比主窗大一圈，同心看着像从主窗展开，
/// 也免得每次弹出来位置都不一样（之前没设位置，靠系统层叠，三个窗各飘各的）。
/// 只保证顶边不贴屏幕上沿；主窗 rect 还没拿到时返回 None，交给系统默认。
fn dialog_position(ctx: &egui::Context, size: egui::Vec2) -> Option<egui::Pos2> {
    let rect = ctx.input(|i| {
        let v = i.viewport();
        v.inner_rect.or(v.outer_rect)
    })?;
    Some(dialog_pos_from(rect, size))
}

/// `dialog_position` 里纯算的那一半（方便测试）：两个窗中心对齐，
/// 设置窗顶边不低于 `DIALOG_EDGE`——比主窗高得多的窗不会顶到屏幕上沿外面。
fn dialog_pos_from(main: egui::Rect, size: egui::Vec2) -> egui::Pos2 {
    egui::pos2(
        main.center().x - size.x * 0.5,
        (main.center().y - size.y * 0.5).max(DIALOG_EDGE),
    )
}

/// 启动时拿主屏尺寸（换算成 egui point）。窗口创建时就要用，
/// 等第一帧从 `viewport().monitor_size` 拿已经晚了——会先在左上角闪一下。
#[cfg(windows)]
fn main() -> eframe::Result<()> {
    let boot_at = std::time::Instant::now();
    let wid_time = std::env::var_os("WID_TIME").is_some();
    let raw = read_raw();
    let cfg = resolved(&raw);
    if wid_time {
        eprintln!("[TIME] 配置解析 = {:?}", boot_at.elapsed());
    }
    let cols = Columns::from_config(&cfg);
    // 行数区间：配置文件里没写 min/max 就都跟着 view_rows 走。
    let lo = cfg.view_rows_min.unwrap_or(cfg.view_rows).clamp(1, 10);
    let hi = cfg.view_rows_max.unwrap_or(cfg.view_rows).clamp(lo, 10);
    let rows = hi;
    // 界面字体：配置里空串就用默认那套。
    let ui_font = if cfg.ui_font.trim().is_empty() {
        fonts::DEFAULT_KEY.to_owned()
    } else {
        cfg.ui_font.trim().to_owned()
    };
    let dark = raw.dark_mode;

    // 窗口在创建时由 eframe 整窗居中（NativeOptions::centered）。
    let args: Vec<String> = std::env::args().skip(1).collect();

    // 用 --mode dict 启动时窗口按注释模式算（更宽、行更高）。
    let boot = parse_args(&args);
    let boot_mode = boot.mode;
    let boot_query = boot.query;
    let boot_on_top = cfg.always_on_top;
    let want_size = if boot_mode == Mode::Dict {
        // 与 App::window_width 同一套算法：左右内边距 + 关键字列 + 注释列。
        let word_w = cfg
            .dict_word_width
            .clamp(config::DICT_WORD_WIDTH_MIN, config::DICT_WORD_WIDTH_MAX) as f32;
        let text_w = if cfg.dict_text_width <= 0 {
            DICT_TEXT_DEFAULT_W
        } else {
            (cfg.dict_text_width as f32).clamp(config::FRONT_WIDTH_MIN as f32, config::FRONT_WIDTH_MAX as f32)
        };
        egui::vec2(
            PAD_X + word_w + text_w + DICT_PAD_X,
            dict_window_height(rows.min(DICT_MAX_ROWS)),
        )
    } else {
        let hanzi = cfg
            .hanzi_size
            .clamp(config::DICT_FONT_SIZE_MIN, config::DICT_FONT_SIZE_MAX);
        let pitch = cfg
            .row_height
            .map(|h| h + LINE_H)
            .unwrap_or(hanzi + GLYPH_GAP + LINE_H);
        egui::vec2(cols.window_width(), window_height(rows, pitch))
    };
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([want_size.x, want_size.y])
        .with_decorations(false);
    let options = eframe::NativeOptions {
        centered: true,
        viewport: viewport
            // 透明 + 自绘圆角底：圆角外面就是桌面，2px 圆角才真圆（同 WindInput_Symbol）。
            // 顶上那 1px 深色非客户区由 `win_edge` 接管 WM_NCCALCSIZE 去掉。
            .with_transparent(true)
            .with_resizable(false)
            // 置顶状态从配置读（`always_on_top`，默认开）：点图钉改它并立刻落盘。
            .with_window_level(if cfg.always_on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
            .with_title("WindInput_Dict")
            // 📚 窗口/任务栏图标（exe 文件图标另由 build.rs 写进资源）。
            .with_icon(egui::IconData {
                rgba: icon_data::icon_rgba(64),
                width: 64,
                height: 64,
            }),
        ..Default::default()
    };

    // 字体读取和引擎解析都提前到创建窗口之前，与窗口/GL 初始化并行；
    // 首帧不用再等磁盘，码表通常也在首帧就绪。
    let (font_tx, font_rx) = std::sync::mpsc::channel();
    {
        let cfg_bg = cfg.clone();
        let ui_font_bg = ui_font.clone();
        std::thread::spawn(move || {
            let t = std::time::Instant::now();
            let prepared = fonts::prepare(&cfg_bg, &ui_font_bg);
            if wid_time {
                eprintln!("[TIME] fonts::prepare(后台) = {:?}", t.elapsed());
            }
            let _ = font_tx.send(prepared);
        });
    }
    let (engine_tx, engine_rx) = std::sync::mpsc::channel();
    {
        let cfg_bg = cfg.clone();
        let with_comments = boot_mode == Mode::Dict;
        std::thread::spawn(move || {
            let t = std::time::Instant::now();
            let engine = if with_comments {
                Engine::load_with_comments(&cfg_bg)
            } else {
                Engine::load(&cfg_bg)
            };
            if wid_time {
                eprintln!(
                    "[TIME] Engine::load(后台, 含注释={with_comments}) = {:?}",
                    t.elapsed()
                );
            }
            let _ = engine_tx.send(engine);
        });
    }

    eframe::run_native(
        "WindInput_Dict",
        options,
        Box::new(move |cc| {
            let t_fonts = std::time::Instant::now();
            let prepared = font_rx
                .recv()
                .unwrap_or_else(|_| fonts::prepare(&cfg, &ui_font));
            fonts::install_prepared(&cc.egui_ctx, prepared);
            fonts::install_fallback_provider(&cc.egui_ctx);
            if wid_time {
                eprintln!("[TIME] 首帧字体安装(含等待) = {:?}", t_fonts.elapsed());
            }
            let (font_draft0, font_custom0, font_path0) = split_ui_font(&ui_font);
            let path_draft = PathDraft::from(&raw, &cols);
            let persisted = raw.clone();
            let boot_dict_draft = DictPathDraft::from(&raw);
            let mut app = App {
                path_draft,
                cfg,
                raw,
                persisted,
                cfg_path: config_path(),
                cols,
                engine: None,
                engine_rx: Some(engine_rx),
                comments_rx: None,
                wid_time,
                boot_at,
                boot_waited: false,
                timed_first_frame: false,
                min_rows: lo,
                max_rows: hi,
                rows_draft: (lo, hi),
                ui_font: ui_font.clone(),
                font_draft: font_draft0,
                font_custom: font_custom0,
                font_path: font_path0,
                dark,
                query: boot_query.clone(),
                results: Vec::new(),
                scroll: 0.0,
                need_focus: true,
                look_dark: None,
                show_ui_settings: false,
                show_path_settings: false,
                show_dict_settings: false,
                dialog_lowered: false,
                dict_set_h_measured: None,
                path_set_h_measured: None,
                dict_card_h: None,
                path_card_h: None,
                dict_path_draft: boot_dict_draft,
                dict_path_msg: String::new(),
                dict_path_msg_ok: true,
                show_help: false,
                ui_pose_pending: false,
                path_pose_pending: false,
                dict_pose_pending: false,
                help_pose_pending: false,
                pending_show: None,
                path_msg: String::new(),
                path_msg_ok: true,
                ui_msg: String::new(),
                last_size: None,
                menu_boost: false,
                on_top: boot_on_top,
                mode: boot_mode,
                dict_rows: Vec::new(),
            };
            app.search();
            Ok(Box::new(app))
        }),
    )
}

/// 给 `Engine::load` 用的一份新配置（引擎拿的是已展开的绝对路径）。

/// 路径设置窗里的一套码表草稿：全部按配置文件里的原样字符串存放（相对路径不会被展开）。
struct SchemaDraft {
    name: String,
    width: i32,
    spelling: String,
    font_path: String,
    family: String,
    /// 「显示」勾选框：不勾就不在主窗里画这一列。
    show: bool,
}

/// 路径设置窗里的一份注释词库草稿（路径保留配置文件里的原样写法）。
struct CommentDraft {
    name: String,
    path: String,
    show: bool,
}

struct PathDraft {
    pinyin: String,
    /// 汉字列宽 / 字号 / 是否显示（写进 config.toml 的 [hanzi] 段）。
    hanzi_width: i32,
    hanzi_size: f32,
    hanzi_show: bool,
    /// 拼音列宽 / 字号 / 是否显示（写进 config.toml 的 [pinyin] 段）。
    pinyin_width: i32,
    pinyin_size: f32,
    pinyin_show: bool,
    schemas: Vec<SchemaDraft>,
    /// 反查（字根模式）的匹配方式。
    match_mode: config::MatchMode,
    /// 字根字体回退：字根列的字体链与汉字列一致（`[roots] fallback`）。
    roots_fallback: bool,
}

impl PathDraft {
    fn from(cfg: &config::Config, cols: &Columns) -> Self {
        Self {
            pinyin: cfg.pinyin_path.clone(),
            hanzi_width: cols.hanzi_w.round() as i32,
            hanzi_size: cfg.hanzi_size,
            hanzi_show: cols.hanzi_show,
            pinyin_width: cols.pinyin_w.round() as i32,
            pinyin_size: cfg.pinyin_size,
            pinyin_show: cols.pinyin_show,
            schemas: cfg
                .schemas
                .iter()
                .enumerate()
                .map(|(i, sc)| SchemaDraft {
                    name: sc.column_name.clone(),
                    width: sc.column_width,
                    spelling: sc.spelling_path.clone(),
                    font_path: sc.font_path.clone(),
                    family: sc.font_family.clone(),
                    show: cols.show.get(i).copied().unwrap_or(true),
                })
                .collect(),
            match_mode: cfg.roots_match,
            roots_fallback: cfg.roots_fallback,
        }
    }
}

/// 「注释设置」窗的草稿：最上面三项（列宽、匹配模式）+ 每份词库的信息。
///
/// 列宽 / 匹配模式与词库列表放在同一个草稿里，一起「应用」或「保存并重载」。
struct DictPathDraft {
    /// 关键字列宽（像素）。
    keyword_width: i32,
    /// 注释列宽（像素）；0 = 按窗口自动吃满剩余。
    comment_width: i32,
    /// 关键字字号。
    keyword_size: f32,
    /// 注释字号。
    comment_size: f32,
    match_mode: config::MatchMode,
    comments: Vec<CommentDraft>,
}

impl DictPathDraft {
    fn from(cfg: &config::Config) -> Self {
        Self {
            keyword_width: cfg.dict_word_width,
            comment_width: cfg.dict_text_width,
            keyword_size: cfg.dict_word_size,
            comment_size: cfg.dict_text_size,
            match_mode: cfg.dict_match,
            // 配置里有多少份就列多少份，不再固定三个位置；
            // 想加就在窗口底部点「添加词库」，想减就点每份右边的「删除」。
            comments: cfg
                .comments
                .iter()
                .map(|cc| CommentDraft {
                    name: cc.name.clone(),
                    path: cc.path.clone(),
                    show: cc.show,
                })
                .collect(),
        }
    }
}

struct App {
    /// 配置原样（相对路径保持），设置窗与保存都基于它。
    raw: config::Config,
    /// 磁盘上那份配置的快照：只有真正写过文件才更新。
    /// 「界面设置」只改行数/字体，写盘时用它做底，免得把「路径设置」里只点了
    /// 「应用」（还没保存）的改动顺手带进 config.toml。
    persisted: config::Config,
    /// 展开过路径的副本，引擎与字体用。
    cfg: config::Config,
    cfg_path: PathBuf,
    /// 引擎数据。创建窗口前就在**后台线程**开始加载；首帧绘制前会等它就绪，
    /// 因此窗口首次出现时已经带着首批结果。
    engine: Option<Engine>,
    /// 后台加载线程的接收端，取到 Some 就换进 `engine` 并置空。
    engine_rx: Option<std::sync::mpsc::Receiver<Engine>>,
    /// 注释词库的后台加载接收端（首次切到注释模式时启动）。
    comments_rx: Option<std::sync::mpsc::Receiver<engine::LoadedComments>>,
    wid_time: bool,
    boot_at: std::time::Instant,
    boot_waited: bool,
    timed_first_frame: bool,
    cols: Columns,
    /// 列表行数区间：结果多时到 max，少时收到 min。
    min_rows: i32,
    max_rows: i32,
    /// 界面设置窗的草稿（点「应用」才写回 min/max）。
    rows_draft: (i32, i32),
    /// 界面正文字体（`fonts::UI_FONTS` 里的 key），点「应用」才换。
    ui_font: String,
    /// 界面设置里的字体草稿：`font_custom` 为假时存预设 key，为真时改用 `font_path`。
    font_draft: String,
    /// 字体下拉框是否选中了「自定义」（选中后下面多一行字体路径）。
    font_custom: bool,
    /// 自定义字体路径草稿。
    font_path: String,
    dark: bool,
    query: String,
    results: Vec<ResultRow>,
    scroll: f32,
    need_focus: bool,
    /// 上一次写进 `Visuals` 的深浅值，避免每帧重复设置样式。
    look_dark: Option<bool>,
    show_ui_settings: bool,
    show_path_settings: bool,
    /// 「注释设置」窗（注释词库设置），与「反查设置」同一种独立窗口。
    show_dict_settings: bool,
    /// 设置窗开着时已把主窗降为普通层级（避免主窗压住设置窗）。
    dialog_lowered: bool,
    /// 两个设置窗实测出来的总高度（第一帧量到后缓存，避免每次开窗都估）。
    dict_set_h_measured: Option<f32>,
    path_set_h_measured: Option<f32>,
    /// 一张词库卡片的真实高度（含卡片间距），由首次渲染量出。
    dict_card_h: Option<f32>,
    /// 一张码表卡片的真实高度（含间距）。
    path_card_h: Option<f32>,
    dict_path_draft: DictPathDraft,
    dict_path_msg: String,
    dict_path_msg_ok: bool,
    /// 帮助窗（独立 viewport，只讲操作方法）。
    show_help: bool,
    /// 设置窗的位置只在「刚打开那一帧」给一次；给过就置回 false，
    /// 否则每帧重设位置，用户拖着拖着会被拽回去。
    ui_pose_pending: bool,
    path_pose_pending: bool,
    dict_pose_pending: bool,
    help_pose_pending: bool,
    /// 哪个设置窗刚建好、还藏着等尺寸落定（下一帧显形）。
    pending_show: Option<egui::ViewportId>,
    path_draft: PathDraft,
    path_msg: String,
    /// 提示是成功（accent 色）还是失败（danger 色）。
    path_msg_ok: bool,
    /// 界面设置写盘失败时的提示（成功就空串，不打扰）。
    ui_msg: String,
    /// 上一次发给系统的窗口尺寸，变了才发 InnerSize。
    last_size: Option<Vec2>,
    /// 菜单展开期间临时把行数撑到 3 行：否则 1 行的小窗装不下菜单（下沿被窗口裁掉）。
    menu_boost: bool,
    /// 是否置顶（标题栏右二的图钉键），默认置顶，启动时 builder 里也是 AlwaysOnTop。
    on_top: bool,
    /// 当前查询模式：字根表 / 注释。点搜索框左侧放大镜切换。
    mode: Mode,
    /// 注释模式的结果行（两列：字符或编码 / 注释），与 `mode` 无关地每次查询都算好。
    dict_rows: Vec<EngineDictRow>,
}

/// 主窗的两种查询：左边是原来那套字根/编码表，右边是词库注释。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// 字根模式：汉字 / 拼音 / 各套五笔编码与字根。
    Roots,
    /// 注释模式：词库里的「词 + 编码 → 释义」，只两列。
    Dict,
}

/// 注释模式的一行。
///
/// 同一个词可能在多份词库里都有（`的` 在汉语字典、词语词典里都有），
/// 它们合成一行，`froms` 里按词库顺序各占一块，每块以 `[词库名]` 起头。
#[derive(Clone, Debug, Default)]
struct EngineDictRow {
    /// 词条名（text 列；没有 text 时是 code）。
    word: String,
    /// 编码（code 列，可能为空）。
    code: String,
    /// 各份词库的释义：(词库名, 释义)。
    froms: Vec<(String, String)>,
    /// 量出来的行高（宽度或字号变过就重量，见 `measure_dict_rows`）。
    h: f32,
    /// 量这一行时用的注释列宽度，用来判断要不要重量。
    measured_w: f32,
}

impl App {
    /// 首帧绘制前等引擎就绪并算出首批结果；窗口此时还没显示，所以出现时已带内容。
    fn wait_initial_engine(&mut self) {
        let Some(rx) = self.engine_rx.take() else {
            return;
        };
        let t = std::time::Instant::now();
        match rx.recv() {
            Ok(engine) => {
                self.engine = Some(engine);
                if self.wid_time {
                    eprintln!(
                        "[TIME] 首帧等待引擎 = {:?}，启动后 {:?}",
                        t.elapsed(),
                        self.boot_at.elapsed()
                    );
                }
                self.search();
            }
            Err(_) => {
                if self.wid_time {
                    eprintln!("[TIME] 首帧等待引擎：后台线程已断开");
                }
            }
        }
    }

    /// 把实测行高校准进配置：下次启动直接按它创建窗口，避免首帧再改高。
    fn calibrate_row_height(&mut self) {
        let actual = self.row_h();
        let cached = self.persisted.row_height;
        if cached.is_some_and(|h| (h - actual).abs() < 0.01) {
            self.raw.row_height = cached;
            return;
        }
        self.raw.row_height = Some(actual);
        self.persisted.row_height = Some(actual);
        match std::fs::write(&self.cfg_path, self.persisted.to_toml()) {
            Ok(()) => {
                if self.wid_time {
                    eprintln!("[TIME] 行高校准写回 = {actual:.2}");
                }
            }
            Err(e) => {
                if self.wid_time {
                    eprintln!("[TIME] 行高校准写回失败：{e}");
                }
            }
        }
    }

    /// 每帧看一眼后台加载线程：数据到了就换进来、重查一次。
    ///
    /// 首帧已经同步等过引擎；这里只作为后续兜底。
    fn poll_engine(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.engine_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(engine) => {
                self.engine = Some(engine);
                self.engine_rx = None;
                if self.wid_time {
                    eprintln!("[TIME] 引擎可用 = {:?}", self.boot_at.elapsed());
                }
                self.search();
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                // 还在加载：下一帧再看（别用 60fps 空转，16ms 一次足够）。
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                // 线程挂了（不该发生），别一直等。
                self.engine_rx = None;
            }
        }
    }

    /// 注释词库后台加载完成后挂到引擎上，并刷新注释模式的命中行。
    fn poll_comments(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.comments_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(batch) => {
                self.comments_rx = None;
                if let Some(engine) = self.engine.as_mut() {
                    engine.attach_comments(batch);
                }
                if self.wid_time {
                    eprintln!("[TIME] 注释词库可用 = {:?}", self.boot_at.elapsed());
                }
                if self.mode == Mode::Dict {
                    self.refresh_dict_rows();
                    self.scroll = 0.0;
                }
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.comments_rx = None;
            }
        }
    }

    fn comments_loaded(&self) -> bool {
        self.engine.as_ref().is_some_and(|e| e.comments_loaded())
    }

    fn start_comments_load(&mut self) {
        if self.comments_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let cfg = self.cfg.clone();
        let wid_time = self.wid_time;
        let boot_at = self.boot_at;
        std::thread::spawn(move || {
            let t = std::time::Instant::now();
            let batch = Engine::parse_comments(&cfg);
            if wid_time {
                eprintln!(
                    "[TIME] Engine::parse_comments(后台) = {:?}，启动后 {:?}",
                    t.elapsed(),
                    boot_at.elapsed()
                );
            }
            let _ = tx.send(batch);
        });
        self.comments_rx = Some(rx);
    }

    fn search(&mut self) {
        // 后台还在加载：先清空，等 `poll_engine` 拿到数据后再查一次。
        let Some(engine) = self.engine.as_ref() else {
            self.results.clear();
            self.dict_rows.clear();
            self.scroll = 0.0;
            return;
        };
        self.results = engine.search(&self.query, 500);
        // 注释命中只在**真的要用注释**时才算：注释词库 8.7 万行，读了才知道。
        // 启动在字根模式下就完全不去碰它，反查能立刻出结果。
        if self.mode == Mode::Dict {
            self.refresh_dict_rows();
        } else {
            // 字根模式下清空（切过去时会重算），别留着上一轮的旧东西。
            self.dict_rows.clear();
        }
        self.scroll = 0.0;
    }

    /// 重算注释模式的命中行；词库还没读就启动后台加载，先返回空列表。
    fn refresh_dict_rows(&mut self) {
        if self.engine.is_none() {
            self.dict_rows.clear();
            return;
        }
        if !self.comments_loaded() {
            self.dict_rows.clear();
            self.start_comments_load();
            return;
        }
        let query = self.query.clone();
        let match_mode = self.raw.dict_match;
        let Some(engine) = self.engine.as_ref() else {
            return;
        };
        self.dict_rows = engine
            .dict_hits(&query, DICT_FETCH_MAX, match_mode)
            .into_iter()
            .map(|h| EngineDictRow {
                word: h.word,
                code: h.code,
                froms: h.froms.into_iter().take(DICT_MAX_FROM).collect(),
                // 高度等首次绘制时按实际宽度量（见 measure_dict_rows）。
                h: 0.0,
                measured_w: f32::NAN,
            })
            .collect();
    }

    /// 切模式：两种模式共用搜索词，切过去立刻按当前词重查一遍并重排窗口。
    fn toggle_mode(&mut self, ctx: &egui::Context) {
        self.mode = match self.mode {
            Mode::Roots => Mode::Dict,
            Mode::Dict => Mode::Roots,
        };
        // 从字根切到注释：注释词库在后台读（只发生一次），读完自动刷新。
        // 切回字根不重算（`dict_rows` 留着，下次切回来还是对的）。
        if self.mode == Mode::Dict {
            self.refresh_dict_rows();
        }
        self.scroll = 0.0;
        // 窗口尺寸跟着模式变（注释模式更宽、行更高、行数更少）。
        self.last_size = None;
        self.sync_window_size(ctx);
    }

    fn lo_hi(&self) -> (i32, i32) {
        let lo = self.min_rows.clamp(1, 10);
        (lo, self.max_rows.clamp(lo, 10))
    }

    /// 当前显示几行：结果条数夹在 [最小, 最大] 之间（两者相等就是固定行数）。
    /// 菜单展开时临时撑到至少 3 行 —— 菜单比 1 行的小窗还高，不撑就直接被窗口裁掉。
    ///
    /// 注释模式这里算的是「基准行数」：条数夹在区间里，但一屏高度是 `基准行数 × 行高`，
    /// 具体哪几条能露出来由 `dict_rows_on_screen()` 按真实行高决定。
    fn rows(&self) -> i32 {
        let (lo, hi) = self.lo_hi();
        // 注释模式行更高，单独封顶（否则窗口会窜出屏幕）。
        let (lo, hi) = if self.mode == Mode::Dict {
            (lo.min(DICT_MAX_ROWS), hi.min(DICT_MAX_ROWS))
        } else {
            (lo, hi)
        };
        let n = (self.row_count().max(1) as i32).clamp(lo, hi);
        if self.menu_boost { n.max(MENU_MIN_ROWS) } else { n }
    }

    /// 当前模式下行数：字根模式看 `results`，注释模式看 `dict_rows`。
    fn row_count(&self) -> usize {
        if self.mode == Mode::Dict {
            self.dict_rows.len()
        } else {
            self.results.len()
        }
    }

    /// 注释模式各行顶部相对内容起点的偏移（长度 = 行数 + 1，最后一项是总高）。
    ///
    /// 行高是按内容量出来的，所以位置只能逐行累加，不能用「行号 × 固定行高」。
    fn dict_offsets(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.dict_rows.len() + 1);
        let mut y = 0.0;
        out.push(0.0);
        for row in &self.dict_rows {
            y += row.h.max(DICT_ROW_MIN_H) + LINE_H;
            out.push(y);
        }
        out
    }

    /// 注释模式视口高度：**从当前滚动位置起，装几行就是几行的高度**。
    ///
    /// 窗口高度每帧跟着这个值走，所以滚到哪一屏、窗口就缩/长到那一屏的实际高度，
    /// 既不会切掉半行，也不会因为别处有长注释而一直留着一大截空白。
    fn dict_viewport_h(&self) -> f32 {
        let offs = self.dict_offsets();
        let total = self.dict_rows.len();
        if total == 0 {
            return DICT_ROW_MIN_H + LINE_H;
        }
        // 当前停在第几行（scroll 由 scroll_dict_rows 保证落在行边界上）。
        let first = offs
            .iter()
            .position(|o| (*o - self.scroll).abs() < 0.6)
            .unwrap_or(0);
        let n = self.dict_rows_per_page().min(total - first).max(1);
        let end = (first + n).min(total);
        let mut h = offs[end] - offs[first];
        // 一条超长注释也不许把窗口顶出屏幕：单行最多 DICT_ROW_MAX_H。
        let cap = (DICT_ROW_MAX_H + LINE_H) * n as f32;
        h = h.min(cap);
        h.max(DICT_ROW_MIN_H + LINE_H)
    }

    /// 注释模式一屏放几行：按 `rows()` 的区间，但不超过总条数。
    fn dict_rows_per_page(&self) -> usize {
        let total = self.dict_rows.len();
        if total == 0 {
            return 1;
        }
        (self.rows().max(1) as usize).min(total)
    }

    /// 注释模式「关键字」列宽（按 config.toml 的 `keyword_width`）。
    fn dict_word_w(&self) -> f32 {
        self.raw
            .dict_word_width
            .clamp(config::DICT_WORD_WIDTH_MIN, config::DICT_WORD_WIDTH_MAX) as f32
    }

    /// 汉字列字号（「反查设置」里的 `hanzi_size`）。
    fn hanzi_size(&self) -> f32 {
        self.raw
            .hanzi_size
            .clamp(config::DICT_FONT_SIZE_MIN, config::DICT_FONT_SIZE_MAX)
    }

    /// 拼音列字号（「反查设置」里的 `pinyin_size`）。
    fn pinyin_size(&self) -> f32 {
        self.raw
            .pinyin_size
            .clamp(config::DICT_FONT_SIZE_MIN, config::DICT_FONT_SIZE_MAX)
    }

    /// 字根模式一行的真实高度：至少 `ROW_H`，字号调大后跟着长。
    ///
    /// 汉字 + Unicode 小字是这一列最高的内容（`hanzi + 3间隙 + uni`，uni 由 hanzi 缩出），
    /// 行高按它加一点上下留白算，字号调到 28 也不会把字挤掉。
    fn row_h(&self) -> f32 {
        let hanzi = self.hanzi_size();
        let need = hanzi + GLYPH_GAP + (UNICODE_SIZE.min(hanzi - 5.0).max(8.0)) + 8.0;
        need.max(ROW_H)
    }

    /// 字根模式的行步进（行高 + 分隔线）。
    fn pitch_rows(&self) -> f32 {
        self.row_h() + LINE_H
    }

    /// 注释模式「关键字」字号（「注释设置」里的 `keyword_size`）。
    fn dict_word_size(&self) -> f32 {
        self.raw
            .dict_word_size
            .clamp(config::DICT_FONT_SIZE_MIN, config::DICT_FONT_SIZE_MAX)
    }

    /// 注释模式「注释」字号（「注释设置」里的 `comment_size`）。
    fn dict_text_size(&self) -> f32 {
        self.raw
            .dict_text_size
            .clamp(config::DICT_FONT_SIZE_MIN, config::DICT_FONT_SIZE_MAX)
    }

    /// 注释模式「注释」列宽：就是「注释设置」里设的那个值（`comment_width`）。
    ///
    /// 写 0 时用 `DICT_TEXT_DEFAULT_W`，窗口宽度也跟着它走。
    fn dict_text_w(&self) -> f32 {
        let configured = self.raw.dict_text_width;
        if configured <= 0 {
            DICT_TEXT_DEFAULT_W
        } else {
            (configured as f32)
                .clamp(config::FRONT_WIDTH_MIN as f32, config::DICT_TEXT_WIDTH_MAX as f32)
        }
    }

    /// 当前模式显示的列宽。
    ///
    /// 注释模式 = 左右内边距 + 关键字列 + 注释列。窗口宽度**完全由这两个列宽决定**，
    /// 改「注释列宽」窗口就跟着变宽变窄，不再有个固定的最小宽度顶着。
    fn window_width(&self) -> f32 {
        if self.mode == Mode::Dict {
            PAD_X + self.dict_word_w() + self.dict_text_w() + DICT_PAD_X
        } else {
            self.cols.window_width()
        }
    }

    /// 一屏的高度（翻页步长）。注释模式按真实行高算，不能用「行数 × 固定行高」。
    fn page_step(&self) -> f32 {
        if self.mode == Mode::Dict {
            self.dict_viewport_h()
        } else {
            self.rows() as f32 * self.pitch_rows()
        }
    }

    /// 当前页码。标题栏的页码胶囊已换成置顶键，这里暂时没有调用点，
    /// 留着是因为窗口高度/翻页提示以后还会用到。
    #[allow(dead_code)]
    fn page(&self) -> usize {
        (self.scroll / self.page_step()).round() as usize + 1
    }

    /// 内容总高：字根模式按条数算，注释模式把实测行高加起来。
    fn content_height(&self) -> f32 {
        if self.mode == Mode::Dict {
            self.dict_offsets().last().copied().unwrap_or(0.0)
        } else {
            self.row_count() as f32 * self.pitch_rows()
        }
    }

    /// 能滚到的最远处：内容总高减去一屏高度（末尾不会留一大片空白）。
    fn max_scroll(&self) -> f32 {
        if self.mode == Mode::Dict {
            // 注释模式：滚到「最后 n 行的顶部」为止（n = 一屏能放的行数），
            // 这样末尾是全屏完整行，不会露出一截空白。
            let offs = self.dict_offsets();
            let total = self.dict_rows.len();
            if total == 0 {
                return 0.0;
            }
            let n = self.dict_rows_per_page().max(1).min(total);
            offs[total - n].max(0.0)
        } else {
            (self.content_height() - self.page_step()).max(0.0)
        }
    }

    /// 结果条数或行数区间一变，窗口高度跟着改；列宽变了宽度也跟着改。
    fn sync_window_size(&mut self, ctx: &egui::Context) {
        let want = vec2(self.window_width(), self.window_height_for(self.rows()));
        let changed = self.last_size.is_none_or(|s| (s - want).abs().max_elem() > 0.01);
        if changed {
            // 只改尺寸、不动位置：注释模式的高度会随滚动变化，
            // **窗口上边保持不动**，只让高度从下方伸缩（顶边固定最符合直觉）。
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(want));
            self.last_size = Some(want);
        }
    }

    /// 按当前模式算窗口高度：两种模式行高不同，所有改窗口高度的地方都走这里。
    /// 窗口高度：字根模式按条数，注释模式按实测出来的一屏高度。
    ///
    /// 菜单展开时（`menu_boost`）再套一层下限：字根模式原本靠 `rows()` 撑到 3 行，
    /// 注释模式的高度根本不看 `rows`（只按实测行高算），结果只有一两条时窗口才
    /// 98 点高，菜单（≈165 点）直接被窗口下沿裁掉。行高又会随字号变，光靠「3 行」
    /// 不可靠，所以两种模式统一取 `MENU_MIN_H` 兜底。
    fn window_height_for(&self, rows: i32) -> f32 {
        let h = if self.mode == Mode::Dict {
            TITLE_H + HEAD_H + self.dict_viewport_h() + LINE_H
        } else {
            window_height(rows, self.pitch_rows())
        };
        if self.menu_boost {
            return h.max(MENU_MIN_H)
                .max(window_height(MENU_MIN_ROWS, self.pitch_rows()));
        }
        h
    }

    /// 滚轮一格 = 一整页。
    fn handle_wheel(&mut self, ctx: &egui::Context) {
        let mut lines = 0.0f32;
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                if let Event::MouseWheel { unit, delta, .. } = e {
                    lines += match unit {
                        egui::MouseWheelUnit::Line => delta.y,
                        egui::MouseWheelUnit::Page => delta.y,
                        egui::MouseWheelUnit::Point => delta.y / 42.0,
                    };
                    false
                } else {
                    true
                }
            });
        });
        if lines.abs() > 1e-4 {
            // 注意符号：egui 的滚轮 `delta.y` 为**正**表示往上滚。
            // 所以「往下滚」= delta < 0 = 往后翻，两种模式都要按这个来，
            // 否则注释模式会跟字根模式反向（曾经就写成过 `lines > 0 → 往下翻`）。
            if self.mode == Mode::Dict {
                // 注释模式：滚轮一格 = 翻一屏（按行数跳），落点是整行。
                let per = self.dict_rows_per_page().max(1) as isize;
                let dir = if lines > 0.0 { -per } else { per };
                self.scroll_dict_rows(dir);
            } else {
                self.scroll = (self.scroll - lines * self.page_step()).clamp(0.0, self.max_scroll());
            }
        }
    }

    /// ↑↓ 一行、PgUp/PgDn 一页（输入框聚焦时也生效，所以先消费掉按键）；Esc 退出。
    fn handle_keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        // Esc：菜单开着时先把这一下让给 egui（由它收起菜单），菜单没开才真的退出窗口。
        if !self.menu_boost && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        // Ctrl+Tab：在「反查（字根）」与「注释」两种查询之间切换，跟点放大镜一个效果。
        // 输入框聚焦时 Ctrl+Tab 不会被 TextEdit 吃掉（它只处理 Tab 本身），所以能正常触发。
        let toggle = ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Tab));
        if toggle {
            self.toggle_mode(ctx);
        }
        let rows = self.rows() as f32;
        let step = ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::PageDown) {
                rows
            } else if i.consume_key(Modifiers::NONE, Key::PageUp) {
                -rows
            } else if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                1.0
            } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                -1.0
            } else {
                0.0
            }
        });
        if step != 0.0 {
            if self.mode == Mode::Dict {
                // 注释模式按**行序号**移动：行高各不相同，按像素加会落到半行上。
                self.scroll_dict_rows(step.round() as isize);
            } else {
                self.scroll =
                    (self.scroll + step * self.pitch_rows()).clamp(0.0, self.max_scroll());
            }
        }
    }

    /// 注释模式按行滚动：`rows` 为负往上、为正往下，落到行边界上。
    ///
    /// 当前停在行 i 时，往下走就跳到 i + n 行顶部；到头就停在最后 n 行处（满屏完整行）。
    fn scroll_dict_rows(&mut self, rows: isize) {
        let offs = self.dict_offsets();
        if offs.len() < 2 {
            self.scroll = 0.0;
            return;
        }
        // 当前停在第几行（scroll 一定落在某个行边界上）。
        let cur = offs
            .iter()
            .position(|o| (*o - self.scroll).abs() < 0.6)
            .unwrap_or(0);
        let total = self.dict_rows.len();
        let per = self.dict_rows_per_page().max(1);
        let target_row = (cur as isize + rows).clamp(0, total as isize) as usize;
        // 最多滚到「最后 per 行的顶部」。
        let max_row = total.saturating_sub(per);
        let row = target_row.min(max_row);
        self.scroll = offs[row.min(offs.len() - 1)];
    }

    /// 主题与控件视觉一次装好：颜色全部来自 Dict 的调色板（照 Symbol 的 `apply_visuals` 做法），
    /// 这样菜单、输入框光标、选区这些原生细节也跟着配色走。
    fn apply_look(&mut self, ctx: &egui::Context) {
        let want = if self.dark { egui::Theme::Dark } else { egui::Theme::Light };
        if ctx.theme() != want {
            ctx.set_theme(want);
        }
        // 只在深浅切换时重写一次 Visuals：每帧 set_visuals 会让 egui 认为样式一直在变。
        if self.look_dark == Some(self.dark) {
            return;
        }
        let p = pal(self.dark);
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.override_text_color = Some(p.text);
        v.weak_text_color = Some(p.muted);
        v.panel_fill = p.bg;
        v.window_fill = p.surface;
        v.window_stroke = Stroke::new(1.0, p.border);
        v.window_corner_radius = CornerRadius::same(DIALOG_RADIUS);
        v.menu_corner_radius = CornerRadius::same(DIALOG_RADIUS);
        v.window_shadow = egui::epaint::Shadow::NONE;
        v.popup_shadow = egui::epaint::Shadow::NONE;
        v.widgets.noninteractive.bg_fill = p.surface_alt;
        v.widgets.noninteractive.weak_bg_fill = p.surface_alt;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.divider);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        // weak_bg_fill 才是按钮、DragValue 的底色（egui 默认是灰 #323232，不在这套色板里）。
        v.widgets.inactive.bg_fill = p.surface;
        v.widgets.inactive.weak_bg_fill = p.surface_alt;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.hovered.bg_fill = p.surface;
        v.widgets.hovered.weak_bg_fill = p.accent.gamma_multiply(0.30);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
        v.widgets.active.bg_fill = p.surface;
        v.widgets.active.weak_bg_fill = p.accent.gamma_multiply(0.45);
        v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.0, p.text);
        v.extreme_bg_color = p.surface;
        v.text_edit_bg_color = Some(p.surface);
        v.hyperlink_color = p.accent_text;
        v.selection.bg_fill = p.accent.gamma_multiply(0.42);
        v.selection.stroke = Stroke::new(1.0, p.text);
        ctx.set_visuals(v);
        self.look_dark = Some(self.dark);
        // 菜单、设置窗里的控件字号：egui 默认 Body/Button 13，本版统一 +1。
        // 悬停提示也顺手改成即刻弹出（原版 0.5s 太慢，词典是扫一眼就要看的）。
        ctx.all_styles_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(UI_SIZE));
            s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(UI_SIZE));
            s.text_styles.insert(egui::TextStyle::Monospace, FontId::new(UI_SIZE, FontFamily::Monospace));
            s.text_styles.insert(egui::TextStyle::Small, FontId::proportional(SEARCH_SIZE - 3.5));
        });
    }

    /// 标题栏：照 WindInput_Symbol 的做法手绘——整条标题色底、左汉堡三线、中搜索框、右关闭，
    /// 控件全是 `interact` + `painter`，配色取 Dict 自己的调色板（浅色主题下这条也跟着变浅）。
    fn title_bar(&mut self, ui: &mut egui::Ui, full: egui::Rect) {
        let p = pal(self.dark);
        let painter = ui.painter().clone();
        let bar = egui::Rect::from_min_size(full.min, vec2(full.width(), TITLE_H));
        // 上面两角跟窗体圆角对齐，下面两角是直的（接列表）。
        painter.rect_filled(
            bar,
            CornerRadius { nw: WIN_RADIUS, ne: WIN_RADIUS, sw: 0, se: 0 },
            p.title,
        );

        let cy = bar.center().y;
        let menu_rect = egui::Rect::from_center_size(pos2(bar.left() + 26.0, cy), vec2(34.0, 26.0));
        let close_rect = egui::Rect::from_center_size(pos2(bar.right() - 26.0, cy), vec2(34.0, 26.0));

        // 置顶键：替代原来的翻页胶囊，固定 34×28，和菜单键/关闭键同尺寸。
        // 离关闭键只留 2px（原来是 8），所以比关闭键略往右靠。
        let top_rect = egui::Rect::from_center_size(
            pos2(close_rect.left() - 2.0 - TOP_BTN_W * 0.5, cy),
            vec2(TOP_BTN_W, BAR_CTL_H),
        );
        // 搜索框两头各留 20：左到菜单键、右到置顶键。
        let search_rect = egui::Rect::from_min_max(
            pos2(menu_rect.right() + BAR_GAP_L, cy - BAR_CTL_H * 0.5),
            pos2(top_rect.left() - BAR_GAP, cy + BAR_CTL_H * 0.5),
        );

        // 拖动区先注册，后面的控件压在它上面才拿得到点击。
        let drag = ui.interact(bar, egui::Id::unique("title_drag"), Sense::drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }

        // 菜单键：三根线。悬停叠层按主题走（深色加白、浅色加黑）。
        let menu = ui.interact(menu_rect, egui::Id::unique("title_menu"), Sense::click());
        // `Popup::menu` 的弹层 id 是「控件 id + popup」，不是控件 id 本身。
        let popup_id = egui::Popup::default_response_id(&menu);
        let menu_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        // 行数设成 1 时窗口只有一行高，菜单（4 条 + 分隔线约 130px）会被窗口下沿裁掉。
        // egui 的弹出层画在同一条窗口里、出不了窗口，所以菜单一打开就把行数临时撑到 3 行，
        // 菜单关掉再收回去——比让弹出层溢出窗口简单也可靠。
        if (menu_open || menu.clicked()) && !self.menu_boost {
            self.menu_boost = true;
            let want = vec2(self.window_width(), self.window_height_for(self.rows()));
            ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(want));
            self.last_size = Some(want);
        }
        if menu.hovered() || menu_open {
            painter.rect_filled(menu_rect, CornerRadius::same(5), title_hover(self.dark));
        }
        let mc = menu_rect.center();
        for dy in [-4.0, 0.0, 4.0] {
            painter.line_segment(
                [pos2(mc.x - 6.5, mc.y + dy), pos2(mc.x + 6.5, mc.y + dy)],
                Stroke::new(1.6, p.on_title),
            );
        }
        menu.clone().on_hover_text("菜单");
        // Popup::menu 自己处理「刚点开那一帧不要判外部点击」，比手写稳。
        // 条目自己画（图标固定 20px 宽的一格、文字固定从 34 起），图标宽度不同也不会串行。
        egui::Popup::menu(&menu).show(|ui| {
            ui.set_width(148.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            let theme_icon = if self.dark { "☀" } else { "🌙" };
            let theme_label = if self.dark { "浅色" } else { "深色" };
            if menu_item(ui, theme_icon, theme_label, self.dark).clicked() {
                self.dark = !self.dark;
                self.raw.dark_mode = self.dark;
                // 立刻写盘：否则重启就回到旧主题（原来只改了内存）。
                self.commit_dark();
                ui.close();
            }
            ui.separator();
            if menu_item(ui, "▤", "界面设置", self.dark).clicked() {
                self.rows_draft = (self.min_rows, self.max_rows);
                let (d, c, p) = split_ui_font(&self.ui_font);
                self.font_draft = d;
                self.font_custom = c;
                self.font_path = p;
                self.show_ui_settings = true;
                self.ui_pose_pending = true;
                ui.close();
            }
            if menu_item(ui, "⚙", "反查设置", self.dark).clicked() {
                self.path_draft = PathDraft::from(&self.raw, &self.cols);
                self.path_msg.clear();
                self.show_path_settings = true;
                self.path_pose_pending = true;
                ui.close();
            }
            if menu_item(ui, "📖", "注释设置", self.dark).clicked() {
                self.dict_path_draft = DictPathDraft::from(&self.raw);
                self.dict_path_msg.clear();
                self.show_dict_settings = true;
                self.dict_pose_pending = true;
                ui.close();
            }
            ui.separator();
            if menu_item(ui, "❓", "帮助", self.dark).clicked() {
                self.show_help = true;
                self.help_pose_pending = true;
                ui.close();
            }
        });
        // 菜单一收起，行数立刻回到正常值（窗口跟着缩回一行）。
        self.menu_boost = egui::Popup::is_id_open(ui.ctx(), popup_id);

        // 搜索框：底、边、放大镜、清除键都自绘，输入框本体 frame(false)（同 Symbol）。
        self.search_box(ui, &painter, search_rect);

        // 置顶键：图钉，默认置顶（accent 色 + 淡底），点一下切换。
        self.top_button(ui, &painter, top_rect);

        // 关闭键：×，悬停铺 danger 红底（Dict 色板里的红，Symbol 的红 ❌ 同一个意思）。
        let close = ui.interact(close_rect, egui::Id::unique("title_close"), Sense::click());
        if close.hovered() {
            painter.rect_filled(close_rect, CornerRadius::same(5), p.danger);
        }
        let cc = close_rect.center();
        let d = 5.0;
        let stroke = Stroke::new(1.4, if close.hovered() { Color32::WHITE } else { p.on_title });
        painter.line_segment([pos2(cc.x - d, cc.y - d), pos2(cc.x + d, cc.y + d)], stroke);
        painter.line_segment([pos2(cc.x + d, cc.y - d), pos2(cc.x - d, cc.y + d)], stroke);
        close.clone().on_hover_text("关闭");
        if close.clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }

    /// 搜索框：圆角胶囊底 + 1px 边（聚焦时边变 accent）+ 放大镜 + 有字时的清除键，
    /// 文字由 `frame(false)` 的 TextEdit 画，跟 Symbol 一致。
    fn search_box(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, rect: egui::Rect) {
        let p = pal(self.dark);
        let edit_id = egui::Id::unique("search_edit");
        let focused = ui.memory(|m| m.has_focus(edit_id));
        let stroke = if focused { p.accent } else { p.border };
        painter.rect(
            rect,
            CornerRadius::same(12),
            p.surface,
            Stroke::new(1.0, stroke),
            egui::StrokeKind::Inside,
        );

        // 左侧图标＝模式切换键：字根模式画放大镜，注释模式画一本书。
        // 命中区放宽到 24×24（视觉上仍是小图标），点一下切模式。
        let icon_rect =
            egui::Rect::from_center_size(pos2(rect.left() + 13.0, rect.center().y), vec2(24.0, 24.0));
        let icon = ui.interact(icon_rect, egui::Id::unique("mode_toggle"), Sense::click());
        let icon_col = if icon.hovered() { p.text } else { p.muted };
        if icon.hovered() {
            painter.rect_filled(icon_rect, CornerRadius::same(5), title_hover(self.dark));
        }
        if self.mode == Mode::Roots {
            // 放大镜：一个圆 + 一段斜柄。
            let mag = pos2(rect.left() + 12.0, rect.center().y - 1.0);
            painter.circle_stroke(mag, 4.0, Stroke::new(1.2, icon_col));
            painter.line_segment(
                [pos2(mag.x + 3.0, mag.y + 3.0), pos2(mag.x + 6.5, mag.y + 6.5)],
                Stroke::new(1.2, icon_col),
            );
        } else {
            // 注释模式：一本翻开的书（两条弧边 + 中缝）。
            let bx = rect.left() + 7.0;
            let by = rect.center().y;
            let st = Stroke::new(1.2, icon_col);
            painter.line_segment([pos2(bx + 5.5, by - 5.0), pos2(bx + 5.5, by + 5.0)], st);
            painter.line_segment([pos2(bx + 0.5, by - 4.0), pos2(bx + 5.5, by - 2.5)], st);
            painter.line_segment([pos2(bx + 0.5, by - 4.0), pos2(bx + 0.5, by + 5.0)], st);
            painter.line_segment([pos2(bx + 0.5, by + 5.0), pos2(bx + 5.5, by + 3.5)], st);
            painter.line_segment([pos2(bx + 5.5, by - 2.5), pos2(bx + 10.5, by - 4.0)], st);
            painter.line_segment([pos2(bx + 10.5, by - 4.0), pos2(bx + 10.5, by + 5.0)], st);
            painter.line_segment([pos2(bx + 10.5, by + 5.0), pos2(bx + 5.5, by + 3.5)], st);
        }
        // 悬停提示：说明这个键干什么，以及等效热键（用户要求把 Ctrl+Tab 写在这里）。
        let tip = if self.mode == Mode::Roots {
            "切换到注释查询\n快捷键：Ctrl+Tab"
        } else {
            "切换到字根查询\n快捷键：Ctrl+Tab"
        };
        let clicked = icon.clone().on_hover_text(tip).clicked();

        let has_clear = !self.query.is_empty();
        let right = rect.right() - if has_clear { 22.0 } else { 8.0 };
        // 输入区给满胶囊内高（上下各让 1px 描边），再让 TextEdit 自己垂直居中；
        // 左边离图标按钮的悬停背景留 3px。
        let edit = egui::Rect::from_min_max(
            pos2(icon_rect.right() + 3.0, rect.top() + 1.0),
            pos2(right.max(icon_rect.right() + 6.0), rect.bottom() - 1.0),
        );

        let mut changed = false;
        ui.scope_builder(UiBuilder::new().max_rect(edit), |ui| {
            let resp = ui.add_sized(
                edit.size(),
                TextEdit::singleline(&mut self.query)
                    .id(edit_id)
                    .frame(egui::Frame::NONE)
                    .margin(Vec2::ZERO)
                    .hint_text(RichText::new(if self.mode == Mode::Dict {
                        "输入单词或编码查注释"
                    } else {
                        "编码/汉字/拼音/Unicode"
                    })
                    .color(p.muted))
                    .font(FontId::proportional(SEARCH_SIZE))
                    .align(Align2::LEFT_CENTER),
            );
            changed = resp.changed();
            if self.need_focus {
                resp.request_focus();
                self.need_focus = false;
            }
        });
        if changed {
            self.search();
        }
        // 点图标＝切模式。放在输入处理之后：切完 `search()` 里已经算好另一种查询的结果。
        if clicked {
            let ctx = ui.ctx().clone();
            self.toggle_mode(&ctx);
        }

        if has_clear {
            let cr = egui::Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), vec2(14.0, 14.0));
            let cresp = ui.interact(cr, egui::Id::unique("search_clear"), Sense::click());
            if cresp.hovered() {
                painter.circle_filled(cr.center(), 7.0, Color32::from_white_alpha(18));
            }
            let cc = if cresp.hovered() { p.text } else { p.muted };
            let k = 3.0;
            let stroke = Stroke::new(1.2, cc);
            painter.line_segment(
                [pos2(cr.center().x - k, cr.center().y - k), pos2(cr.center().x + k, cr.center().y + k)],
                stroke,
            );
            painter.line_segment(
                [pos2(cr.center().x + k, cr.center().y - k), pos2(cr.center().x - k, cr.center().y + k)],
                stroke,
            );
            cresp.clone().on_hover_text("清空");
            if cresp.clicked() {
                self.query.clear();
                self.search();
            }
        }
    }

    /// 置顶键：手绘「横条 + 上箭头」符号。浅色主题激活时 accent 蓝 + 淡蓝底；
    /// 深色主题激活时用 `#A8BFC9` 且**不铺底色**（只有悬停才给一层淡淡的白）。
    /// 系统侧的置顶用 `ViewportCommand::WindowLevel`，与启动时 builder 里的初值一致。
    fn top_button(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, rect: egui::Rect) {
        let p = pal(self.dark);
        let on = self.on_top;
        let resp = ui.interact(rect, egui::Id::unique("title_top"), Sense::click());
        if on && !self.dark {
            // 浅色主题：accent 淡底，标出「已置顶」。
            painter.rect_filled(rect, CornerRadius::same(5), accent_soft(self.dark));
        } else if resp.hovered() {
            // 深色激活态不铺底，只在鼠标悬停时给一点反馈。
            painter.rect_filled(rect, CornerRadius::same(5), title_hover(self.dark));
        }

        let c = rect.center();
        let col = if on {
            if self.dark { ON_TOP_DARK } else { p.accent }
        } else {
            p.muted
        };
        // 置顶符号（照用户给的图）：顶上一道横条 + 向上的箭头（翼 + 竖杆），整符号 14×12。
        // 横条和竖杆用填充矩形画在**整数像素**上：既不会糊成两格灰，也不会左右偏半格
        // （之前用 line_segment 画 1.4px 的竖杆，抗锯齿把重心推到 c.x+0.5，看着不在中间）。
        let cx = c.x.round();
        // 横条压成 1px、整符号再上移 1px（所以 cy 回到取整值本身，不再 +1）。
        let cy = c.y.round();
        let y_bar = cy - 6.0; // 横条那 1 行
        let y_tip = cy - 5.0; // 箭头尖（紧贴横条下沿）
        let y_tail = cy + 6.0; // 竖杆末端：共 11 行（y 12..22）
        painter.rect_filled(
            egui::Rect::from_min_max(pos2(cx - 7.0, y_bar), pos2(cx + 7.0, y_bar + 1.0)),
            0.0,
            col,
        );
        painter.rect_filled(
            egui::Rect::from_min_max(pos2(cx - 1.0, y_tip), pos2(cx + 1.0, y_tail)),
            0.0,
            col,
        );
        let s = Stroke::new(1.6, col);
        painter.line_segment([pos2(cx - 5.0, y_tip + 5.0), pos2(cx, y_tip)], s);
        painter.line_segment([pos2(cx + 5.0, y_tip + 5.0), pos2(cx, y_tip)], s);

        if resp.clicked() {
            self.on_top = !self.on_top;
            self.raw.always_on_top = self.on_top;
            // 立刻落盘：否则重启就忘了（跟深浅色一样处理）。
            self.commit_on_top();
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::WindowLevel(if self.on_top {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                }));
        }
        resp.on_hover_text(if on { "置顶：已开启" } else { "置顶：已关闭" });
    }

    /// 表头：整条 surface_alt 底色 + 列名 + 底部分隔线（原版就是这么一条带）。
    /// 列名在两向都居中：水平落在自己那一列的中间，垂直落在这一条带的中间。
    fn header(&self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD_H), Sense::hover());
        let pal = pal(self.dark);
        let font = FontId::proportional(HEADER_SIZE);
        let color = pal.text;
        let cy = rect.center().y;
        let p = ui.painter();

        p.rect_filled(rect, 0.0, pal.surface_alt);

        // 注释模式只有两列：关键字、注释。
        if self.mode == Mode::Dict {
            // 「关键字」跟下面内容一样**在列内水平居中**（下方词条也是居中的，表头对齐才不突兀）。
            p.text(
                pos2(rect.left() + self.dict_word_w() * 0.5, cy),
                Align2::CENTER_CENTER,
                "关键字",
                font.clone(),
                color,
            );
            p.text(
                pos2(rect.left() + self.dict_word_w() + DICT_PAD_X, cy),
                Align2::LEFT_CENTER,
                "注释",
                font.clone(),
                color,
            );
            p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, pal.divider));
            return;
        }

        // 列名左对齐：x 取各列内容的起始横坐标（汉字列 = PAD_X、拼音列 = pinyin_x()、
        // 码表列 = x_of()），与下面数据行里第一个字的左缘对齐，不再居中。
        if self.cols.hanzi_show {
            p.text(
                pos2(rect.left() + PAD_X, cy),
                Align2::LEFT_CENTER,
                "汉字",
                font.clone(),
                color,
            );
        }
        if self.cols.pinyin_show {
            p.text(
                pos2(rect.left() + self.cols.pinyin_x(), cy),
                Align2::LEFT_CENTER,
                "拼音",
                font.clone(),
                color,
            );
        }
        for (i, name) in self.cols.names.iter().enumerate() {
            if !self.cols.visible(i) {
                continue;
            }
            let x = self.cols.x_of(i);
            p.text(pos2(rect.left() + x, cy), Align2::LEFT_CENTER, name, font.clone(), color);
        }
        p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, pal.divider));
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        if self.mode == Mode::Dict {
            self.dict_table(ui);
            return;
        }
        // 只占列表那一块。
        let (rect, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), self.page_step() - LINE_H),
            Sense::hover(),
        );
        let pal = pal(self.dark);
        let painter = ui.painter().clone();
        // 汉字/拼音字号可在「反查设置」里改；Unicode 那行小字跟着汉字字号等比缩。
        let hanzi_size = self.hanzi_size();
        let hanzi_font = FontId::proportional(hanzi_size);
        let uni_font = FontId::proportional(UNICODE_SIZE.min(hanzi_size - 5.0).max(8.0));
        let pinyin_font = FontId::proportional(self.pinyin_size());
        let row_h = self.row_h();
        let code_font = FontId::new(CODE_SIZE, FontFamily::Monospace);
        let text_color = pal.text;
        let weak = pal.muted;
        let accent = pal.accent_text;
        let line = Stroke::new(1.0, pal.divider);
        // 悬停行：文字色 6% 叠在底上（windui 的 hover_overlay 就是这一档）。
        let hover = Color32::from_rgba_unmultiplied(pal.text.r(), pal.text.g(), pal.text.b(), 15);
        // 编码相对字根右移「一个空格」：按等宽网格取一个字符位的宽度
        // （等宽字体里空格宽＝字符宽；雅黑不是等宽，直接用空格宽只有 4px，看不出来）。
        let code_dx = ui.ctx().fonts_mut(|f| f.glyph_width(&code_font, '0')).max(1.0);

        let pitch = self.pitch_rows();
        let first = (self.scroll / pitch).floor().max(0.0) as usize;
        let last = (((self.scroll + rect.height()) / pitch).ceil() as usize).min(self.results.len());

        for i in first..last {
            let row = &self.results[i];
            let y = rect.top() + i as f32 * pitch - self.scroll;
            let r = egui::Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), row_h));
            let resp = ui.interact(r, egui::Id::unique(("row", i)), Sense::click());
            if resp.hovered() {
                painter.rect_filled(r, 0.0, hover);
            }
            if resp.secondary_clicked() {
                ui.ctx().copy_text(self.row_text(i));
            }
            let p = painter.with_clip_rect(rect.intersect(r));

            // 汉字 + Unicode：整块按行高垂直居中（不再从行顶往下摞）。
            if self.cols.hanzi_show {
                let glyph = p.layout_no_wrap(row.glyph.clone(), hanzi_font.clone(), text_color);
                let uni = p.layout_no_wrap(row.unicode.clone(), uni_font.clone(), weak);
                let block = glyph.size().y + GLYPH_GAP + uni.size().y;
                let top = r.top() + ((row_h - block) * 0.5).max(1.0);
                p.galley(pos2(r.left() + PAD_X, top), glyph.clone(), text_color);
                p.galley(pos2(r.left() + PAD_X, top + glyph.size().y + GLYPH_GAP), uni, weak);
            }

            // 拼音：按实际折行高度居中（多音字最多三行）；路径设置里可以关掉这一列。
            if self.cols.pinyin_show {
                let pw = self.cols.pinyin_w - 4.0;
                let pinyin = p.layout(row.pinyin.clone(), pinyin_font.clone(), weak, pw);
                let pinyin_rect =
                    egui::Rect::from_min_size(pos2(r.left() + self.cols.pinyin_x(), r.top()), vec2(pw, row_h));
                let py = r.top() + ((row_h - pinyin.size().y) * 0.5).max(0.5);
                painter
                    .with_clip_rect(pinyin_rect.intersect(rect))
                    .galley(pos2(pinyin_rect.left(), py), pinyin, weak);
            }

            // 码 + 字根：同样整块居中。
            for (c, code) in row.codes.iter().enumerate() {
                if !self.cols.visible(c) {
                    continue;
                }
                let x = rect.left() + self.cols.x_of(c);
                let w = self.cols.widths.get(c).copied().unwrap_or(100.0);
                let cell = egui::Rect::from_min_size(pos2(x, r.top()), vec2(w, row_h));
                let cp = painter.with_clip_rect(cell.intersect(rect));
                let (txt, color) = if code.trim().is_empty() { ("—", weak) } else { (code.as_str(), accent) };
                let code_g = cp.layout_no_wrap(txt.to_owned(), code_font.clone(), color);
                let roots_g = row
                    .roots
                    .get(c)
                    .filter(|v| !v.trim().is_empty())
                    .map(|roots| {
                        let fam = row.fonts.get(c).map(String::as_str).unwrap_or("");
                        cp.layout_no_wrap(
                            roots.clone(),
                            FontId::new(ROOTS_SIZE, fonts::roots_family(fam)),
                            text_color,
                        )
                    });
                let h = code_g.size().y
                    + roots_g.as_ref().map(|g| CODE_GAP + g.size().y).unwrap_or(0.0);
                // 整块再上提 1px：原来字根底边顶在行分隔线上，看着太挤。
                // 码 + 字根这一块比行高还高一点，别再夹到 0（那样上提/下移就失效了），
                // 允许小幅负偏移，由画布的 clip_rect 去裁。
                let top = cell.top() + ((row_h - h) * 0.5 - ROOTS_LIFT).max(-6.0);
                // 编码与字根左对齐后右移一个空格（等宽字体的一个字符位）。
                cp.galley(pos2(cell.left() + code_dx, top), code_g.clone(), color);
                if let Some(g) = roots_g {
                    cp.galley(pos2(cell.left(), top + code_g.size().y + CODE_GAP), g, text_color);
                }
            }

            painter.hline(rect.x_range(), r.bottom(), line);
        }

        if self.results.is_empty() {
            ui.centered_and_justified(|ui| ui.label(RichText::new("没有匹配结果").weak()));
        }
    }

    /// 注释模式的结果表：只两列——「字符/编码」与「注释」。
    ///
    /// 第一列上半是词条名（text 列），下面灰色小字是编码（code 列）。
    /// 第二列按来源分块：每块以 `[词库名]`（#CD853F）起头，紧跟释义；
    /// 换一份词库就换一块（块间留 `DICT_FROM_GAP`）。释义折行，超出用「…」收尾。
    /// 量每一行的高度：注释按实际折行数算，第一列（词条+编码）也可能折行。
    ///
    /// 只在「注释列宽度变了 / 字号变了 / 内容变了」时重量（结果记在 `row.h` 与
    /// `row.measured_w` 里），平时每帧只读缓存，不会每次都排一遍文字。
    fn measure_dict_rows(&mut self, ctx: &egui::Context, text_w: f32) {
        let word_w = self.dict_word_w() - DICT_PAD_X * 2.0;
        let word_size = self.dict_word_size();
        let text_size = self.dict_text_size();
        for row in &mut self.dict_rows {
            if (row.measured_w - text_w).abs() < 0.5 && row.h > 0.0 {
                continue;
            }
            row.measured_w = text_w;
            // 第一列：词条（可折行）+ 编码小字。用与绘制**同一个 job** 量，高度才不会差。
            let word_job = dict_centered_job(
                &row.word,
                FontId::proportional(word_size),
                Color32::PLACEHOLDER,
                word_w,
            );
            let mut left_h = ctx.fonts_mut(|f| f.layout_job(word_job)).size().y;
            if !row.code.trim().is_empty() {
                let code_job = dict_centered_job(
                    &row.code,
                    FontId::new(DICT_CODE_SIZE, FontFamily::Monospace),
                    Color32::PLACEHOLDER,
                    word_w,
                );
                left_h += GLYPH_GAP + ctx.fonts_mut(|f| f.layout_job(code_job)).size().y;
            }
            // 第二列：各来源块累加。
            let mut right_h = 0.0;
            for (k, (from, text)) in row.froms.iter().enumerate() {
                if k > 0 {
                    right_h += DICT_FROM_GAP;
                }
                let job = dict_block_job(from, text, text_w, text_size, Color32::PLACEHOLDER);
                let g = ctx.fonts_mut(|f| f.layout_job(job));
                right_h += g.size().y;
            }
            let h = DICT_TEXT_TOP + left_h.max(right_h) + DICT_TEXT_BOTTOM;
            row.h = h.clamp(DICT_ROW_MIN_H, DICT_ROW_MAX_H);
        }
    }

    fn dict_table(&mut self, ui: &mut egui::Ui) {
        // 表格只占一屏，多出来的靠 scroll 翻。一屏高度按实测行高算。
        let vh = self.dict_viewport_h();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), vh), Sense::hover());
        let pal = pal(self.dark);
        let painter = ui.painter().clone();
        let word_size = self.dict_word_size();
        let text_size = self.dict_text_size();
        let word_font = FontId::proportional(word_size);
        let code_font = FontId::new(DICT_CODE_SIZE, FontFamily::Monospace);
        let hover = Color32::from_rgba_unmultiplied(pal.text.r(), pal.text.g(), pal.text.b(), 15);
        let line = Stroke::new(1.0, pal.divider);
        // 两列宽度都取自「注释设置」里的设置（注释列设为 0 时自动吃满）。
        let word_col_w = self.dict_word_w();
        let word_w = word_col_w - DICT_PAD_X * 2.0;
        let text_x = rect.left() + word_col_w + DICT_PAD_X;
        let text_w = self.dict_text_w();

        if self.dict_rows.is_empty() {
            ui.centered_and_justified(|ui| ui.label(RichText::new("没有匹配的注释").weak()));
            return;
        }

        // 先按当前宽度把行高量出来，下面的位置与窗口高度都以它为准。
        let ctx = ui.ctx().clone();
        self.measure_dict_rows(&ctx, text_w);
        let offs = self.dict_offsets();

        for i in 0..self.dict_rows.len() {
            let row = self.dict_rows[i].clone();
            let top_off = offs[i];
            let h = row.h.max(DICT_ROW_MIN_H);
            let y = rect.top() + top_off - self.scroll;
            let r = egui::Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), h));
            if r.bottom() < rect.top() || r.top() > rect.bottom() {
                continue;
            }
            let resp = ui.interact(r, egui::Id::unique(("dict_row", i)), Sense::click());
            if resp.hovered() {
                painter.rect_filled(r, 0.0, hover);
            }
            if resp.secondary_clicked() {
                let mut s = String::new();
                for (from, text) in &row.froms {
                    if !s.is_empty() {
                        s.push('\n');
                    }
                    s.push_str(&format!("{}\t[{}]{}", row.word, from, text));
                }
                ui.ctx().copy_text(s);
            }
            let p = painter.with_clip_rect(rect.intersect(r));

            // 第一列：词条 + 编码小字，可折行且每行**水平居中**，整块在行内**垂直居中**。
            let word_cell =
                egui::Rect::from_min_size(pos2(r.left(), r.top()), vec2(word_col_w, h));
            let wp = painter.with_clip_rect(word_cell.intersect(rect));
            let cx = word_cell.center().x;
            let wjob = dict_centered_job(&row.word, word_font.clone(), pal.accent_text, word_w);
            let wg = wp.layout_job(wjob.clone());
            let cjob = if row.code.trim().is_empty() {
                None
            } else {
                Some(dict_centered_job(&row.code, code_font.clone(), pal.muted, word_w))
            };
            let code_h = cjob
                .as_ref()
                .map(|j| wp.layout_job(j.clone()).size().y)
                .unwrap_or(0.0);
            let left_h = wg.size().y + if cjob.is_some() { GLYPH_GAP + code_h } else { 0.0 };
            let left_y = r.top() + ((h - left_h) * 0.5).max(DICT_TEXT_TOP);
            draw_centered(&wp, cx, left_y, wjob);
            if let Some(job) = cjob {
                draw_centered(&wp, cx, left_y + wg.size().y + GLYPH_GAP, job);
            }

            // 第二列：每个来源一块，`[词库名]` 用 #CD853F，释义接在后面。
            // 先把各块的实际高度量出来，整块在行内**垂直居中**。
            let jobs: Vec<egui::text::LayoutJob> = row
                .froms
                .iter()
                .map(|(from, text)| dict_block_job(from, text, text_w, text_size, pal.text))
                .collect();
            let galleys: Vec<_> = jobs.iter().map(|j| p.layout_job(j.clone())).collect();
            let right_h: f32 = galleys.iter().map(|g| g.size().y).sum::<f32>()
                + (row.froms.len().saturating_sub(1)) as f32 * DICT_FROM_GAP;
            let mut by = r.top() + ((h - right_h) * 0.5).max(DICT_TEXT_TOP);
            for g in galleys {
                p.galley(pos2(text_x, by), g.clone(), pal.text);
                by += g.size().y + DICT_FROM_GAP;
            }

            painter.hline(rect.x_range(), r.bottom(), line);
        }
        // 表格底部外框线（与字根模式一致：最后也有一条分隔线）。
        painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
    }


    fn row_text(&self, i: usize) -> String {
        let row = &self.results[i];
        let mut s = format!("{}　{}\n", row.glyph, row.pinyin);
        let mut first = true;
        for c in 0..row.codes.len() {
            if !self.cols.visible(c) {
                continue;
            }
            if !first {
                s.push('\n');
            }
            first = false;
            let name = self.cols.names.get(c).map(String::as_str).unwrap_or("");
            let roots = row.roots.get(c).map(String::as_str).unwrap_or("");
            s.push_str(&format!("{name}：{}　{roots}", row.codes[c]));
        }
        s
    }

    /// 「界面设置」：改成跟「路径设置」同一种独立窗口（同样的圆角卡片 + 标题条），
    /// 最上面是界面字体选择，下面两行最小/最大行数（‹ 值 › 步进器）。
    fn ui_settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_ui_settings {
            return;
        }
        let c = ctx.clone();
        // 窗口比卡片高：多出来的那截是透明区，专门给字体下拉列表浮着用。
        let want = vec2(
            UI_SETTINGS_W,
            ui_settings_card_h()
                + font_popup_room()
                + if self.font_custom { CUSTOM_FONT_ROW_H } else { 0.0 },
        );
        let vid = egui::ViewportId::from_hash_of("ui_settings");
        // 新窗被创建时 winit 先给一个系统默认尺寸（本机实测 1440x857），我们请求的
        // 尺寸下一帧才生效——中间那几十毫秒会闪出一个大窗。所以第一帧建成**隐藏**的，
        // 等尺寸落定了下一帧再显形（下面 show_now 那段）。
        let show_now = self.pending_show == Some(vid);
        if show_now {
            self.pending_show = None;
        }
        if self.ui_pose_pending || show_now {
            // 建窗和显形这两帧别等事件，否则窗口要等到下次鼠标动才画出来。
            c.request_repaint();
        }
        let mut vb = egui::ViewportBuilder::default()
            .with_title("界面设置")
            .with_visible(!self.ui_pose_pending)
            .with_inner_size([want.x, want.y])
            .with_decorations(false)
            .with_transparent(true)
            // 跟着主窗走：主窗置顶时设置窗也置顶，否则会被主窗压在下面。
            .with_window_level(if self.on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
            .with_resizable(false);
        // 位置只在刚打开那一帧给一次，之后让用户自己拖。
        if self.ui_pose_pending || show_now {
            if let Some(p) = dialog_position(ctx, want) {
                vb = vb.with_position(p);
            }
        }
        let close = c.show_viewport_immediate(
            vid,
            vb,
            |ui, _class| {
                if self.ui_pose_pending {
                    self.ui_pose_pending = false;
                    // 这一帧建的是隐藏窗，等尺寸落定再显形。
                    self.pending_show = Some(vid);
                }
                #[cfg(windows)]
                win_edge::fix_top_edge(win_edge::Win::UiSettings);
                let p = pal(self.dark);
                // 卡片永远按固定尺寸铺，窗口加高的部分留白给下拉列表。
                let card = egui::Rect::from_min_size(
                    ui.max_rect().min,
                    vec2(
                        UI_SETTINGS_W,
                        ui_settings_card_h() + if self.font_custom { CUSTOM_FONT_ROW_H } else { 0.0 },
                    ),
                );
                let (body, closed) = dialog_shell_in(ui, self.dark, "界面设置", card);
                let mut close = closed;
                ui.spacing_mut().interact_size.y = FIELD_H;

                let left = body.left();
                let right = body.right();
                let row_h = FIELD_H;
                let label = FontId::proportional(UI_SIZE);
                let mut y = body.top();

                // 一、界面字体：下拉框列出系统里确实存在的几套中文字体。
                ui.painter().text(
                    pos2(left, y + row_h * 0.5),
                    Align2::LEFT_CENTER,
                    "界面字体：",
                    label.clone(),
                    p.muted,
                );
                let combo_w = (right - left - FIELD_LABEL_W).max(80.0);
                let combo_rect =
                    egui::Rect::from_min_size(pos2(left + FIELD_LABEL_W, y), vec2(combo_w, row_h));
                let mut cui = ui.new_child(
                    UiBuilder::new().max_rect(combo_rect).layout(Layout::left_to_right(Align::Center)),
                );
                // 界面字体：下拉框列出系统里确实存在的几套中文字体，末项是「自定义」。
                let cur = if self.font_custom {
                    "自定义".to_owned()
                } else {
                    fonts::label_of(&self.font_draft)
                };
                egui::ComboBox::from_id_salt("ui_font")
                    .width(combo_w - 4.0)
                    .height(FONT_POPUP_MAX_H)
                    .selected_text(RichText::new(cur).size(UI_SIZE))
                    .show_ui(&mut cui, |ui| {
                        // 「自定义」放第一项：列表一展开就看得见，不用先滚一段。
                        if ui
                            .selectable_label(self.font_custom, RichText::new("自定义").size(UI_SIZE))
                            .clicked()
                        {
                            self.font_custom = true;
                            ui.close();
                        }
                        ui.separator();
                        for f in fonts::UI_FONTS {
                            let picked = !self.font_custom && self.font_draft == f.key;
                            if ui
                                .selectable_label(picked, RichText::new(f.label).size(UI_SIZE))
                                .clicked()
                            {
                                self.font_draft = f.key.to_owned();
                                self.font_custom = false;
                                ui.close();
                            }
                        }
                        // 列表比窗口高，能滚：滚动条常驻，别让人以为后面没东西了。
                        ui.style_mut().spacing.scroll.bar_width = 5.0;
                        ui.style_mut().spacing.scroll.floating = false;
                    });
                y += row_h + 12.0;

                // 选「自定义」才多这一行，就贴在下拉框下面。
                if self.font_custom {
                    ui.painter().text(
                        pos2(left, y + row_h * 0.5),
                        Align2::LEFT_CENTER,
                        "字体路径：",
                        label.clone(),
                        p.muted,
                    );
                    let field_w = (right - left - FIELD_LABEL_W - BROWSE_W - 14.0).max(60.0);
                    let edit_rect =
                        egui::Rect::from_min_size(pos2(left + FIELD_LABEL_W, y), vec2(field_w, row_h));
                    let mut eui = ui.new_child(
                        UiBuilder::new()
                            .max_rect(edit_rect)
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    // 框就这么宽，长路径显示不全，悬停给完整的一串。
                    eui.add_sized(
                        vec2(field_w, row_h),
                        TextEdit::singleline(&mut self.font_path)
                            .font(FontId::proportional(UI_SIZE))
                            .hint_text("字体文件路径")
                            .margin(vec2(6.0, 4.0)),
                    )
                    .on_hover_text(&self.font_path);
                    let btn_rect = egui::Rect::from_min_size(
                        pos2(left + FIELD_LABEL_W + field_w + 6.0, y),
                        vec2(BROWSE_W, row_h),
                    );
                    let mut bui = ui.new_child(
                        UiBuilder::new()
                            .max_rect(btn_rect)
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    if bui
                        .add_sized(vec2(BROWSE_W, row_h), egui::Button::new("浏览…"))
                        .clicked()
                    {
                        if let Some(path) = pick_font_file(&self.font_path) {
                            self.font_path = path;
                        }
                    }
                    y += row_h + 10.0;
                }

                ui.painter()
                    .hline(egui::Rangef::new(left, right), y, Stroke::new(1.0, p.divider));
                y += 13.0;

                // 二、最小 / 最大行数。
                ui.painter().text(
                    pos2(left, y + row_h * 0.5),
                    Align2::LEFT_CENTER,
                    "最小行数：",
                    label.clone(),
                    p.muted,
                );
                let pill = egui::Rect::from_min_size(
                    pos2(left + FIELD_LABEL_W, y),
                    vec2(right - left - FIELD_LABEL_W, row_h),
                );
                let painter = ui.painter().clone();
                stepper(ui, &painter, pill, self.dark, "min_rows", &mut self.rows_draft.0, 1..=10);
                y += row_h + 10.0;

                ui.painter().text(
                    pos2(left, y + row_h * 0.5),
                    Align2::LEFT_CENTER,
                    "最大行数：",
                    label,
                    p.muted,
                );
                let pill = egui::Rect::from_min_size(
                    pos2(left + FIELD_LABEL_W, y),
                    vec2(right - left - FIELD_LABEL_W, row_h),
                );
                let lo = self.rows_draft.0.clamp(1, 10);
                stepper(ui, &painter, pill, self.dark, "max_rows", &mut self.rows_draft.1, lo..=10);

                // 底部按钮：右对齐，取消 / 应用（应用后窗口不关，能接着调）。
                let foot = egui::Rect::from_min_max(
                    pos2(left, body.bottom() - row_h),
                    pos2(right, body.bottom()),
                );
                if !self.ui_msg.is_empty() {
                    ui.painter().text(
                        pos2(left, foot.center().y),
                        Align2::LEFT_CENTER,
                        &self.ui_msg,
                        FontId::proportional(SEARCH_SIZE - 2.0),
                        p.danger,
                    );
                }
                let mut f = ui.new_child(
                    UiBuilder::new().max_rect(foot).layout(Layout::right_to_left(Align::Center)),
                );
                f.spacing_mut().item_spacing.x = 8.0;
                // 右对齐布局，加入顺序 = 从右往左：保存并重载 / 应用 / 取消。
                let primary = egui::Button::new(RichText::new("保存并重载").color(Color32::WHITE))
                    .fill(p.accent)
                    .stroke(Stroke::NONE);
                if f.add(primary).clicked() {
                    self.commit_ui(&c, true);
                    close = true;
                }
                if f.button("应用").clicked() {
                    self.commit_ui(&c, false);
                }
                if f.button("取消").clicked() {
                    close = true;
                }
                close
            },
        );
        if show_now {
            c.send_viewport_cmd_to(vid, ViewportCommand::Visible(true));
        }
        if close {
            self.show_ui_settings = false;
            self.pending_show = None;
        }
    }

    /// 行数步进器由自由函数 `stepper` 画（借用 self 的字段比借用整个 self 干净）。


    /// 主题切换立刻落盘：只改**磁盘快照**上的 `dark_mode` 再写，
    /// 路径设置里只点了「应用」（还没保存）的改动不会被顺手带进 config.toml（同 `commit_ui`）。
    fn commit_dark(&mut self) {
        let mut disk = self.persisted.clone();
        disk.dark_mode = self.dark;
        match std::fs::write(&self.cfg_path, disk.to_toml()) {
            Ok(()) => self.persisted = disk,
            Err(e) => self.ui_msg = format!("写 config.toml 失败：{e}"),
        }
    }

    /// 置顶状态变化时立刻写盘（跟 `commit_dark` 同一套路：
    /// 以磁盘快照为底，只改这一个键，别把别的窗里「应用」还没保存的改动带下去）。
    fn commit_on_top(&mut self) {
        let mut disk = self.persisted.clone();
        disk.always_on_top = self.on_top;
        match std::fs::write(&self.cfg_path, disk.to_toml()) {
            Ok(()) => self.persisted = disk,
            Err(e) => self.ui_msg = format!("写 config.toml 失败：{e}"),
        }
    }

    /// 界面设置里的「应用」：界面字体与行数区间立即生效，并写回 config.toml。
    /// 把「界面设置」的草稿落到内存；`save` 为真时再写 config.toml。
    ///
    /// 跟另外两个设置窗一致：`save=false`（「应用」）只让本次运行生效，
    /// `save=true`（「保存并重载」）才写盘。以前这里不管点哪个都会写文件。
    fn commit_ui(&mut self, ctx: &egui::Context, save: bool) {
        let lo = self.rows_draft.0.clamp(1, 10);
        let hi = self.rows_draft.1.clamp(lo, 10);
        self.min_rows = lo;
        self.max_rows = hi;
        self.ui_font = if self.font_custom {
            self.font_path.trim().to_owned()
        } else {
            self.font_draft.clone()
        };
        self.scroll = 0.0;
        self.raw.view_rows = hi;
        self.raw.view_rows_min = Some(lo);
        self.raw.view_rows_max = Some(hi);
        self.raw.ui_font = self.ui_font.clone();
        if save {
            // 写盘时以「磁盘快照 + 这次的行数/字体」为底：别的设置窗里只点了「应用」的
            // 改动仍留在内存，不会被这里顺手写进文件。
            let mut disk = self.persisted.clone();
            disk.view_rows = hi;
            disk.view_rows_min = Some(lo);
            disk.view_rows_max = Some(hi);
            disk.ui_font = self.ui_font.clone();
            self.ui_msg = match std::fs::write(&self.cfg_path, disk.to_toml()) {
                Ok(()) => {
                    self.persisted = disk;
                    String::new()
                }
                Err(e) => format!("写 config.toml 失败：{e}"),
            };
        } else {
            self.ui_msg.clear();
        }
        fonts::install(ctx, &self.cfg, &self.ui_font);
        // 自定义字体路径敲错 / 没选时给句话，不然用户以为已经换上了（写盘失败的消息优先）。
        if self.ui_msg.is_empty() {
            if self.font_custom && self.ui_font.is_empty() {
                self.ui_msg = "自定义字体还没选文件，用的是默认字体".to_owned();
            } else if let Some(warn) = fonts::check(&self.ui_font) {
                self.ui_msg = warn;
            }
        }
        self.last_size = None;
        self.sync_window_size(ctx);
    }

    /// 「反查设置」：码表/拼音/汉字列的设置（注释词库挪到「注释设置」窗）。
    fn path_settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_path_settings {
            return;
        }
        let c = ctx.clone();
        let want = vec2(PATH_W, self.path_settings_height());
        let vid = egui::ViewportId::from_hash_of("path_settings");
        // 新窗被创建时 winit 先给一个系统默认尺寸（本机实测 1440x857），我们请求的
        // 尺寸下一帧才生效——中间那几十毫秒会闪出一个大窗。所以第一帧建成**隐藏**的，
        // 等尺寸落定了下一帧再显形（下面 show_now 那段）。
        let show_now = self.pending_show == Some(vid);
        if show_now {
            self.pending_show = None;
        }
        if self.path_pose_pending || show_now {
            // 建窗和显形这两帧别等事件，否则窗口要等到下次鼠标动才画出来。
            c.request_repaint();
        }
        let mut vb = egui::ViewportBuilder::default()
            .with_title("反查设置")
            .with_visible(!self.path_pose_pending)
            .with_inner_size([want.x, want.y])
            .with_decorations(false)
            .with_transparent(true)
            // 同界面设置：跟随主窗的置顶状态。
            .with_window_level(if self.on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
            .with_resizable(false);
        // 位置只在刚打开那一帧给一次，之后让用户自己拖。
        if self.path_pose_pending || show_now {
            if let Some(p) = dialog_position(ctx, want) {
                vb = vb.with_position(p);
            }
        }
        let close = c.show_viewport_immediate(
            vid,
            vb,
            |ui, _class| {
                let p = pal(self.dark);
                if self.path_pose_pending {
                    self.path_pose_pending = false;
                    // 这一帧建的是隐藏窗，等尺寸落定再显形。
                    self.pending_show = Some(vid);
                }
                #[cfg(windows)]
                win_edge::fix_top_edge(win_edge::Win::PathSettings);
                let (body, closed) = dialog_shell(ui, self.dark, "反查设置");
                let mut close = closed;
                // 按钮跟界面设置一样高（默认 interact_size.y 只有 18，按钮会显小）。
                ui.spacing_mut().interact_size.y = FIELD_H;

                let foot_h = 30.0;
                let list_rect = egui::Rect::from_min_max(
                    body.min,
                    pos2(body.right(), body.bottom() - foot_h - 10.0),
                );
                let mut list_ui = ui.new_child(
                    UiBuilder::new().max_rect(list_rect).layout(Layout::top_down(Align::Min)),
                );
                list_ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                let n_schemas = self.path_draft.schemas.len();

                // 与「注释设置」同一套分区：上面几项（匹配方式 + 汉字/拼音列）固定不动，
                // 下面码表做成卡片区、只在这个区域里滚。
                let fixed_h = FIELD_H * 4.0 + CARD_GAP * 4.0 + 12.0;
                let fixed_rect = egui::Rect::from_min_max(
                    list_rect.min,
                    pos2(list_rect.right(), (list_rect.top() + fixed_h).min(list_rect.bottom())),
                );
                let mut top_ui = ui.new_child(
                    UiBuilder::new().max_rect(fixed_rect).layout(Layout::top_down(Align::Min)),
                );
                top_ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                let cards_top;
                {
                    let ui = &mut top_ui;
                    match_mode_row(ui, "匹配方式：", &mut self.path_draft.match_mode);
                    // 汉字列：没有数据文件，只有列宽与「显示」两项（随 config.toml 落盘）。
                    // 汉字：字号 → 列宽 → 显示。
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        label_cell(ui, "汉字字号：", p.muted);
                        ui.add(
                            egui::DragValue::new(&mut self.path_draft.hanzi_size)
                                .range(config::DICT_FONT_SIZE_MIN..=config::DICT_FONT_SIZE_MAX)
                                .speed(0.2)
                                .max_decimals(1),
                        );
                        ui.add_space(10.0);
                        ui.label(RichText::new("列宽：").size(UI_SIZE).color(p.muted));
                        ui.add(
                            egui::DragValue::new(&mut self.path_draft.hanzi_width)
                                .range(config::FRONT_WIDTH_MIN..=config::FRONT_WIDTH_MAX)
                                .speed(0.4)
                                .suffix(" px"),
                        );
                        ui.add_space(14.0);
                        check_box(ui, &mut self.path_draft.hanzi_show, "显示", self.dark);
                    });
                    // 拼音码表：路径 + 列宽 + 显示（拼音也是主窗的一列）。
                    field_row(ui, "拼音码表：", &mut self.path_draft.pinyin, Some(("文本文件", &["txt"])));
                    // 拼音：字号 → 列宽 → 显示。
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        label_cell(ui, "拼音字号：", p.muted);
                        ui.add(
                            egui::DragValue::new(&mut self.path_draft.pinyin_size)
                                .range(config::DICT_FONT_SIZE_MIN..=config::DICT_FONT_SIZE_MAX)
                                .speed(0.2)
                                .max_decimals(1),
                        );
                        ui.add_space(10.0);
                        ui.label(RichText::new("列宽：").size(UI_SIZE).color(p.muted));
                        ui.add(
                            egui::DragValue::new(&mut self.path_draft.pinyin_width)
                                .range(config::FRONT_WIDTH_MIN..=config::FRONT_WIDTH_MAX)
                                .speed(0.4)
                                .suffix(" px"),
                        );
                        ui.add_space(14.0);
                        check_box(ui, &mut self.path_draft.pinyin_show, "显示", self.dark);
                    });
                    cards_top = top_ui.min_rect().bottom() + CARD_GAP;
                }

                // 码表卡片区：高度按「两张卡」算，卡高同样是实测出来的。
                // 同「注释设置」：卡高取上一次真实渲染的值，首帧没有就先用估算。
                let card_one = self.path_card_h.unwrap_or(FIELD_H * 4.0 + 30.0);
                let cards_h = card_one * 2.0 + CARD_GAP;
                let cards_top_abs = cards_top;
                let cards_rect = egui::Rect::from_min_max(
                    pos2(list_rect.left(), cards_top.min(list_rect.bottom())),
                    pos2(list_rect.right(), (cards_top + cards_h).min(list_rect.bottom())),
                );
                let mut list_ui = ui.new_child(
                    UiBuilder::new().max_rect(cards_rect).layout(Layout::top_down(Align::Min)),
                );
                list_ui.spacing_mut().item_spacing = vec2(0.0, CARD_GAP);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt("schema_cards")
                    .show(&mut list_ui, |ui| {
                        // 删除不能在遍历时改数组，先记下来、循环外再移除。
                        let mut remove_schema: Option<usize> = None;
                        for (i, sd) in self.path_draft.schemas.iter_mut().enumerate() {
                            // 与「注释设置」一样做成带边框的卡片，一套码表一张。
                            let out = egui::Frame::default()
                                .fill(p.surface)
                                .stroke(Stroke::new(1.0, p.border))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(egui::Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        label_cell(ui, "列名：", p.muted);
                                        ui.add_sized(
                                            vec2(150.0, FIELD_H),
                                            TextEdit::singleline(&mut sd.name)
                                                .font(FontId::proportional(UI_SIZE))
                                                .margin(vec2(6.0, 4.0)),
                                        );
                                        ui.add_space(10.0);
                                        ui.label(RichText::new("列宽：").size(UI_SIZE).color(p.muted));
                                        ui.add(
                                            egui::DragValue::new(&mut sd.width)
                                                .range(config::FRONT_WIDTH_MIN..=config::FRONT_WIDTH_MAX)
                                                .speed(0.4)
                                                .suffix(" px"),
                                        );
                                        ui.add_space(14.0);
                                        check_box(ui, &mut sd.show, "显示", self.dark);
                                        ui.add_space(8.0);
                                        if ui
                                            .add_sized(vec2(46.0, FIELD_H), egui::Button::new("删除"))
                                            .clicked()
                                        {
                                            remove_schema = Some(i);
                                        }
                                    });
                                    field_row(ui, "字根路径：", &mut sd.spelling, Some(("文本文件", &["txt"])));
                                    field_row(
                                        ui,
                                        "字体路径：",
                                        &mut sd.font_path,
                                        Some(("字体文件", &["ttf", "otf", "ttc"])),
                                    );
                                    field_row(ui, "字体家族名", &mut sd.family, None);
                                });
                            // 第一张卡的真实高度决定了「两张卡」的窗口该多高。
                            if i == 0 && out.response.rect.height() > 1.0 {
                                let hh = out.response.rect.height() + CARD_GAP;
                                if self.path_card_h.is_none_or(|h| (h - hh).abs() > 0.5) {
                                    self.path_card_h = Some(hh);
                                    let total = TITLE_H + cards_top_abs - list_rect.top()
                                        + hh * 2.0 + CARD_GAP
                                        + DIALOG_PAD * 2.0 + 10.0 + 30.0;
                                    self.path_set_h_measured = Some(total);
                                    ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(vec2(
                                        PATH_W, total,
                                    )));
                                }
                            }
                            let _ = (i, n_schemas);
                            ui.add_space(CARD_GAP);
                        }
                        if let Some(i) = remove_schema {
                            self.path_draft.schemas.remove(i);
                        }
                        // 加一套空码表：路径留空，填好、点「应用」才会真的写进配置。
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        for text in [
                            "字根字形在 Unicode 私用区，需要各码表自己的字体；字体路径/家族名改完重启才生效。",
                            r"路径可以写相对程序目录：\data\pinyin_map.txt 就是程序目录下 data\pinyin_map.txt，正反斜杠都认。",
                            "想多加一套码表：在 config.toml 里复制一段 [wubiXX] 改好五个键，重启后列表就多一列。",
                            "注释词库在菜单的「注释设置」里设置。",
                            "字根列里有字显示成方块时，勾底栏的「字根字体回退」：字根字体没有的字就按汉字列那套兜底显示。",
                        ] {
                            // 显式 wrap：ScrollArea 里 label 默认按内容宽度排，长句会顶出右边界。
                            ui.add(
                                egui::Label::new(
                                    RichText::new(text).size(SEARCH_SIZE - 2.0).color(p.muted),
                                )
                                .wrap(),
                            );
                        }
                    });

                if !self.path_msg.is_empty() {
                    ui.painter().text(
                        pos2(body.left(), body.bottom() - foot_h - 6.0),
                        Align2::LEFT_BOTTOM,
                        &self.path_msg,
                        FontId::proportional(SEARCH_SIZE - 2.0),
                        if self.path_msg_ok { p.accent_text } else { p.danger },
                    );
                }

                let foot = egui::Rect::from_min_max(
                    pos2(body.left(), body.bottom() - foot_h),
                    body.right_bottom(),
                );
                let mut f = ui.new_child(UiBuilder::new().max_rect(foot).layout(Layout::left_to_right(Align::Center)));
                f.spacing_mut().item_spacing.x = 8.0;
                // 「添加字根」放底部固定栏：放滚动区里会被卡片顶走、看不见。
                if f.button("＋ 添加字根").clicked() {
                    self.path_draft.schemas.push(SchemaDraft {
                        name: String::new(),
                        width: 100,
                        spelling: String::new(),
                        font_path: String::new(),
                        family: String::new(),
                        show: true,
                    });
                }
                // 字根字体回退：勾上后字根列的字体链与汉字列一致（界面字体 + 扩展区兜底）。
                check_box(
                    &mut f,
                    &mut self.path_draft.roots_fallback,
                    "字根字体回退",
                    self.dark,
                );
                // 右侧按钮靠右：再开一个右对齐的层。
                let right = egui::Rect::from_min_max(
                    pos2(body.left() + 140.0, body.bottom() - foot_h),
                    body.right_bottom(),
                );
                let mut r = ui.new_child(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)));
                r.spacing_mut().item_spacing.x = 8.0;
                let primary = egui::Button::new(RichText::new("保存并重载").color(Color32::WHITE))
                    .fill(p.accent)
                    .stroke(Stroke::NONE);
                if r.add(primary).clicked() {
                    match self.commit_paths(&c, true) {
                        Ok(()) => close = true,
                        Err(e) => {
                            self.path_msg = e;
                            self.path_msg_ok = false;
                        }
                    }
                }
                if r.button("应用").clicked() {
                    match self.commit_paths(&c, false) {
                        Ok(()) => {
                            self.path_msg = "已应用（未写入 config.toml）".to_owned();
                            self.path_msg_ok = true;
                        }
                        Err(e) => {
                            self.path_msg = e;
                            self.path_msg_ok = false;
                        }
                    }
                }
                if r.button("取消").clicked() {
                    close = true;
                }
                close
            },
        );
        if show_now {
            c.send_viewport_cmd_to(vid, ViewportCommand::Visible(true));
        }
        if close {
            self.show_path_settings = false;
            self.pending_show = None;
        }
    }

    /// 「反查设置」窗的总高度：标题 + 固定区（匹配方式 + 汉字/拼音）+ 两张码表卡 + 底栏。
    fn path_settings_height(&self) -> f32 {
        if let Some(h) = self.path_set_h_measured {
            return h;
        }
        let fixed = FIELD_H * 3.0 + CARD_GAP * 3.0;
        let cards = card_h2() * 2.0 + CARD_GAP;
        (TITLE_H + fixed + cards + DIALOG_PAD * 2.0 + 10.0 + 30.0).max(320.0)
    }

    /// 「注释设置」窗的总高度：标题 + 固定设置区 + 三张卡片 + 底栏。
    ///
    /// 固定设置区现在是紧凑两行（字号+列宽同行），高度按 `FIELD_H` 估：
    /// 匹配方式 1 行、关键字 1 行、注释 1 行，行距 6。
    fn dict_settings_height(&self) -> f32 {
        // 有实测值就用实测值（窗口打开后第一帧就会量出来），没有再退回估算。
        if let Some(h) = self.dict_set_h_measured {
            return h;
        }
        let settings = FIELD_H * 3.0 + CARD_GAP * 2.0;
        let cards = card_h() * DICT_CARDS_VISIBLE + CARD_GAP * (DICT_CARDS_VISIBLE - 1.0);
        (TITLE_H + settings + cards + DIALOG_PAD * 2.0 + 10.0 + 30.0).max(320.0)
    }

    /// 「注释设置」：注释词库的设置窗，与「反查设置」同一套骨架。
    ///
    /// 最上面三项是全局设置（关键字列宽 / 注释列宽 / 匹配方式），
    /// 下面是每份词库的「词库名 + 词库路径 + 显示」，想加几份就在 config.toml 里加几段。
    fn dict_settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_dict_settings {
            return;
        }
        let c = ctx.clone();
        let want = vec2(DICT_SET_W, self.dict_settings_height());
        let vid = egui::ViewportId::from_hash_of("dict_settings");
        // 新窗被创建时 winit 先给一个系统默认尺寸（本机实测 1440x857），我们请求的
        // 尺寸下一帧才生效——中间那几十毫秒会闪出一个大窗。所以第一帧建成**隐藏**的，
        // 等尺寸落定了下一帧再显形（下面 show_now 那段）。
        let show_now = self.pending_show == Some(vid);
        if show_now {
            self.pending_show = None;
        }
        if self.dict_pose_pending || show_now {
            // 建窗和显形这两帧别等事件，否则窗口要等到下次鼠标动才画出来。
            c.request_repaint();
        }
        let mut vb = egui::ViewportBuilder::default()
            .with_title("注释设置")
            .with_visible(!self.dict_pose_pending)
            .with_inner_size([want.x, want.y])
            .with_decorations(false)
            .with_transparent(true)
            // 同另外两个窗：跟随主窗的置顶状态。
            .with_window_level(if self.on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
            .with_resizable(false);
        // 位置只在刚打开那一帧给一次，之后让用户自己拖。
        if self.dict_pose_pending || show_now {
            if let Some(p) = dialog_position(ctx, want) {
                vb = vb.with_position(p);
            }
        }
        let close = c.show_viewport_immediate(
            vid,
            vb,
            |ui, _class| {
                let p = pal(self.dark);
                if self.dict_pose_pending {
                    self.dict_pose_pending = false;
                    // 这一帧建的是隐藏窗，等尺寸落定再显形。
                    self.pending_show = Some(vid);
                }
                #[cfg(windows)]
                win_edge::fix_top_edge(win_edge::Win::DictSettings);
                let (body, closed) = dialog_shell(ui, self.dark, "注释设置");
                let mut close = closed;
                ui.spacing_mut().interact_size.y = FIELD_H;

                let foot_h = 30.0;
                let list_rect = egui::Rect::from_min_max(
                    body.min,
                    pos2(body.right(), body.bottom() - foot_h - 10.0),
                );
                let mut list_ui = ui.new_child(
                    UiBuilder::new().max_rect(list_rect).layout(Layout::top_down(Align::Min)),
                );
                list_ui.spacing_mut().item_spacing = vec2(0.0, 6.0);

                // 上面这几项（列宽/字号/匹配方式）是固定区，不参与滚动，
                // 免得滚词库时把设置项也卷走、还得滚回去才看得见。
                let fixed_h = FIELD_H * 5.0 + 6.0 * 4.0 + 6.0;
                let fixed_rect = egui::Rect::from_min_max(
                    list_rect.min,
                    pos2(list_rect.right(), (list_rect.top() + fixed_h).min(list_rect.bottom())),
                );
                let mut top_ui = ui.new_child(
                    UiBuilder::new().max_rect(fixed_rect).layout(Layout::top_down(Align::Min)),
                );
                let title_end;
                top_ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                {
                    let ui = &mut top_ui;
                    // 顺序：匹配方式置顶；下面两行分别是「关键字」与「注释」的字号 + 列宽。
                    match_mode_row(ui, "匹配方式：", &mut self.dict_path_draft.match_mode);
                    {
                        // 关键字：字号 + 列宽同一行。
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new("关键字字号：")
                                    .size(UI_SIZE)
                                    .color(p.muted),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.dict_path_draft.keyword_size)
                                    .range(config::DICT_FONT_SIZE_MIN..=config::DICT_FONT_SIZE_MAX)
                                    .speed(0.2)
                                    .max_decimals(1),
                            );
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new("关键字列宽：")
                                    .size(UI_SIZE)
                                    .color(p.muted),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.dict_path_draft.keyword_width)
                                    .range(config::DICT_WORD_WIDTH_MIN..=config::DICT_WORD_WIDTH_MAX)
                                    .speed(0.4)
                                    .suffix(" px"),
                            );
                        });
                        // 注释：字号 + 列宽同一行。
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new("注释字号：")
                                    .size(UI_SIZE)
                                    .color(p.muted),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.dict_path_draft.comment_size)
                                    .range(config::DICT_FONT_SIZE_MIN..=config::DICT_FONT_SIZE_MAX)
                                    .speed(0.2)
                                    .max_decimals(1),
                            );
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new("注释列宽：")
                                    .size(UI_SIZE)
                                    .color(p.muted),
                            );
                            ui.add(
                                egui::DragValue::new(&mut self.dict_path_draft.comment_width)
                                    .range(0..=config::DICT_TEXT_WIDTH_MAX)
                                    .speed(0.4)
                                    .suffix(" px"),
                            );
                            ui.label(
                                RichText::new("0 = 自动吃满")
                                    .size(SEARCH_SIZE - 2.0)
                                    .color(p.muted),
                            );
                        });
                    }
                    // 固定区实际用掉多少高度（顶部到光标处），卡片区从它下面开始。
                    let used = top_ui.min_rect().bottom() - fixed_rect.top();
                    title_end = fixed_rect.top() + used + 6.0;
                }

                // 卡片区：独立滚动，滚不到上面的设置项。
                // 高度固定为「三张卡」那么多，词库再多也只在这个区域里滚。
                // 第一次画时把真实布局量一遍，算出窗口该多高，再让窗口自己校正；
                // 之后都用缓存值，不再猜行高（字号可调，猜必偏）。
                let fixed_used = title_end - list_rect.top();
                // 卡高用**上一次真实渲染**量到的值（`dict_card_h`），第一次没有就先用估算开窗，
                // 画完这一帧会写入真实值，下一帧窗口自动校正。
                let card_one = self.dict_card_h.unwrap_or(FIELD_H * 2.0 + 20.0);
                let cards_h = card_one * DICT_CARDS_VISIBLE + CARD_GAP * (DICT_CARDS_VISIBLE - 1.0);
                let cards_rect = egui::Rect::from_min_max(
                    pos2(list_rect.left(), title_end.min(list_rect.bottom())),
                    pos2(
                        list_rect.right(),
                        (title_end + cards_h).min(list_rect.bottom()),
                    ),
                );
                let mut list_ui = ui.new_child(
                    UiBuilder::new().max_rect(cards_rect).layout(Layout::top_down(Align::Min)),
                );
                list_ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt("dict_cards")
                    .show(&mut list_ui, |ui| {
                        // 词库列表：每份一块带边框的卡片，删哪个都行。
                        // 删除不能在遍历时改数组，先记下来、循环外再移除。
                        let mut remove_at: Option<usize> = None;
                        for (i, cd) in self.dict_path_draft.comments.iter_mut().enumerate() {
                            let card = egui::Frame::default()
                                .fill(if self.dark { p.surface } else { p.surface })
                                .stroke(Stroke::new(1.0, p.border))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(egui::Margin::symmetric(8, 6));
                            let out = card.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    label_cell(ui, "词库名：", p.muted);
                                    ui.add_sized(
                                        vec2(150.0, FIELD_H),
                                        TextEdit::singleline(&mut cd.name)
                                            .font(FontId::proportional(UI_SIZE))
                                            .margin(vec2(6.0, 4.0)),
                                    );
                                    ui.add_space(14.0);
                                    check_box(ui, &mut cd.show, "显示", self.dark);
                                    ui.add_space(8.0);
                                    if ui
                                        .add_sized(vec2(46.0, FIELD_H), egui::Button::new("删除"))
                                        .clicked()
                                    {
                                        remove_at = Some(i);
                                    }
                                    ui.add_space(6.0);
                                });
                                field_row(
                                    ui,
                                    "词库路径：",
                                    &mut cd.path,
                                    Some(("词库文件", &["yaml", "yml", "txt"])),
                                );
                            });
                            // 记下第一张卡的真实高度：卡片区高度、窗口高度都靠它算，
                            // 不是猜出来的（字号/内边距改了也自动跟上）。
                            if i == 0 && out.response.rect.height() > 1.0 {
                                let hh = out.response.rect.height() + CARD_GAP;
                                if self.dict_card_h.is_none_or(|h| (h - hh).abs() > 0.5) {
                                    self.dict_card_h = Some(hh);
                                    let total = TITLE_H
                                        + fixed_used
                                        + hh * DICT_CARDS_VISIBLE
                                        + CARD_GAP * (DICT_CARDS_VISIBLE - 1.0)
                                        + DIALOG_PAD * 2.0
                                        + 10.0
                                        + 30.0;
                                    self.dict_set_h_measured = Some(total);
                                    ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(vec2(
                                        DICT_SET_W,
                                        total,
                                    )));
                                }
                            }
                            ui.add_space(CARD_GAP);
                        }
                        if let Some(i) = remove_at {
                            self.dict_path_draft.comments.remove(i);
                        }
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        for text in [
                            "词库是 Rime 的 .dict.yaml：头部 columns 声明列序，必须有 comment 列，text / code 至少一个。",
                            r"路径可以写相对程序目录：\data\en_cn.dict.yaml 就是程序目录下 data\en_cn.dict.yaml。",
                            "「添加词库」加上来的空路径不会写进配置；填好路径、点「保存并重载」才生效。",
                            "匹配方式选「模糊」时：精确 > 开头 > 包含 > 按顺序跳字，四档依次排。",
                        ] {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(text).size(SEARCH_SIZE - 2.0).color(p.muted),
                                )
                                .wrap(),
                            );
                        }
                    });

                if !self.dict_path_msg.is_empty() {
                    ui.painter().text(
                        pos2(body.left(), body.bottom() - foot_h - 6.0),
                        Align2::LEFT_BOTTOM,
                        &self.dict_path_msg,
                        FontId::proportional(SEARCH_SIZE - 2.0),
                        if self.dict_path_msg_ok { p.accent_text } else { p.danger },
                    );
                }

                let foot = egui::Rect::from_min_max(
                    pos2(body.left(), body.bottom() - foot_h),
                    body.right_bottom(),
                );
                let mut f = ui.new_child(
                    UiBuilder::new().max_rect(foot).layout(Layout::left_to_right(Align::Center)),
                );
                f.spacing_mut().item_spacing.x = 8.0;
                // 「添加词库」放底部固定栏：放滚动区里会被内容顶走、看不见。
                if f.button("＋ 添加词库").clicked() {
                    self.dict_path_draft.comments.push(CommentDraft {
                        name: String::new(),
                        path: String::new(),
                        show: true,
                    });
                }
                let right = egui::Rect::from_min_max(
                    pos2(body.left() + 140.0, body.bottom() - foot_h),
                    body.right_bottom(),
                );
                let mut r = ui.new_child(
                    UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)),
                );
                r.spacing_mut().item_spacing.x = 8.0;
                let primary = egui::Button::new(RichText::new("保存并重载").color(Color32::WHITE))
                    .fill(p.accent)
                    .stroke(Stroke::NONE);
                if r.add(primary).clicked() {
                    match self.commit_dict_paths(&c, true) {
                        Ok(()) => close = true,
                        Err(e) => {
                            self.dict_path_msg = e;
                            self.dict_path_msg_ok = false;
                        }
                    }
                }
                if r.button("应用").clicked() {
                    match self.commit_dict_paths(&c, false) {
                        Ok(()) => {
                            self.dict_path_msg = "已应用（未写入 config.toml）".to_owned();
                            self.dict_path_msg_ok = true;
                        }
                        Err(e) => {
                            self.dict_path_msg = e;
                            self.dict_path_msg_ok = false;
                        }
                    }
                }
                if r.button("取消").clicked() {
                    close = true;
                }
                close
            },
        );
        if show_now {
            c.send_viewport_cmd_to(vid, ViewportCommand::Visible(true));
        }
        if close {
            self.show_dict_settings = false;
            self.pending_show = None;
        }
    }

    /// 把「注释设置」草稿写回配置：内存立即生效（重载引擎并重查），`save` 时再写 config.toml。
    fn commit_dict_paths(&mut self, ctx: &egui::Context, save: bool) -> Result<(), String> {
        let mut raw = self.raw.clone();
        raw.dict_word_width = self
            .dict_path_draft
            .keyword_width
            .clamp(config::DICT_WORD_WIDTH_MIN, config::DICT_WORD_WIDTH_MAX);
        raw.dict_text_width = if self.dict_path_draft.comment_width <= 0 {
            0
        } else {
            self.dict_path_draft
                .comment_width
                .clamp(config::FRONT_WIDTH_MIN, config::DICT_TEXT_WIDTH_MAX)
        };
        raw.dict_word_size = self
            .dict_path_draft
            .keyword_size
            .clamp(config::DICT_FONT_SIZE_MIN, config::DICT_FONT_SIZE_MAX);
        raw.dict_text_size = self
            .dict_path_draft
            .comment_size
            .clamp(config::DICT_FONT_SIZE_MIN, config::DICT_FONT_SIZE_MAX);
        raw.dict_match = self.dict_path_draft.match_mode;
        // 词库按草稿**整体重建**：顺序就是窗口里看到的顺序（增、删、调序都以草稿为准）。
        // 路径为空的那条跳过——刚点「添加词库」还没选文件时不写进配置。
        // key 沿用原来的（没变的话），新增的按 commentNN 取下一个空号。
        let old_keys: Vec<String> = raw.comments.iter().map(|c| c.key.clone()).collect();
        let mut used: Vec<String> = Vec::new();
        let mut next_n = 1usize;
        let mut comments: Vec<config::CommentConfig> = Vec::new();
        for (i, cd) in self.dict_path_draft.comments.iter().enumerate() {
            let path = cd.path.trim();
            if path.is_empty() {
                continue;
            }
            // 尽量沿用原位那份的 key，让 config.toml 里的表名保持稳定。
            let mut key = old_keys.get(i).cloned().unwrap_or_default();
            if key.is_empty() || used.iter().any(|k| !k.is_empty() && *k == key) {
                loop {
                    let k = format!("comment{next_n:02}");
                    next_n += 1;
                    if !used.contains(&k) && !old_keys.contains(&k) {
                        key = k;
                        break;
                    }
                }
            }
            used.push(key.clone());
            comments.push(config::CommentConfig {
                key,
                name: if cd.name.trim().is_empty() {
                    String::new()
                } else {
                    cd.name.trim().to_owned()
                },
                path: path.to_owned(),
                show: cd.show,
            });
        }
        // 名字空的给个默认名（用文件名或「词库 N」），免得界面上出现空白的来源标签。
        for (i, cc) in comments.iter_mut().enumerate() {
            if cc.name.is_empty() {
                let base = std::path::Path::new(&cc.path)
                    .file_stem()
                    .and_then(|f| f.to_str())
                    .unwrap_or("")
                    .to_owned();
                cc.name = if base.is_empty() {
                    format!("词库 {}", i + 1)
                } else {
                    base
                };
            }
        }
        raw.comments = comments;
        if save {
            std::fs::write(&self.cfg_path, raw.to_toml())
                .map_err(|e| format!("写 {} 失败：{e}", self.cfg_path.display()))?;
        }
        self.raw = raw;
        if save {
            self.persisted = self.raw.clone();
        }
        self.cfg = resolved(&self.raw);
        self.cols = Columns::from_config(&self.cfg);
        fonts::install(ctx, &self.cfg, &self.ui_font);
        self.comments_rx = None;
        self.engine = Some(if self.mode == Mode::Dict {
            Engine::load_with_comments(&self.cfg)
        } else {
            Engine::load(&self.cfg)
        });
        self.search();
        Ok(())
    }

    /// 「帮助」：只讲怎么用（没有版本号、作者、技术细节），按小节排；内容比窗高就在正文里滚。
    fn help_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_help {
            return;
        }
        let c = ctx.clone();
        let want = vec2(HELP_W, HELP_H);
        let vid = egui::ViewportId::from_hash_of("help");
        // 新窗被创建时 winit 先给一个系统默认尺寸（本机实测 1440x857），我们请求的
        // 尺寸下一帧才生效——中间那几十毫秒会闪出一个大窗。所以第一帧建成**隐藏**的，
        // 等尺寸落定了下一帧再显形（下面 show_now 那段）。
        let show_now = self.pending_show == Some(vid);
        if show_now {
            self.pending_show = None;
        }
        if self.help_pose_pending || show_now {
            // 建窗和显形这两帧别等事件，否则窗口要等到下次鼠标动才画出来。
            c.request_repaint();
        }
        let mut vb = egui::ViewportBuilder::default()
            .with_title("帮助")
            .with_visible(!self.help_pose_pending)
            .with_inner_size([want.x, want.y])
            .with_decorations(false)
            .with_transparent(true)
            // 同另外两个窗：跟随主窗的置顶状态。
            .with_window_level(if self.on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
            .with_resizable(false);
        // 位置只在刚打开那一帧给一次，之后让用户自己拖。
        if self.help_pose_pending || show_now {
            if let Some(p) = dialog_position(ctx, want) {
                vb = vb.with_position(p);
            }
        }
        let close = c.show_viewport_immediate(
            vid,
            vb,
            |ui, _class| {
                if self.help_pose_pending {
                    self.help_pose_pending = false;
                    // 这一帧建的是隐藏窗，等尺寸落定再显形。
                    self.pending_show = Some(vid);
                }
                #[cfg(windows)]
                win_edge::fix_top_edge(win_edge::Win::Help);
                let (body, closed) = dialog_shell(ui, self.dark, "帮助");
                let mut body_ui = ui.new_child(
                    UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)),
                );
                // 小节标题与条目之间稍微松一点，条目之间保持半行。
                body_ui.spacing_mut().item_spacing = vec2(0.0, 5.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut body_ui, |ui| {
                        help_section(
                            ui,
                            self.dark,
                            "一、检索",
                            &[
                                "顶部搜索框边输入边出结果，下面四种写法都认：",
                                "五笔编码：kkkk（大小写都行）",
                                "汉字：口（生僻字也认）",
                                "拼音：kou（只写音节，不用带声调）",
                                "Unicode 码位：U+53E3",
                                "点搜索框右侧的 ✕ 清空；清空后列出字典最前面的条目。",
                            ],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "二、两种查询模式",
                            &[
                                "点搜索框左侧那个图标，在「字根查询」和「注释查询」之间切换，图标会跟着变（放大镜 / 书本）。",
                                "字根查询：看汉字、拼音、各套五笔编码与拆字字根。",
                                "注释查询：查词库里的词或编码，结果只有「字符/编码」和「注释」两列。",
                                "两种模式共用同一个搜索框，切换时搜索词保留，按当前词立刻重查。",
                                "两种模式的匹配方式各自独立：反查在「反查设置」里选，注释在「注释设置」里选，都是精确 / 开头 / 模糊。",
                                "模糊匹配的排序是：完全相同 > 以它开头 > 中间包含 > 按顺序跳字出现（aple 能查到 apple）。",
                            ],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "三、看结果",
                            &[
                                "字根查询每行从左到右是：汉字（下面灰色小字是它的码位）→ 拼音 → 各套码表的编码，编码下方是这一套码表的字根。",
                                "编码是蓝色，字根是正文色；格子里写「—」表示这套码表没有这个字的编码。",
                                "注释查询两列：左边「关键字」是词条（下面灰色小字是编码），右边「注释」是释义，以 [词库名] 标明来源。",
                                "关键字可以折行且每行居中；两列内容都在行内垂直居中，行高按内容自动长。",
                                "多音字的拼音会折成两三行，整块仍然在本行里居中。",
                                "最上面那一条是表头，列名在「反查设置」里改。",
                            ],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "四、翻页",
                            &[
                                "滚轮：一次翻一屏。",
                                "↑ / ↓：往上 / 往下一条。",
                                "PgUp / PgDn：上一屏 / 下一屏。",
                                "翻到头就停住，不会绕回去。",
                            ],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "五、复制",
                            &["右键点任意一行：把这一行的汉字、拼音、各套码表的编码与字根一起复制，粘出来是一段多行纯文本（注释模式复制的是「词 <Tab> 编码 <Tab> 释义」）。"],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "六、窗口与标题栏",
                            &[
                                "按住标题栏空白处拖动，可以挪窗口。",
                                "左上「≡」菜单：浅色 / 深色切换、界面设置、反查设置、注释设置、帮助。",
                                "「图钉」：开关窗口置顶，默认是开；关掉后窗口会被别的程序盖住。这个状态会记住，下次打开还是上次那样。",
                                "右上「✕」或按 Esc 关闭程序；菜单展开时按 Esc 只收起菜单。",
                            ],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "七、设置",
                            &[
                                "界面设置：换界面字体（下拉框第一项「自定义」下可以选字体文件）、定最小 / 最大行数。",
                                "反查设置：匹配方式、汉字字号/列宽、拼音字号/列宽，每套码表的列名 / 列宽 / 字根文件 / 字根字体。「＋ 添加字根」加一套，「删除」去掉一套。",
                                "反查设置底栏的「字根字体回退」：勾上后字根列跟汉字列走同一条字体回退，字根字体里没有的字也能兜底显示。",
                                "注释设置：匹配方式、关键字字号/列宽、注释字号/列宽，以及每份注释词库的词库名 / 路径 / 显示。「＋ 添加词库」加一份，「删除」去掉一份。",
                                "「应用」只让这次运行生效，「保存并重载」才写进配置文件。",
                                "关掉某一列，主窗会跟着变窄；改字根字体要重启程序才生效。",
                            ],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "八、命令行参数",
                            &[
                                "第一个参数是要查的词，第二个参数是打开的界面。",
                                "WindInput_Dict.exe apple：反查模式，直接查 apple。",
                                "WindInput_Dict.exe apple DICT：注释模式，直接查 apple。",
                                "WindInput_Dict.exe DICT：只开注释模式，不查词（不分大小写）。",
                                "不跟参数：反查模式，空查询。",
                                "第二个参数写 roots 也认，等于明确指定反查。",
                                "老写法仍可用：--query 词、--mode dict。",
                            ],
                        );
                        // 七、照原版（正式工程那版帮助）最后一段抄进来：命令直通车的接法。
                        help_title(ui, self.dark, "九、在清风输入法里当「小词典」用（命令直通车）");
                        help_para(
                            ui,
                            self.dark,
                            "把这段加到清风输入法的命令直通车里，即可把上次上屏的字作为参数传进来，直接查出它的三套五笔编码与字根：",
                        );
                        help_code(
                            ui,
                            self.dark,
                            r#"$CC("小词典", proc.run("${USER_DATA}\Tools\清风小词典\WindInput_Dict.exe",last()))"#,
                        );
                        help_bullets(
                            ui,
                            self.dark,
                            &[
                                r#"$CC("菜单文字", 命令)：加一条直通车命令，菜单里显示为「小词典」"#,
                                "last()：上次上屏的内容，会作为第一个位置参数传给 exe，程序启动即按它查询",
                                "${USER_DATA}：清风输入法的用户数据目录，按你实际放置的路径改（也可换成绝对路径）",
                                r"因为传进来的是位置参数，程序不会把 --xxx 开关当成查询；上屏多个字时按「多字逐行展开」处理。exe 所在目录记得一并放好 config.toml 和 data\（配置文件按 exe 目录定位）",
                            ],
                        );
                    });
                // 帮助窗里按 Esc 只关这一扇窗（主窗的 Esc 是退出程序，别混）。
                let esc = ui
                    .ctx()
                    .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                closed || esc
            },
        );
        if show_now {
            c.send_viewport_cmd_to(vid, ViewportCommand::Visible(true));
        }
        if close {
            self.show_help = false;
            self.pending_show = None;
        }
    }

    /// 把路径草稿写回配置：内存立即生效（重载引擎与字根字体），`save` 时再写 config.toml。
    fn commit_paths(&mut self, ctx: &egui::Context, save: bool) -> Result<(), String> {
        let mut raw = self.raw.clone();
        raw.pinyin_path = self.path_draft.pinyin.trim().to_owned();
        raw.hanzi_width = self
            .path_draft
            .hanzi_width
            .clamp(config::FRONT_WIDTH_MIN, config::FRONT_WIDTH_MAX);
        raw.hanzi_size = self
            .path_draft
            .hanzi_size
            .clamp(config::DICT_FONT_SIZE_MIN, config::DICT_FONT_SIZE_MAX);
        raw.hanzi_show = self.path_draft.hanzi_show;
        raw.pinyin_width = self
            .path_draft
            .pinyin_width
            .clamp(config::FRONT_WIDTH_MIN, config::FRONT_WIDTH_MAX);
        raw.pinyin_size = self
            .path_draft
            .pinyin_size
            .clamp(config::DICT_FONT_SIZE_MIN, config::DICT_FONT_SIZE_MAX);
        raw.pinyin_show = self.path_draft.pinyin_show;

        // 码表按草稿**整体重建**：增、删都以窗口里看到的为准。
        // 拆字表路径为空的那条跳过（刚点「添加字根」还没选文件时不写进配置）。
        // key 尽量沿用原位那份，保证 config.toml 里的表名稳定。
        let old_keys: Vec<String> = raw.schemas.iter().map(|s| s.key.clone()).collect();
        let mut used: Vec<String> = Vec::new();
        let mut next_n = 1usize;
        let mut schemas: Vec<config::SchemaConfig> = Vec::new();
        for (i, sd) in self.path_draft.schemas.iter().enumerate() {
            let spelling = sd.spelling.trim();
            if spelling.is_empty() {
                continue;
            }
            let mut key = old_keys.get(i).cloned().unwrap_or_default();
            if key.is_empty() || used.iter().any(|k| !k.is_empty() && *k == key) {
                loop {
                    let k = format!("wubi{next_n:02}");
                    next_n += 1;
                    if !used.contains(&k) && !old_keys.contains(&k) {
                        key = k;
                        break;
                    }
                }
            }
            used.push(key.clone());
            let mut sc = self
                .raw
                .schemas
                .get(i)
                .cloned()
                .unwrap_or_else(|| config::SchemaConfig::from_key(&key));
            sc.key = key;
            if !sd.name.trim().is_empty() {
                sc.column_name = sd.name.trim().to_owned();
            } else if sc.column_name.trim().is_empty() {
                sc.column_name = format!("字根{}", schemas.len() + 1);
            }
            sc.column_width = sd.width.clamp(30, 400);
            sc.spelling_path = spelling.to_owned();
            sc.font_path = sd.font_path.trim().to_owned();
            sc.font_family = sd.family.trim().to_owned();
            sc.show = sd.show;
            schemas.push(sc);
        }
        raw.schemas = schemas;
        // 反查的匹配方式（注释词库的设置挪到「注释设置」窗了）。
        raw.roots_match = self.path_draft.match_mode;
        raw.roots_fallback = self.path_draft.roots_fallback;
        raw.ensure_font_families();
        if save {
            std::fs::write(&self.cfg_path, raw.to_toml())
                .map_err(|e| format!("写 {} 失败：{e}", self.cfg_path.display()))?;
        }
        self.raw = raw;
        if save {
            // 磁盘上就是这份了，下次「界面设置」写盘拿它做底。
            self.persisted = self.raw.clone();
        }
        self.cfg = resolved(&self.raw);
        // 列宽、显示、拼音这些都从配置里读，不再单独搬内存。
        self.cols = Columns::from_config(&self.cfg);
        // 草稿按落盘后的配置重排：删掉的条目不会留在窗口里、空路径的也被剔除。
        self.path_draft = PathDraft::from(&self.raw, &self.cols);
        fonts::install(ctx, &self.cfg, &self.ui_font);
        self.comments_rx = None;
        self.engine = Some(if self.mode == Mode::Dict {
            Engine::load_with_comments(&self.cfg)
        } else {
            Engine::load(&self.cfg)
        });
        self.search();
        Ok(())
    }
}

/// 小窗骨架：透明窗里铺一张圆角卡片（细边）+ 自绘标题条（左标题、右 ✕，整条可拖动），
/// 返回正文区与是否点了关闭。
fn dialog_shell(ui: &mut egui::Ui, dark: bool, title: &str) -> (egui::Rect, bool) {
    dialog_shell_in(ui, dark, title, ui.max_rect())
}

/// 同上，但卡片画在给定的矩形里（不一定是整个窗口）。
/// 「界面设置」下拉框展开时窗口要临时加高，卡片仍按原尺寸铺，多出来的那截透明留给列表。
fn dialog_shell_in(
    ui: &mut egui::Ui,
    dark: bool,
    title: &str,
    full: egui::Rect,
) -> (egui::Rect, bool) {
    let p = pal(dark);
    let painter = ui.painter().clone();
    painter.rect_filled(full, CornerRadius::same(DIALOG_RADIUS), p.surface);
    painter.rect_stroke(
        full,
        CornerRadius::same(DIALOG_RADIUS),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );

    let bar = egui::Rect::from_min_size(full.min, vec2(full.width(), DIALOG_TITLE_H));
    painter.rect_filled(
        bar,
        CornerRadius { nw: DIALOG_RADIUS, ne: DIALOG_RADIUS, sw: 0, se: 0 },
        p.title,
    );
    painter.text(
        pos2(bar.left() + 12.0, bar.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(UI_SIZE),
        p.on_title,
    );

    let close_rect =
        egui::Rect::from_center_size(pos2(bar.right() - 17.0, bar.center().y), vec2(24.0, 22.0));

    // 拖动区先注册，✕ 后注册才抢得过它。
    let drag = ui.interact(bar, egui::Id::unique(("dialog_drag", title)), Sense::drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let close = ui.interact(close_rect, egui::Id::unique(("dialog_close", title)), Sense::click());
    if close.hovered() {
        painter.rect_filled(close_rect, CornerRadius::same(4), p.danger);
    }
    let cc = close_rect.center();
    let d = 4.6;
    let stroke = Stroke::new(1.3, if close.hovered() { Color32::WHITE } else { p.on_title });
    painter.line_segment([pos2(cc.x - d, cc.y - d), pos2(cc.x + d, cc.y + d)], stroke);
    painter.line_segment([pos2(cc.x + d, cc.y - d), pos2(cc.x - d, cc.y + d)], stroke);

    let body = egui::Rect::from_min_max(
        pos2(full.left() + DIALOG_PAD, bar.bottom() + DIALOG_PAD),
        pos2(full.right() - DIALOG_PAD, full.bottom() - DIALOG_PAD),
    );
    (body, close.clicked())
}

/// 帮助窗里的一个小节标题：前面一道 3px accent 竖条。
fn help_title(ui: &mut egui::Ui, dark: bool, title: &str) {
    let p = pal(dark);
    let w = ui.available_width();
    let (head, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
    ui.painter().rect_filled(
        egui::Rect::from_min_size(pos2(head.left(), head.center().y - 7.0), vec2(3.0, 14.0)),
        CornerRadius::same(1),
        p.accent,
    );
    ui.painter().text(
        pos2(head.left() + 11.0, head.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(UI_SIZE),
        p.text,
    );
}

/// 条目列表：「· 」开头，按窗宽自动折行（手排 galley 而不是 label，悬挂缩进才对得齐）。
fn help_bullets(ui: &mut egui::Ui, dark: bool, items: &[&str]) {
    let p = pal(dark);
    let w = ui.available_width();
    let font = FontId::proportional(SEARCH_SIZE - 1.0);
    let indent = 11.0;
    // 留 10px 给滚动条，免得最后一行文字压在条子上。
    let wrap = (w - indent - 10.0).max(60.0);
    let origin = ui.cursor().min;
    let painter = ui.painter().clone();
    let mut y = origin.y;
    for item in items {
        let g = painter.layout(format!("· {item}"), font.clone(), p.muted, wrap);
        let h = g.size().y;
        painter.galley(pos2(origin.x + indent, y), g, p.muted);
        y += h + 5.0;
    }
    let used = y - origin.y + 6.0;
    let _ = ui.allocate_space(vec2(w, used));
}

/// 小节里的一段普通正文（左缩进同条目，跟标题拉开一点）。
fn help_para(ui: &mut egui::Ui, dark: bool, text: &str) {
    let p = pal(dark);
    let w = ui.available_width();
    let indent = 11.0;
    let font = FontId::proportional(SEARCH_SIZE - 1.0);
    let origin = ui.cursor().min;
    let g = ui.painter().layout(text.to_owned(), font, p.muted, (w - indent - 10.0).max(60.0));
    let h = g.size().y;
    ui.painter().galley(pos2(origin.x + indent, origin.y), g, p.muted);
    let _ = ui.allocate_space(vec2(w, h + 5.0));
}

/// 代码块：等宽字、一层次色底 + 1px 边，整行不折（窗宽按最长那行留出来）。
fn help_code(ui: &mut egui::Ui, dark: bool, code: &str) {
    let p = pal(dark);
    let w = ui.available_width();
    let font = FontId::new(CODE_SIZE - 4.0, FontFamily::Monospace);
    let g = ui.painter().layout(code.to_owned(), font, p.text, w - 24.0);
    let h = g.size().y + 16.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(4),
        p.surface_alt,
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    painter.galley(pos2(rect.left() + 8.0, rect.top() + 8.0), g, p.text);
}

/// 标题 + 条目，就是帮助窗里最普通的一节。
fn help_section(ui: &mut egui::Ui, dark: bool, title: &str, items: &[&str]) {
    help_title(ui, dark, title);
    help_bullets(ui, dark, items);
}

/// 设置窗里的一行：左标签（定宽）+ 输入框（吃满剩余）+ 可选「浏览…」。
fn field_row(ui: &mut egui::Ui, label: &str, value: &mut String, pick: Option<(&str, &[&str])>) {
    let muted = ui.visuals().weak_text_color();
    let total = ui.available_width();
    let btn_w = if pick.is_some() { BROWSE_W + 6.0 } else { 0.0 };
    // 两个控件间距共 12px，再留 8px 余量给滚动条，别让整行顶出右边界。
    let field_w = (total - FIELD_LABEL_W - btn_w - 20.0).max(90.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        label_cell(ui, label, muted);
        ui.add_sized(
            vec2(field_w, FIELD_H),
            TextEdit::singleline(value)
                .font(FontId::proportional(UI_SIZE))
                .margin(vec2(6.0, 4.0)),
        );
        if let Some((name, exts)) = pick {
            if ui.add_sized(vec2(BROWSE_W, FIELD_H), egui::Button::new("浏览…")).clicked() {
                let mut dlg = rfd::FileDialog::new().add_filter(name, exts);
                if let Some(dir) = std::path::Path::new(value.trim()).parent() {
                    if dir.exists() {
                        dlg = dlg.set_directory(dir);
                    }
                }
                if let Some(path) = dlg.pick_file() {
                    *value = path.display().to_string();
                }
            }
        }
    });
}

/// 挑一个字体文件（界面字体的「选择字体路径…」）。打开时尽量落在当前字体所在目录：
/// 自定义路径就顺着它找，预设 key 就直接开系统字体目录。
/// `ui_font` 里可能是预设 key，也可能是一个字体文件路径；拆成
/// 「预设草稿 / 是否自定义 / 路径草稿」三份给「界面设置」用。
fn split_ui_font(spec: &str) -> (String, bool, String) {
    let s = spec.trim();
    if !s.is_empty() && !fonts::is_preset(s) {
        (String::new(), true, s.to_owned())
    } else {
        (s.to_owned(), false, String::new())
    }
}

fn pick_font_file(current: &str) -> Option<String> {
    let mut dlg = rfd::FileDialog::new()
        .set_title("选择字体文件")
        .add_filter("字体文件", &["ttf", "ttc", "otf"]);
    let dir = if fonts::is_preset(current) {
        Some(std::path::PathBuf::from(r"C:\Windows\Fonts"))
    } else {
        config::resolve_path(current)
            .parent()
            .map(std::path::Path::to_path_buf)
    };
    if let Some(dir) = dir.filter(|d| d.is_dir()) {
        dlg = dlg.set_directory(dir);
    }
    dlg.pick_file().map(|p| p.display().to_string())
}

fn label_cell(ui: &mut egui::Ui, text: &str, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(FIELD_LABEL_W, FIELD_H), Sense::hover());
    ui.painter().text(
        pos2(r.left(), r.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(UI_SIZE),
        color,
    );
}

/// 勾选框：按钮底 + 蓝底白勾（照 TypingPractice 的「乱序 / 去除空格」样式）。
/// 方框、文字都可点；宽高按文字量出来，直接塞进 horizontal 里用。
fn check_box(ui: &mut egui::Ui, checked: &mut bool, label: &str, dark: bool) -> egui::Response {
    let p = pal(dark);
    let box_sz = 14.0;
    let gap = 6.0;
    let pad = 8.0;
    let h = FIELD_H;
    let font = FontId::proportional(UI_SIZE);
    let text_color = ui.visuals().text_color();
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), text_color)
        .size()
        .x;
    let (rect, mut resp) =
        ui.allocate_exact_size(vec2(pad * 2.0 + box_sz + gap + text_w, h), Sense::click());
    if resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }
    let vis = ui.style().interact(&resp);
    ui.painter()
        .rect(rect, vis.corner_radius, vis.weak_bg_fill, vis.bg_stroke, egui::StrokeKind::Inside);
    let bx = egui::Rect::from_center_size(
        pos2(rect.left() + pad + box_sz * 0.5, rect.center().y),
        vec2(box_sz, box_sz),
    );
    if *checked {
        ui.painter().rect_filled(bx, CornerRadius::same(3), p.accent);
        let c = bx.center();
        ui.painter().line_segment(
            [pos2(c.x - 3.5, c.y + 0.2), pos2(c.x - 1.0, c.y + 2.8)],
            Stroke::new(1.6, Color32::WHITE),
        );
        ui.painter().line_segment(
            [pos2(c.x - 1.0, c.y + 2.8), pos2(c.x + 3.8, c.y - 2.6)],
            Stroke::new(1.6, Color32::WHITE),
        );
    } else {
        ui.painter().rect(
            bx,
            CornerRadius::same(3),
            p.surface,
            Stroke::new(1.0, if resp.hovered() { p.accent } else { p.border }),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        pos2(bx.right() + gap, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        text_color,
    );
    resp
}

/// 菜单里的一条：左侧图标占固定一格（居中画），文字固定从格子右边起，
/// 所以 ☀ / ▤ / ⚙ / ❓ 宽窄不同也不会参差。
fn menu_item(ui: &mut egui::Ui, icon: &str, label: &str, dark: bool) -> egui::Response {
    let p = pal(dark);
    let h = 28.0;
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    // 菜单本身铺的是 surface，悬停用 surface_alt（浅色主题下就是 #F1F5F9）。
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(4), p.surface_alt);
    }
    let icon_c = pos2(rect.left() + MENU_ICON_X + MENU_ICON_W * 0.5, rect.center().y);
    ui.painter().text(icon_c, Align2::CENTER_CENTER, icon, FontId::proportional(UI_SIZE), p.text);
    ui.painter().text(
        pos2(rect.left() + MENU_ICON_X + MENU_ICON_W + MENU_ICON_GAP, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(UI_SIZE),
        p.text,
    );
    resp
}

/// 一个「‹」或「›」小箭头，翻页胶囊和行数步进器共用。
fn draw_chevron(painter: &egui::Painter, c: egui::Pos2, right: bool, col: Color32) {
    let (tip, back) = if right { (2.2, -2.2) } else { (-2.2, 2.2) };
    painter.add(egui::Shape::line(
        vec![pos2(c.x + back, c.y - 3.6), pos2(c.x + tip, c.y), pos2(c.x + back, c.y + 3.6)],
        Stroke::new(1.4, col),
    ));
}

/// 行数步进器：胶囊里左 ‹、右 ›、中间数值，画法与翻页胶囊一致。
fn stepper(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: egui::Rect,
    dark: bool,
    name: &'static str,
    value: &mut i32,
    range: std::ops::RangeInclusive<i32>,
) {
    let p = pal(dark);
    painter.rect(
        rect,
        CornerRadius::same(12),
        p.surface,
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
    let prev_r = egui::Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(20.0, 20.0));
    let next_r = egui::Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(20.0, 20.0));
    let prev = ui.interact(prev_r, egui::Id::unique((name, "prev")), Sense::click());
    let next = ui.interact(next_r, egui::Id::unique((name, "next")), Sense::click());
    let prev_on = *value > *range.start();
    let next_on = *value < *range.end();
    if prev_on && prev.hovered() {
        painter.rect_filled(prev_r, CornerRadius::same(9), Color32::from_white_alpha(18));
    }
    if next_on && next.hovered() {
        painter.rect_filled(next_r, CornerRadius::same(9), Color32::from_white_alpha(18));
    }
    let prev_col = if !prev_on { p.border } else if prev.hovered() { p.text } else { p.muted };
    let next_col = if !next_on { p.border } else if next.hovered() { p.text } else { p.muted };
    draw_chevron(painter, prev_r.center(), false, prev_col);
    draw_chevron(painter, next_r.center(), true, next_col);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        value.to_string(),
        FontId::proportional(UI_SIZE),
        p.text,
    );
    if prev.clicked() && prev_on {
        *value -= 1;
    }
    if next.clicked() && next_on {
        *value += 1;
    }
}

impl eframe::App for App {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        // 透明：圆角之外直接露出桌面（和 WindInput_Symbol 一样）。
        [0.0, 0.0, 0.0, 0.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.boot_waited {
            self.boot_waited = true;
            self.wait_initial_engine();
        }
        if !self.timed_first_frame {
            self.timed_first_frame = true;
            if self.wid_time {
                eprintln!("[TIME] 首帧开始 = {:?}", self.boot_at.elapsed());
            }
        }
        self.apply_look(&ctx);
        self.poll_engine(&ctx);
        self.poll_comments(&ctx);
        self.handle_wheel(&ctx);
        self.handle_keys(&ctx);
        self.sync_window_size(&ctx);
        // 去掉无边框窗顶部那 1px 非客户区（只做一次，之后是空转的原子读）。
        #[cfg(windows)]
        win_edge::fix_top_edge(win_edge::Win::Main);

        let full = ui.max_rect();
        let p = pal(self.dark);
        // 背景自己铺：圆角 2px，圆角外是透明区，这就是窗口圆角的来源。
        ui.painter().rect_filled(full, CornerRadius::same(WIN_RADIUS), p.bg);
        self.title_bar(ui, full);

        let body = egui::Rect::from_min_max(
            pos2(full.left(), full.top() + TITLE_H),
            full.right_bottom(),
        );
        let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body).layout(Layout::top_down(Align::Min)));
        body_ui.spacing_mut().item_spacing = Vec2::ZERO;
        self.header(&mut body_ui);
        self.table(&mut body_ui);
        // 注释模式的行高是 `table()` 里按实际宽度量出来的，量完才知道窗口该多高，
        // 所以画完再同步一次（同一帧内尺寸变化由下一帧生效，肉眼看不到跳动）。
        if self.mode == Mode::Dict {
            self.sync_window_size(&ctx);
        }
        self.calibrate_row_height();

        // 一圈 1px 细边压在最上层：2px 圆角靠它才看得出来。
        ui.painter().rect_stroke(
            full,
            CornerRadius::same(WIN_RADIUS),
            Stroke::new(1.0, p.border),
            egui::StrokeKind::Inside,
        );

        // 三个设置/帮助窗都是独立窗口（界面设置在左，路径设置在右，帮助居中）。
        self.ui_settings_dialog(&ctx);
        self.path_settings_dialog(&ctx);
        // 三个设置窗打开期间，主窗临时降为普通层级：
        // 两边都 AlwaysOnTop 时，Windows 只看谁后激活，主窗一点就把设置窗压下去了，
        // 右下角的按钮会被主窗盖住。这里按「有没有设置窗开着」统一切换，关掉后恢复。
        let any_dialog =
            self.show_ui_settings || self.show_path_settings || self.show_dict_settings || self.show_help;
        if any_dialog != self.dialog_lowered {
            self.dialog_lowered = any_dialog;
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if any_dialog {
                WindowLevel::Normal
            } else if self.on_top {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            }));
        }
        self.dict_settings_dialog(&ctx);
        self.help_dialog(&ctx);
    }
}

#[cfg(test)]
mod args_tests {
    use super::*;

    fn p(args: &[&str]) -> BootArgs {
        parse_args(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn no_args_boots_roots_with_empty_query() {
        let b = p(&[]);
        assert_eq!(b.query, "");
        assert_eq!(b.mode, Mode::Roots);
    }

    #[test]
    fn first_positional_is_the_query() {
        let b = p(&["apple"]);
        assert_eq!(b.query, "apple");
        assert_eq!(b.mode, Mode::Roots);
    }

    #[test]
    fn second_positional_dict_switches_to_dict_mode() {
        let b = p(&["apple", "DICT"]);
        assert_eq!(b.query, "apple");
        assert_eq!(b.mode, Mode::Dict);
        // 小写也认
        assert_eq!(p(&["apple", "dict"]).mode, Mode::Dict);
        assert_eq!(p(&["apple", "Dict"]).mode, Mode::Dict);
    }

    #[test]
    fn second_positional_roots_stays_roots() {
        let b = p(&["apple", "roots"]);
        assert_eq!(b.query, "apple");
        assert_eq!(b.mode, Mode::Roots);
    }

    #[test]
    fn dict_alone_is_dict_mode_with_empty_query() {
        // `WindInput_Dict.exe DICT`：没给词，但模式要生效（老写法，继续支持）。
        let b = p(&["DICT"]);
        assert_eq!(b.mode, Mode::Dict);
        assert_eq!(b.query, "");
    }

    #[test]
    fn two_plain_words_are_joined_into_query() {
        // 两个都不是模式词：拼起来当查询，模式不变。
        let b = p(&["apple", "book"]);
        assert_eq!(b.query, "applebook");
        assert_eq!(b.mode, Mode::Roots);
    }

    #[test]
    fn legacy_flags_still_work() {
        let b = p(&["--mode", "dict", "--query", "apple"]);
        assert_eq!(b.mode, Mode::Dict);
        assert_eq!(b.query, "apple");
    }

    #[test]
    fn flag_does_not_swallow_positional_query() {
        // --query 的值不能被当成模式或位置词。
        let b = p(&["--query", "kkkk"]);
        assert_eq!(b.query, "kkkk");
        assert_eq!(b.mode, Mode::Roots);
    }
}

#[cfg(test)]
mod dialog_pos_tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(x, y), vec2(w, h))
    }

    #[test]
    fn dialog_center_matches_main_center() {
        // 主窗 330x180 在屏幕中下，设置窗 700x560 比它大得多：两者中心重合。
        let main = rect(300.0, 600.0, 330.0, 180.0);
        let size = vec2(700.0, 560.0);
        let p = dialog_pos_from(main, size);
        assert!((p.x + size.x * 0.5 - main.center().x).abs() < 0.01);
        assert!((p.y + size.y * 0.5 - main.center().y).abs() < 0.01);
    }

    #[test]
    fn dialog_never_pokes_past_top_edge() {
        // 主窗贴着屏幕顶上（center.y=90）时，560 高的设置窗原本会算到 -190。
        let p = dialog_pos_from(rect(0.0, 0.0, 330.0, 180.0), vec2(700.0, 560.0));
        assert_eq!(p.y, DIALOG_EDGE);
    }

    #[test]
    fn dialog_follows_main_window() {
        // 主窗往右下挪 100px，设置窗跟着挪 100px（位置是算出来的，不是定死的坐标）。
        let size = vec2(700.0, 560.0);
        let a = dialog_pos_from(rect(0.0, 400.0, 330.0, 180.0), size);
        let b = dialog_pos_from(rect(100.0, 500.0, 330.0, 180.0), size);
        assert!((b.x - a.x - 100.0).abs() < 0.01);
        assert!((b.y - a.y - 100.0).abs() < 0.01);
    }

    #[test]
    fn popup_room_fits_whole_list() {
        // 窗口高（卡片 + 透明区）必须放得下从列表起点往下的一整张列表。
        assert!(ui_settings_card_h() + font_popup_room() >= font_popup_top() + FONT_POPUP_MAX_H);
    }

    #[test]
    fn menu_boost_height_fits_whole_menu() {
        // 菜单本体 ≈165 点、从标题栏下面铺开，窗口得比它高，否则最后几项被裁掉。
        assert!(MENU_MIN_H >= TITLE_H + 165.0);
        // 注释模式只查到一条结果时窗口就一行高（实测 98 点），必须能被下限撑起来。
        let one_dict_row = TITLE_H + HEAD_H + (DICT_ROW_MIN_H + LINE_H) + LINE_H;
        assert!(one_dict_row < MENU_MIN_H);
        // 字号调到最小时「3 行」只有 50 来点，说明不能拿 3 行当唯一依据。
        assert!(window_height(MENU_MIN_ROWS, 18.0) < MENU_MIN_H);
    }

    #[test]
    fn card_height_is_summed_not_hardcoded() {
        // 卡片高由各行高度加起来，改 FIELD_H 会自动跟着变（这里只校验公式自洽）。
        let expect = TITLE_H
            + DIALOG_PAD * 2.0
            + FIELD_H
            + 12.0
            + 13.0
            + FIELD_H
            + 10.0
            + FIELD_H
            + 8.0
            + FIELD_H;
        assert!((ui_settings_card_h() - expect).abs() < 0.01);
        // 内容（到最后一行底部）必须落在按钮上方，否则会叠在一起。
        let content_bottom = DIALOG_PAD + FIELD_H + 12.0 + 13.0 + FIELD_H + 10.0 + FIELD_H;
        assert!(content_bottom + 8.0 <= ui_settings_card_h() - DIALOG_PAD - FIELD_H + 0.01);
    }
}

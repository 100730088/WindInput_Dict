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
/// 汉字/拼音列默认宽度（路径设置里可改，落在 config.toml 的 hanzi_width / pinyin_width）。
const HANZI_W_DEFAULT: i32 = config::HANZI_WIDTH_DEFAULT;
const PINYIN_W_DEFAULT: i32 = config::PINYIN_WIDTH_DEFAULT;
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
/// 行高：40 → 42 → 44 → 46（本版再加 2，字根底离分隔线 3px）。
const ROW_H: f32 = 46.0;
const LINE_H: f32 = 1.0;
const PITCH: f32 = ROW_H + LINE_H;
/// 主窗圆角（照 Symbol 那种小圆角）。
const WIN_RADIUS: u8 = 2;
const DIALOG_RADIUS: u8 = 6;
const DIALOG_TITLE_H: f32 = 34.0;
const DIALOG_PAD: f32 = 14.0;
const FIELD_LABEL_W: f32 = 104.0;
const FIELD_H: f32 = 26.0;
const BROWSE_W: f32 = 56.0;

/// 结果列表字号：汉字 19 → 18，拼音 13。
const HANZI_SIZE: f32 = 18.0;
/// 汉字下面那行 U+XXXX：12 → 11（比汉字小一档，够看就行）。
const UNICODE_SIZE: f32 = 11.0;
const PINYIN_SIZE: f32 = 13.0;
const CODE_SIZE: f32 = 15.0;
const ROOTS_SIZE: f32 = 17.0;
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
/// 启动位置：水平居中，竖直中心再往下 屏高 × 这个比例。
const START_Y_BIAS: f32 = 0.10;

const UI_SETTINGS_W: f32 = 330.0;
const UI_SETTINGS_H: f32 = 222.0;
const PATH_W: f32 = 700.0;
/// 汉字多了「列宽 / 显示」一行，窗口再高一点（760 还在 1080 屏内）。
const PATH_H: f32 = 760.0;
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
    /// 每列是否显示（路径设置里的「显示」勾选框，默认全勾）。
    show: Vec<bool>,
    /// 汉字列宽与是否显示（路径设置里可改）。
    hanzi_w: f32,
    hanzi_show: bool,
    /// 拼音列宽（路径设置里可改）。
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

fn window_height(rows: i32) -> f32 {
    TITLE_H + HEAD_H + rows.clamp(1, 10) as f32 * PITCH + LINE_H
}

/// config.toml 优先取 exe 同目录（`target\release` 里已经有 data 与 config.toml，
/// 这样 data 的 `\data\…` 相对路径就能自己找到），没有就退回正式工程目录。
fn config_path() -> PathBuf {
    let local = config::base_dir().join("config.toml");
    if local.exists() {
        local
    } else {
        PathBuf::from(r"D:\WorkBuddy\2026-12-04-17-21-52\WindInput_Dict\config.toml")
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
    cfg.ensure_font_families();
    cfg
}

fn initial_query(args: &[String]) -> String {
    if let Some(i) = args.iter().position(|a| a == "--query") {
        return args.get(i + 1).cloned().unwrap_or_default();
    }
    if args.iter().any(|a| a.starts_with("--")) {
        return String::new();
    }
    args.join("")
}

/// 居中偏下的启动位置。`mon`（显示器尺寸）与 `want`（窗口尺寸）都是 egui point 单位。
fn centered_start(mon: egui::Vec2, want: egui::Vec2) -> egui::Pos2 {
    let x = ((mon.x - want.x) * 0.5).max(0.0);
    let y = (((mon.y - want.y) * 0.5) + mon.y * START_Y_BIAS).max(0.0);
    egui::pos2(x, y)
}

/// 启动时拿主屏尺寸（换算成 egui point）。窗口创建时就要用，
/// 等第一帧从 `viewport().monitor_size` 拿已经晚了——会先在左上角闪一下。
#[cfg(windows)]
fn startup_monitor_size() -> Option<egui::Vec2> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetDpiForSystem() -> u32;
    }
    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    let dpi = unsafe { GetDpiForSystem() };
    let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) } as f32;
    let h = unsafe { GetSystemMetrics(SM_CYSCREEN) } as f32;
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    Some(egui::vec2(w / scale, h / scale))
}

#[cfg(not(windows))]
fn startup_monitor_size() -> Option<egui::Vec2> {
    None
}

fn main() -> eframe::Result<()> {
    let raw = read_raw();
    let cfg = resolved(&raw);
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

    // 启动位置在窗口创建时就定好（Win32 提前算），第一帧只做兜底校准。
    // 若放到第一帧的 place_start() 里发 OuterPosition，会先在左上角闪一下。
    let want_size = egui::vec2(cols.window_width(), window_height(rows));
    let start_pos = startup_monitor_size().map(|mon| centered_start(mon, want_size));
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([want_size.x, want_size.y])
        .with_decorations(false);
    if let Some(p) = start_pos {
        viewport = viewport.with_position(p);
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            // 透明 + 自绘圆角底：圆角外面就是桌面，2px 圆角才真圆（同 WindInput_Symbol）。
            // 顶上那 1px 深色非客户区由 `win_edge` 接管 WM_NCCALCSIZE 去掉。
            .with_transparent(true)
            .with_resizable(false)
            // 置顶按钮的初值：默认置顶。点击后用 WindowLevel 命令切换。
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_title("WindInput_Dict"),
        ..Default::default()
    };

    let args: Vec<String> = std::env::args().skip(1).collect();
    eframe::run_native(
        "WindInput_Dict",
        options,
        Box::new(move |cc| {
            fonts::install(&cc.egui_ctx, &cfg, &ui_font);
            let engine = Engine::load(&cfg);
            let path_draft = PathDraft::from(&raw, &cols);
            let persisted = raw.clone();
            let mut app = App {
                path_draft,
                cfg,
                raw,
                persisted,
                cfg_path: config_path(),
                cols,
                engine,
                min_rows: lo,
                max_rows: hi,
                rows_draft: (lo, hi),
                ui_font: ui_font.clone(),
                font_draft: ui_font.clone(),
                dark,
                query: initial_query(&args),
                results: Vec::new(),
                scroll: 0.0,
                need_focus: true,
                look_dark: None,
                show_ui_settings: false,
                show_path_settings: false,
                show_help: false,
                path_msg: String::new(),
                path_msg_ok: true,
                ui_msg: String::new(),
                last_size: None,
                placed: false,
                menu_boost: false,
                on_top: true,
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

struct PathDraft {
    pinyin: String,
    /// 汉字列宽与是否显示（写进 config.toml 的 hanzi_width / hanzi_show）。
    hanzi_width: i32,
    hanzi_show: bool,
    /// 拼音列宽与是否显示（只存在内存里，config.toml 还没这两个键）。
    pinyin_width: i32,
    pinyin_show: bool,
    schemas: Vec<SchemaDraft>,
}

impl PathDraft {
    fn from(cfg: &config::Config, cols: &Columns) -> Self {
        Self {
            pinyin: cfg.pinyin_path.clone(),
            hanzi_width: cols.hanzi_w.round() as i32,
            hanzi_show: cols.hanzi_show,
            pinyin_width: cols.pinyin_w.round() as i32,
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
    engine: Engine,
    cols: Columns,
    /// 列表行数区间：结果多时到 max，少时收到 min。
    min_rows: i32,
    max_rows: i32,
    /// 界面设置窗的草稿（点「应用」才写回 min/max）。
    rows_draft: (i32, i32),
    /// 界面正文字体（`fonts::UI_FONTS` 里的 key），点「应用」才换。
    ui_font: String,
    font_draft: String,
    dark: bool,
    query: String,
    results: Vec<ResultRow>,
    scroll: f32,
    need_focus: bool,
    /// 上一次写进 `Visuals` 的深浅值，避免每帧重复设置样式。
    look_dark: Option<bool>,
    show_ui_settings: bool,
    show_path_settings: bool,
    /// 帮助窗（独立 viewport，只讲操作方法）。
    show_help: bool,
    path_draft: PathDraft,
    path_msg: String,
    /// 提示是成功（accent 色）还是失败（danger 色）。
    path_msg_ok: bool,
    /// 界面设置写盘失败时的提示（成功就空串，不打扰）。
    ui_msg: String,
    /// 上一次发给系统的窗口尺寸，变了才发 InnerSize。
    last_size: Option<Vec2>,
    /// 启动定位只做一次（第一帧拿到显示器尺寸后才摆位置）。
    placed: bool,
    /// 菜单展开期间临时把行数撑到 3 行：否则 1 行的小窗装不下菜单（下沿被窗口裁掉）。
    menu_boost: bool,
    /// 是否置顶（标题栏右二的图钉键），默认置顶，启动时 builder 里也是 AlwaysOnTop。
    on_top: bool,
}

impl App {
    fn search(&mut self) {
        self.results = self.engine.search(&self.query, 500);
        self.scroll = 0.0;
    }

    fn lo_hi(&self) -> (i32, i32) {
        let lo = self.min_rows.clamp(1, 10);
        (lo, self.max_rows.clamp(lo, 10))
    }

    /// 当前显示几行：结果条数夹在 [最小, 最大] 之间（两者相等就是固定行数）。
    /// 菜单展开时临时撑到至少 3 行 —— 菜单比 1 行的小窗还高，不撑就直接被窗口裁掉。
    fn rows(&self) -> i32 {
        let (lo, hi) = self.lo_hi();
        let n = (self.results.len().max(1) as i32).clamp(lo, hi);
        if self.menu_boost { n.max(MENU_MIN_ROWS) } else { n }
    }

    fn page_step(&self) -> f32 {
        self.rows() as f32 * PITCH
    }

    fn viewport_height(&self) -> f32 {
        self.page_step()
    }

    fn pages(&self) -> usize {
        let total = self.results.len() as f32 * PITCH;
        ((total / self.page_step()).ceil() as usize).max(1)
    }

    /// 当前页码。标题栏的页码胶囊已换成置顶键，这里暂时没有调用点，
    /// 留着是因为窗口高度/翻页提示以后还会用到。
    #[allow(dead_code)]
    fn page(&self) -> usize {
        (self.scroll / self.page_step()).round() as usize + 1
    }

    fn max_scroll(&self) -> f32 {
        self.pages().saturating_sub(1) as f32 * self.page_step()
    }

    /// 结果条数或行数区间一变，窗口高度跟着改；列宽变了宽度也跟着改。
    fn sync_window_size(&mut self, ctx: &egui::Context) {
        let want = vec2(self.cols.window_width(), window_height(self.rows()));
        let changed = self.last_size.is_none_or(|s| (s - want).abs().max_elem() > 0.01);
        if changed {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(want));
            self.last_size = Some(want);
        }
    }

    /// 启动摆位兜底：窗口在 `main()` 里已按 Win32 算好的位置创建（见 `with_position`），
    /// 这里只在创建时未能拿到显示器尺寸的情况下补一次。正常路径下位置已经对了。
    fn place_start(&mut self, ctx: &egui::Context) {
        if self.placed {
            return;
        }
        let mon = ctx.input(|i| i.viewport().monitor_size);
        let Some(mon) = mon else {
            return;
        };
        let want = vec2(self.cols.window_width(), window_height(self.rows()));
        let p = centered_start(mon, want);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(p));
        self.placed = true;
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
            self.scroll = (self.scroll - lines * self.page_step()).clamp(0.0, self.max_scroll());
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
            self.scroll = (self.scroll + step * PITCH).clamp(0.0, self.max_scroll());
        }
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
        let drag = ui.interact(bar, egui::Id::new("title_drag"), Sense::drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }

        // 菜单键：三根线。悬停叠层按主题走（深色加白、浅色加黑）。
        let menu = ui.interact(menu_rect, egui::Id::new("title_menu"), Sense::click());
        // `Popup::menu` 的弹层 id 是「控件 id + popup」，不是控件 id 本身。
        let popup_id = egui::Popup::default_response_id(&menu);
        let menu_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        // 行数设成 1 时窗口只有一行高，菜单（4 条 + 分隔线约 130px）会被窗口下沿裁掉。
        // egui 的弹出层画在同一条窗口里、出不了窗口，所以菜单一打开就把行数临时撑到 3 行，
        // 菜单关掉再收回去——比让弹出层溢出窗口简单也可靠。
        if (menu_open || menu.clicked()) && !self.menu_boost {
            self.menu_boost = true;
            let want = vec2(self.cols.window_width(), window_height(self.rows()));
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
                self.font_draft = self.ui_font.clone();
                self.show_ui_settings = true;
                ui.close();
            }
            if menu_item(ui, "⚙", "路径设置", self.dark).clicked() {
                self.path_draft = PathDraft::from(&self.raw, &self.cols);
                self.path_msg.clear();
                self.show_path_settings = true;
                ui.close();
            }
            ui.separator();
            if menu_item(ui, "❓", "帮助", self.dark).clicked() {
                self.show_help = true;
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
        let close = ui.interact(close_rect, egui::Id::new("title_close"), Sense::click());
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
        let edit_id = egui::Id::new("search_edit");
        let focused = ui.memory(|m| m.has_focus(edit_id));
        let stroke = if focused { p.accent } else { p.border };
        painter.rect(
            rect,
            CornerRadius::same(12),
            p.surface,
            Stroke::new(1.0, stroke),
            egui::StrokeKind::Inside,
        );

        let mag = pos2(rect.left() + 13.0, rect.center().y);
        painter.circle_stroke(mag, 4.0, Stroke::new(1.2, p.muted));
        painter.line_segment(
            [pos2(mag.x + 3.0, mag.y + 3.0), pos2(mag.x + 6.5, mag.y + 6.5)],
            Stroke::new(1.2, p.muted),
        );

        let has_clear = !self.query.is_empty();
        let right = rect.right() - if has_clear { 22.0 } else { 8.0 };
        // 输入区给满胶囊内高（上下各让 1px 描边），再让 TextEdit 自己垂直居中。
        let edit = egui::Rect::from_min_max(
            pos2(rect.left() + 24.0, rect.top() + 1.0),
            pos2(right.max(rect.left() + 30.0), rect.bottom() - 1.0),
        );

        let mut changed = false;
        ui.scope_builder(UiBuilder::new().max_rect(edit), |ui| {
            let resp = ui.add_sized(
                edit.size(),
                TextEdit::singleline(&mut self.query)
                    .id(edit_id)
                    .frame(egui::Frame::NONE)
                    .margin(Vec2::ZERO)
                    .hint_text(RichText::new("编码/汉字/拼音/Unicode").color(p.muted))
                    .font(FontId::proportional(SEARCH_SIZE))
                    .vertical_align(Align::Center),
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

        if has_clear {
            let cr = egui::Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), vec2(14.0, 14.0));
            let cresp = ui.interact(cr, egui::Id::new("search_clear"), Sense::click());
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
        let resp = ui.interact(rect, egui::Id::new("title_top"), Sense::click());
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
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), self.viewport_height() - LINE_H), Sense::hover());
        let pal = pal(self.dark);
        let painter = ui.painter().clone();
        let hanzi_font = FontId::proportional(HANZI_SIZE);
        let uni_font = FontId::proportional(UNICODE_SIZE);
        let pinyin_font = FontId::proportional(PINYIN_SIZE);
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

        let first = (self.scroll / PITCH).floor().max(0.0) as usize;
        let last = (((self.scroll + rect.height()) / PITCH).ceil() as usize).min(self.results.len());

        for i in first..last {
            let row = &self.results[i];
            let y = rect.top() + i as f32 * PITCH - self.scroll;
            let r = egui::Rect::from_min_size(pos2(rect.left(), y), vec2(rect.width(), ROW_H));
            let resp = ui.interact(r, egui::Id::new(("row", i)), Sense::click());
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
                let top = r.top() + ((ROW_H - block) * 0.5).max(1.0);
                p.galley(pos2(r.left() + PAD_X, top), glyph.clone(), text_color);
                p.galley(pos2(r.left() + PAD_X, top + glyph.size().y + GLYPH_GAP), uni, weak);
            }

            // 拼音：按实际折行高度居中（多音字最多三行）；路径设置里可以关掉这一列。
            if self.cols.pinyin_show {
                let pw = self.cols.pinyin_w - 4.0;
                let pinyin = p.layout(row.pinyin.clone(), pinyin_font.clone(), weak, pw);
                let pinyin_rect =
                    egui::Rect::from_min_size(pos2(r.left() + self.cols.pinyin_x(), r.top()), vec2(pw, ROW_H));
                let py = r.top() + ((ROW_H - pinyin.size().y) * 0.5).max(0.5);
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
                let cell = egui::Rect::from_min_size(pos2(x, r.top()), vec2(w, ROW_H));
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
                let top = cell.top() + ((ROW_H - h) * 0.5 - ROOTS_LIFT).max(-6.0);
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
        let close = c.show_viewport_immediate(
            egui::ViewportId::from_hash_of("ui_settings"),
            egui::ViewportBuilder::default()
                .with_title("界面设置")
                .with_inner_size([UI_SETTINGS_W, UI_SETTINGS_H])
                .with_decorations(false)
                .with_transparent(true)
                // 跟着主窗走：主窗置顶时设置窗也置顶，否则会被主窗压在下面。
                .with_window_level(if self.on_top {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                })
                .with_resizable(false),
            |ui, _class| {
                #[cfg(windows)]
                win_edge::fix_top_edge(win_edge::Win::UiSettings);
                let p = pal(self.dark);
                let (body, closed) = dialog_shell(ui, self.dark, "界面设置");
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
                let cur = fonts::label_of(&self.font_draft);
                egui::ComboBox::from_id_salt("ui_font")
                    .width(combo_w - 4.0)
                    .selected_text(RichText::new(cur).size(UI_SIZE))
                    .show_ui(&mut cui, |ui| {
                        for f in fonts::UI_FONTS {
                            ui.selectable_value(
                                &mut self.font_draft,
                                f.key.to_owned(),
                                RichText::new(f.label).size(UI_SIZE),
                            );
                        }
                    });
                y += row_h + 12.0;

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
                let apply = egui::Button::new(RichText::new("应用").color(Color32::WHITE))
                    .fill(p.accent)
                    .stroke(Stroke::NONE);
                if f.add(apply).clicked() {
                    self.commit_ui(&c);
                }
                if f.button("取消").clicked() {
                    close = true;
                }
                close
            },
        );
        if close {
            self.show_ui_settings = false;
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

    /// 界面设置里的「应用」：界面字体与行数区间立即生效，并写回 config.toml。
    fn commit_ui(&mut self, ctx: &egui::Context) {
        let lo = self.rows_draft.0.clamp(1, 10);
        let hi = self.rows_draft.1.clamp(lo, 10);
        self.min_rows = lo;
        self.max_rows = hi;
        self.ui_font = self.font_draft.clone();
        self.scroll = 0.0;
        self.raw.view_rows = hi;
        self.raw.view_rows_min = Some(lo);
        self.raw.view_rows_max = Some(hi);
        self.raw.ui_font = self.ui_font.clone();
        // 写盘时以「磁盘快照 + 这次的行数/字体」为底：路径设置里只点了「应用」的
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
        fonts::install(ctx, &self.cfg, &self.ui_font);
    }

    /// 「路径设置」：原 windui 版设置窗的内容，用 egui 重写一遍。
    fn path_settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_path_settings {
            return;
        }
        let c = ctx.clone();
        let close = c.show_viewport_immediate(
            egui::ViewportId::from_hash_of("path_settings"),
            egui::ViewportBuilder::default()
                .with_title("路径设置")
                .with_inner_size([PATH_W, PATH_H])
                .with_decorations(false)
                .with_transparent(true)
                // 同界面设置：跟随主窗的置顶状态。
                .with_window_level(if self.on_top {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                })
                .with_resizable(false),
            |ui, _class| {
                let p = pal(self.dark);
                #[cfg(windows)]
                win_edge::fix_top_edge(win_edge::Win::PathSettings);
                let (body, closed) = dialog_shell(ui, self.dark, "路径设置");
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

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut list_ui, |ui| {
                        // 汉字列：没有数据文件，只有列宽与「显示」两项（随 config.toml 落盘）。
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            label_cell(ui, "汉字：", p.muted);
                            ui.label(RichText::new("列宽：").size(UI_SIZE).color(p.muted));
                            ui.add(
                                egui::DragValue::new(&mut self.path_draft.hanzi_width)
                                    .range(30..=400)
                                    .speed(0.4)
                                    .suffix(" px"),
                            );
                            ui.add_space(14.0);
                            check_box(ui, &mut self.path_draft.hanzi_show, "显示", self.dark);
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);
                        field_row(ui, "拼音码表：", &mut self.path_draft.pinyin, Some(("文本文件", &["txt"])));
                        // 拼音也跟码表列一样有列宽与「显示」（随 config.toml 一起落盘）。
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            label_cell(ui, "列宽：", p.muted);
                            ui.add(
                                egui::DragValue::new(&mut self.path_draft.pinyin_width)
                                    .range(30..=400)
                                    .speed(0.4)
                                    .suffix(" px"),
                            );
                            ui.add_space(14.0);
                            check_box(ui, &mut self.path_draft.pinyin_show, "显示", self.dark);
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);
                        for (i, sd) in self.path_draft.schemas.iter_mut().enumerate() {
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
                                        .range(30..=400)
                                        .speed(0.4)
                                        .suffix(" px"),
                                );
                                ui.add_space(14.0);
                                check_box(ui, &mut sd.show, "显示", self.dark);
                            });
                            field_row(ui, "字根路径：", &mut sd.spelling, Some(("文本文件", &["txt"])));
                            field_row(
                                ui,
                                "字体路径：",
                                &mut sd.font_path,
                                Some(("字体文件", &["ttf", "otf", "ttc"])),
                            );
                            field_row(ui, "字体家族名", &mut sd.family, None);
                            if i + 1 < n_schemas {
                                ui.add_space(2.0);
                                ui.separator();
                                ui.add_space(2.0);
                            }
                        }
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        for text in [
                            "字根字形在 Unicode 私用区，需要各码表自己的字体；字体路径/家族名改完重启才生效。",
                            r"路径可以写相对程序目录：\data\pinyin_map.txt 就是程序目录下 data\pinyin_map.txt，正反斜杠都认。",
                            "想多加一套码表：在 config.toml 里复制一段 [wubiXX] 改好五个键，重启后列表就多一列。",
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
                if f.button("恢复默认").clicked() {
                    let d = config::Config::default();
                    self.path_draft.pinyin = d.pinyin_path.clone();
                    self.path_draft.hanzi_width = HANZI_W_DEFAULT;
                    self.path_draft.hanzi_show = true;
                    self.path_draft.pinyin_width = PINYIN_W_DEFAULT;
                    self.path_draft.pinyin_show = true;
                    for (i, sd) in self.path_draft.schemas.iter_mut().enumerate() {
                        if let Some(sc) = d.schemas.get(i) {
                            sd.name = sc.column_name.clone();
                            sd.width = sc.column_width;
                            sd.spelling = sc.spelling_path.clone();
                            sd.font_path = sc.font_path.clone();
                            sd.family = sc.font_family.clone();
                            sd.show = true;
                        }
                    }
                }
                // 右侧按钮靠右：再开一个右对齐的层。
                let right = egui::Rect::from_min_max(
                    pos2(body.left() + 120.0, body.bottom() - foot_h),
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
        if close {
            self.show_path_settings = false;
        }
    }

    /// 「帮助」：只讲怎么用（没有版本号、作者、技术细节），按小节排；内容比窗高就在正文里滚。
    fn help_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_help {
            return;
        }
        let c = ctx.clone();
        let close = c.show_viewport_immediate(
            egui::ViewportId::from_hash_of("help"),
            egui::ViewportBuilder::default()
                .with_title("帮助")
                .with_inner_size([HELP_W, HELP_H])
                .with_decorations(false)
                .with_transparent(true)
                // 同另外两个窗：跟随主窗的置顶状态。
                .with_window_level(if self.on_top {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                })
                .with_resizable(false),
            |ui, _class| {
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
                            "二、看结果",
                            &[
                                "每行从左到右是：汉字（下面灰色小字是它的码位）→ 拼音 → 各套码表的编码，编码下方是这一套码表的字根。",
                                "编码是蓝色，字根是正文色；格子里写「—」表示这套码表没有这个字的编码。",
                                "多音字的拼音会折成两三行，整块仍然在本行里居中。",
                                "最上面那一条是表头，列名在「路径设置」里改。",
                            ],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "三、翻页",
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
                            "四、复制",
                            &["右键点任意一行：把这一行的汉字、拼音、各套码表的编码与字根一起复制，粘出来是一段多行纯文本。"],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "五、窗口与标题栏",
                            &[
                                "按住标题栏空白处拖动，可以挪窗口。",
                                "左上「≡」菜单：浅色 / 深色切换、界面设置、路径设置、帮助。",
                                "「图钉」：开关窗口置顶，默认是开；关掉后窗口会被别的程序盖住。",
                                "右上「✕」或按 Esc 关闭程序；菜单展开时按 Esc 只收起菜单。",
                            ],
                        );
                        help_section(
                            ui,
                            self.dark,
                            "六、设置",
                            &[
                                "界面设置：换界面字体、定最小 / 最大行数。点「应用」立刻生效并写进配置文件，窗口不关，可以接着调。",
                                "路径设置：拼音码表，每套码表的列名 / 列宽 / 字根文件 / 字根字体，以及每列显不显示。",
                                "「应用」只让这次运行生效，「保存并重载」才写进配置文件。",
                                "关掉某一列，主窗会跟着变窄；改字根字体要重启程序才生效。",
                            ],
                        );
                        // 七、照原版（正式工程那版帮助）最后一段抄进来：命令直通车的接法。
                        help_title(ui, self.dark, "七、在清风输入法里当「小词典」用（命令直通车）");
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
        if close {
            self.show_help = false;
        }
    }

    /// 把路径草稿写回配置：内存立即生效（重载引擎与字根字体），`save` 时再写 config.toml。
    fn commit_paths(&mut self, ctx: &egui::Context, save: bool) -> Result<(), String> {
        let mut raw = self.raw.clone();
        raw.pinyin_path = self.path_draft.pinyin.trim().to_owned();
        for (sc, sd) in raw.schemas.iter_mut().zip(self.path_draft.schemas.iter()) {
            if !sd.name.trim().is_empty() {
                sc.column_name = sd.name.trim().to_owned();
            }
            sc.column_width = sd.width.clamp(30, 400);
            sc.spelling_path = sd.spelling.trim().to_owned();
            sc.font_path = sd.font_path.trim().to_owned();
            sc.font_family = sd.family.trim().to_owned();
        }
        raw.hanzi_width = self
            .path_draft
            .hanzi_width
            .clamp(config::FRONT_WIDTH_MIN, config::FRONT_WIDTH_MAX);
        raw.hanzi_show = self.path_draft.hanzi_show;
        raw.pinyin_width = self
            .path_draft
            .pinyin_width
            .clamp(config::FRONT_WIDTH_MIN, config::FRONT_WIDTH_MAX);
        raw.pinyin_show = self.path_draft.pinyin_show;
        for (sc, sd) in raw.schemas.iter_mut().zip(self.path_draft.schemas.iter()) {
            sc.show = sd.show;
        }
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
        fonts::install(ctx, &self.cfg, &self.ui_font);
        self.engine = Engine::load(&self.cfg);
        self.search();
        Ok(())
    }
}

/// 小窗骨架：透明窗里铺一张圆角卡片（细边）+ 自绘标题条（左标题、右 ✕，整条可拖动），
/// 返回正文区与是否点了关闭。
fn dialog_shell(ui: &mut egui::Ui, dark: bool, title: &str) -> (egui::Rect, bool) {
    let p = pal(dark);
    let full = ui.max_rect();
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
    let drag = ui.interact(bar, egui::Id::new(("dialog_drag", title)), Sense::drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let close = ui.interact(close_rect, egui::Id::new(("dialog_close", title)), Sense::click());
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

/// 勾选框：原生方框样式（1px 边 + 3px 圆角），勾上就整格填 accent，**不画对勾**。
/// 方框、文字都可点；宽高按文字量出来，直接塞进 horizontal 里用。
fn check_box(ui: &mut egui::Ui, checked: &mut bool, label: &str, dark: bool) -> egui::Response {
    let p = pal(dark);
    let box_sz = 15.0;
    let gap = 7.0;
    let h = FIELD_H;
    let font = FontId::proportional(UI_SIZE);
    let text_w = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), p.text).size().x;
    let (rect, mut resp) = ui.allocate_exact_size(vec2(box_sz + gap + text_w, h), Sense::click());
    if resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }
    let bx = egui::Rect::from_center_size(
        pos2(rect.left() + box_sz * 0.5, rect.center().y),
        vec2(box_sz, box_sz),
    );
    let (fill, stroke) = if *checked {
        (p.accent, Stroke::new(1.0, p.accent))
    } else if resp.hovered() {
        (p.surface, Stroke::new(1.0, p.accent))
    } else {
        (p.surface, Stroke::new(1.0, p.border))
    };
    ui.painter().rect(bx, CornerRadius::same(3), fill, stroke, egui::StrokeKind::Inside);
    ui.painter().text(
        pos2(bx.right() + gap, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        p.text,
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
    let prev = ui.interact(prev_r, egui::Id::new((name, "prev")), Sense::click());
    let next = ui.interact(next_r, egui::Id::new((name, "next")), Sense::click());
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
        self.apply_look(&ctx);
        self.handle_wheel(&ctx);
        self.handle_keys(&ctx);
        self.sync_window_size(&ctx);
        // 去掉无边框窗顶部那 1px 非客户区（只做一次，之后是空转的原子读）。
        #[cfg(windows)]
        win_edge::fix_top_edge(win_edge::Win::Main);
        self.place_start(&ctx);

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
        self.help_dialog(&ctx);
    }
}

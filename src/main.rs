//  GUI 程序不创建控制台窗口（否则会多出一个以 exe 路径为标题的窗口）。
#![windows_subsystem = "windows"]

mod config;
mod engine;

use config::Config;
use engine::{Engine, ResultRow};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use windui::core::{EventCtx, Widget};
use windui::event::{Event, PointerKind};
use windui::prelude::*;

/// 主窗里除结果区之外的固定高度：边框 2 + 标题栏 35 + 表头 28。
///
/// 标题栏和表头是紧贴的——中间原本留了 6px 的空隙，露出一条深色缝，
/// 看着像没画满，已去掉（表头背景直接接在标题栏下）。
const CHROME_H: i32 = 65;

/// 主窗高度按「显示几行」算：固定部分 + 每行一个 `ROW_PITCH`（63 = 内容 62 + 分隔线 1）。
/// 行数来自 config.toml 的 `view_rows`（默认 3，允许 1~10），不显示半行。
fn window_height(rows: i32) -> i32 {
    rows.clamp(config::VIEW_ROWS_MIN, config::VIEW_ROWS_MAX) * ROW_PITCH + CHROME_H
}
/// 结果行里汉字列、拼音列、两列之间的空白间隔，以及左右内边距。
const HANZI_W: i32 = 60;
const PINYIN_W: i32 = 84;
const GAP_W: i32 = 8;
const PAD_X: i32 = 10;
/// 留给右侧滚动条的余量（列宽改了窗口要跟着变，不然会压住滚动条）。
const SCROLLBAR_W: i32 = 6;

/// 结果列表的列信息：表头文字与列宽，全部来自 config.toml（几套码表就有几列）。
#[derive(Clone)]
struct Columns {
    names: Vec<String>,
    widths: Vec<i32>,
}

impl Columns {
    fn from_config(cfg: &Config) -> Self {
        Self {
            names: cfg.column_names(),
            widths: cfg.column_widths(),
        }
    }

    /// 窗体宽度按列宽算：左右内边距 + 汉字 + 拼音 + 间隔 + 各列 + 滚动条余量。
    fn window_width(&self) -> i32 {
        PAD_X * 2 + HANZI_W + PINYIN_W + GAP_W + self.widths.iter().sum::<i32>() + SCROLLBAR_W
    }
}

struct AppState {
    config: Config,
    engine: Engine,
    revision: u64,
}

/// 设置窗口里一套码表的可编辑项。列宽用字符串输入，保存时再转数字。
#[derive(Clone, Copy)]
struct SchemaSignals {
    name: Signal<String>,
    width: Signal<String>,
    spelling: Signal<String>,
    font_path: Signal<String>,
    font_family: Signal<String>,
}

#[derive(Clone)]
struct SettingsSignals {
    pinyin: Signal<String>,
    /// 与 config.schemas 一一对应，顺序相同。
    schemas: Vec<SchemaSignals>,
}

impl SchemaSignals {
    fn from(schema: &config::SchemaConfig) -> Self {
        Self {
            name: signal(schema.column_name.clone()),
            width: signal(schema.column_width.to_string()),
            spelling: signal(schema.spelling_path.clone()),
            font_path: signal(schema.font_path.clone()),
            font_family: signal(schema.font_family.clone()),
        }
    }

    fn reload(&self, schema: &config::SchemaConfig) {
        self.name.set(schema.column_name.clone());
        self.width.set(schema.column_width.to_string());
        self.spelling.set(schema.spelling_path.clone());
        self.font_path.set(schema.font_path.clone());
        self.font_family.set(schema.font_family.clone());
    }
}

fn main() {
    let mut config = Config::load();
    config.ensure_font_families();
    // 首次运行时在程序目录生成 config.toml，方便直接编辑路径与明暗设置。
    if !Config::path().exists() {
        let _ = config.save();
    }

    // 每套码表的字根字体各自以「仅本进程私有」方式加载：不污染系统字体列表，
    // 各列再用自己的字体家族名渲染 PUA 字形。设置里改字体后需重启程序。
    #[cfg(windows)]
    for path in config.font_paths() {
        install_private_font(&path);
    }

    let state = Arc::new(RwLock::new(AppState {
        engine: Engine::load(&config),
        config: config.clone(),
        revision: 0,
    }));

    let args: Vec<String> = std::env::args().skip(1).collect();
    let query = signal(initial_query_from_args(&args));
    let results = signal(Vec::<ResultRow>::new());
    let status = signal(String::new());
    // 结果列表的滚动位置（像素），与列表容器双向绑定：键盘翻页写它，滚轮/拖滚动条读它。
    let scroll_pos = signal(0i32);
    // 点列表/菜单会把输入框的焦点弄丢，之后方向键就没人收了。这个计数器一加，
    // 输入框就把焦点取回来（`focus_when`），键盘翻页随时可用。
    let focus_tick = signal(0u64);
    // 上一次被容器钳回的偏移（防止吸附与钳制来回顶、每帧重排）。
    let mut snap_rejected = i32::MIN;
    // 吸附只在滚动「停下来」之后做：滚轮连续事件之间不动它，才不会边滚边被拽回去。
    let mut last_scroll = 0i32;
    let mut still_since = Instant::now();

    let settings = SettingsSignals {
        pinyin: signal(config.pinyin_path.clone()),
        schemas: config.schemas.iter().map(SchemaSignals::from).collect(),
    };

    run_search(&state, &query.get(), results, status);

    let timer_state = Arc::clone(&state);
    let settings_state = Arc::clone(&state);
    let mut last_query = query.get();
    let mut last_revision = u64::MAX;

    // 控件树须在 .theme() 之后构造：field 等组合子在构造期读主题。
    let mut theme = if config.dark_mode {
        Theme::dark()
    } else {
        Theme::default()
    };
    // 滚动条紧贴容器右缘；滑块提亮一档，三行窗口里"下面还有内容"要看得出来。
    theme.scrollbar.margin = Some(0.0);
    theme.scrollbar.thumb = Some(if config.dark_mode {
        Color::hex(0x475569)
    } else {
        Color::hex(0x94A3B8)
    });
    // 设置窗口的表单标签固定列宽 110；列名一长（如「五笔新世纪 家族」）会被折成两行
    // 再被行高切掉。限制一行 + 末尾省略（悬停看全文），标签列始终整齐。
    theme.form.label_max_lines = Some(1);
    // 列名与列宽来自 config.toml；窗口宽度按列宽算，改配置后窗口跟着变。
    // 显示几行也来自配置（view_rows），窗口高度按行数算。
    let cols = Columns::from_config(&config);
    let win_w = cols.window_width();
    let view_rows = config.view_rows;
    let win_h = window_height(view_rows);
    let mut app = App::new("WindInput_Dict", win_w, win_h).theme(theme);
    // 主窗水平居中、垂直方向靠下（约 2/3 高度处）。
    #[cfg(windows)]
    {
        let (x, y) = start_position(win_w, win_h);
        app = app.position(x, y);
    }
    let theme_handle = app.theme_handle();
    let dark = signal(config.dark_mode);
    // 菜单里显示「切换到」的目标主题。
    let theme_caption = signal(String::from(if config.dark_mode { "浅色" } else { "深色" }));

    // 自绘标题栏：☰ 菜单 + 输入栏 + 最大化/关闭。整条可拖动，控件上照常交互。
    let title_bar = Element::row()
        .width_match()
        .height(36)
        .cross(Align::Stretch)
        .bg(Color::hex(0x22262F))
        .window_drag()
        .child(
            Element::icon_button("☰")
                .fg(Color::WHITE)
                .on_click(move |ctx| {
                    // 菜单每弹一次都重新拿一份信号句柄（settings 含 Vec，不是 Copy）。
                    let settings = settings.clone();
                    let items = vec![
                        MenuItem::run(theme_caption.get(), {
                            let th = theme_handle.clone();
                            let cfg_state = settings_state.clone();
                            move |_| {
                                let next_dark = !dark.get();
                                dark.set(next_dark);
                                theme_caption.set(String::from(if next_dark { "浅色" } else { "深色" }));
                                th.update(|t| {
                                    t.palette = if next_dark {
                                        Palette::dark()
                                    } else {
                                        Palette::default()
                                    }
                                });
                                let mut st = cfg_state.write().unwrap();
                                st.config.dark_mode = next_dark;
                                let _ = st.config.save();
                            }
                        }, false),
                        MenuItem::run("设置", {
                            let st_state = settings_state.clone();
                            move |ctx| {
                                {
                                    let st = st_state.read().unwrap();
                                    let c = &st.config;
                                    settings.pinyin.set(c.pinyin_path.clone());
                                    // 每次都按配置重灌一遍，设置窗才是「当前值」。
                                    for (sig, sc) in settings.schemas.iter().zip(&c.schemas) {
                                        sig.reload(sc);
                                    }
                                }
                                ctx.open_window(settings_window(
                                    settings.clone(),
                                    Arc::clone(&st_state),
                                    query,
                                    results,
                                    status,
                                ));
                            }
                        }, false),
                        MenuItem::run("帮助", move |ctx| {
                            ctx.open_window(help_window());
                        }, false),
                    ];
                    let mut req = MenuRequest::below(ctx.bounds(), items);
                    req.click_through = false;
                    ctx.show_menu_request(req);
                }),
        )
        .child(Element::flex_spacer())
        .child(
            Element::text_input(query, "编码 / 汉字 / 拼音")
                .width(220)
                .height(30)
                .margin_xy(12, 3)
                // 启动即聚焦，直接打字/按方向键不用先点一下；之后焦点被点走时靠
                // `focus_tick` 收回来。
                .autofocus()
                .focus_when(focus_tick)
                // 单行输入框把 Up/Down/PageUp/PageDown 转发到这里（自己不用这些键）；
                // 返回 true 表示吃掉，免得再往窗口级快捷键走。
                .on_nav_key(move |_ctx, ev| {
                    if !ev.pressed {
                        return false;
                    }
                    let rows = match ev.key {
                        Key::Down => 1,
                        Key::Up => -1,
                        Key::PageDown => view_rows,
                        Key::PageUp => -view_rows,
                        _ => return false,
                    };
                    // 越界值不用自己钳：容器在 arrange 时钳回并写回信号。
                    scroll_pos.set(scroll_pos.get() + rows * ROW_PITCH);
                    true
                })
                .on_submit({
                    let submit_state = Arc::clone(&state);
                    move |_| {
                        let q = query.get();
                        run_search(&submit_state, &q, results, status);
                    }
                }),
        )
        .child(Element::flex_spacer())
        .child(Element::window_button(WindowButtonKind::Minimize).fg(Color::WHITE))
        .child(Element::window_button(WindowButtonKind::Maximize).fg(Color::WHITE))
        .child(Element::window_button(WindowButtonKind::Close).fg(Color::WHITE))
        .child(Element::leaf().width(6).height_match());

    let ui = Element::col()
        .fill()
        .bg_role(Role::Bg)
        .child(title_bar)
        .child(result_header(&cols))
        // 查询变化时整体重建列表（含滚动容器），避免保留上一次的滚动偏移导致半行显示。
        .child(
            Element::switcher(query, {
                let data = results;
                let row_cols = cols.clone();
                move |_| {
                    // 查询变了才走到这里：先把滚动位置清零再建新列表，
                    // 否则新列表会继承上一次的偏移（绑定信号是全局的）。
                    scroll_pos.set(0);
                    let row_cols = row_cols.clone();
                    Element::list_signal(data, |r: &ResultRow| r.key.clone(), move |r| {
                        result_row(r, row_cols.clone(), view_rows, focus_tick, scroll_pos)
                    })
                        .fill()
                        .scroll_position(scroll_pos)
                }
            })
            // 用 weight 而不是 fill：switcher 内部是 stack（按内容取尺寸），
            // 只有拿到一个"确定的高度"它才把视口交给列表，列表才能溢出并滚动。
            .weight(1.0),
        );

    app.frameless()
        // 兜底：焦点不在输入框（比如刚拖过滚动条）时，方向键也能翻。
        .on_shortcut(move |_ctx, ev| {
            if !ev.pressed {
                return false;
            }
            let rows = match ev.key {
                Key::Down => 1,
                Key::Up => -1,
                Key::PageDown => view_rows,
                Key::PageUp => -view_rows,
                _ => return false,
            };
            scroll_pos.set(scroll_pos.get() + rows * ROW_PITCH);
            true
        })
        .on_interval(Duration::from_millis(60), move |_ctx| {
            // 滚轮/拖滚动条走的是容器自己的 48px 步长，行高 62，除不尽会停在半行上。
            // 等它彻底停住（60ms 内没再动）再把偏移吸到最近的行边界：
            // 滚动过程中一点不干预，所以多格连滚是原生的跟手速度，不会一格一行地磨。
            let p = scroll_pos.get();
            if p != last_scroll {
                last_scroll = p;
                still_since = Instant::now();
            } else if p != snap_rejected && still_since.elapsed() >= Duration::from_millis(180) {
                let snapped = snap_offset(p);
                if snapped != p {
                    snap_rejected = p;
                    scroll_pos.set(snapped);
                    last_scroll = snapped;
                }
            }
            let q = query.get();
            let rev = timer_state.read().unwrap().revision;
            if q != last_query || rev != last_revision {
                run_search(&timer_state, &q, results, status);
                last_query = q;
                last_revision = rev;
            }
        })
        .content(ui)
        .screenshot_from_args()
        .run();
}

/// 初始查询：`--query 工`，或位置参数（`WindInput_Dict.exe 工`、`WindInput_Dict.exe 在 人`）。
///
/// 只要出现任何 `--xxx` 开关就说明是调试/截屏调用，此时位置参数是开关的值
/// （如 `--screenshot 出图.png`），不能当成查询。
fn initial_query_from_args(args: &[String]) -> String {
    if let Some(i) = args.iter().position(|a| a == "--query") {
        return args.get(i + 1).cloned().unwrap_or_default();
    }
    if args.iter().any(|a| a.starts_with("--")) {
        return String::new();
    }
    args.join("")
}

#[cfg(windows)]
fn start_position(w: i32, h: i32) -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let x = (screen_w - w) / 2;
    let y = (screen_h - h) * 2 / 3;
    (x.max(0), y.max(0))
}

#[cfg(windows)]
fn install_private_font(path: &str) {
    use windows::Win32::Graphics::Gdi::{AddFontResourceExW, FR_PRIVATE};
    let mut wide: Vec<u16> = path.encode_utf16().collect();
    wide.push(0);
    let added =
        unsafe { AddFontResourceExW(windows::core::PCWSTR(wide.as_ptr()), FR_PRIVATE, None) };
    if added == 0 {
        eprintln!("私有字体加载失败：{path}");
    }
}

fn run_search(
    state: &Arc<RwLock<AppState>>,
    text: &str,
    results: Signal<Vec<ResultRow>>,
    status: Signal<String>,
) {
    let started = Instant::now();
    let st = state.read().unwrap();
    let rows = st.engine.search(text, 200);
    let count = rows.len();
    let ms = started.elapsed().as_millis();
    let keyword = if text.trim().is_empty() {
        "常用字"
    } else {
        text.trim()
    };
    let mut message = format!("{count} 个字 · 关键词：{keyword} · {ms} ms");
    if let Some(err) = st.engine.errors.first() {
        message.push_str(" · 注意：");
        message.push_str(err);
    }
    status.set(message);
    results.set(rows);
}

/// 结果表头。三套码表的列名与列宽取自 config.toml（`[wubi86]` / `[wubi98]` / `[wubi06]`）。
fn result_header(cols: &Columns) -> Element {
    let mut bar = Element::hstack()
        .width_match()
        .spacing(0)
        .padding_xy(PAD_X, 6)
        .bg_role(Role::SurfaceAlt)
        .child(
            Element::label("汉字")
                .width(HANZI_W)
                .font_size(12.0)
                .font_weight(600),
        )
        .child(
            Element::label("拼音")
                .width(PINYIN_W)
                .font_size(12.0)
                .font_weight(600),
        )
        .child(Element::leaf().width(GAP_W));
    for (name, width) in cols.names.iter().zip(cols.widths.iter().copied()) {
        bar = bar.child(
            Element::label(name.clone())
                .width(width)
                .font_size(12.0)
                .font_weight(600),
        );
    }
    bar
}

fn roots_label(roots: &str, family: &str) -> Element {
    // 关键：windui 标签的行框默认取「字号」本身（line_height_px().unwrap_or(size)），
    // 15 号的字根字形墨迹有 15~16px 高，底部一两像素会被行框切掉——「圈」的下弧缺一块。
    // 显式给行高倍数，行框 15×1.6=24px，字形上下都有余量。
    let label = Element::label(roots.to_string())
        .font_size(15.0)
        .line_height(1.6)
        .max_lines(1);
    if family.trim().is_empty() {
        label
    } else {
        label.font_family(family.to_string())
    }
}

fn schema_cell(code: &str, roots: &str, family: &str, width: i32) -> Element {
    let code_line = if code.is_empty() {
        Element::label("—".to_string())
            .font_family("Consolas")
            .font_size(13.5)
            .fg_role(Role::TextMuted)
            .max_lines(1)
    } else {
        Element::label(code.to_string())
            .font_family("Consolas")
            .font_size(13.5)
            .fg_role(Role::AccentText)
            .max_lines(1)
    };
    Element::col()
        .width(width)
        .spacing(4)
        .child(code_line)
        .child(roots_label(roots, family).width_match())
}

/// 一条结果行的内容高度（编码行 + 字根行 + 上下内边距）。
const ROW_H: i32 = 62;
/// 相邻两行的周期 = 内容 62 + 行底分隔线 1。滚动偏移、翻页都按这个走。
///
/// 实测（截图像素）：每行 70..131 是 62px，132 是 1px 分隔线，下一行从 133 起，
/// 所以周期是 63 而不是 62。用 62 去算偏移会每行漂 1px，滚到底时顶行被切掉半行——
/// 这是「滚多了就不对」的根因。视口也因此必须是 63 的整数倍（见 `window_height`）。
const ROW_PITCH: i32 = 63;

/// 把任意滚动偏移吸附到最近的行边界（0、63、126…）。
///
/// 滚轮一格固定走 48px（windui `containers.rs` 里写死 `scroll_px(delta, 48)`），
/// 行周期 63，除不尽，鼠标滚完就停在半行上——这就是「滚轮后只显示一半」的原因。
/// 所以不拦截滚轮（保持原生的多格连滚速度），只在它停住后把偏移拽回整行。
fn snap_offset(offset: i32) -> i32 {
    if offset <= 0 {
        return 0;
    }
    let rows = (offset as f32 / ROW_PITCH as f32).round() as i32;
    (rows * ROW_PITCH).max(0)
}

/// 结果行的滚轮处理：一格滚一屏（正好 `rows` 行）。
///
/// 为什么不让滚动容器自己滚：windui 的滚轮一格固定 48px
/// （`ScrollWidget::wheel_vertical` 里写死 `scroll_px(delta, 48)`），
/// 一格只有 0.76 行，滚起来又慢又会停在半行上。这里把一格直接换算成整屏，
/// 写回的偏移天然落在行边界上（`ROW_PITCH` 的整数倍），也不必再靠吸附去纠。
///
/// 本控件在祖先链上比滚动容器**先**拿到 Wheel（命中测试从最深节点往上冒泡），
/// 吃掉之后容器就不会再挪它自己那 48px。
struct RowWheel {
    pos: Signal<i32>,
    /// 一屏几行（config.toml 的 `view_rows`），一格滚这么多行。
    rows: i32,
    /// 未凑满一格的滚轮零头（1/120 格），给高精度滚轮与触控板用。
    rem: i32,
}

impl RowWheel {
    fn new(pos: Signal<i32>, rows: i32) -> Self {
        Self { pos, rows, rem: 0 }
    }
}

impl Widget for RowWheel {
    fn on_event(&mut self, _ctx: &mut EventCtx, ev: &Event) -> bool {
        let Event::Pointer(p) = ev else {
            return false;
        };
        let PointerKind::Wheel(delta) = p.kind else {
            return false;
        };
        // windui 约定：delta > 0 = 向上滚；一格 = 120。正数 = 往下翻。
        self.rem -= delta;
        let mut notches = 0;
        while self.rem >= 120 {
            self.rem -= 120;
            notches += 1;
        }
        while self.rem <= -120 {
            self.rem += 120;
            notches -= 1;
        }
        if notches != 0 {
            // 一格一屏：上下滚动幅度与 PageUp/PageDown 完全一致。
            let step = notches * ROW_PITCH * self.rows;
            self.pos.set((self.pos.get() + step).max(0));
        }
        // 不管是否凑满一格都吃掉：漏给容器就又挪 48px，行边界就丢了。
        true
    }
}


///
/// 曾经的「显示不全」有两个独立原因，都已修掉，不要再靠加这个值去救：
/// 1. 字根行框默认等于字号（15px），字形墨迹 15~16px 高，底部被行框切掉
///    → 详见 `roots_label` 的 `line_height(1.6)`；
/// 2. 行距只有 54px 时字根挤着分隔线 → 现在行内容 62px + 分隔线 1px（见 ROW_PITCH）。
const ROW_PAD_V: i32 = 6;

fn result_row(
    row: ResultRow,
    cols: Columns,
    view_rows: i32,
    focus_tick: Signal<u64>,
    scroll_pos: Signal<i32>,
) -> Element {
    let toast_text = format!("已复制「{}」的编码与拆字", row.glyph);
    // 复制出去的纯文本也用配置里的列名，跟界面保持一致；列数随配置走。
    let mut copy_text = format!("{}　{}\n", row.glyph, row.pinyin);
    for i in 0..row.codes.len() {
        let name = cols.names.get(i).map(String::as_str).unwrap_or("");
        let roots = row.roots.get(i).map(String::as_str).unwrap_or("");
        copy_text.push_str(&format!("{}：{}　{}", name, row.codes[i], roots));
        if i + 1 < row.codes.len() {
            copy_text.push('\n');
        }
    }
    let bump_focus = move || focus_tick.set(focus_tick.get().wrapping_add(1));
    let mut line = Element::hstack()
        .clickable()
        .width_match()
        // 行高固定：多音字（拼音 3 行）的行本来就比别的行高一点，一旦不等高，
        // 内容总高就不是行周期的整数倍，滚到底时吸附与容器钳制会互相顶。
        .height(ROW_H)
        // 滚轮在这一层吃掉，一格一屏（见 RowWheel）。
        .widget(RowWheel::new(scroll_pos, view_rows))
        .padding_xy(PAD_X, ROW_PAD_V)
        .spacing(0)
        // 左键不复制，只把焦点还给输入框（否则点完列表方向键就哑了）。
        .on_click(move |_| bump_focus())
        // 复制走右击菜单（逐行给菜单项，点谁复制谁）；点完同样把焦点还回去。
        .on_context_menu(move || {
            let text = copy_text.clone();
            let toast = toast_text.clone();
            vec![MenuItem::run(
                "复制",
                move |ctx| {
                    ctx.clipboard_set(&text);
                    ctx.toast(toast.clone());
                    bump_focus();
                },
                false,
            )]
        })
        .child(
            Element::col()
                .width(HANZI_W)
                .spacing(7)
                // 汉字与 Unicode 整体比编码列略低一点，视觉上更贴近字根基线。
                .padding_edges(Insets::new(0, 8, 0, 0))
                .child(
                    Element::label(row.glyph.clone())
                        .font_size(16.0)
                        .fg_role(Role::Text),
                )
                .child(
                    Element::label(row.unicode.clone())
                        .font_size(10.0)
                        .fg_role(Role::TextMuted),
                ),
        )
        .child(
            Element::label(row.pinyin.clone())
                .width(PINYIN_W)
                .font_size(11.0)
                .fg_role(Role::TextMuted)
                // 「欸」有 10 个读音，两行放不下会截断，留三行保证多音字全部列出。
                .max_lines(3),
        )
        .child(Element::leaf().width(GAP_W));

    if row.codes.iter().all(|c| c.trim().is_empty()) {
        // 三套码表都没有这个字（常见于扩展 B 区及以后的生僻字），
        // 给一句明确提示，而不是三列各挂一个破折号。
        line = line.child(
            Element::label("所配置的码表均未收录此字".to_string())
                .font_size(12.0)
                .fg_role(Role::TextMuted),
        );
    } else {
        // 列数 = 配置里的码表数：有几套就画几列。
        for i in 0..row.codes.len() {
            let roots = row.roots.get(i).map(String::as_str).unwrap_or("");
            let family = row.fonts.get(i).map(String::as_str).unwrap_or("");
            let width = cols.widths.get(i).copied().unwrap_or(100);
            line = line.child(schema_cell(&row.codes[i], roots, family, width));
        }
    }

    Element::col()
        .width_match()
        .child(line)
        .child(Element::divider())
}

fn section_title(title: &str) -> Element {
    Element::hstack()
        .child(Element::leaf().size(4, 14).corner(2.0).bg_role(Role::Accent))
        .child(Element::label(title).font_size(13.0).font_weight(600))
}

fn path_field(
    label: String,
    value: Signal<String>,
    dialog_title: &'static str,
    filter_name: &'static str,
    extensions: &'static [&'static str],
) -> Element {
    Element::field(
        label,
        Element::hstack()
            .width_match()
            .spacing(6)
            .child(Element::text_input(value, "文件路径").width(620))
            .child(
                Element::button("浏览")
                    .small()
                    .neutral()
                    .width(42)
                    .on_click(move |ctx| {
                        let dlg = PickDialog::new()
                            .title(dialog_title)
                            .filter(filter_name, extensions);
                        ctx.request_pick_file(dlg, move |picked| {
                            if let Some(p) = picked {
                                value.set(p.to_string_lossy().into_owned());
                            }
                        });
                    }),
            ),
    )
}

fn family_field(label: String, value: Signal<String>) -> Element {
    Element::field(
        label,
        Element::text_input(value, "如：文楷字根").width(620),
    )
}

/// 「列名 + 列宽」两格，紧凑并排。标签就是这套码表的当前列名，
/// 所以一眼能看出这两格属于哪一列。
fn column_field(label: String, s: SchemaSignals) -> Element {
    Element::field(
        label,
        Element::hstack()
            .width_match()
            .spacing(8)
            .cross(Align::Center)
            .child(
                Element::label("列名")
                    .font_size(12.0)
                    .fg_role(Role::TextMuted),
            )
            .child(Element::text_input(s.name, "表头列名").width(200))
            .child(
                Element::label("列宽")
                    .font_size(12.0)
                    .fg_role(Role::TextMuted),
            )
            .child(Element::text_input(s.width, "100").width(72))
            .child(
                Element::label("px")
                    .font_size(11.0)
                    .fg_role(Role::TextMuted),
            ),
    )
}

fn settings_window(
    s: SettingsSignals,
    state: Arc<RwLock<AppState>>,
    query: Signal<String>,
    results: Signal<Vec<ResultRow>>,
    status: Signal<String>,
) -> WindowRequest {
    // 每套码表一组：列名/列宽两格 + 码表 + 字体 + 家族名。组数按 config.toml 的段落来，
    // 配置里多一段，设置窗口里就多一组。
    let mut list = Element::col()
        .width_match()
        .padding(4)
        .spacing(12)
        .child(section_title("码表、列与字根字体"))
        .child(path_field(
            "拼音码表".to_string(),
            s.pinyin,
            "选择拼音码表",
            "文本文件",
            &["txt"],
        ));

    for sig in &s.schemas {
        let name = sig.name.get();
        list = list.child(
            Element::col()
                .width_match()
                .spacing(6)
                .child(column_field(name.clone(), *sig))
                .child(path_field(
                    format!("{name} 码表"),
                    sig.spelling,
                    "选择拆字码表",
                    "文本文件",
                    &["txt"],
                ))
                .child(path_field(
                    format!("{name} 字体"),
                    sig.font_path,
                    "选择字根字体",
                    "字体文件",
                    &["ttf", "otf", "ttc"],
                ))
                .child(family_field(format!("{name} 家族"), sig.font_family)),
        );
    }

    list = list
        .child(
            Element::label("字根字形位于 Unicode 私用区，需各码表自己的字体显示。字体路径/家族名修改后，重启程序才会生效。")
                .font_size(12.0)
                .fg_role(Role::TextMuted)
                .width_match(),
        )
        .child(
            // 路径两种写法都行：绝对路径，或相对程序目录（开头 \ 可省，正反斜杠都认）。
            Element::label(
                r"路径也可以写相对程序目录的相对路径，例如 \data\pinyin_map.txt 就是程序目录下的 data\pinyin_map.txt。",
            )
                .font_size(12.0)
                .fg_role(Role::TextMuted)
                .width_match(),
        )
        .child(
            Element::label("想再加一套码表：在 config.toml 里复制一段 [wubiXX] 改好五个键，重启后结果列表就多出一列（列名/列宽也可以在这里直接改）。")
                .font_size(12.0)
                .fg_role(Role::TextMuted)
                .width_match(),
        );

    let body = Element::scroll().weight(1.0).child(list);

    let save_state = Arc::clone(&state);
    let s_reset = s.clone();
    let s_save = s.clone();
    let footer = Element::row()
        .width_match()
        .spacing(8)
        .child(
            Element::button("恢复默认")
                .small()
                .neutral()
                .on_click(move |_| {
                    let d = Config::default();
                    s_reset.pinyin.set(d.pinyin_path.clone());
                    // 段比默认多（用户自己加的）就保持原样，只把已有的那几套还原。
                    for (i, sig) in s_reset.schemas.iter().enumerate() {
                        if let Some(sc) = d.schemas.get(i) {
                            sig.reload(sc);
                        }
                    }
                }),
        )
        .child(Element::flex_spacer())
        .child(
            Element::button("取消")
                .neutral()
                .on_click(move |ctx| ctx.request_close()),
        )
        .child(Element::button("保存并重载").on_click(move |ctx| {
            // 以当前配置为底，保留 dark_mode、段落名等这次没编辑的字段。
            let mut cfg = save_state.read().unwrap().config.clone();
            cfg.pinyin_path = s_save.pinyin.get();
            for (sc, sig) in cfg.schemas.iter_mut().zip(s_save.schemas.iter()) {
                let name = sig.name.get();
                if !name.trim().is_empty() {
                    sc.column_name = name;
                }
                // 列宽填坏了就保持原值，别把窗口撑坏。
                if let Some(w) = config::normalize_width(&sig.width.get()) {
                    sc.column_width = w;
                }
                sc.spelling_path = sig.spelling.get();
                sc.font_path = sig.font_path.get();
                sc.font_family = sig.font_family.get();
            }
            cfg.ensure_font_families();
            if let Err(e) = cfg.save() {
                ctx.toast_err(format!("保存配置失败：{e}"));
                return;
            }
            let engine = Engine::load(&cfg);
            {
                let mut st = save_state.write().unwrap();
                st.config = cfg;
                st.engine = engine;
                st.revision = st.revision.wrapping_add(1);
            }
            results.set(Vec::new());
            let q = query.get();
            run_search(&save_state, &q, results, status);
            ctx.toast("设置已保存并重载（列名/列宽/字体变更重启后生效）");
            ctx.request_close();
        }));

    // 高度 830：每套码表 4 行（列名/列宽、码表、字体、家族名）+ 拼音 1 行 + 两行说明 + 按钮，
    // 三套时一屏放完；加段后超出就在窗口里滚动。
    Window::new("设置 · 码表与字根字体", 820, 830)
        .single("settings")
        .resizable(false)
        .content(move || {
            Element::col()
                .fill()
                .bg_role(Role::Bg)
                .padding(12)
                .spacing(10)
                .child(body)
                .child(footer)
        })
}

/// 「帮助」窗口：简要使用说明。内容是静态的，没有可编辑控件，
/// 所以只读一次构建好（Element 可整段搬进 content 闭包）。
fn help_window() -> WindowRequest {
    // 一条普通说明文字。
    let tip = |text: &str| {
        Element::label(text.to_string())
            .font_size(13.0)
            .width_match()
    };
    // 命令/快捷键一类的引用样式：浅底色块。
    let quote = |text: &str| {
        Element::col()
            .width_match()
            .padding_xy(10, 8)
            .bg_role(Role::SurfaceAlt)
            .child(
                Element::label(text.to_string())
                    .font_size(13.0)
                    .line_height(1.5)
                    .width_match(),
            )
    };

    // 每节 = 标题 + 若干条，节内间距小；节与节之间用大一点的间距分组。
    let section = |title: &str, rows: Vec<Element>| {
        let mut c = Element::col().width_match().spacing(4).child(section_title(title));
        for r in rows {
            c = c.child(r);
        }
        c
    };

    let body = Element::col()
        .width_match()
        // 标题栏改成自绘后，外层不再有 padding，把左右留白挪到这里。
        .padding_xy(12, 8)
        .spacing(12)
        .child(section("基本用法", vec![tip(
            "输入框启动即聚焦，打字即时查询；不输入时显示常用字。四种查法：\n\
             · 五笔编码：rqyy 精确匹配，rq 按前缀列出\n\
             · 汉字：直接输入，多字逐行展开\n\
             · 拼音：gong / gōng / lv / lǜ 都认，多音字列出全部读音\n\
             · Unicode：U+7684",
        )]))
        .child(section("操作", vec![tip(
            "↑ / ↓：上下滚一行　　PgUp / PgDn：翻一屏（一屏 = view_rows 行）\n\
             鼠标滚轮：一格滚一屏，停手后自动吸附到整行\n\
             左键点列表行：把焦点还给输入框\n\
             右键点列表行 → 复制：复制该行的汉字、拼音与各方案编码、字根\n\
             ☰ 菜单：切换深色 / 浅色、设置、帮助",
        )]))
        .child(section("配置", vec![tip(
            "config.toml 在 exe 同目录，改完重启生效；设置窗口保存后立即重载（列名/列宽/字体变更重启窗口后生效）。\n\
             想再加一套码表：复制一段 [wubiXX]，填好 column_name / column_width / spelling_path / font_path / font_family 五个键，窗口宽度按列宽自动重算。\n\
             路径可写绝对路径，也可写相对程序目录：\\data\\pinyin_map.txt。",
        )]))
        .child(section("在清风输入法里当「小词典」用（命令直通车）", vec![
            tip("把这段加到清风输入法的命令直通车里，即可把上次上屏的字作为参数传进来，直接查出它的三套五笔编码与字根："),
            quote(
                r#"$CC("📕 小词典", proc.run("${USER_DATA}\Tools\清风小字典\WindInput_Dict.exe",last()))"#,
            ),
            tip(
                r#"$CC("菜单文字", 命令)：加一条直通车命令，菜单里显示为「📕 小词典」
last()：上次上屏的内容，会作为第一个位置参数传给 exe，程序启动即按它查询
${USER_DATA}：清风输入法的用户数据目录，按你实际放置的路径改（也可换成绝对路径）"#,
            ),
            tip(
                "因为传进来的是位置参数，程序不会把 --xxx 开关当成查询；上屏多个字时按「多字逐行展开」处理。exe 所在目录记得一并放好 config.toml 和 data\\（配置文件按 exe 目录定位）。",
            ),
        ]));

    let body = Element::scroll().weight(1.0).child(body);

    // 自绘标题栏：深底、左侧「使用说明」，只有关闭钮（无最小化/最大化），整条可拖动。
    let title_bar = Element::row()
        .width_match()
        .height(36)
        .cross(Align::Stretch)
        .bg(Color::hex(0x22262F))
        .window_drag()
        .child(
            Element::label("使用说明")
                .font_size(13.0)
                .font_weight(600)
                .fg(Color::WHITE)
                .margin_xy(12, 0),
        )
        .child(Element::flex_spacer())
        .child(Element::window_button(WindowButtonKind::Close).fg(Color::WHITE))
        .child(Element::leaf().width(6).height_match());

    Window::new("帮助 · 使用说明", 640, 602)
        .single("help")
        .resizable(false)
        .frameless(true)
        .content(move || {
            Element::col()
                .fill()
                .bg_role(Role::Bg)
                .child(title_bar)
                .child(body)
        })
}

#[cfg(test)]
mod tests {
    use super::{initial_query_from_args, snap_offset, window_height, ROW_PITCH};

    #[test]
    fn window_height_follows_view_rows() {
        // 三行：边框 2 + 标题栏 35 + 表头 28 + 3×63 = 254（标题栏与表头之间那条 6px 缝已去掉）。
        assert_eq!(window_height(3), 254);
        assert_eq!(window_height(1), 128);
        // 每多一行就多一个行周期，正好是整行，不会露半行。
        assert_eq!(window_height(5) - window_height(3), ROW_PITCH * 2);
        // 越界值钳到 1~10，窗口不会变负也不会长到屏幕外。
        assert_eq!(window_height(0), window_height(1));
        assert_eq!(window_height(99), window_height(crate::config::VIEW_ROWS_MAX));
    }

    fn q(args: &[&str]) -> String {
        initial_query_from_args(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn reads_query_from_args() {
        assert_eq!(q(&[]), "");
        assert_eq!(q(&["工"]), "工");
        // 多个位置参数拼接（cmd 里空格会拆成多个）
        assert_eq!(q(&["在", "人", "人在要"]), "在人人在要");
        // 显式开关优先
        assert_eq!(q(&["--query", "𪛜"]), "𪛜");
        // 调试/截屏调用：位置参数是开关的值，不能当查询
        assert_eq!(q(&["--screenshot", "out.png"]), "");
        assert_eq!(q(&["--query", "工", "--screenshot", "a.png"]), "工");
    }

    #[test]
    fn snap_offset_lands_on_row_boundaries() {
        // 滚轮一格 48px → 吸附到最近的一行（62）。
        assert_eq!(snap_offset(48), ROW_PITCH);
        // 键盘用的整行偏移原样不动，吸附不会把它挪走。
        assert_eq!(snap_offset(0), 0);
        assert_eq!(snap_offset(ROW_PITCH), ROW_PITCH);
        assert_eq!(snap_offset(ROW_PITCH * 3), ROW_PITCH * 3);
        // 两格 96 → 124（最近的是第二行）。
        assert_eq!(snap_offset(96), ROW_PITCH * 2);
        // 不过界成负数：顶部小偏移回 0。
        assert_eq!(snap_offset(5), 0);
        assert_eq!(snap_offset(-40), 0);
    }
}

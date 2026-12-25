use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// 列宽允许的范围：太窄字根放不下，太宽窗口会撑出屏幕。
pub const COLUMN_WIDTH_MIN: i32 = 40;
pub const COLUMN_WIDTH_MAX: i32 = 400;

/// 主窗显示几行：默认三行，允许 1~10 行（再多会超出小屏）。
pub const VIEW_ROWS_DEFAULT: i32 = 3;
pub const VIEW_ROWS_MIN: i32 = 1;
pub const VIEW_ROWS_MAX: i32 = 10;

/// 汉字列宽：默认 56，范围与界面上的步进框一致（30~2000）。
/// 拼音列宽同范围（默认 80），所以下限/上限共用一组常量。
pub const HANZI_WIDTH_DEFAULT: i32 = 56;
pub const PINYIN_WIDTH_DEFAULT: i32 = 80;
/// 汉字与拼音列的字号默认值（范围跟注释模式共用 10~28）。
pub const HANZI_SIZE_DEFAULT: f32 = 19.0;
pub const PINYIN_SIZE_DEFAULT: f32 = 14.0;
pub const FRONT_WIDTH_MIN: i32 = 30;
/// 所有列宽的统一上限。原来卡在 400，长释义（注释列）和宽码表根本不够用；
/// 放到 2000 基本等于「不限制」，同时仍挡住手滑写错的天文数字。
pub const FRONT_WIDTH_MAX: i32 = 2000;
/// 注释列宽的上限（与其它列一致；写 0 仍然是「按窗口自动吃满」）。
pub const DICT_TEXT_WIDTH_MAX: i32 = FRONT_WIDTH_MAX;

/// 注释模式两列的默认宽度：「关键字」固定 104；「注释」写 0 表示按窗口自动吃满。
pub const DICT_WORD_WIDTH_DEFAULT: i32 = 104;
pub const DICT_TEXT_WIDTH_DEFAULT: i32 = 0;
/// 关键字列允许的范围（比汉字/拼音列宽一档，因为词条可能折行）。
pub const DICT_WORD_WIDTH_MIN: i32 = 60;
pub const DICT_WORD_WIDTH_MAX: i32 = FRONT_WIDTH_MAX;
/// 注释模式两列的字号默认值与范围（10~28，再大窗口就挤了）。
pub const DICT_WORD_SIZE_DEFAULT: f32 = 15.0;
pub const DICT_TEXT_SIZE_DEFAULT: f32 = 14.0;
pub const DICT_FONT_SIZE_MIN: f32 = 10.0;
pub const DICT_FONT_SIZE_MAX: f32 = 28.0;

fn def_pinyin() -> String {
    r"X:\Program\WindInput\data\pinyin_map.txt".into()
}
fn schema_dir(id: &str) -> String {
    format!(r"X:\Program\WindInput\userdata\schemas\ime_{id}\Default")
}

/// 程序所在目录：配置里写的相对路径都以它为基准（也是 config.toml 的位置）。
pub fn base_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

/// 路径是绝对的吗（盘符 `X:\…` / `X:/…`，或 UNC `\\server\share`）。
fn is_absolute_path(s: &str) -> bool {
    if s.starts_with(r"\\") || s.starts_with("//") {
        return true;
    }
    let b = s.as_bytes();
    // `X:xxx` 这种盘符相对路径也当绝对处理，交给系统去解析。
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// 把配置里的路径解析成真正要打开的文件路径。
///
/// 支持三种写法，设置里可以直接手打：
/// - 绝对路径：`X:\Program\WindInput\data\pinyin_map.txt`
/// - 相对程序目录：`\data\pinyin_map.txt`（开头的反斜杠可有可无，正斜杠也认）
///   → `<程序目录>\data\pinyin_map.txt`
/// - 空串：返回空路径（调用方按“没配”处理）
pub fn resolve_path(raw: &str) -> PathBuf {
    let s = raw.trim();
    if s.is_empty() {
        return PathBuf::new();
    }
    if is_absolute_path(s) {
        return PathBuf::from(s);
    }
    // 单反斜杠开头（`\data\…`）在 Windows 里是“当前盘根”，这里按用户直觉
    // 当成“程序目录”处理，而不是跑到 X:\data 去。
    let rel = s.trim_start_matches(['\\', '/']);
    base_dir().join(rel)
}

/// 一套码表的配置：表头列名、列宽、拆字码表、字根字体。
///
/// 在 config.toml 里每套码表占一个一级表（如 `[wubi86]`），表名随意起，
/// 只要表里出现下面五个键之一，程序就把它当成一列（`show` 只管显隐，不参与判定）。
/// **段可以自己加**：复制一段改成 `[wubi07]`（表名换成别的也行）填好六个键，重启就多一列。
#[derive(Clone, Debug, PartialEq)]
pub struct SchemaConfig {
    /// config.toml 里的表名（`[wubi86]` 里的 `wubi86`），保存时原样写回。
    pub key: String,
    /// 表头列名，显示在结果列表的第一行。
    pub column_name: String,
    /// 该列的宽度（像素）。
    pub column_width: i32,
    /// 拆字/编码码表路径。
    pub spelling_path: String,
    /// 字根字体文件（字根字形在 PUA 私用区）。
    pub font_path: String,
    /// 字体家族名；留空则由程序从字体文件里读。
    pub font_family: String,
    /// 这一列是否显示（路径设置里的「显示」勾选框）；不显示就不画，宽度也省掉。
    pub show: bool,
}

impl SchemaConfig {
    /// 按表名造一套默认配置。已知的三套（86/98/06）给中文列名和真实默认路径，
    /// 其它表名（用户自己加的段）列名就用表名，路径留空等用户填。
    pub fn from_key(key: &str) -> Self {
        let known = match key {
            "wubi86" | "86" => Some(("五笔86", "wubi86", "wubi86_spelling.txt")),
            "wubi98" | "98" => Some(("五笔98", "wubi98", "98wb_spelling.txt")),
            "wubi06" | "06" => Some(("五笔新世纪", "wubi06", "06wb_spelling.txt")),
            _ => None,
        };
        match known {
            Some((name, id, spelling_file)) => {
                let dir = schema_dir(id);
                Self {
                    key: key.into(),
                    column_name: name.into(),
                    column_width: 100,
                    spelling_path: Path::new(&dir)
                        .join(spelling_file)
                        .to_string_lossy()
                        .into_owned(),
                    font_path: Path::new(&dir)
                        .join("文楷字根.ttf")
                        .to_string_lossy()
                        .into_owned(),
                    font_family: String::new(),
                    show: true,
                }
            }
            None => Self {
                key: key.into(),
                column_name: key.into(),
                column_width: 100,
                spelling_path: String::new(),
                font_path: String::new(),
                font_family: String::new(),
                show: true,
            },
        }
    }
}

/// 一套注释词库的配置（如 `[comment_en]`）。
///
/// 词库是 Rime 的 `.dict.yaml`（`columns: [text, code, weight, comment]`），
/// 程序取前两列建索引（text 按原样、code 按小写），`comment` 列就是释义。
/// 跟码表一样**可以配多个**：复制一段换个表名，主窗底部就多一块释义。
#[derive(Clone, Debug, PartialEq)]
pub struct CommentConfig {
    /// config.toml 里的表名（`[comment_en]` 里的 `comment_en`），保存时原样写回。
    pub key: String,
    /// 释义区左上角显示的词库名（如「英文主词库」）。
    pub name: String,
    /// 词库文件路径。
    pub path: String,
    /// 释义区里是否给这份词库留高（不显示就不占位置）。
    pub show: bool,
}

impl CommentConfig {
    pub fn from_key(key: &str) -> Self {
        Self {
            key: key.into(),
            name: key.into(),
            path: String::new(),
            show: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// 主窗结果区显示几行（窗口高度按它算），默认 3。
    pub view_rows: i32,
    /// 行数区间：结果多时到 max、少时收到 min；没写就都跟着 `view_rows`。
    pub view_rows_min: Option<i32>,
    pub view_rows_max: Option<i32>,
    /// 字根模式实测内容行高（不含分隔线），首帧校准后写回，下次启动直接用来算窗口高度。
    pub row_height: Option<f32>,
    pub pinyin_path: String,
    /// 几套码表，顺序 = config.toml 里段落的先后顺序（默认三套，可加）。
    pub schemas: Vec<SchemaConfig>,
    /// 几套注释词库，顺序 = config.toml 里段落的先后顺序（默认一套英文，可加）。
    pub comments: Vec<CommentConfig>,
    /// 界面明暗：true = 深色。
    pub dark_mode: bool,
    /// 窗口是否置顶（标题栏图钉键的状态），默认开。
    pub always_on_top: bool,
    /// 界面字体：`fonts::UI_FONTS` 里的 key（如 `msyh`），或直接写字体文件路径
    /// （绝对路径 / 相对程序目录，跟别的路径一个规矩）；空串 = 用默认字体。
    pub ui_font: String,
    /// 汉字列宽（像素），默认 56。
    pub hanzi_width: i32,
    /// 是否显示汉字列；false 时主窗不画这一列（宽度也一并省掉）。
    pub hanzi_show: bool,
    /// 拼音列宽（像素），默认 80。
    pub pinyin_width: i32,
    /// 是否显示拼音列。
    pub pinyin_show: bool,
    /// 汉字列字号（像素），默认 19。
    pub hanzi_size: f32,
    /// 拼音列字号（像素），默认 14。
    pub pinyin_size: f32,
    /// 注释模式「关键字」列宽（像素），默认 104。
    pub dict_word_width: i32,
    /// 注释模式「注释」列宽（像素）；0 = 按窗口宽度自动吃满剩余。
    pub dict_text_width: i32,
    /// 注释模式「关键字」字号（像素），默认 15。
    pub dict_word_size: f32,
    /// 注释模式「注释」字号（像素），默认 14。
    pub dict_text_size: f32,
    /// 注释模式的匹配方式（`MatchMode`），默认模糊。
    pub dict_match: MatchMode,
    /// 字根模式的匹配方式（`MatchMode`），默认「开头」——原来就是精确 + 开头，
    /// 精确排在开头前面，选「开头」保持老行为不变。
    pub roots_match: MatchMode,
    /// 字根字体回退：打开后字根列的字体链与汉字列一致（界面字体 + 扩展区兜底），
    /// 字根字体里没有的字符也能正常显示。默认关，保持老行为。
    pub roots_fallback: bool,
}

/// 查询的匹配方式（「注释路径 / 反查路径」两个设置窗里都能选）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchMode {
    /// 只认完全相同的输入。
    Exact,
    /// 精确优先，其次以输入开头的（默认，等同老版行为）。
    Prefix,
    /// 模糊：精确 > 开头 > 包含 > 子序列（按顺序跳字出现）。
    #[default]
    Fuzzy,
}

impl MatchMode {
    /// config.toml 里写的值 → 枚举；认不出就用默认。
    pub fn parse(raw: &str) -> Self {
        let v = raw.trim().trim_matches(['\'', '"']).to_ascii_lowercase();
        match v.as_str() {
            "exact" | "精确" => Self::Exact,
            "prefix" | "开头" => Self::Prefix,
            _ => Self::Fuzzy,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Prefix => "prefix",
            Self::Fuzzy => "fuzzy",
        }
    }

    /// 设置界面里显示的中文名。
    pub fn label(self) -> &'static str {
        match self {
            Self::Exact => "精确匹配",
            Self::Prefix => "开头匹配",
            Self::Fuzzy => "模糊匹配",
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            view_rows: VIEW_ROWS_DEFAULT,
            view_rows_min: None,
            view_rows_max: None,
            row_height: None,
            pinyin_path: def_pinyin(),
            schemas: vec![
                SchemaConfig::from_key("wubi86"),
                SchemaConfig::from_key("wubi98"),
                SchemaConfig::from_key("wubi06"),
            ],
            comments: vec![CommentConfig {
                key: "comment_en".into(),
                name: "英文主词库".into(),
                path: r"\data\en_cn.dict.yaml".into(),
                show: true,
            }],
            dark_mode: true,
            always_on_top: true,
            ui_font: String::new(),
            hanzi_width: HANZI_WIDTH_DEFAULT,
            hanzi_show: true,
            pinyin_width: PINYIN_WIDTH_DEFAULT,
            pinyin_show: true,
            hanzi_size: HANZI_SIZE_DEFAULT,
            pinyin_size: PINYIN_SIZE_DEFAULT,
            dict_word_width: DICT_WORD_WIDTH_DEFAULT,
            dict_text_width: DICT_TEXT_WIDTH_DEFAULT,
            dict_word_size: DICT_WORD_SIZE_DEFAULT,
            dict_text_size: DICT_TEXT_SIZE_DEFAULT,
            dict_match: MatchMode::Fuzzy,
            roots_match: MatchMode::Prefix,
            roots_fallback: false,
        }
    }
}

impl Config {
    /// 解析配置文件文本（TOML 的扁平子集：`key = 值` 与 `[表名]` 两种行）。
    ///
    /// - 文件顶部（第一个 `[表]` 之前）：`view_rows_min` / `view_rows_max`、`dark_mode`、`always_on_top`、
    ///   `ui_font`，以及旧版的扁平键 `view_rows` / `pinyin_path` / `hanzi_width` / `pinyin_show`
    ///   等（老配置照旧能读）。
    /// - `[hanzi]` / `[pinyin]` 两段：`width`（列宽）+ `show`（是否显示），`[pinyin]` 还有
    ///   `path`（拼音码表路径），都不当作码表。
    /// - 每个 `[表]`：只要里面出现 `column_name` / `column_width` / `spelling_path` /
    ///   `font_path` / `font_family` 中任意一个，就当作一套码表，**按出现顺序排成一列**。
    ///   表名随便起（`[wubi07]`、`[97版]` 都行），段里没写的键用该表名的默认值。
    /// - 不含上述键的表、注释、认不出的键一律忽略。
    pub fn parse(text: &str) -> Self {
        let mut cfg = Self::default();

        // 先按 `[表]` 切块：第 0 块是文件顶部（还没有表头）的全局字段。
        let mut blocks: Vec<(Option<String>, Vec<&str>)> = vec![(None, Vec::new())];
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                blocks.push((Some(name.trim().to_string()), Vec::new()));
            } else {
                blocks.last_mut().unwrap().1.push(line);
            }
        }

        // 全局块：拼音路径、明暗、行数、汉字/拼音两列、界面字体，以及旧版扁平键。
        if let Some((_, lines)) = blocks.first() {
            for line in lines {
                let Some((k, v)) = line.split_once('=') else {
                    continue;
                };
                let key = k.trim();
                let raw = v.trim();
                if apply_global_key(&mut cfg, key, raw) {
                    continue;
                }
                // 旧版扁平写法：按固定顺序套到前三套上。
                let Some(val) = unquote(raw) else {
                    continue;
                };
                match key {
                    "wubi86_path" => cfg.schemas[0].spelling_path = val,
                    "wubi98_path" => cfg.schemas[1].spelling_path = val,
                    "wubi06_path" => cfg.schemas[2].spelling_path = val,
                    "font86_path" => cfg.schemas[0].font_path = val,
                    "font86_family" => cfg.schemas[0].font_family = val,
                    "font98_path" => cfg.schemas[1].font_path = val,
                    "font98_family" => cfg.schemas[1].font_family = val,
                    "font06_path" => cfg.schemas[2].font_path = val,
                    "font06_family" => cfg.schemas[2].font_family = val,
                    _ => {}
                }
            }
        }

        // 段落块：认得那五个键的才算一套码表。
        let mut schemas: Vec<SchemaConfig> = Vec::new();
        let mut comments: Vec<CommentConfig> = Vec::new();
        for (name, lines) in blocks.iter().skip(1) {
            let Some(name) = name else { continue };
            // 全局键写在某个表里也照收（手改文件时很容易这么写）。
            for line in lines {
                let Some((k, v)) = line.split_once('=') else {
                    continue;
                };
                apply_global_key(&mut cfg, k.trim(), v.trim());
            }
            // `[dict_ui]` / `[roots]`：注释模式与反查模式各自的设置。
            // 这两段必须先于 `apply_global_key` 处理——因为里面都有 `match` 键，
            // 但一个属于注释、一个属于反查，不能用同一个全局键。
            let is_dict_ui = name.eq_ignore_ascii_case("dict_ui") || name.eq_ignore_ascii_case("comment_ui");
            let is_roots_cfg = name.eq_ignore_ascii_case("roots") || name.eq_ignore_ascii_case("lookup");
            if is_dict_ui || is_roots_cfg {
                for line in lines {
                    let Some((k, v)) = line.split_once('=') else {
                        continue;
                    };
                    let (key, raw) = (k.trim(), v.trim());
                    match key {
                        "match" => {
                            if is_dict_ui {
                                cfg.dict_match = MatchMode::parse(raw);
                            } else {
                                cfg.roots_match = MatchMode::parse(raw);
                            }
                        }
                        "keyword_width" | "word_width" if is_dict_ui => {
                            if let Some(w) = parse_dict_word_width(raw) {
                                cfg.dict_word_width = w;
                            }
                        }
                        "comment_width" | "text_width" if is_dict_ui => {
                            let digits: String = raw.chars().filter(|c| *c != '_').collect();
                            match digits.trim().parse::<i32>() {
                                Ok(0) => cfg.dict_text_width = 0,
                                Ok(w) if w > 0 => {
                                    cfg.dict_text_width = w.clamp(FRONT_WIDTH_MIN, DICT_TEXT_WIDTH_MAX);
                                }
                                _ => {}
                            }
                        }
                        // 字号：写成小数也可以（15 / 15.5 都认）。
                        "keyword_size" | "word_size" if is_dict_ui => {
                            if let Some(v) = parse_font_size(raw) {
                                cfg.dict_word_size = v;
                            }
                        }
                        "comment_size" | "text_size" if is_dict_ui => {
                            if let Some(v) = parse_font_size(raw) {
                                cfg.dict_text_size = v;
                            }
                        }
                        // 字根列的字体回退（只属于反查模式）。
                        "fallback" | "roots_fallback" if is_roots_cfg => {
                            cfg.roots_fallback = raw.trim_matches(['\'', '"']).eq_ignore_ascii_case("true");
                        }
                        _ => {}
                    }
                }
                continue;
            }
            // `[hanzi]` / `[pinyin]`：只有 width / show 两个键，单独解析，别按码表收成一列。
            let is_hanzi = name.eq_ignore_ascii_case("hanzi");
            let is_pinyin = name.eq_ignore_ascii_case("pinyin");
            if is_hanzi || is_pinyin {
                for line in lines {
                    let Some((k, v)) = line.split_once('=') else {
                        continue;
                    };
                    let (key, raw) = (k.trim(), v.trim());
                    match key {
                        // `[pinyin]` 里的 `path`：拼音码表路径（原来写在文件顶部的 pinyin_path）。
                        "path" if is_pinyin => {
                            if let Some(val) = unquote(raw) {
                                cfg.pinyin_path = val;
                            }
                        }
                        "width" => {
                            if let Some(w) = parse_front_width(raw) {
                                if is_hanzi {
                                    cfg.hanzi_width = w;
                                } else {
                                    cfg.pinyin_width = w;
                                }
                            }
                        }
                        "show" => {
                            if is_hanzi {
                                cfg.hanzi_show = raw.starts_with("true");
                            } else {
                                cfg.pinyin_show = raw.starts_with("true");
                            }
                        }
                        // 字号：汉字列 / 拼音列各自一份。
                        "size" | "font_size" => {
                            if let Some(v) = parse_font_size(raw) {
                                if is_hanzi {
                                    cfg.hanzi_size = v;
                                } else {
                                    cfg.pinyin_size = v;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                continue;
            }
            let is_schema = lines.iter().any(|line| {
                line.split_once('=')
                    .map(|(k, _)| SCHEMA_FIELDS.contains(&k.trim()))
                    .unwrap_or(false)
            });
            // 注释词库：段里出现这两个键之一就按一份词库收，别误当码表
            // （码表段里没有 `dict_path`，所以两者不会打架）。
            let is_comment = lines.iter().any(|line| {
                line.split_once('=')
                    .map(|(k, _)| COMMENT_FIELDS.contains(&k.trim()))
                    .unwrap_or(false)
            });
            if is_comment {
                let mut cc = CommentConfig::from_key(name);
                for line in lines {
                    let Some((k, v)) = line.split_once('=') else {
                        continue;
                    };
                    let (key, raw) = (k.trim(), v.trim());
                    match key {
                        "name" | "dict_name" => {
                            if let Some(val) = unquote(raw) {
                                cc.name = val;
                            }
                        }
                        "dict_path" | "path" => {
                            if let Some(val) = unquote(raw) {
                                cc.path = val;
                            }
                        }
                        "show" => cc.show = raw.starts_with("true"),
                        _ => {}
                    }
                }
                comments.push(cc);
                continue;
            }
            if !is_schema {
                continue;
            }
            let mut sc = SchemaConfig::from_key(name);
            for line in lines {
                let Some((k, v)) = line.split_once('=') else {
                    continue;
                };
                let key = k.trim();
                let raw = v.trim();
                match key {
                    "column_name" => {
                        if let Some(val) = unquote(raw) {
                            sc.column_name = val;
                        }
                    }
                    "column_width" => {
                        if let Some(w) = parse_width(raw) {
                            sc.column_width = w;
                        }
                    }
                    "spelling_path" => {
                        if let Some(val) = unquote(raw) {
                            sc.spelling_path = val;
                        }
                    }
                    "font_path" => {
                        if let Some(val) = unquote(raw) {
                            sc.font_path = val;
                        }
                    }
                    "font_family" => {
                        if let Some(val) = unquote(raw) {
                            sc.font_family = val;
                        }
                    }
                    "show" => sc.show = raw.starts_with("true"),
                    _ => {}
                }
            }
            schemas.push(sc);
        }
        // 有段落就全按段落来（数量、顺序）；一个段落都没有才用默认三套。
        if !schemas.is_empty() {
            cfg.schemas = schemas;
        }
        // 词库同理：写了 `[comment_*]` 段就按段来，一个都没写就留默认那套英文词库。
        if !comments.is_empty() {
            cfg.comments = comments;
        }
        cfg
    }

    /// 序列化成配置文件文本（与 `parse` 互为逆）。
    pub fn to_toml(&self) -> String {
        let mut text = String::from(
            "# WindInput_Dict 配置（程序目录）。带反斜杠的路径用单引号原样保存，改完重启生效。\n\
             # 路径可写绝对路径，也可写相对程序目录的路径（开头 \\ 可省），如 \\data\\pinyin_map.txt。\n\
             # 每套码表占一个 [表]，表名随意；想多一列就复制一段改个表名，填好六个键。\n\
             # view_rows_min / view_rows_max 是行数区间（结果少时收到 min、多时到 max）。\n\
             # ui_font 界面字体：msyh 雅黑 / deng 等线 / simsun 宋体 / fangsong 仿宋 / simhei 黑体 / simkai 楷体 / segoe；\n\
             #   也可以直接写字体文件路径（绝对路径，或相对程序目录，如 \\data\\华文宋体.ttf），\n\
             #   机器上没有华文宋体（Office 附带）时，宋体会退成仿宋，这时换成自备的宋体文件即可。\n\
             #   「界面设置」里字体下拉选「自定义」，下面那行可直接挑文件，不用手改这里。\n\
             # [hanzi] / [pinyin] 两段：width 列宽（30~2000），size 字号（10~28），show 是否显示这一列；\n\
             # [pinyin] 里另有 path 拼音码表路径。\n",
        );
        // 行数区间：只有设过才写（没设就是「跟随默认行数」，读回来仍是 None，能原样往返）。
        let lo = self
            .view_rows_min
            .map(|v| v.clamp(VIEW_ROWS_MIN, VIEW_ROWS_MAX));
        let hi = self
            .view_rows_max
            .map(|v| v.clamp(lo.unwrap_or(VIEW_ROWS_MIN), VIEW_ROWS_MAX));
        if let Some(lo) = lo {
            text.push_str(&format!("view_rows_min = {lo}\n"));
        }
        if let Some(hi) = hi {
            text.push_str(&format!("view_rows_max = {hi}\n"));
        }
        text.push_str("dark_mode = ");
        text.push_str(if self.dark_mode { "true" } else { "false" });
        text.push_str("\nalways_on_top = ");
        text.push_str(if self.always_on_top { "true" } else { "false" });
        text.push('\n');
        text.push_str("ui_font = ");
        push_quoted(&mut text, &self.ui_font);
        text.push('\n');
        if let Some(h) = self.row_height {
            text.push_str("# 字根模式实测行高（自动校准，勿手改）\nrow_height = ");
            text.push_str(&fmt_row_height(h));
            text.push('\n');
        }

        // 汉字列 / 拼音列各自一段：这两个不是码表，只是列宽与显示开关。
        text.push_str("\n# 汉字列：width 列宽（30~2000），size 字号（10~28），show 是否显示这一列。\n[hanzi]\n");
        text.push_str(&format!("width = {}\n", self.hanzi_width));
        text.push_str(&format!("size = {}\n", fmt_num(self.hanzi_size)));
        text.push_str("show = ");
        text.push_str(if self.hanzi_show { "true" } else { "false" });
        text.push('\n');
        text.push_str("\n# 拼音列：path 拼音码表，width 列宽（30~2000），size 字号（10~28），show 是否显示这一列。\n[pinyin]\n");
        text.push_str("path = ");
        push_quoted(&mut text, &self.pinyin_path);
        text.push('\n');
        text.push_str(&format!("width = {}\n", self.pinyin_width));
        text.push_str(&format!("size = {}\n", fmt_num(self.pinyin_size)));
        text.push_str("show = ");
        text.push_str(if self.pinyin_show { "true" } else { "false" });
        text.push('\n');

        // 注释模式：两列宽度与匹配方式（对应「注释路径」设置窗最上面那几项）。
        text.push_str(
            "\n# 注释模式：「关键字」列宽、「注释」列宽（0 = 按窗口自动吃满），\n\
             # match 匹配方式：exact 精确 / prefix 开头 / fuzzy 模糊。\n[dict_ui]\n",
        );
        text.push_str(&format!("keyword_width = {}\n", self.dict_word_width));
        text.push_str(&format!("comment_width = {}\n", self.dict_text_width));
        text.push_str(&format!("keyword_size = {}\n", fmt_num(self.dict_word_size)));
        text.push_str(&format!("comment_size = {}\n", fmt_num(self.dict_text_size)));
        text.push_str(&format!("match = '{}'\n", self.dict_match.as_str()));

        // 字根模式（反查）的匹配方式，单独一段。
        text.push_str(
            "\n# 反查（字根模式）的匹配方式：exact 精确 / prefix 开头 / fuzzy 模糊。\n\
             # fallback 字根字体回退：true 时字根列的字体链与汉字列一致，\n\
             #   字根字体里没有的字符用界面字体 / 扩展区兜底显示。\n[roots]\n",
        );
        text.push_str(&format!("match = '{}'\n", self.roots_match.as_str()));
        text.push_str("fallback = ");
        text.push_str(if self.roots_fallback { "true" } else { "false" });
        text.push('\n');

        for (i, sc) in self.schemas.iter().enumerate() {
            let key = section_key(sc, i);
            text.push('\n');
            text.push_str(&format!(
                "# {}：column_name 表头列名，column_width 列宽（像素），\n\
                 # spelling_path 拆字码表，font_path / font_family 字根字体，show 是否显示这一列。\n",
                sc.column_name
            ));
            text.push_str(&format!("[{key}]\n"));
            text.push_str("column_name = ");
            push_quoted(&mut text, &sc.column_name);
            text.push('\n');
            text.push_str(&format!("column_width = {}\n", sc.column_width));
            text.push_str("show = ");
            text.push_str(if sc.show { "true" } else { "false" });
            text.push('\n');
            text.push_str("spelling_path = ");
            push_quoted(&mut text, &sc.spelling_path);
            text.push('\n');
            text.push_str("font_path = ");
            push_quoted(&mut text, &sc.font_path);
            text.push('\n');
            text.push_str("font_family = ");
            push_quoted(&mut text, &sc.font_family);
            text.push('\n');
        }

        // 注释词库段放在码表后面：主窗底部那几块释义就按这里的顺序排。
        for (i, cc) in self.comments.iter().enumerate() {
            let key = if cc.key.trim().is_empty() {
                format!("comment{:02}", i + 1)
            } else {
                cc.key.clone()
            };
            text.push('\n');
            text.push_str(&format!(
                "# {}：name 释义区显示的词库名，dict_path Rime 词库（.dict.yaml），\n\
                 # show 是否显示这份词库的释义。想多加一套就复制一段改个表名。\n",
                cc.name
            ));
            text.push_str(&format!("[{key}]\n"));
            text.push_str("name = ");
            push_quoted(&mut text, &cc.name);
            text.push('\n');
            text.push_str("dict_path = ");
            push_quoted(&mut text, &cc.path);
            text.push('\n');
            text.push_str("show = ");
            text.push_str(if cc.show { "true" } else { "false" });
            text.push('\n');
        }
        text
    }

    /// 家族名为空时从字体文件自动读取（相对路径按程序目录解析）。
    pub fn ensure_font_families(&mut self) {
        for sc in &mut self.schemas {
            if sc.font_family.trim().is_empty() {
                sc.font_family = font_family_name(&resolve_path(&sc.font_path)).unwrap_or_default();
            }
        }
    }

    pub fn font_families(&self) -> Vec<String> {
        self.schemas.iter().map(|s| s.font_family.clone()).collect()
    }

    /// 表头列名（与 `schemas` 一一对应）。
    pub fn column_names(&self) -> Vec<String> {
        self.schemas.iter().map(|s| s.column_name.clone()).collect()
    }

    /// 词库名（与 `comments` 一一对应）。
    #[cfg(test)]
    pub fn comment_names(&self) -> Vec<String> {
        self.comments.iter().map(|c| c.name.clone()).collect()
    }

    /// 列宽（已按上下限钳过，与 `schemas` 一一对应）。
    pub fn column_widths(&self) -> Vec<i32> {
        self.schemas
            .iter()
            .map(|s| s.column_width.clamp(COLUMN_WIDTH_MIN, COLUMN_WIDTH_MAX))
            .collect()
    }
}

/// 一套码表认的键：段里出现任意一个，就说明这段是「一套码表」。
const SCHEMA_FIELDS: [&str; 5] = [    "column_name",
    "column_width",
    "spelling_path",
    "font_path",
    "font_family",
];

/// 一套注释词库认的键：出现 `dict_path` / `dict_name` 就按词库收
/// （`path` 也让认，但只在已判为词库的段里用，避免跟 `[pinyin]` 的 `path` 撞车）。
const COMMENT_FIELDS: [&str; 2] = ["dict_path", "dict_name"];

/// 写回时的表名：用户起的名字原样保留，空的按顺序补一个 `wubi04` 之类。
fn section_key(sc: &SchemaConfig, index: usize) -> String {
    if !sc.key.trim().is_empty() {
        return sc.key.clone();
    }
    format!("wubi{:02}", index + 1)
}

/// 把界面上输入的列宽字符串转成像素值：只认正整数，越界钳一下，非法返回 None。
#[cfg(test)]
pub fn normalize_width(raw: &str) -> Option<i32> {
    parse_width(raw)
}

/// 列宽：只接受正整数（允许带下划线分隔），并钳到合理区间。
fn parse_width(raw: &str) -> Option<i32> {
    let digits: String = raw.chars().filter(|c| *c != '_').collect();
    let w: i32 = digits.trim().parse().ok()?;
    if w <= 0 {
        return None;
    }
    Some(w.clamp(COLUMN_WIDTH_MIN, COLUMN_WIDTH_MAX))
}

/// 主窗行数：只认整数，越界钳到 1~10；写坏了返回 None（保持默认三行）。
fn parse_view_rows(raw: &str) -> Option<i32> {
    let digits: String = raw.chars().filter(|c| *c != '_').collect();
    let n: i32 = digits.trim().parse().ok()?;
    if n <= 0 {
        return None;
    }
    Some(n.clamp(VIEW_ROWS_MIN, VIEW_ROWS_MAX))
}

/// 全局键：写在文件顶部（或手滑写进某个表里也照收）。认了就返回 true。
///
/// 值和码表段里那几个键不冲突，都是原型界面能改的东西：行数、明暗、字体、
/// 汉字/拼音两列的列宽与显示。
fn apply_global_key(cfg: &mut Config, key: &str, raw: &str) -> bool {
    match key {
        "dark_mode" => cfg.dark_mode = raw.starts_with("true"),
        "always_on_top" => cfg.always_on_top = raw.starts_with("true"),
        "view_rows" => {
            if let Some(n) = parse_view_rows(raw) {
                cfg.view_rows = n;
            }
        }
        "view_rows_min" => {
            if let Some(n) = parse_view_rows(raw) {
                cfg.view_rows_min = Some(n);
            }
        }
        "view_rows_max" => {
            if let Some(n) = parse_view_rows(raw) {
                cfg.view_rows_max = Some(n);
            }
        }
        "row_height" => {
            if let Some(h) = parse_row_height(raw) {
                cfg.row_height = Some(h);
            }
        }
        "pinyin_path" => {
            if let Some(val) = unquote(raw) {
                cfg.pinyin_path = val;
            }
        }
        "ui_font" => {
            // 手改文件时常忘了引号，这里裸词也认（`ui_font = simsun`）。
            let val = unquote(raw).unwrap_or_else(|| raw.to_owned());
            cfg.ui_font = val.trim().to_owned();
        }
        "hanzi_width" => {
            if let Some(w) = parse_front_width(raw) {
                cfg.hanzi_width = w;
            }
        }
        "hanzi_show" => cfg.hanzi_show = raw.starts_with("true"),
        "pinyin_width" => {
            if let Some(w) = parse_front_width(raw) {
                cfg.pinyin_width = w;
            }
        }
        "pinyin_show" => cfg.pinyin_show = raw.starts_with("true"),
        // 注释模式两列：0 表示「注释」按窗口宽度自动吃满。
        "dict_word_width" | "keyword_width" => {
            if let Some(w) = parse_dict_word_width(raw) {
                cfg.dict_word_width = w;
            }
        }
        "dict_text_width" | "comment_width" => {
            let digits: String = raw.chars().filter(|c| *c != '_').collect();
            match digits.trim().parse::<i32>() {
                Ok(0) => cfg.dict_text_width = 0,
                Ok(w) if w > 0 => {
                    cfg.dict_text_width = w.clamp(FRONT_WIDTH_MIN, DICT_TEXT_WIDTH_MAX);
                }
                _ => {}
            }
        }
        "dict_word_size" | "keyword_size" => {
            if let Some(v) = parse_font_size(raw) {
                cfg.dict_word_size = v;
            }
        }
        "dict_text_size" | "comment_size" => {
            if let Some(v) = parse_font_size(raw) {
                cfg.dict_text_size = v;
            }
        }
        "dict_match" => cfg.dict_match = MatchMode::parse(raw),
        "roots_match" => cfg.roots_match = MatchMode::parse(raw),
        _ => return false,
    }
    true
}

/// 关键字列宽：范围比汉字/拼音列宽一档（60~400），写坏回落默认。
fn parse_dict_word_width(raw: &str) -> Option<i32> {
    let digits: String = raw.chars().filter(|c| *c != '_').collect();
    let w: i32 = digits.trim().parse().ok()?;
    if w <= 0 {
        return None;
    }
    Some(w.clamp(DICT_WORD_WIDTH_MIN, DICT_WORD_WIDTH_MAX))
}

/// 汉字/拼音列宽：与码表列宽分开，下限 30（界面上也是这样），越界钳、写坏回落默认。
fn parse_front_width(raw: &str) -> Option<i32> {
    let digits: String = raw.chars().filter(|c| *c != '_').collect();
    let w: i32 = digits.trim().parse().ok()?;
    if w <= 0 {
        return None;
    }
    Some(w.clamp(FRONT_WIDTH_MIN, FRONT_WIDTH_MAX))
}

/// 字号：认 `15`、`15.5`、`'15'` 这几种写法，超范围就夹回 10~28。
fn parse_font_size(raw: &str) -> Option<f32> {
    let v: f32 = raw.trim().trim_matches(['\'', '"']).parse().ok()?;
    if !v.is_finite() || v <= 0.0 {
        return None;
    }
    Some(v.clamp(DICT_FONT_SIZE_MIN, DICT_FONT_SIZE_MAX))
}

fn parse_row_height(raw: &str) -> Option<f32> {
    let v: f32 = raw.trim().trim_matches(['\'', '"']).parse().ok()?;
    if !v.is_finite() || v <= 0.0 {
        return None;
    }
    Some(v.clamp(8.0, 240.0))
}

/// 行高缓存保留两位小数并去掉尾零，保证读回来后与实测值的误差小于 0.01。
fn fmt_row_height(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// 写回 toml 用：整数就不带小数点（`15` 而不是 `15.0`），小数保留一位。
fn fmt_num(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{:.0}", v)
    } else {
        format!("{:.1}", v)
    }
}

/// 解析 TOML 字符串值：支持字面量（单引号，`X:\a\b` 原样）与基本字符串（双引号，识别转义）。
fn unquote(raw: &str) -> Option<String> {
    if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Some(inner.to_string());
    }
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next()? {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            'u' => {
                // \u{4E2D}
                let mut hex = String::new();
                let mut ch = it.next()?;
                if ch == '{' {
                    ch = it.next()?;
                }
                while ch != '}' {
                    hex.push(ch);
                    ch = it.next()?;
                }
                if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(c);
                }
            }
            other => {
                // 未知转义按原样保留，别把用户的路径吃坏。
                out.push('\\');
                out.push(other);
            }
        }
    }
    Some(out)
}

/// 写 TOML 字符串：路径里有反斜杠时用字面量字符串（不用转义，手改也直观）。
fn push_quoted(out: &mut String, value: &str) {
    if !value.contains('\'') && !value.chars().any(|c| c.is_control()) {
        out.push('\'');
        out.push_str(value);
        out.push('\'');
        return;
    }
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
}

/// 读取 TTF/OTF 的 name 表，取字体家族名（nameID=1）。不依赖系统字体安装。
pub fn font_family_name(path: &Path) -> Option<String> {
    let data = fs::read(path).ok()?;
    if data.len() < 12 {
        return None;
    }
    let num_tables = u16::from_be_bytes([data[4], data[5]]) as usize;
    let mut name_range = None;
    for i in 0..num_tables {
        let start = 12 + i * 16;
        if start + 16 > data.len() {
            break;
        }
        if &data[start..start + 4] == b"name" {
            let offset = u32::from_be_bytes(data[start + 8..start + 12].try_into().ok()?) as usize;
            let length = u32::from_be_bytes(data[start + 12..start + 16].try_into().ok()?) as usize;
            if offset.checked_add(length)? <= data.len() {
                name_range = Some((offset, length));
            }
            break;
        }
    }
    let (start, len) = name_range?;
    let table = &data[start..start + len];
    if table.len() < 6 {
        return None;
    }
    let count = u16::from_be_bytes([table[2], table[3]]) as usize;
    let string_offset = u16::from_be_bytes([table[4], table[5]]) as usize;

    let mut fallback: Option<String> = None;
    for i in 0..count {
        let rec = 6 + i * 12;
        if rec + 12 > table.len() {
            break;
        }
        let platform = u16::from_be_bytes([table[rec], table[rec + 1]]);
        let encoding = u16::from_be_bytes([table[rec + 2], table[rec + 3]]);
        let name_id = u16::from_be_bytes([table[rec + 6], table[rec + 7]]);
        let length = u16::from_be_bytes([table[rec + 8], table[rec + 9]]) as usize;
        let offset = u16::from_be_bytes([table[rec + 10], table[rec + 11]]) as usize;
        if name_id != 1 || string_offset + offset + length > table.len() {
            continue;
        }
        let raw = &table[string_offset + offset..string_offset + offset + length];
        let decoded = if platform == 3 && (encoding == 1 || encoding == 10) {
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        } else {
            raw.iter().map(|&b| b as char).collect()
        };
        let decoded = decoded.trim_matches('\0').trim().to_string();
        if decoded.is_empty() {
            continue;
        }
        if platform == 3 {
            return Some(decoded);
        }
        fallback = Some(decoded);
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::{Config, DICT_TEXT_WIDTH_MAX, DICT_WORD_WIDTH_MAX, FRONT_WIDTH_MAX};

    /// 旧版扁平格式（由 `toml::to_string_pretty` 写出）：路径单引号、中文家族名双引号。
    const OLD_FILE: &str = r#"pinyin_path = 'X:\Program\WindInput\data\pinyin_map.txt'
wubi86_path = 'X:\Program\WindInput\userdata\schemas\ime_wubi86\Default\wubi86_spelling.txt'
wubi98_path = 'X:\a.txt'
wubi06_path = 'X:\b.txt'
font86_path = 'X:\Program\WindInput\文楷字根.ttf'
font86_family = "文楷字根"
font98_path = 'X:\c.ttf'
font98_family = "文楷字根"
font06_path = 'X:\d.ttf'
font06_family = "文楷字根"
dark_mode = true
"#;

    /// 新版分表格式。
    const NEW_FILE: &str = r#"pinyin_path = 'X:\py.txt'
dark_mode = false

# 五笔86
[wubi86]
column_name = '86 版'
column_width = 120
spelling_path = 'X:\86.txt'
font_path = 'X:\86.ttf'
font_family = '字根86'

[wubi98]
column_name = '98 版'
column_width = 90
spelling_path = 'X:\98.txt'
font_path = 'X:\98.ttf'
font_family = "字根98"

[wubi06]
column_name = '新世纪'
column_width = 110
spelling_path = 'X:\06.txt'
font_path = 'X:\06.ttf'
font_family = '字根06'
"#;

    #[test]
    fn reads_file_written_by_toml_crate() {
        let c = Config::parse(OLD_FILE);
        assert_eq!(c.pinyin_path, r"X:\Program\WindInput\data\pinyin_map.txt");
        assert_eq!(
            c.schemas[0].spelling_path,
            r"X:\Program\WindInput\userdata\schemas\ime_wubi86\Default\wubi86_spelling.txt"
        );
        assert_eq!(c.schemas[0].font_path, r"X:\Program\WindInput\文楷字根.ttf");
        assert_eq!(c.schemas[0].font_family, "文楷字根");
        // 旧文件没有列名/列宽：用默认值。
        assert_eq!(c.schemas[0].column_name, "五笔86");
        assert_eq!(c.schemas[0].column_width, 100);
        assert_eq!(c.schemas.len(), 3);
        assert!(c.dark_mode);
    }

    #[test]
    fn reads_sectioned_file() {
        let c = Config::parse(NEW_FILE);
        assert_eq!(c.pinyin_path, r"X:\py.txt");
        assert!(!c.dark_mode);
        assert_eq!(c.column_names(), ["86 版", "98 版", "新世纪"]);
        assert_eq!(c.column_widths(), [120, 90, 110]);
        assert_eq!(c.schemas[0].spelling_path, r"X:\86.txt");
        assert_eq!(c.schemas[1].font_family, "字根98");
        assert_eq!(c.schemas[2].font_path, r"X:\06.ttf");
        assert_eq!(c.schemas[2].key, "wubi06");
    }

    #[test]
    fn extra_section_becomes_another_column() {
        // 自己加的第四段：表名随便起，按出现顺序排。
        let text = format!(
            "{NEW_FILE}\n[wubi07]\ncolumn_name = '五笔07'\ncolumn_width = 130\n\
             spelling_path = 'X:\\07.txt'\nfont_path = 'X:\\07.ttf'\nfont_family = '字根07'\n"
        );
        let c = Config::parse(&text);
        assert_eq!(c.schemas.len(), 4);
        assert_eq!(c.column_names()[3], "五笔07");
        assert_eq!(c.column_widths()[3], 130);
        assert_eq!(c.schemas[3].key, "wubi07");

        // 段顺序就是列顺序：新段插在中间也按文件顺序排。
        let text2 = text.replace(
            "[wubi98]",
            "[zzz]\ncolumn_name = '插队'\ncolumn_width = 70\nspelling_path = 'X:\\z.txt'\n\n[wubi98]",
        );
        let c = Config::parse(&text2);
        assert_eq!(c.column_names()[1], "插队");
        assert_eq!(c.schemas.len(), 5);
    }

    #[test]
    fn unknown_table_without_schema_keys_is_ignored() {
        let c = Config::parse("[ui]\ntheme = 'dark'\nfont_size = 12\n");
        assert_eq!(c.schemas.len(), 3, "不含码表键的表不该变成一列");
        assert_eq!(c.schemas, Config::default().schemas);
    }

    #[test]
    fn missing_fields_fall_back_to_default() {
        let c = Config::parse("dark_mode = false\n");
        let d = Config::default();
        assert_eq!(c.pinyin_path, d.pinyin_path);
        assert_eq!(c.schemas, d.schemas);
        assert!(!c.dark_mode);
    }

    #[test]
    fn ignores_comments_and_unknown_keys() {
        let c = Config::parse("# 注释\n[table]\nnope = 'x'\ndark_mode = false\n");
        assert_eq!(c, Config::parse("dark_mode = false\n"));
    }

    #[test]
    fn column_width_is_clamped_and_ignores_garbage() {
        let c = Config::parse("[wubi86]\ncolumn_width = 1000\n");
        assert_eq!(c.column_widths()[0], super::COLUMN_WIDTH_MAX);
        let c = Config::parse("[wubi86]\ncolumn_width = 3\n");
        assert_eq!(c.column_widths()[0], super::COLUMN_WIDTH_MIN);
        for bad in ["'abc'", "0", "-50", ""] {
            let c = Config::parse(&format!("[wubi86]\ncolumn_width = {bad}\n"));
            assert_eq!(c.schemas[0].column_width, 100, "坏值 {bad} 应回落默认");
        }
        // 界面输入走同一个转换函数。
        assert_eq!(super::normalize_width(" 88 "), Some(88));
        assert_eq!(super::normalize_width("abc"), None);
    }

    #[test]
    fn view_rows_defaults_to_three_and_is_clamped() {
        // 没写 / 写坏 / 0 都回落三行。
        assert_eq!(Config::parse("").view_rows, super::VIEW_ROWS_DEFAULT);
        assert_eq!(Config::parse("view_rows = 0\n").view_rows, 3);
        assert_eq!(Config::parse("view_rows = abc\n").view_rows, 3);
        assert_eq!(Config::parse("view_rows = -2\n").view_rows, 3);
        // 正常值照收，越界钳到上限。
        assert_eq!(Config::parse("view_rows = 5\n").view_rows, 5);
        assert_eq!(
            Config::parse("view_rows = 99\n").view_rows,
            super::VIEW_ROWS_MAX
        );
        // 写在某个表里也认（手改文件很容易写错位置）。
        assert_eq!(Config::parse("[ui]\nview_rows = 4\n").view_rows, 4);

        // 写回时不再写 `view_rows`（只留 min/max 两键），区间两键能往返。
        let mut c = Config::default();
        c.view_rows = 6;
        c.view_rows_min = Some(4);
        c.view_rows_max = Some(6);
        let text = c.to_toml();
        assert!(
            !text.lines().any(|l| l.trim_start().starts_with("view_rows =")),
            "不应再写 view_rows"
        );
        let back = Config::parse(&text);
        assert_eq!((back.view_rows_min, back.view_rows_max), (Some(4), Some(6)));
    }

    /// 置顶状态要能写进去、也能读回来；老配置没这个键就用默认值（开）。
    #[test]
    fn always_on_top_round_trips() {
        let mut c = Config::default();
        assert!(c.always_on_top, "默认应该是置顶");
        c.always_on_top = false;
        let text = c.to_toml();
        assert!(text.contains("always_on_top = false"), "{text}");
        assert!(!Config::parse(&text).always_on_top);
        // 老配置里没有这个键 → 保持默认（开）。
        assert!(Config::parse("dark_mode = false\n").always_on_top);
    }

    #[test]
    fn row_height_is_optional_and_round_trips() {
        assert_eq!(Config::default().row_height, None);
        assert_eq!(Config::parse("").row_height, None);
        assert_eq!(Config::parse("row_height = 48.5\n").row_height, Some(48.5));
        assert_eq!(Config::parse("row_height = bad\n").row_height, None);

        let mut c = Config::default();
        c.row_height = Some(51.25);
        let text = c.to_toml();
        assert!(text.contains("row_height = 51.25"), "{text}");
        assert_eq!(Config::parse(&text).row_height, Some(51.25));
        assert!(Config::default().to_toml().lines().all(|l| !l.starts_with("row_height")));
    }

    /// 列宽上限放到 2000：400 已经卡不住注释这种长释义了。
    #[test]
    fn roots_fallback_round_trips() {
        // 默认关：老配置文件读进来行为不变。
        assert!(!Config::default().roots_fallback);
        assert!(!Config::parse("").roots_fallback);
        // `[roots]` 段里的 fallback 只影响反查，不会被当成码表收成一列。
        let c = Config::parse("[roots]\nmatch = 'fuzzy'\nfallback = true\n");
        assert!(c.roots_fallback);
        assert_eq!(c.roots_match, super::MatchMode::Fuzzy);
        assert!(c.schemas.iter().all(|s| s.key != "roots"));
        // 写回去也要有。
        assert!(c.to_toml().contains("fallback = true"), "{}", c.to_toml());
        // 注释模式那段里的 fallback 不该串到反查来。
        let c = Config::parse("[dict_ui]\nfallback = true\n");
        assert!(!c.roots_fallback);
    }

    #[test]
    fn wide_columns_are_not_clamped_at_400() {
        assert!(FRONT_WIDTH_MAX >= 1200);
        assert_eq!(DICT_WORD_WIDTH_MAX, FRONT_WIDTH_MAX);
        assert_eq!(DICT_TEXT_WIDTH_MAX, FRONT_WIDTH_MAX);
        // 写 1200 要能原样读回来。
        let c = Config::parse("comment_width = 1200\n");
        assert_eq!(c.dict_text_width, 1200);
    }

    #[test]
    fn hanzi_and_pinyin_have_their_own_sections() {
        let mut c = Config::default();
        c.hanzi_width = 94;
        c.hanzi_show = false;
        c.pinyin_width = 72;
        c.pinyin_show = false;
        c.hanzi_size = 21.0;
        c.pinyin_size = 16.5;
        let text = c.to_toml();
        assert!(
            text.contains("[hanzi]\nwidth = 94\nsize = 21\nshow = false"),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                "[pinyin]\npath = '{}'\nwidth = 72\nsize = 16.5\nshow = false",
                c.pinyin_path
            )),
            "{text}"
        );
        // 这两段不能被当成码表收进列里。
        let back = Config::parse(&text);
        assert_eq!(back.schemas.len(), 3);
        assert_eq!((back.hanzi_width, back.hanzi_show), (94, false));
        assert_eq!((back.pinyin_width, back.pinyin_show), (72, false));
        // 字号也要能读回来（整数写成 21、小数写成 16.5）。
        assert_eq!((back.hanzi_size, back.pinyin_size), (21.0, 16.5));
        assert_eq!(back.pinyin_path, c.pinyin_path);
        // 旧版扁平键仍能读，老配置不失效。
        let old = Config::parse(
            "hanzi_width = 70\nhanzi_show = false\npinyin_show = false\npinyin_path = 'X:\\py.txt'\n",
        );
        assert_eq!((old.hanzi_width, old.hanzi_show), (70, false));
        assert!(!old.pinyin_show);
        assert_eq!(old.pinyin_path, r"X:\py.txt");
    }

    #[test]
    fn resolves_relative_paths_against_program_dir() {
        use super::{base_dir, resolve_path};
        use std::path::PathBuf;

        let base = base_dir();
        // 绝对路径原样保留。
        assert_eq!(resolve_path(r"X:\Program\WindInput\data\pinyin_map.txt"),
                   PathBuf::from(r"X:\Program\WindInput\data\pinyin_map.txt"));
        assert_eq!(resolve_path(r"\\srv\share\a.txt"), PathBuf::from(r"\\srv\share\a.txt"));
        // `\data\x.txt` 按“程序目录\data\x.txt”，不是 X:\data\x.txt。
        assert_eq!(resolve_path(r"\data\pinyin_map.txt"),
                   base.join("data").join("pinyin_map.txt"));
        // 开头不带反斜杠、用正斜杠也认。
        assert_eq!(resolve_path("data/pinyin_map.txt"),
                   base.join("data").join("pinyin_map.txt"));
        assert_eq!(resolve_path("  data\\py.txt  "), base.join("data").join("py.txt"));
        // 上层目录写法（..\..\）：join 原样保留 ..，交给系统按 exe 目录逐级解析。
        // 用于 exe 深埋在子目录（如 Tools\清风小字典\）而数据在上级的部署方式。
        assert_eq!(resolve_path(r"..\..\..\data\pinyin_map.txt"),
                   base.join(r"..\..\..\data\pinyin_map.txt"));
        assert_eq!(resolve_path(r"..\..\schemas\ime_wubi86\Default\86.txt"),
                   base.join(r"..\..\schemas\ime_wubi86\Default\86.txt"));
        // 空串 = 没配。
        assert_eq!(resolve_path("   "), PathBuf::new());
    }

    #[test]
    fn comment_sections_are_not_schemas() {
        // 词库段不能被当成码表收成一列，否则主窗右边会莫名多一列。
        let text = format!(
            "{NEW_FILE}\n# 词库\n[comment_en]\nname = '英文主词库'\n\
             dict_path = '\\data\\en_cn.dict.yaml'\nshow = true\n"
        );
        let c = Config::parse(&text);
        assert_eq!(c.schemas.len(), 3, "词库段不该变成码表列");
        assert_eq!(c.comments.len(), 1);
        assert_eq!(c.comments[0].key, "comment_en");
        assert_eq!(c.comments[0].name, "英文主词库");
        assert_eq!(c.comments[0].path, r"\data\en_cn.dict.yaml");
        assert!(c.comments[0].show);

        // 多套词库按出现顺序排。
        let two = format!(
            "{text}[comment_zh]\nname = '中文词库'\ndict_path = '\\data\\zh.dict.yaml'\nshow = false\n"
        );
        let c = Config::parse(&two);
        assert_eq!(c.comment_names(), ["英文主词库", "中文词库"]);
        assert!(!c.comments[1].show);
    }

    #[test]
    fn no_comment_section_keeps_default_dictionary() {
        // 老配置（一个 [comment_*] 段都没有）仍要有默认那套英文词库，不能变空。
        let c = Config::parse(NEW_FILE);
        assert_eq!(c.comments, Config::default().comments);
    }

    #[test]
    fn writes_comment_sections_and_round_trips() {
        let mut c = Config::default();
        c.comments[0].name = "英文/主词库".into();
        c.comments[0].show = false;
        let text = c.to_toml();
        assert!(text.contains("[comment_en]"), "{text}");
        assert!(text.contains("dict_path = '\\data\\en_cn.dict.yaml'"), "{text}");
        let back = Config::parse(&text);
        assert_eq!(back.comments, c.comments);
        assert_eq!(back.schemas, c.schemas, "词库段不能影响码表");
    }

    #[test]
    fn round_trips_through_text() {
        let mut c = Config::default();
        // 反斜杠 + 双引号（走单引号字面量）
        c.schemas[0].font_family = "含\"引号\"与\\反斜杠".into();
        // 单引号（只能走双引号 + 转义）
        c.schemas[1].font_family = "it's".into();
        // 控制字符也走转义分支
        c.schemas[2].font_family = "a\tb".into();
        c.schemas[0].column_name = "86 列".into();
        c.schemas[1].column_width = 88;
        // 词库名里带单引号：也要能原样往返。
        c.comments[0].name = "英文 it's".into();
        c.dark_mode = false;
        assert_eq!(Config::parse(&c.to_toml()), c);
    }

    #[test]
    fn writes_each_schema_under_its_own_table() {
        let mut c = Config::default();
        c.schemas.push(super::SchemaConfig::from_key("wubi07"));
        let text = c.to_toml();
        for key in ["[wubi86]", "[wubi98]", "[wubi06]", "[wubi07]"] {
            assert!(text.contains(key), "缺少 {key}");
        }
        assert!(text.contains("column_width = 100"));
        // 头部只留全局键：路径都进了各自的段（pinyin_path → [pinyin] 的 path）。
        let first_table = text.find("\n[").unwrap();
        let head = &text[..first_table];
        assert!(!head.contains("pinyin_path"), "全局段不该再有路径：{head}");
        assert!(text.contains("[pinyin]\npath = '"), "{text}");
    }
}

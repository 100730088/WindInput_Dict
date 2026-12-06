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
/// 只要表里出现下面五个键之一，程序就把它当成一列。**段可以自己加**：
/// 复制一段改成 `[wubi07]`（表名换成别的也行）填上五个键，重启就多一列。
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
                }
            }
            None => Self {
                key: key.into(),
                column_name: key.into(),
                column_width: 100,
                spelling_path: String::new(),
                font_path: String::new(),
                font_family: String::new(),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// 主窗结果区显示几行（窗口高度按它算），默认 3。
    pub view_rows: i32,
    pub pinyin_path: String,
    /// 几套码表，顺序 = config.toml 里段落的先后顺序（默认三套，可加）。
    pub schemas: Vec<SchemaConfig>,
    /// 界面明暗：true = 深色。
    pub dark_mode: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            view_rows: VIEW_ROWS_DEFAULT,
            pinyin_path: def_pinyin(),
            schemas: vec![
                SchemaConfig::from_key("wubi86"),
                SchemaConfig::from_key("wubi98"),
                SchemaConfig::from_key("wubi06"),
            ],
            dark_mode: true,
        }
    }
}

impl Config {
    /// 配置文件固定在程序所在文件夹，便于随程序一起备份/迁移。
    pub fn path() -> PathBuf {
        base_dir().join("config.toml")
    }

    pub fn load() -> Self {
        match fs::read_to_string(Self::path()) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::default(),
        }
    }

    /// 解析配置文件文本（TOML 的扁平子集：`key = 值` 与 `[表名]` 两种行）。
    ///
    /// - 文件顶部（第一个 `[表]` 之前）：`view_rows`、`pinyin_path`、`dark_mode`，
    ///   以及旧版的扁平键 `wubi86_path` / `font86_path` 等（老配置照旧能读）。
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

        // 全局块：拼音路径、明暗、旧版扁平键。
        if let Some((_, lines)) = blocks.first() {
            for line in lines {
                let Some((k, v)) = line.split_once('=') else {
                    continue;
                };
                let key = k.trim();
                let raw = v.trim();
                if key == "dark_mode" {
                    cfg.dark_mode = raw.starts_with("true");
                    continue;
                }
                if key == "view_rows" {
                    if let Some(n) = parse_view_rows(raw) {
                        cfg.view_rows = n;
                    }
                    continue;
                }
                let Some(val) = unquote(raw) else {
                    continue;
                };
                match key {
                    "pinyin_path" => cfg.pinyin_path = val,
                    // 旧版扁平写法：按固定顺序套到前三套上。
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
        for (name, lines) in blocks.iter().skip(1) {
            let Some(name) = name else { continue };
            // 全局键写在某个表里也照收（手改文件时很容易这么写）。
            for line in lines {
                let Some((k, v)) = line.split_once('=') else {
                    continue;
                };
                match k.trim() {
                    "dark_mode" => cfg.dark_mode = v.trim().starts_with("true"),
                    "view_rows" => {
                        if let Some(n) = parse_view_rows(v.trim()) {
                            cfg.view_rows = n;
                        }
                    }
                    "pinyin_path" => {
                        if let Some(val) = unquote(v.trim()) {
                            cfg.pinyin_path = val;
                        }
                    }
                    _ => {}
                }
            }
            let is_schema = lines.iter().any(|line| {
                line.split_once('=')
                    .map(|(k, _)| SCHEMA_FIELDS.contains(&k.trim()))
                    .unwrap_or(false)
            });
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
                    _ => {}
                }
            }
            schemas.push(sc);
        }
        // 有段落就全按段落来（数量、顺序）；一个段落都没有才用默认三套。
        if !schemas.is_empty() {
            cfg.schemas = schemas;
        }
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&path, self.to_toml()).map_err(|e| e.to_string())
    }

    /// 序列化成配置文件文本（与 `parse` 互为逆）。
    pub fn to_toml(&self) -> String {
        let mut text = String::from(
            "# WindInput_Dict 配置（程序目录）。带反斜杠的路径用单引号原样保存，改完重启生效。\n\
             # 路径可写绝对路径，也可写相对程序目录的路径（开头 \\ 可省），如 \\data\\pinyin_map.txt。\n\
             # 每套码表占一个 [表]，表名随意；想多一列就复制一段改个表名，填好五个键。\n\
             # view_rows 主窗结果区显示几行（1~10，默认 3），窗口高度按它算。\n",
        );
        text.push_str(&format!("view_rows = {}\n", self.view_rows));
        text.push_str("pinyin_path = ");
        push_quoted(&mut text, &self.pinyin_path);
        text.push('\n');
        text.push_str("dark_mode = ");
        text.push_str(if self.dark_mode { "true" } else { "false" });
        text.push('\n');

        for (i, sc) in self.schemas.iter().enumerate() {
            let key = section_key(sc, i);
            text.push('\n');
            text.push_str(&format!(
                "# {}：column_name 表头列名，column_width 列宽（像素），\n\
                 # spelling_path 拆字码表，font_path / font_family 字根字体。\n",
                sc.column_name
            ));
            text.push_str(&format!("[{key}]\n"));
            text.push_str("column_name = ");
            push_quoted(&mut text, &sc.column_name);
            text.push('\n');
            text.push_str(&format!("column_width = {}\n", sc.column_width));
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

    /// 各套字根字体的真实路径（已把相对路径按程序目录展开）。
    pub fn font_paths(&self) -> Vec<String> {
        self.schemas
            .iter()
            .map(|s| resolve_path(&s.font_path).to_string_lossy().into_owned())
            .collect()
    }

    pub fn font_families(&self) -> Vec<String> {
        self.schemas.iter().map(|s| s.font_family.clone()).collect()
    }

    /// 表头列名（与 `schemas` 一一对应）。
    pub fn column_names(&self) -> Vec<String> {
        self.schemas.iter().map(|s| s.column_name.clone()).collect()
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

/// 写回时的表名：用户起的名字原样保留，空的按顺序补一个 `wubi04` 之类。
fn section_key(sc: &SchemaConfig, index: usize) -> String {
    if !sc.key.trim().is_empty() {
        return sc.key.clone();
    }
    format!("wubi{:02}", index + 1)
}

/// 把界面上输入的列宽字符串转成像素值：只认正整数，越界钳一下，非法返回 None。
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
    use super::Config;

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

        // 写回时它在文件最上面（第一个有效行），且能往返。
        let mut c = Config::default();
        c.view_rows = 6;
        let text = c.to_toml();
        let first = text
            .lines()
            .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
        assert_eq!(first, Some("view_rows = 6"));
        assert_eq!(Config::parse(&text).view_rows, 6);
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
        // 分表之后不能再有全局键混在表里：pinyin_path 必须在第一个「行首的 [」之前。
        let first_table = text.find("\n[").unwrap();
        assert!(text[..first_table].contains("pinyin_path"));
    }
}

use crate::config::Config;
use std::collections::{HashMap, HashSet};
use std::fs;

#[derive(Clone, Debug, PartialEq, Eq)]
struct EntryData {
    character: char,
    roots: String,
    code: String,
    unicode: String,
}

#[derive(Default)]
struct SchemaTable {
    entries: usize,
    by_code: HashMap<String, Vec<EntryData>>,
    by_char: HashMap<char, Vec<EntryData>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultRow {
    pub key: String,
    pub glyph: String,
    /// 全部读音，按码表频率顺序，用「、」分隔。
    pub pinyin: String,
    pub unicode: String,
    pub codes: Vec<String>,
    pub roots: Vec<String>,
    pub fonts: Vec<String>,
    pub matched: String,
}

pub struct Engine {
    tables: Vec<SchemaTable>,
    pinyin: HashMap<char, Vec<String>>,
    pinyin_index: HashMap<String, Vec<char>>,
    pub errors: Vec<String>,
    fonts: Vec<String>,
}

impl Engine {
    pub fn load(config: &Config) -> Self {
        let mut errors = Vec::new();
        // 几套码表由 config.toml 的段落数决定，这里跟着配置走，不写死 3。
        let mut tables: Vec<SchemaTable> = config
            .schemas
            .iter()
            .map(|_| SchemaTable::default())
            .collect();

        for (i, sc) in config.schemas.iter().enumerate() {
            // 配置里可以写相对路径（`\data\…` 相对程序目录），这里统一展开。
            let path = crate::config::resolve_path(&sc.spelling_path);
            match fs::read_to_string(&path) {
                Ok(text) => {
                    let table = parse_wubi(&text);
                    if table.entries == 0 {
                        errors.push(format!(
                            "{}：码表为空（{}）",
                            sc.column_name,
                            path.display()
                        ));
                    }
                    tables[i] = table;
                }
                Err(e) => errors.push(format!("{}：{e}（{}）", sc.column_name, path.display())),
            }
        }

        let pinyin_path = crate::config::resolve_path(&config.pinyin_path);
        let pinyin = match fs::read_to_string(&pinyin_path) {
            Ok(text) => parse_pinyin(&text),
            Err(e) => {
                errors.push(format!("拼音码表：{e}（{}）", pinyin_path.display()));
                HashMap::new()
            }
        };

        let mut all_chars = HashSet::new();
        for table in &tables {
            all_chars.extend(table.by_char.keys().copied());
        }
        let mut pinyin_index: HashMap<String, Vec<char>> = HashMap::new();
        for ch in all_chars {
            if let Some(pys) = pinyin.get(&ch) {
                for py in pys {
                    let plain = plain_pinyin(py);
                    if plain.is_empty() {
                        // 滤空说明这个读音全是「认不出的字母」（如未收录的带调拉丁字母）。
                        // 绝不能把它当空键塞进索引，否则前缀匹配会命中全部拼音。
                        continue;
                    }
                    let list = pinyin_index.entry(plain).or_default();
                    if !list.contains(&ch) {
                        list.push(ch);
                    }
                }
            }
        }

        Self {
            tables,
            pinyin,
            pinyin_index,
            errors,
            fonts: config.font_families(),
        }
    }

    /// 一次查询返回三套编码并列的结果；同一汉字只占一行。
    pub fn search(&self, input: &str, limit: usize) -> Vec<ResultRow> {
        let q = input.trim();
        let mut candidates: Vec<(char, u8)> = Vec::new();

        if q.is_empty() {
            for ch in common_chars() {
                candidates.push((ch, 9));
            }
        } else if q.len() >= 4 && (q.starts_with("U+") || q.starts_with("u+")) {
            if let Ok(cp) = u32::from_str_radix(&q[2..], 16) {
                if let Some(ch) = char::from_u32(cp) {
                    candidates.push((ch, 0));
                }
            }
        }

        if !q.is_empty() && q.chars().all(|c| c.is_ascii_alphabetic()) {
            let code = q.to_ascii_lowercase();
            let mut exact = false;
            for table in &self.tables {
                if let Some(list) = table.by_code.get(&code) {
                    exact = true;
                    for e in list {
                        candidates.push((e.character, 0));
                    }
                }
            }
            if !exact {
                for table in &self.tables {
                    let mut keys: Vec<&String> = table
                        .by_code
                        .keys()
                        .filter(|key| key.starts_with(&code))
                        .collect();
                    keys.sort_by(|a, b| (a.len(), a.as_str()).cmp(&(b.len(), b.as_str())));
                    for key in keys {
                        for e in &table.by_code[key] {
                            candidates.push((e.character, 1));
                        }
                        if candidates.len() >= limit * 4 {
                            break;
                        }
                    }
                }
            }
        }

        if candidates.is_empty() && !q.is_empty() {
            let chars: Vec<char> = q.chars().filter(|c| !c.is_whitespace()).collect();
            // 只含非 ASCII 字母数字的输入才按「汉字」反查；带拉丁字母的（如带调的 gōng）
            // 交给下面的拼音反查。
            let hanzi_only = !chars.is_empty()
                && chars
                    .iter()
                    .all(|c| !c.is_ascii_alphanumeric() && !c.is_ascii_punctuation() && !is_latin_letter(*c));
            if hanzi_only {
                for ch in chars {
                    let known = self.tables.iter().any(|t| t.by_char.contains_key(&ch))
                        || self.pinyin.contains_key(&ch);
                    // 码表里没有的字也单独占一行（至少给出 U+ 码位），
                    // 绝不能落进拼音反查，否则会倒出所有拼音首字母相同的字。
                    candidates.push((ch, if known { 0 } else { 4 }));
                }
            } else {
                let plain = plain_pinyin(q);
                // 过滤后为空串意味着输入里没有任何拼音字母（纯符号等），
                // 空串会被 starts_with("") 命中全部拼音，必须提前返回。
                if !plain.is_empty() {
                    if let Some(chars) = self.pinyin_index.get(&plain) {
                        for ch in chars {
                            candidates.push((*ch, 2));
                        }
                    } else {
                        let mut keys: Vec<&String> = self
                            .pinyin_index
                            .keys()
                            .filter(|k| k.starts_with(&plain))
                            .collect();
                        keys.sort_by(|a, b| (a.len(), a.as_str()).cmp(&(b.len(), b.as_str())));
                        for key in keys {
                            for ch in &self.pinyin_index[key] {
                                candidates.push((*ch, 3));
                            }
                            if candidates.len() >= limit * 4 {
                                break;
                            }
                        }
                    }
                }
            }
        }

        // 去重但不重排：保留汉字首次出现的位置（输入多个汉字时即输入顺序，
        // 编码/拼音查询时则是码表顺序）。重复出现时只更新为更高的匹配优先级。
        let mut first_seen: HashMap<char, usize> = HashMap::new();
        let mut ordered: Vec<(char, u8)> = Vec::new();
        for (ch, rank) in candidates {
            if let Some(&idx) = first_seen.get(&ch) {
                if rank < ordered[idx].1 {
                    ordered[idx].1 = rank;
                }
            } else {
                first_seen.insert(ch, ordered.len());
                ordered.push((ch, rank));
            }
        }
        // 稳定排序：同优先级内继续保持上面的顺序。
        ordered.sort_by_key(|(_, rank)| *rank);
        ordered
            .into_iter()
            .take(limit)
            .map(|(ch, rank)| self.build_row(ch, rank))
            .collect()
    }

    fn build_row(&self, ch: char, rank: u8) -> ResultRow {
        // 列数跟码表数一致（config.toml 里加一段就多一列）。
        let mut codes = vec![String::new(); self.tables.len()];
        let mut roots = vec![String::new(); self.tables.len()];
        let mut unicode = format!("U+{:04X}", ch as u32);

        for (i, table) in self.tables.iter().enumerate() {
            if let Some(list) = table.by_char.get(&ch) {
                codes[i] = list.iter().map(|e| e.code.clone()).collect::<Vec<_>>().join(" / ");
                roots[i] = list.iter().map(|e| e.roots.clone()).collect::<Vec<_>>().join(" / ");
                if let Some(e) = list.first() {
                    unicode = e.unicode.clone();
                }
            }
        }

        let matched = match rank {
            0 => "精确",
            1 => "编码前缀",
            2 => "拼音",
            3 => "拼音前缀",
            4 => "未收录",
            _ => "常用字",
        };

        ResultRow {
            key: format!("{}:{}", ch, unicode),
            glyph: ch.to_string(),
            // 多音字全部列出，保持码表里的常用度顺序。
            pinyin: self
                .pinyin
                .get(&ch)
                .map(|p| p.join("、"))
                .unwrap_or_default(),
            unicode,
            codes,
            roots,
            fonts: self.fonts.clone(),
            matched: matched.to_string(),
        }
    }
}

fn common_chars() -> Vec<char> {
    "的一是在不了有和人这中大为上个国我以要他时来用们生到作地于出就分对成会可主发年动同工也能下过子说产种面而方后多定行学法所民得经十三之进着等部度家电力里如水化高自二理起小物现实加量都两体制机当使点从业本去把性好应开它合还因由其些然前外天政四日那社义事平形相全表间样与关各重新线内数正心反你明看原又么利比或但质气第向道命此变条只没结解问意建月公无系军很情者最立代想已通并提直题党程展五果料象员革位入常文总次品活设及管类"
        .chars()
        .collect()
}

fn parse_wubi(text: &str) -> SchemaTable {
    let mut table = SchemaTable::default();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 4 {
            continue;
        }
        let Some(character) = fields[0].trim().chars().next() else {
            continue;
        };
        let code = fields[2].trim().to_ascii_lowercase();
        if code.is_empty() {
            continue;
        }
        let entry = EntryData {
            character,
            roots: fields[1].to_string(),
            code,
            unicode: fields[3].trim().to_string(),
        };
        table
            .by_code
            .entry(entry.code.clone())
            .or_default()
            .push(entry.clone());
        table.by_char.entry(character).or_default().push(entry);
        table.entries += 1;
    }
    table
}

fn parse_pinyin(text: &str) -> HashMap<char, Vec<String>> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let head = line.split('#').next().unwrap_or("").trim();
        let Some((code, pinyins)) = head.split_once(':') else {
            continue;
        };
        let hex = code.trim().trim_start_matches("U+").trim_start_matches("u+");
        let Ok(cp) = u32::from_str_radix(hex, 16) else {
            continue;
        };
        let Some(ch) = char::from_u32(cp) else {
            continue;
        };
        let list: Vec<String> = pinyins
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !list.is_empty() {
            map.insert(ch, list);
        }
    }
    map
}

/// 去掉声调符号，便于用 "zhong" 查到 "zhōng"。
fn plain_pinyin(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .chars()
        .filter_map(|c| match c {
            'ā' | 'á' | 'ǎ' | 'à' | 'ä' | 'â' | 'ã' | 'å' => Some('a'),
            'ē' | 'é' | 'ě' | 'è' | 'ë' | 'ê' => Some('e'),
            // 码表里「欸」U+6B38 的 ê 用了越南语式加调写法（ế ề ể ễ ệ），
            // 它们不在上面这张表里，会被整字滤空，故单列并同样归一为 e。
            'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' => Some('e'),
            'ī' | 'í' | 'ǐ' | 'ì' | 'ï' | 'î' => Some('i'),
            'ō' | 'ó' | 'ǒ' | 'ò' | 'ö' | 'ô' | 'õ' => Some('o'),
            'ū' | 'ú' | 'ǔ' | 'ù' | 'û' => Some('u'),
            'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' => Some('v'),
            'ń' | 'ň' | 'ǹ' => Some('n'),
            'ḿ' => Some('m'),
            c if c.is_ascii() => Some(c),
            _ => None,
        })
        .collect()
}

/// 带调的拉丁字母（é、ế、ü…）属于拼音，不是汉字：
/// 判断汉字串时要先把它们排除，否则输入 "ế" 会被当成一个码表外的汉字。
fn is_latin_letter(c: char) -> bool {
    matches!(c as u32, 0x00C0..=0x024F | 0x1E00..=0x1EFF | 0xFB00..=0xFB06)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str, content: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("windinput_dict_test_{}_{}", std::process::id(), name));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn parses_wubi() {
        let table = parse_wubi("# 注释\n工\t字根\taaaa\tU+5DE5\n");
        assert_eq!(table.entries, 1);
        assert_eq!(table.by_code["aaaa"][0].character, '工');
        assert_eq!(table.by_char[&'工'][0].code, "aaaa");
    }

    #[test]
    fn strips_pinyin_tones() {
        assert_eq!(plain_pinyin("Zhōng"), "zhong");
        assert_eq!(plain_pinyin("lǜ"), "lv");
    }

    #[test]
    fn lists_three_schemas_and_all_pinyin() {
        let wubi86 = "# 注释\n工\t字根86\taaaa\tU+5DE5\n";
        let wubi98 = "# 注释\n工\t字根98\taaaa\tU+5DE5\n";
        let wubi06 = "# 注释\n工\t字根06\taaaa\tU+5DE5\n";
        let pinyin = "# 注释\nU+5DE5: gōng,gông  # 工\n";
        let p86 = temp_file("w86.txt", wubi86);
        let p98 = temp_file("w98.txt", wubi98);
        let p06 = temp_file("w06.txt", wubi06);
        let pp = temp_file("pinyin.txt", pinyin);
        let mut cfg = Config::default();
        cfg.pinyin_path = pp.to_string_lossy().into_owned();
        cfg.schemas[0].spelling_path = p86.to_string_lossy().into_owned();
        cfg.schemas[1].spelling_path = p98.to_string_lossy().into_owned();
        cfg.schemas[2].spelling_path = p06.to_string_lossy().into_owned();
        let engine = Engine::load(&cfg);

        let by_code = engine.search("aaaa", 10);
        assert_eq!(by_code.len(), 1);
        assert_eq!(by_code[0].codes, ["aaaa", "aaaa", "aaaa"]);
        assert_eq!(by_code[0].roots, ["字根86", "字根98", "字根06"]);
        assert_eq!(by_code[0].pinyin, "gōng、gông");

        let by_char = engine.search("工", 10);
        assert_eq!(by_char.len(), 1);
        let by_pinyin = engine.search("gong", 10);
        assert_eq!(by_pinyin[0].glyph, "工");
        let by_unicode = engine.search("U+5DE5", 10);
        assert_eq!(by_unicode[0].glyph, "工");

        let _ = std::fs::remove_dir_all(pp.parent().unwrap());
    }

    #[test]
    fn keeps_input_character_order() {
        let wubi = "人\t字根\twwww\tU+4EBA\n工\t字根\taaaa\tU+5DE5\n口\t字根\tkkkk\tU+53E3\n";
        let pinyin = "U+4EBA: rén\nU+5DE5: gōng\nU+53E3: kǒu\n";
        let p86 = temp_file("w86_order.txt", wubi);
        let p98 = temp_file("w98_order.txt", wubi);
        let p06 = temp_file("w06_order.txt", wubi);
        let pp = temp_file("pinyin_order.txt", pinyin);
        let mut cfg = Config::default();
        cfg.pinyin_path = pp.to_string_lossy().into_owned();
        cfg.schemas[0].spelling_path = p86.to_string_lossy().into_owned();
        cfg.schemas[1].spelling_path = p98.to_string_lossy().into_owned();
        cfg.schemas[2].spelling_path = p06.to_string_lossy().into_owned();
        let engine = Engine::load(&cfg);

        let glyphs: Vec<String> = engine
            .search("口人工", 10)
            .into_iter()
            .map(|r| r.glyph)
            .collect();
        assert_eq!(glyphs, ["口", "人", "工"]);

        let glyphs_dup: Vec<String> = engine
            .search("工工口", 10)
            .into_iter()
            .map(|r| r.glyph)
            .collect();
        assert_eq!(glyphs_dup, ["工", "口"]);

        let _ = std::fs::remove_dir_all(pp.parent().unwrap());
    }
    #[test]
    fn unknown_character_stays_alone() {
        let wubi = "工\t字根\taaaa\tU+5DE5\n";
        let pinyin = "U+5DE5: gōng\nU+963F: ā\n";
        let p86 = temp_file("w86_unk.txt", wubi);
        let p98 = temp_file("w98_unk.txt", wubi);
        let p06 = temp_file("w06_unk.txt", wubi);
        let pp = temp_file("pinyin_unk.txt", pinyin);
        let mut cfg = Config::default();
        cfg.pinyin_path = pp.to_string_lossy().into_owned();
        cfg.schemas[0].spelling_path = p86.to_string_lossy().into_owned();
        cfg.schemas[1].spelling_path = p98.to_string_lossy().into_owned();
        cfg.schemas[2].spelling_path = p06.to_string_lossy().into_owned();
        let engine = Engine::load(&cfg);

        // 码表外的字：只给它自己一行，不能倒出所有拼音首字母相同的字。
        let rows = engine.search("𪛜", 10);
        assert_eq!(rows.len(), 1, "未收录的字只应占一行");
        assert_eq!(rows[0].glyph, "𪛜");
        assert_eq!(rows[0].unicode, "U+2A6DC");
        assert!(rows[0].codes.iter().all(|c| c.is_empty()));

        // 纯符号输入同样不能命中全部拼音。
        assert!(engine.search("??", 10).is_empty());

        let _ = std::fs::remove_dir_all(pp.parent().unwrap());
    }
    #[test]
    fn plain_pinyin_never_yields_empty_for_known_letters() {
        // 码表里「欸」用的是越南语式加调写法，必须同样归一为 e。
        assert_eq!(plain_pinyin("ế"), "e");
        assert_eq!(plain_pinyin("ề"), "e");
        assert_eq!(plain_pinyin("ê̄"), "e");
        assert_eq!(plain_pinyin("Zhōng"), "zhong");
    }

    #[test]
    fn toned_latin_input_is_pinyin_not_hanzi() {
        // 欸 U+6B38 的读音取自真实码表；阿 用于确认不会串到别的字。
        let wubi = "欸\t字根\tctdw\tU+6B38\n阿\t字根\tbskg\tU+963F\n";
        let pinyin = "U+6B38: āi,ǎi,ê̄,ế,ê̌,ề,éi,ěi,èi,ēi\nU+963F: ā,ē\n";
        let p86 = temp_file("w86_toned.txt", wubi);
        let p98 = temp_file("w98_toned.txt", wubi);
        let p06 = temp_file("w06_toned.txt", wubi);
        let pp = temp_file("pinyin_toned.txt", pinyin);
        let mut cfg = Config::default();
        cfg.pinyin_path = pp.to_string_lossy().into_owned();
        cfg.schemas[0].spelling_path = p86.to_string_lossy().into_owned();
        cfg.schemas[1].spelling_path = p98.to_string_lossy().into_owned();
        cfg.schemas[2].spelling_path = p06.to_string_lossy().into_owned();
        let engine = Engine::load(&cfg);

        // 全部读音都能显示
        let rows = engine.search("欸", 10);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].pinyin.contains('ế') && rows[0].pinyin.contains('ề'));

        // 输入带调的 "ế" 应走拼音反查，只命中 欸，而不是把它当汉字或倒出全部拼音
        let by_toned = engine.search("ế", 10);
        // "ế" → e，同音字是 欸（ê̄/ế/ề）与 阿（ē），不该出现别的字。
        assert_eq!(by_toned.len(), 2, "带调拼音只应命中同音字");
        assert!(by_toned.iter().any(|r| r.glyph == "欸"));
        assert!(by_toned.iter().all(|r| r.glyph == "欸" || r.glyph == "阿"));
    }
}

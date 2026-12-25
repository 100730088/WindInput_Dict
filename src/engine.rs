use crate::config::Config;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::fs;

/// 扁平字符串池：把短字符串 NUL 分隔塞进一块 `Vec<u8>`，记录里只存 `u32` 偏移。
///
/// 原本每条码表/词条要 3~5 个 `String`（各自一次堆分配），索引再克隆一遍键；
/// 现在一整张表只占一块连续缓冲，查询时按偏移取 `&str`，不再有逐条堆分配。
struct StringArena {
    buf: Vec<u8>,
}

impl Default for StringArena {
    fn default() -> Self {
        // 偏移 0 固定是空串，这样缺省偏移（0）就能安全表示「无值」。
        Self { buf: vec![0] }
    }
}

impl StringArena {
    fn push(&mut self, s: &str) -> u32 {
        debug_assert!(!s.as_bytes().contains(&0), "字符串池以 NUL 分隔");
        let off = self.buf.len() as u32;
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
        off
    }

    fn get(&self, off: u32) -> &str {
        let rest = &self.buf[off as usize..];
        let end = rest.iter().position(|&b| b == 0).expect("字符串池以 NUL 结尾");
        // SAFETY: push 只接受合法 &str，每条以 NUL 结尾，故 [off..off+end] 必是合法 UTF-8。
        unsafe { std::str::from_utf8_unchecked(&rest[..end]) }
    }
}

/// 排序扁平索引：key 字符串存进 `StringArena`，值统一摊平在 `vals` 里。
///
/// 加载后不再修改，故按 key 字典序排好：精确查找二分，前缀查找 `partition_point`
/// 加 `starts_with`。相比 `HashMap<String, Vec<V>>`，既省掉每键的 `String` 堆分配，
/// 也省掉每键一个 `Vec<V>` 的堆分配；前缀查询还不用再扫全表排序。
#[derive(Default)]
struct FlatIndex<V: Copy> {
    /// (key 在 arena 中的偏移, vals 起点, 个数)，按 arena 内字符串字典序排好
    keys: Vec<(u32, u32, u32)>,
    vals: Vec<V>,
}

impl<V: Copy> FlatIndex<V> {
    fn build(arena: &StringArena, mut items: Vec<(u32, V)>) -> Self {
        // 稳定排序：同一 key 内的值保留插入顺序（码表常用度顺序、拼音多音字顺序）。
        items.sort_by(|a, b| arena.get(a.0).cmp(arena.get(b.0)));
        let mut keys = Vec::new();
        let mut vals = Vec::with_capacity(items.len());
        let mut i = 0;
        while i < items.len() {
            let key = items[i].0;
            let start = vals.len() as u32;
            while i < items.len() && items[i].0 == key {
                vals.push(items[i].1);
                i += 1;
            }
            keys.push((key, start, (vals.len() as u32) - start));
        }
        Self { keys, vals }
    }

    fn get(&self, arena: &StringArena, key: &str) -> Option<&[V]> {
        let i = self
            .keys
            .binary_search_by(|&(off, _, _)| arena.get(off).cmp(key))
            .ok()?;
        let (_, start, len) = self.keys[i];
        Some(&self.vals[start as usize..][..len as usize])
    }

    fn prefix<'a>(
        &'a self,
        arena: &'a StringArena,
        key: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a [V])> + 'a {
        let start = self
            .keys
            .partition_point(|&(off, _, _)| arena.get(off) < key);
        self.keys[start..]
            .iter()
            .take_while(move |&&(off, _, _)| arena.get(off).starts_with(key))
            .map(move |&(off, s, n)| (arena.get(off), &self.vals[s as usize..][..n as usize]))
    }

    #[cfg(test)]
    fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

/// 拼音表：`char` 键和读音字符串都压进同一池，读音偏移按字存扁平索引。
#[derive(Default)]
struct PinyinTable {
    arena: StringArena,
    by_char: FlatIndex<u32>,
}

impl PinyinTable {
    fn get(&self, ch: char) -> Option<&[u32]> {
        let mut buf = [0u8; 4];
        self.by_char.get(&self.arena, ch.encode_utf8(&mut buf))
    }

    fn contains_key(&self, ch: char) -> bool {
        self.get(ch).is_some()
    }

    fn len(&self) -> usize {
        self.by_char.keys.len()
    }

    fn chars(&self) -> impl Iterator<Item = (char, &[u32])> {
        self.by_char.keys.iter().map(move |&(off, start, len)| {
            (
                self.arena.get(off).chars().next().expect("拼音表键必为单字符"),
                &self.by_char.vals[start as usize..][..len as usize],
            )
        })
    }
}

/// 拼音反查索引：无声调音节 → 汉字列表，同样走 arena + 扁平索引。
#[derive(Default)]
struct PinyinIndex {
    arena: StringArena,
    by_syllable: FlatIndex<char>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct EntryData {
    character: char,
    roots: u32,
    code: u32,
    unicode: u32,
}

#[derive(Default)]
struct SchemaTable {
    arena: StringArena,
    entries: Vec<EntryData>,
    /// 键复用 `entries[].code` 的 arena 偏移，不重复存一份编码字符串。
    by_code: FlatIndex<u32>,
    by_char: HashMap<char, Vec<u32>>,
}

/// 一份注释词库（Rime `.dict.yaml`）：词条表。
///
/// 头部 `columns:` 声明的列序决定读哪几列（见 `parse_columns`）：`comment` 必填，
/// `text`（字/词）与 `code`（编码）至少填一个。查询走 `words_lower` / `codes_lower`
/// 的全表扫描（top-k 剪枝），不再额外建 `exact` / `lower` / `by_code` / `dups`
/// 四份从未被读到的索引。
#[derive(Default)]
struct CommentTable {
    /// 显示用的词库名（`[comment_xx]` 里的 `name`）。
    name: String,
    /// 这一份是否参与查询（`show = false` 的照样加载，只是不查也不算高度）。
    show: bool,
    /// 所有短字符串都在这里，下面 `items` 用偏移引用。
    arena: StringArena,
    /// 词条：`display` / `comment` / `code` / `words_lower` / `codes_lower` 的池偏移。
    items: Vec<CommentItem>,
    /// 加载失败/为空的说明，显示在释义区。
    error: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CommentItem {
    display: u32,
    comment: u32,
    code: u32,
    words_lower: u32,
    codes_lower: u32,
}

impl CommentTable {
    fn display(&self, i: usize) -> &str {
        self.arena.get(self.items[i].display)
    }
    fn text(&self, i: usize) -> &str {
        self.arena.get(self.items[i].comment)
    }
    fn code(&self, i: usize) -> &str {
        self.arena.get(self.items[i].code)
    }
    fn words_lower(&self, i: usize) -> &str {
        self.arena.get(self.items[i].words_lower)
    }
    fn codes_lower(&self, i: usize) -> &str {
        self.arena.get(self.items[i].codes_lower)
    }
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
    comments: Vec<CommentTable>,
    /// 注释词库是否已读入（启动时先不读，见 `load_comments`）。
    comments_loaded: bool,
    pinyin: PinyinTable,
    pinyin_index: PinyinIndex,
    pub errors: Vec<String>,
    fonts: Vec<String>,
}

/// 后台解析好、还没挂到 `Engine` 上的注释词库。
pub struct LoadedComments {
    tables: Vec<CommentTable>,
    errors: Vec<String>,
}

impl Engine {
    pub fn load(config: &Config) -> Self {
        Self::load_impl(config, false)
    }

    /// 连注释词库一起加载（`--mode dict` 启动用），与码表/拼音并发解析。
    pub fn load_with_comments(config: &Config) -> Self {
        Self::load_impl(config, true)
    }

    fn load_impl(config: &Config, with_comments: bool) -> Self {
        let (tables, pinyin, errors, comments) = std::thread::scope(|scope| {
            let table_handles: Vec<_> = config
                .schemas
                .iter()
                .map(|sc| scope.spawn(move || load_schema(sc)))
                .collect();
            let pinyin_handle = scope.spawn(|| load_pinyin_file(&config.pinyin_path));
            let comments_handle =
                with_comments.then(|| scope.spawn(|| Self::parse_comments(config)));

            let mut tables = Vec::with_capacity(table_handles.len());
            let mut errors = Vec::new();
            for handle in table_handles {
                let (table, err) = handle.join().expect("码表加载线程异常");
                tables.push(table);
                errors.extend(err);
            }
            let (pinyin, err) = pinyin_handle.join().expect("拼音加载线程异常");
            errors.extend(err);
            let comments = comments_handle.map(|h| h.join().expect("注释加载线程异常"));
            (tables, pinyin, errors, comments)
        });

        let mut schema_chars = HashSet::with_capacity(pinyin.len());
        for table in &tables {
            schema_chars.extend(table.by_char.keys().copied());
        }
        // 先把「无声调音节 → 汉字」去重收齐，再一次性压进 arena 建扁平索引。
        let mut seen: HashMap<String, Vec<char>> = HashMap::new();
        for (ch, offs) in pinyin.chars() {
            if !schema_chars.contains(&ch) {
                continue;
            }
            for &off in offs {
                let plain = plain_pinyin(pinyin.arena.get(off));
                if plain.is_empty() {
                    // 滤空说明这个读音全是「认不出的字母」（如未收录的带调拉丁字母）。
                    // 绝不能把它当空键塞进索引，否则前缀匹配会命中全部拼音。
                    continue;
                }
                let list = seen.entry(plain).or_default();
                if !list.contains(&ch) {
                    list.push(ch);
                }
            }
        }
        let mut index_arena = StringArena::default();
        let mut index_items: Vec<(u32, char)> = Vec::with_capacity(seen.len());
        for (plain, chars) in &seen {
            let off = index_arena.push(plain);
            for &ch in chars {
                index_items.push((off, ch));
            }
        }
        let mut pinyin_index = PinyinIndex {
            arena: index_arena,
            by_syllable: FlatIndex::default(),
        };
        pinyin_index.by_syllable = FlatIndex::build(&pinyin_index.arena, index_items);

        let mut engine = Self {
            tables,
            comments: Vec::new(),
            comments_loaded: false,
            pinyin,
            pinyin_index,
            errors,
            fonts: config.font_families(),
        };
        if let Some(batch) = comments {
            engine.attach_comments(batch);
        }
        engine
    }

    /// 在后台线程解析全部注释词库（多份之间也并行），不改 `Engine` 状态。
    pub fn parse_comments(config: &Config) -> LoadedComments {
        let results: Vec<_> = std::thread::scope(|scope| {
            let handles: Vec<_> = config
                .comments
                .iter()
                .map(|cc| scope.spawn(move || load_comment(cc)))
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("注释加载线程异常"))
                .collect()
        });
        let mut tables = Vec::with_capacity(results.len());
        let mut errors = Vec::new();
        for (table, err) in results {
            tables.push(table);
            errors.extend(err);
        }
        LoadedComments { tables, errors }
    }

    /// 挂上后台解析好的注释词库；重复调用是空操作。
    pub fn attach_comments(&mut self, batch: LoadedComments) {
        if self.comments_loaded {
            return;
        }
        self.comments = batch.tables;
        self.errors.extend(batch.errors);
        self.comments_loaded = true;
    }

    /// 同步读注释词库（测试用；界面走后台线程）。
    #[cfg(test)]
    pub fn load_comments(&mut self, config: &Config) {
        if self.comments_loaded {
            return;
        }
        let batch = Self::parse_comments(config);
        self.attach_comments(batch);
    }

    /// 注释词库是否已读入。
    pub fn comments_loaded(&self) -> bool {
        self.comments_loaded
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
                if let Some(list) = table.by_code.get(&table.arena, &code) {
                    exact = true;
                    for &i in list {
                        candidates.push((table.entries[i as usize].character, 0));
                    }
                }
            }
            if !exact {
                for table in &self.tables {
                    let mut keys: Vec<(&str, &[u32])> =
                        table.by_code.prefix(&table.arena, &code).collect();
                    keys.sort_by(|a, b| (a.0.len(), a.0).cmp(&(b.0.len(), b.0)));
                    for (_, list) in keys {
                        for &i in list {
                            candidates.push((table.entries[i as usize].character, 1));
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
                        || self.pinyin.contains_key(ch);
                    // 码表里没有的字也单独占一行（至少给出 U+ 码位），
                    // 绝不能落进拼音反查，否则会倒出所有拼音首字母相同的字。
                    candidates.push((ch, if known { 0 } else { 4 }));
                }
            } else {
                let plain = plain_pinyin(q);
                // 过滤后为空串意味着输入里没有任何拼音字母（纯符号等），
                // 空串会被 starts_with("") 命中全部拼音，必须提前返回。
                if !plain.is_empty() {
                    if let Some(chars) = self
                        .pinyin_index
                        .by_syllable
                        .get(&self.pinyin_index.arena, &plain)
                    {
                        for &ch in chars {
                            candidates.push((ch, 2));
                        }
                    } else {
                        let mut keys: Vec<(&str, &[char])> = self
                            .pinyin_index
                            .by_syllable
                            .prefix(&self.pinyin_index.arena, &plain)
                            .collect();
                        keys.sort_by(|a, b| (a.0.len(), a.0).cmp(&(b.0.len(), b.0)));
                        for (_, chars) in keys {
                            for &ch in chars {
                                candidates.push((ch, 3));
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

    fn build_row(&self, ch: char, rank: u8) -> ResultRow {        // 列数跟码表数一致（config.toml 里加一段就多一列）。
        let mut codes = vec![String::new(); self.tables.len()];
        let mut roots = vec![String::new(); self.tables.len()];
        let mut unicode = format!("U+{:04X}", ch as u32);

        for (i, table) in self.tables.iter().enumerate() {
            if let Some(list) = table.by_char.get(&ch) {
                codes[i] = list
                    .iter()
                    .map(|&j| table.arena.get(table.entries[j as usize].code))
                    .collect::<Vec<_>>()
                    .join(" / ");
                roots[i] = list
                    .iter()
                    .map(|&j| table.arena.get(table.entries[j as usize].roots))
                    .collect::<Vec<_>>()
                    .join(" / ");
                // 拆字库没有 Unicode 列，此时保留按字码位生成的 `U+XXXX`。
                if let Some(entry) = list
                    .first()
                    .map(|&j| table.entries[j as usize])
                    .filter(|e| !table.arena.get(e.unicode).trim().is_empty())
                {
                    unicode = table.arena.get(entry.unicode).to_owned();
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
                .get(ch)
                .map(|offs| {
                    offs.iter()
                        .map(|&off| self.pinyin.arena.get(off))
                        .collect::<Vec<_>>()
                        .join("、")
                })
                .unwrap_or_default(),
            unicode,
            codes,
            roots,
            fonts: self.fonts.clone(),
            matched: matched.to_string(),
        }
    }

    /// 注释模式要显示的行：按配置顺序把各份词库的命中摊平，最多 `limit` 条。
    ///
    /// 查法是「整串 → 编码 → 前缀」：
    /// - 输入 `apple` / `Apple` → 命中 `Apple` 那一条（原样优先，其次忽略大小写）；
    /// - 输入 `pingguo` → 走 code 索引命中「苹果」（词库声明了 code 列才有）；
    /// - 前面都没命中、且输入是拉丁字母/数字 → 取词条或编码以它开头的几条，
    ///   这样边打字边看释义也够用；
    /// - 输入是汉字（如 `的`）→ 词库里正好有「的」才命中，否则空。
    pub fn dict_hits(&self, input: &str, limit: usize, mode: crate::config::MatchMode) -> Vec<DictHit> {
        let q = input.trim();
        if q.is_empty() || limit == 0 {
            return Vec::new();
        }
        // 查询词只小写一次；词库侧的 `words_lower` / `codes_lower` 在加载时就存好了，
        // 整条扫描路径不再有条数级分配（原先每条都要 to_lowercase 两遍）。
        let ql = q.to_lowercase();

        // 候选键：(匹配等级, 词库顺序, 词条下标)。元组的自然序正是原来的排序规则：
        // 先质量，再词库顺序，再文件顺序（词库按权重排，靠前的更常用）。
        type Cand = (HitRank, usize, usize);
        let mut cands: Vec<Cand> = Vec::new();
        for (ti, t) in self.comments.iter().enumerate() {
            if !t.show || !t.error.is_empty() {
                continue;
            }
            for i in 0..t.items.len() {
                let mut best = HitRank::matches_lower(mode, t.words_lower(i), &ql);
                // 词条名不匹配时，再看编码（`pingguo` → 「苹果」）。
                if best.is_none() {
                    let code = t.codes_lower(i);
                    if !code.is_empty() {
                        best = HitRank::matches_lower(mode, code, &ql).map(|r| match r {
                            // 编码命中比词条名命中低一档，避免抢在词条前面。
                            HitRank::Exact => HitRank::Prefix,
                            other => other,
                        });
                    }
                }
                if let Some(rank) = best {
                    cands.push((rank, ti, i));
                }
            }
        }
        if cands.is_empty() {
            return Vec::new();
        }

        // top-k：原实现是「全排序 → 顺序归并 → 满 limit 行即停」，真正会参与归并的
        // 只是 key 不超过「第 limit 个不同词代表键」的那批候选。用容量 limit 的最大堆
        // 把这个上界（cutoff）找出来，就不必对整表排序。
        let cutoff = if cands.len() <= limit {
            // 候选还不够 limit 条，全部参与。
            (HitRank::Subsequence, usize::MAX, usize::MAX)
        } else {
            // 最大堆：堆顶是堆内最大的 key；新候选更小才换掉它，留下的就是最小的 limit 个。
            let mut heap: BinaryHeap<Cand> = BinaryHeap::new();
            // seen 借用预存的小写串，零分配。它只做保守去重：Unicode 小写相同但
            // eq_ignore_ascii_case 为假（如 CAFÉ / café）时会被当成同一个词，
            // 只会让 cutoff 偏大、多扫几条，归并阶段仍按原逻辑截断，结果不变。
            let mut seen: HashSet<&str> = HashSet::new();
            for &(rank, ti, i) in &cands {
                let wl = self.comments[ti].words_lower(i);
                if seen.contains(wl) {
                    continue;
                }
                if heap.len() < limit {
                    seen.insert(wl);
                    heap.push((rank, ti, i));
                } else if (rank, ti, i) < *heap.peek().unwrap() {
                    let old = heap.pop().unwrap();
                    seen.remove(self.comments[old.1].words_lower(old.2));
                    seen.insert(wl);
                    heap.push((rank, ti, i));
                }
            }
            if heap.len() < limit {
                (HitRank::Subsequence, usize::MAX, usize::MAX)
            } else {
                *heap.peek().unwrap()
            }
        };

        // 只留 cutoff 以内的候选并排序，规模约等于 limit 而不是整表。
        cands.retain(|c| *c <= cutoff);
        cands.sort_unstable();

        // 按词条归并：同一个词在多份词库里都有时，合成一条、各来源各占一块。
        let mut out: Vec<DictHit> = Vec::new();
        for (_, ti, i) in cands {
            if out.len() >= limit {
                break;
            }
            let t = &self.comments[ti];
            let word = t.display(i).to_owned();
            let text = t.text(i).to_owned();
            let code = t.code(i).to_owned();
            // 同一个词已有一条就并进去；否则新开一行。
            if let Some(p) = out.iter().position(|h| h.word.eq_ignore_ascii_case(&word)) {
                // 同一份词库、同一段释义只留一份（Aggies / aggies 这种重复）。
                let dup = out[p].froms.iter().any(|(f, tx)| *f == t.name && *tx == text);
                if !dup {
                    out[p].froms.push((t.name.clone(), text));
                }
                if out[p].code.is_empty() {
                    out[p].code = code;
                }
            } else {
                out.push(DictHit {
                    word,
                    code,
                    froms: vec![(t.name.clone(), text)],
                });
            }
        }
        out
    }}

/// 模糊匹配的质量等级，越小越靠前。
///
/// 用户选的「模糊」= 精确 > 开头 > 包含 > 子序列（按顺序跳字出现）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HitRank {
    /// 完全一样（`apple` → `Apple`）。
    Exact = 0,
    /// 以输入开头（`app` → `apple`）。
    Prefix = 1,
    /// 中间包含（`ple` → `apple`）。
    Contains = 2,
    /// 按顺序跳字出现（`ape` → `apple`）。
    Subsequence = 3,
}

impl HitRank {
    /// 一个候选词对查询词的匹配等级；不匹配返回 None。
    ///
    /// 全部按小写比较（`APPLE` 也能查到 `Apple`）。调用方若已持有小写串，
    /// 直接走 `of_lower` 省掉这里的两次分配。
    #[cfg(test)]
    pub fn of(word: &str, query: &str) -> Option<Self> {
        let w = word.to_lowercase();
        let q = query.to_lowercase();
        Self::of_lower(&w, &q)
    }

    /// 与 `of` 同语义，但要求两个入参已经是 Unicode 小写。
    /// 词库侧的小写在加载时就存好了（`CommentTable::words_lower`），
    /// 查询词由 `dict_hits` 小写一次，于是整条查询路径零分配。
    pub fn of_lower(w: &str, q: &str) -> Option<Self> {
        if q.is_empty() {
            return None;
        }
        if w == q {
            return Some(Self::Exact);
        }
        if w.starts_with(q) {
            return Some(Self::Prefix);
        }
        if w.contains(q) {
            return Some(Self::Contains);
        }
        // 子序列：查询词的每个字符按顺序出现即可（中间可以隔字）。
        let mut it = w.chars();
        for c in q.chars() {
            loop {
                match it.next() {
                    Some(x) if x == c => break,
                    Some(_) => continue,
                    None => return None,
                }
            }
        }
        Some(Self::Subsequence)
    }

    /// 按用户选的模式判定：`Exact` 只认完全一致、`Prefix` 认精确与开头、`Fuzzy` 全认。
    #[cfg(test)]
    pub fn matches(mode: crate::config::MatchMode, word: &str, query: &str) -> Option<Self> {
        let w = word.to_lowercase();
        let q = query.to_lowercase();
        Self::matches_lower(mode, &w, &q)
    }

    /// 与 `matches` 同语义，入参须已小写。
    pub fn matches_lower(
        mode: crate::config::MatchMode,
        w_lower: &str,
        q_lower: &str,
    ) -> Option<Self> {
        use crate::config::MatchMode;
        let rank = Self::of_lower(w_lower, q_lower)?;
        match mode {
            MatchMode::Exact if rank != Self::Exact => None,
            MatchMode::Prefix if rank > Self::Prefix => None,
            _ => Some(rank),
        }
    }
}
/// 注释模式的一行（引擎侧）：词条名 / 编码 / 各词库给的释义。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DictHit {
    pub word: String,
    pub code: String,
    /// (词库名, 释义)，按配置里的词库顺序。
    pub froms: Vec<(String, String)>,
}

fn load_schema(sc: &crate::config::SchemaConfig) -> (SchemaTable, Option<String>) {
    let path = crate::config::resolve_path(&sc.spelling_path);
    match fs::read_to_string(&path) {
        Ok(text) => {
            let table = parse_wubi(&text);
            let err = table
                .entries
                .is_empty()
                .then(|| format!("{}：码表为空（{}）", sc.column_name, path.display()));
            (table, err)
        }
        Err(e) => (
            SchemaTable::default(),
            Some(format!("{}：{e}（{}）", sc.column_name, path.display())),
        ),
    }
}

fn load_pinyin_file(path: &str) -> (PinyinTable, Option<String>) {
    let path = crate::config::resolve_path(path);
    match fs::read_to_string(&path) {
        Ok(text) => (parse_pinyin(&text), None),
        Err(e) => (
            PinyinTable::default(),
            Some(format!("拼音码表：{e}（{}）", path.display())),
        ),
    }
}

fn load_comment(cc: &crate::config::CommentConfig) -> (CommentTable, Option<String>) {
    let path = crate::config::resolve_path(&cc.path);
    let mut table = CommentTable {
        name: cc.name.clone(),
        show: cc.show,
        ..CommentTable::default()
    };
    let err = match fs::read_to_string(&path) {
        Ok(text) => {
            parse_dict_yaml(&text, &mut table);
            if table.error.is_empty() && table.items.is_empty() {
                table.error = format!("词库为空（{}）", path.display());
            }
            (!table.error.is_empty()).then(|| format!("{}：{}", cc.name, table.error))
        }
        Err(e) => {
            table.error = format!("读取失败：{e}（{}）", path.display());
            Some(format!("{}：{e}（{}）", cc.name, path.display()))
        }
    };
    (table, err)
}

fn common_chars() -> Vec<char> {
    "的一是在不了有和人这中大为上个国我以要他时来用们生到作地于出就分对成会可主发年动同工也能下过子说产种面而方后多定行学法所民得经十三之进着等部度家电力里如水化高自二理起小物现实加量都两体制机当使点从业本去把性好应开它合还因由其些然前外天政四日那社义事平形相全表间样与关各重新线内数正心反你明看原又么利比或但质气第向道命此变条只没结解问意建月公无系军很情者最立代想已通并提直题党程展五果料象员革位入常文总次品活设及管类"
        .chars()
        .collect()
}

fn parse_wubi(text: &str) -> SchemaTable {
    let est = text.bytes().filter(|b| *b == b'\n').count() / 2;
    let mut table = SchemaTable::default();
    table.arena.buf.reserve(text.len());
    table.entries.reserve(est);
    table.by_char.reserve(est);
    let mut by_code_items: Vec<(u32, u32)> = Vec::with_capacity(est / 2);
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        // 两种格式都收：
        //   标准码表 4 列——汉字 / 字根 / 编码 / U+XXXX；
        //   拆字库   3 列——汉字 / 字根 / 编码（形如 `rqyy→r`），没有 Unicode 列。
        // 3 列文件只按第一列汉字建索引，不参与编码反查（它的编码列不是纯码）。
        let mut cols = line.split('\t');
        let (Some(f0), Some(f1), Some(f2)) = (cols.next(), cols.next(), cols.next()) else {
            continue;
        };
        let Some(character) = f0.trim().chars().next() else {
            continue;
        };
        let code = f2.trim().to_ascii_lowercase();
        if code.is_empty() {
            continue;
        }
        let col4 = cols.next();
        let entry = EntryData {
            character,
            roots: table.arena.push(f1),
            code: table.arena.push(&code),
            // 缺 Unicode 列就留空，显示时用字本身的码位兜底（见 build_row）。
            unicode: col4.map(|s| table.arena.push(s.trim())).unwrap_or_default(),
        };
        let idx = table.entries.len() as u32;
        table.entries.push(entry);
        if col4.is_some() {
            // code 的字节已经压进 arena（EntryData.code），键直接复用它的偏移。
            by_code_items.push((entry.code, idx));
        }
        table.by_char.entry(character).or_default().push(idx);
    }
    table.by_code = FlatIndex::build(&table.arena, by_code_items);
    table
}

/// 解析 Rime 词库（`.dict.yaml`）的头部 `columns: [...]`，返回各列的含义与下标。
///
/// 规则（按用户要求）：`comment` 列**必须**有；`text`（字/词）与 `code`（编码）
/// **至少有一个**。列序完全按头部声明的来，不假设固定位置。
///
/// 返回 `(text 列下标, code 列下标, comment 列下标)`。缺 comment、或 text/code
/// 两个都没有时返回 `Err(原因)`，整份词库作废并在释义区显示原因。
fn parse_columns(header: &str) -> Result<(Option<usize>, Option<usize>, usize), String> {
    let mut cols: Vec<String> = Vec::new();
    // 头部可能是折行的 `columns:` 后面跟 `- text` 这类写法，也认单行 `[a, b, c]`。
    let mut in_columns = false;
    for line in header.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("columns:") {
            in_columns = true;
            let rest = rest.trim();
            if !rest.is_empty() {
                // 单行写法：columns: [text, code, weight, comment]
                push_cols(&mut cols, rest);
                in_columns = false;
            }
            continue;
        }
        if in_columns {
            // 块写法：后面若干行 `- text`
            if let Some(item) = t.strip_prefix('-') {
                let name = item.trim().trim_matches(['[', ']', '\'', '"']);
                if !name.is_empty() {
                    cols.push(name.to_ascii_lowercase());
                }
            } else {
                in_columns = false;
            }
        }
    }

    if cols.is_empty() {
        return Err("词库头部没写 columns，认不出哪一列是释义".into());
    }
    let find = |want: &str| cols.iter().position(|c| c == want);
    let text = find("text").or_else(|| find("word"));
    let code = find("code");
    let Some(comment) = find("comment") else {
        return Err(format!("词库缺 comment 列（columns: {}）", cols.join(", ")));
    };
    if text.is_none() && code.is_none() {
        return Err(format!("词库缺 text 与 code 列（columns: {}）", cols.join(", ")));
    }
    Ok((text, code, comment))
}

/// 把 `[text, code, weight, comment]` 或 `text, code` 拆成列名列表。
fn push_cols(cols: &mut Vec<String>, raw: &str) {
    for item in raw.trim().trim_matches(['[', ']']).split(',') {
        let name = item.trim().trim_matches(['[', ']', '\'', '"']);
        if !name.is_empty() {
            cols.push(name.to_ascii_lowercase());
        }
    }
}

/// 解析 Rime 词库（`.dict.yaml`）。
///
/// 开头那段 `--- … ...` 是 YAML 头部（`name` / `version` / `columns`），
/// 正文每行按 `columns` 声明的顺序用制表符分隔。
///
/// 取两列：**text**（字/词，原样、区分大小写）与 **code**（编码，统一小写），
/// 两边都预存小写串——查「苹果」和查「pingguo」都该命中同一条。释义取 **comment** 列。
/// text 没写但 code 有的词条，就拿 code 当词条显示（反过来同理）。
fn parse_dict_yaml(text: &str, table: &mut CommentTable) {
    table.arena.buf.reserve(text.len());
    // 先把头部与正文切开：`---` 与 `...` 之间是头部。
    let mut header = String::new();
    let mut body: Vec<&str> = Vec::new();
    let mut in_header = false;
    let mut seen_header = false;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed == "---" {
            in_header = true;
            seen_header = true;
            continue;
        }
        if trimmed == "..." {
            in_header = false;
            continue;
        }
        if in_header {
            header.push_str(line);
            header.push('\n');
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        body.push(line);
    }

    // 有些词库省掉了 `---`，只写 `name:` / `columns:` 然后直接 `...`。
    // 这种要先从头几行里把 columns 抠出来，再决定正文从哪一行起——
    // 否则会把整份当默认四列读，真正的释义被当成 code 列。
    if !seen_header {
        let mut cols_at: Option<usize> = None;
        let mut first_body = 0usize;
        let mut block_mode = false;
        for (i, raw) in body.iter().enumerate() {
            let t = raw.trim();
            if t == "..." {
                first_body = i + 1;
                break;
            }
            if let Some(rest) = t.strip_prefix("columns:") {
                cols_at = Some(i);
                block_mode = rest.trim().is_empty();
                header.push_str(raw);
                header.push('\n');
                continue;
            }
            // columns 之后连续的 `- name` 行也算头部。
            if cols_at.is_some() && block_mode {
                if t.starts_with('-') {
                    header.push_str(raw);
                    header.push('\n');
                    continue;
                }
                first_body = i;
                break;
            }
            if cols_at.is_none() && (t.starts_with("name:") || t.starts_with("version:")) {
                continue;
            }
            first_body = i;
            break;
        }
        body.drain(..first_body);
    }

    let (text_col, code_col, comment_col) = match parse_columns(&header) {
        Ok(v) => v,
        Err(e) => {
            table.error = e;
            return;
        }
    };

    for line in body {
        let fields: Vec<&str> = line.split('\t').collect();
        let get = |i: Option<usize>| {
            i.and_then(|i| fields.get(i))
                .map(|s| s.trim())
                .unwrap_or("")
        };
        let word = get(text_col);
        let code = get(code_col);
        // text 与 code 只要有内容就收；两个都空（权重行误入等）跳过。
        if word.is_empty() && code.is_empty() {
            continue;
        }
        // 显示用的词条名：优先 text，没有就退回 code。
        let display = if word.is_empty() { code } else { word };
        let comment = get(Some(comment_col));
        // 预存小写：查询时按条做 to_lowercase 曾是主要瓶颈（3.6 万条 × 每次查询）。
        // 绝大多数词条与编码本来就是小写，直接复用原串偏移，不再往池里塞第二份。
        let display_off = table.arena.push(display);
        let code_off = table.arena.push(code);
        let wl = display.to_lowercase();
        let cl = code.to_lowercase();
        let words_lower = if wl == display {
            display_off
        } else {
            table.arena.push(&wl)
        };
        let codes_lower = if cl == code {
            code_off
        } else {
            table.arena.push(&cl)
        };
        table.items.push(CommentItem {
            display: display_off,
            comment: table.arena.push(comment),
            code: code_off,
            words_lower,
            codes_lower,
        });
    }
}

fn parse_pinyin(text: &str) -> PinyinTable {
    let est = text.bytes().filter(|b| *b == b'\n').count() / 2;
    let mut table = PinyinTable::default();
    table.arena.buf.reserve(text.len() / 2);
    let mut items: Vec<(u32, u32)> = Vec::with_capacity(est);
    let mut buf = [0u8; 4];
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
        let key = table.arena.push(ch.encode_utf8(&mut buf));
        for py in pinyins.split(',') {
            let py = py.trim();
            if !py.is_empty() {
                items.push((key, table.arena.push(py)));
            }
        }
    }
    table.by_char = FlatIndex::build(&table.arena, items);
    table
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

    #[test]
    fn topk_dict_hits_matches_full_scan() {
        // 回归保护：top-k 的 cutoff 剪枝不得改变输出。用一份会触发堆路径的词库
        // （词条数 > limit），把结果与朴素全排序实现逐字段对比。
        fn naive(eng: &Engine, input: &str, limit: usize, mode: crate::config::MatchMode) -> Vec<DictHit> {
            if input.trim().is_empty() { return Vec::new(); }
            let q = input.trim();
            let mut cands: Vec<(HitRank, usize, usize)> = Vec::new();
            for (ti, t) in eng.comments.iter().enumerate() {
                if !t.show || !t.error.is_empty() { continue; }
                for i in 0..t.items.len() {
                    let mut best = HitRank::matches(mode, t.display(i), q);
                    if best.is_none() {
                        let code = t.code(i);
                        if !code.is_empty() {
                            best = HitRank::matches(mode, code, q).map(|r| match r {
                                HitRank::Exact => HitRank::Prefix,
                                other => other,
                            });
                        }
                    }
                    if let Some(rank) = best { cands.push((rank, ti, i)); }
                }
            }
            cands.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
            let mut out: Vec<DictHit> = Vec::new();
            for (_, ti, i) in cands {
                if out.len() >= limit { break; }
                let t = &eng.comments[ti];
                let word = t.display(i).to_owned();
                let text = t.text(i).to_owned();
                let code = t.code(i).to_owned();
                if let Some(p) = out.iter().position(|h| h.word.eq_ignore_ascii_case(&word)) {
                    let dup = out[p].froms.iter().any(|(f, tx)| *f == t.name && *tx == text);
                    if !dup { out[p].froms.push((t.name.clone(), text)); }
                    if out[p].code.is_empty() { out[p].code = code; }
                } else {
                    out.push(DictHit { word, code, froms: vec![(t.name.clone(), text)] });
                }
            }
            out
        }

        // 300 条：含大小写变体、重复词、编码列，确保命中数 > limit 走堆路径。
        let mut lines = String::from("---\nname: t\ncolumns: [text, code, comment]\n...\n");
        for i in 0..300 {
            let word = if i % 17 == 0 { format!("App{}", i) } else { format!("app{}", i) };
            let code = format!("ap{}", i);
            lines.push_str(&format!("{}\t{}\t释义{}\n", word, code, i));
        }
        let dict = temp_file("topk.dict.yaml", &lines);
        let mut cfg = Config::default();
        cfg.pinyin_path = temp_file("py_topk.txt", "U+5DE5: gONG\n").to_string_lossy().into_owned();
        cfg.schemas.truncate(1);
        cfg.schemas[0].spelling_path =
            temp_file("w86_topk.txt", "工\t字根\taaaa\tU+5DE5\n").to_string_lossy().into_owned();
        cfg.comments = vec![crate::config::CommentConfig {
            key: "comment_topk".into(),
            name: "测试词库".into(),
            path: dict.to_string_lossy().into_owned(),
            show: true,
        }];
        let mut engine = Engine::load(&cfg);
        engine.load_comments(&cfg);

        use crate::config::MatchMode;
        for mode in [MatchMode::Fuzzy, MatchMode::Prefix, MatchMode::Exact] {
            for q in ["app", "APP", "ap1", "p2", "app1"] {
                for limit in [1usize, 3, 20, 200] {
                    assert_eq!(
                        engine.dict_hits(q, limit, mode),
                        naive(&engine, q, limit, mode),
                        "q={q:?} limit={limit} mode={mode:?}"
                    );
                }
            }
        }
        let _ = std::fs::remove_dir_all(dict.parent().unwrap());
    }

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
        assert_eq!(table.entries.len(), 1);
        let idx = table.by_code.get(&table.arena, "aaaa").unwrap()[0] as usize;
        assert_eq!(table.entries[idx].character, '工');
        let ci = table.by_char[&'工'][0] as usize;
        assert_eq!(table.arena.get(table.entries[ci].code), "aaaa");
    }

    #[test]
    fn parses_three_column_chaizi() {
        // 拆字库只有三列（汉字 / 字根 / `编码→简码`），没有 Unicode：
        // 只按第一列汉字建索引，不参与编码反查。
        let table = parse_wubi("的\t白勹丶\t rqyy→r\n了\t了乛亅\tbnh→b\n");
        assert_eq!(table.entries.len(), 2);
        assert!(table.by_code.is_empty(), "3 列文件不应建编码索引");
        let ci = table.by_char[&'的'][0] as usize;
        assert_eq!(table.arena.get(table.entries[ci].code), "rqyy→r");
        assert_eq!(table.arena.get(table.entries[ci].unicode), "", "缺 Unicode 列时应留空");
    }

    #[test]
    fn three_column_lookup_by_hanzi_still_fills_codepoint() {
        // 3 列码表按汉字查得到，Unicode 用字本身的码位兜底，不能空着。
        let chaizi = temp_file("c26.txt", "的\t白勹丶\trqyy→r\n");
        let mut cfg = Config::default();
        // 只留一套码表，免得默认的另外几套读到项目里的真实数据干扰断言。
        cfg.schemas.truncate(1);
        cfg.schemas[0].spelling_path = chaizi.to_string_lossy().into_owned();
        let engine = Engine::load(&cfg);

        let rows = engine.search("的", 10);
        assert_eq!(rows[0].glyph, "的");
        assert_eq!(rows[0].codes[0], "rqyy→r");
        assert_eq!(rows[0].unicode, "U+7684");

        // 编码反查不应从 3 列码表命中。
        assert!(engine.search("rqyy", 10).is_empty());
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
    fn comment_table_reads_rime_dict_yaml() {
        // 头部 `--- … ...` 要跳过，正文四列按 columns 声明取。
        let yaml = "# 注释词库\n# encoding: utf-8\n---\nname: t\nversion: \"1\"\n\
                    columns: [text, code, weight, comment]\n...\n\
                    Apple\tapple\t700\tn.苹果\n\
                    app\tapp\t600\t应用\n\
                    AI agent\taa\t600\t\n\
                    的\tde\t10\t助词\n";
        let mut table = CommentTable::default();
        parse_dict_yaml(yaml, &mut table);
        assert_eq!(table.items.len(), 4, "头部那些行不该被当成词条");
        assert!(table.error.is_empty(), "{}", table.error);
        assert_eq!(table.display(0), "Apple");
        assert_eq!(table.text(0), "n.苹果");
        assert_eq!(table.text(2), "", "释义为空也要收词条");
        // 预存小写：apple 也能查到 Apple 那一条。
        assert_eq!(table.words_lower(0), "apple");
        assert_eq!(table.codes_lower(0), "apple");
        // 已是小写的串直接复用原偏移，含大写的才另存一份。
        assert_ne!(table.items[0].words_lower, table.items[0].display, "Apple 需另存小写");
        assert_eq!(table.items[0].codes_lower, table.items[0].code, "apple 应复用原偏移");
        assert_eq!(table.items[1].words_lower, table.items[1].display, "app 应复用原偏移");
        assert_eq!(table.items[1].codes_lower, table.items[1].code, "app 应复用原偏移");
    }

    #[test]
    fn columns_order_comes_from_header() {
        // 列序换了也要按名取：comment 在前、text 在后。
        let yaml = "---\ncolumns: [comment, code, text]\n...\n\
                    苹果的英文\tapple\tApple\n";
        let mut table = CommentTable::default();
        parse_dict_yaml(yaml, &mut table);
        assert!(table.error.is_empty(), "{}", table.error);
        assert_eq!(table.display(0), "Apple", "text 列才是词条名");
        assert_eq!(table.text(0), "苹果的英文", "comment 列才是释义");
        assert_eq!(table.code(0), "apple");
    }

    #[test]
    fn missing_comment_column_rejects_whole_dict() {
        // comment 列必须有：没有就整份作废，并在释义区说明原因。
        let yaml = "---\ncolumns: [text, code, weight]\n...\nApple\tapple\t700\n";
        let mut table = CommentTable::default();
        parse_dict_yaml(yaml, &mut table);
        assert!(table.items.is_empty());
        assert!(table.error.contains("comment"), "错误信息应点名 comment：{}", table.error);
    }

    #[test]
    fn text_or_code_alone_is_enough() {
        // text 与 code 任意一个都行：只有 text 的取 text，只有 code 的拿 code 当词条名。
        let only_text = "---\ncolumns: [text, weight, comment]\n...\n苹果\t700\tn.apple\n";
        let mut t1 = CommentTable::default();
        parse_dict_yaml(only_text, &mut t1);
        assert!(t1.error.is_empty(), "{}", t1.error);
        assert_eq!((t1.display(0), t1.text(0)), ("苹果", "n.apple"));
        assert_eq!(t1.code(0), "");

        let only_code = "---\ncolumns: [code, comment]\n...\npingguo\t苹果\n";
        let mut t2 = CommentTable::default();
        parse_dict_yaml(only_code, &mut t2);
        assert!(t2.error.is_empty(), "{}", t2.error);
        assert_eq!((t2.display(0), t2.text(0)), ("pingguo", "苹果"));
        assert_eq!(t2.codes_lower(0), "pingguo");

        // text / code 两个都没有：不合法。
        let neither = "---\ncolumns: [weight, comment]\n...\n700\tx\n";
        let mut t3 = CommentTable::default();
        parse_dict_yaml(neither, &mut t3);
        assert!(t3.error.contains("text"), "{}", t3.error);
    }

    #[test]
    fn fuzzy_ranks_exact_prefix_contains_subsequence() {
        use super::HitRank;
        assert_eq!(HitRank::of("Apple", "apple"), Some(HitRank::Exact));
        assert_eq!(HitRank::of("apple", "app"), Some(HitRank::Prefix));
        assert_eq!(HitRank::of("apple", "ple"), Some(HitRank::Contains));
        // 按顺序跳字出现：a…p…e
        assert_eq!(HitRank::of("apple", "ape"), Some(HitRank::Subsequence));
        // 顺序不对就不算命中。
        assert_eq!(HitRank::of("apple", "epa"), None);
        assert_eq!(HitRank::of("apple", ""), None);

        // 三种模式各自的门槛。
        use crate::config::MatchMode;
        assert_eq!(HitRank::matches(MatchMode::Exact, "apple", "app"), None);
        assert_eq!(HitRank::matches(MatchMode::Prefix, "apple", "app"), Some(HitRank::Prefix));
        assert_eq!(HitRank::matches(MatchMode::Prefix, "apple", "ple"), None);
        assert_eq!(
            HitRank::matches(MatchMode::Fuzzy, "apple", "ape"),
            Some(HitRank::Subsequence)
        );
    }

    #[test]
    fn fuzzy_results_sorted_by_quality() {
        // 「模糊」下四条都能命中 app 相关词，但要按 精确 > 开头 > 包含 > 子序列 排。
        let dict = temp_file(
            "fz.dict.yaml",
            "---\ncolumns: [text, comment]\n...\n\
             app\t精确\n\
             apple\t开头\n\
             xappx\t包含\n\
             a-p-p-x\t子序列\n",
        );
        let mut cfg = Config::default();
        cfg.pinyin_path = temp_file("py_fz.txt", "U+5DE5: gōng\n").to_string_lossy().into_owned();
        cfg.schemas.truncate(1);
        cfg.schemas[0].spelling_path =
            temp_file("w86_fz.txt", "工\t字根\taaaa\tU+5DE5\n").to_string_lossy().into_owned();
        cfg.comments = vec![crate::config::CommentConfig {
            key: "comment_fz".into(),
            name: "测试词库".into(),
            path: dict.to_string_lossy().into_owned(),
            show: true,
        }];
        let mut engine = Engine::load(&cfg);
        // 注释词库现在按需加载，测试里手动读一次。
        engine.load_comments(&cfg);

        let words: Vec<String> = engine
            .dict_hits("app", 10, crate::config::MatchMode::Fuzzy)
            .into_iter()
            .map(|h| h.word)
            .collect();
        assert_eq!(words[0], "app", "精确的最前");
        assert_eq!(words[1], "apple", "开头匹配第二");
        assert_eq!(words[2], "xappx", "包含匹配第三");
        assert_eq!(words[3], "a-p-p-x", "子序列最后");

        // 换成「精确」模式就只剩 app 一条。
        let exact = engine.dict_hits("app", 10, crate::config::MatchMode::Exact);
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].word, "app");

        let _ = std::fs::remove_dir_all(dict.parent().unwrap());
    }

    #[test]
    fn same_word_from_two_dicts_becomes_two_blocks() {
        // 同一个词在两份词库里都有：合成一条，`froms` 里各占一块（界面会换行分块显示）。
        let d1 = temp_file(
            "d1.dict.yaml",
            "---\ncolumns: [text, comment]\n...\n的\t助词，表示修饰关系\n",
        );
        let d2 = temp_file(
            "d2.dict.yaml",
            "---\ncolumns: [text, comment]\n...\n的\t定语的标志\n",
        );
        let mut cfg = Config::default();
        cfg.pinyin_path = temp_file("py_two.txt", "U+5DE5: gōng\n").to_string_lossy().into_owned();
        cfg.schemas.truncate(1);
        cfg.schemas[0].spelling_path =
            temp_file("w86_two.txt", "的\t字根\trqyy\tU+7684\n").to_string_lossy().into_owned();
        cfg.comments = vec![
            crate::config::CommentConfig {
                key: "comment_a".into(),
                name: "汉语字典".into(),
                path: d1.to_string_lossy().into_owned(),
                show: true,
            },
            crate::config::CommentConfig {
                key: "comment_b".into(),
                name: "词语词典".into(),
                path: d2.to_string_lossy().into_owned(),
                show: true,
            },
        ];
        let mut engine = Engine::load(&cfg);
        // 注释词库现在按需加载，测试里手动读一次。
        engine.load_comments(&cfg);
        let h = engine.dict_hits("的", 10, crate::config::MatchMode::Fuzzy);
        assert_eq!(h.len(), 1, "同一个词只占一行");
        assert_eq!(h[0].word, "的");
        assert_eq!(h[0].froms.len(), 2, "两个词库各一块");
        assert_eq!(h[0].froms[0].0, "汉语字典");
        assert_eq!(h[0].froms[1].0, "词语词典");
        assert_eq!(h[0].froms[1].1, "定语的标志");

        let _ = std::fs::remove_dir_all(d1.parent().unwrap());
    }

    #[test]
    fn header_without_leading_dashes_is_also_read() {
        // 真实词库（汉语字典）就是这种写法：没有 `---`，直接 name / columns / `...`。
        // 必须按 columns 读两列，别把释义错当成 code 列。
        let yaml = "# 注释\nname: hanyu\ncolumns:\n  - text\n  - comment\n...\n\
                    嗄\tá｜部首口·13画｜1.叹词\n阿\tā｜部首阝·7画\n";
        let mut table = CommentTable::default();
        parse_dict_yaml(yaml, &mut table);
        assert!(table.error.is_empty(), "{}", table.error);
        assert_eq!(table.items.len(), 2);
        assert_eq!(table.display(0), "嗄");
        assert_eq!(table.text(0), "á｜部首口·13画｜1.叹词", "第二列是 comment");
        assert!(
            (0..table.items.len()).all(|i| table.code(i).is_empty()),
            "没有 code 列就不该有编码"
        );
    }

    #[test]
    fn header_columns_may_be_a_block_list() {
        // YAML 块写法：columns: 后面跟若干 `- name` 行。
        let yaml = "---\nname: t\ncolumns:\n  - text\n  - code\n  - comment\n...\nApple\tapple\tn.苹果\n";
        let mut table = CommentTable::default();
        parse_dict_yaml(yaml, &mut table);
        assert!(table.error.is_empty(), "{}", table.error);
        assert_eq!(table.text(0), "n.苹果");
    }

    #[test]
    fn dict_hits_prefers_exact_then_prefix() {
        let dict = temp_file(
            "cmt.dict.yaml",
            "---\nname: t\ncolumns: [text, code, weight, comment]\n...\n\
             Apple\tapple\t700\tn.苹果\nApple Pie\tap\t500\tn.苹果派\n\
             app\tapp\t600\t应用\n",
        );
        let wubi = temp_file("w86_cmt.txt", "工\t字根\taaaa\tU+5DE5\n");
        let pinyin = temp_file("py_cmt.txt", "U+5DE5: gōng\n");
        let mut cfg = Config::default();
        cfg.pinyin_path = pinyin.to_string_lossy().into_owned();
        cfg.schemas.truncate(1);
        cfg.schemas[0].spelling_path = wubi.to_string_lossy().into_owned();
        cfg.comments = vec![crate::config::CommentConfig {
            key: "comment_en".into(),
            name: "英文主词库".into(),
            path: dict.to_string_lossy().into_owned(),
            show: true,
        }];
        let mut engine = Engine::load(&cfg);
        // 注释词库现在按需加载，测试里手动读一次。
        engine.load_comments(&cfg);

        // 整串命中排第一，其余同前缀的跟在后面。
        let h = engine.dict_hits("apple", 5, crate::config::MatchMode::Fuzzy);
        assert_eq!(h[0].word, "Apple");
        assert_eq!(h[0].froms, [("英文主词库".to_string(), "n.苹果".to_string())]);
        assert_eq!(h[0].code, "apple");
        assert_eq!(h.len(), 2, "apple 也是 Apple Pie 的前缀");

        // 大写输入命中同一条。
        assert_eq!(engine.dict_hits("APPLE", 5, crate::config::MatchMode::Fuzzy)[0].word, "Apple");

        // 编码反查：ap 是 Apple Pie 的编码。
        assert_eq!(engine.dict_hits("ap", 1, crate::config::MatchMode::Fuzzy).len(), 1);

        // 前缀兜底：app 命中 app / Apple / Apple Pie 三条。
        assert_eq!(engine.dict_hits("app", 5, crate::config::MatchMode::Fuzzy).len(), 3);
        assert_eq!(engine.dict_hits("app", 1, crate::config::MatchMode::Fuzzy).len(), 1, "limit 要生效");

        // 汉字输入、以及 show=false 都不给内容。
        assert!(engine.dict_hits("工", 5, crate::config::MatchMode::Fuzzy).is_empty());
        cfg.comments[0].show = false;
        let engine = Engine::load(&cfg);
        assert!(engine.dict_hits("apple", 5, crate::config::MatchMode::Fuzzy).is_empty());

        let _ = std::fs::remove_dir_all(dict.parent().unwrap());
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



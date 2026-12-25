# WindInput_Dict

一个用于 **五笔反查** 的小工具：输入五笔编码、汉字、拼音或 Unicode 码位，同屏并列列出汉字、拼音，以及多套五笔方案（默认 86 / 98 / 新世纪）的编码与拆字字根。

纯 Rust（edition 2024）+ [egui](https://crates.io/crates/egui) 0.38（[eframe](https://crates.io/crates/eframe)，glow/OpenGL 后端），无边框透明窗与全部控件自绘，单个 exe 约 **3.6 MB**，无运行库依赖；常驻工作集约 **90 MB**（字根模式）/ **96 MB**（注释模式）。

![主窗口](docs/主窗口.png)

## 功能

- **四种查法**
  - 五笔编码：输入字母，先精确匹配，无结果再按前缀匹配（如 `rqyy`、`rq`）
  - 汉字：直接粘贴/输入汉字，多字逐行展开（如 `的是`）
  - 拼音：全拼、带声调、ü/v 都认（如 `gong`、`gōng`、`lv`、`lǜ`），多音字列出全部读音
  - Unicode：`U+7684` / `u+7684`
- **同屏多方案并列**：一套码表一列，列名与列宽都从配置读，想加几套就加几段
- **拆字字根**：每列可配自己的 TTF 与字体家族，字根字形不串列；字根字体缺字时可勾选「字根字体回退」，改走界面字体 / 扩展区兜底
- **列可隐藏**：汉字列、拼音列、任意一套码表都能单独关掉，窗口宽度跟着变
- **两种查询模式**：点搜索框左侧图标（或按 `Ctrl+Tab`）在「字根查询 / 注释查询」之间切换。注释模式只显示两列——关键字、注释；同一词条的每份词库释义各占一块，以 `[词库名]`（棕橙 `#CD853F`）起头
- **三档匹配方式**：精确 / 开头 / 模糊（模糊 = 精确 > 开头 > 包含 > 按顺序跳字，如 `aple` → `apple`），字根与注释各自独立设置
- **空白查询显示常用字**，启动即可用
- **窗口置顶**：标题栏的图钉键一键开关，默认开，状态记进配置
- **可挂进清风输入法**：命令直通车把上次上屏的字当参数传入，一键反查（见下文）
- 深浅色主题切换，记住上次选择；界面字体可选（雅黑 / 等线 / 宋体 / 仿宋 / 黑体 / 楷体 / Segoe UI），也能直接指定字体文件
- 内置「帮助」窗口，只讲怎么用

![多行示例](docs/多行示例.png)

## 使用

启动后输入框已自动聚焦，直接打字，列表随输入实时刷新。

| 操作 | 说明 |
| --- | --- |
| 输入框内打字 | 实时查询 |
| `↑` / `↓` | 上下一条 |
| `PgUp` / `PgDn` | 翻一屏（一屏 = 当前显示行数） |
| 鼠标滚轮 | 一格翻一屏 |
| `Ctrl+Tab` | 在「字根查询」与「注释查询」之间切换 |
| **右键点列表行** | 复制该行：字根模式复制汉字 + 拼音 + 显示中的各方案编码与字根；注释模式每份词库一行 `词<Tab>[词库名]释义` |
| 点搜索框右侧 `✕` | 清空输入 |
| **点搜索框左侧图标** | 在「字根查询」与「注释查询」之间切换（图标跟着变：放大镜 / 书本） |
| 拖标题栏空白处 | 移动窗口 |
| `☰` 菜单 | 「浅色 / 深色」「界面设置」「反查设置」「注释设置」「帮助」 |
| 标题栏图钉键 | 开关窗口置顶（默认开，切换即写入配置） |
| `✕` 或 `Esc` | 退出程序（菜单展开时 `Esc` 只收起菜单） |

![菜单](docs/菜单.png)

也可带初始查询启动，方便做成快捷方式或命令行调用：

```bat
WindInput_Dict.exe 工          :: 位置参数直接当查询
WindInput_Dict.exe 在 人      :: 多个参数拼接成「在人」
WindInput_Dict.exe --query rqyy
```

### 在清风输入法里当「小词典」用（命令直通车）

把这段加到清风输入法的**命令直通车**里，即可把**上次上屏的字**作为参数传进来，直接查出它的三套五笔编码与字根：

```
$CC("小词典", proc.run("${USER_DATA}\Tools\清风小词典\WindInput_Dict.exe",last()))
```

- `$CC("菜单文字", 命令)`：加一条直通车命令，菜单里显示为「小词典」（前面可以再放个图标）
- `last()`：上次上屏的内容，会作为第一个位置参数传给 exe，程序启动即按它查询
- `${USER_DATA}`：清风输入法的用户数据目录，按你实际放置的路径改（也可换成绝对路径）

因为传进来的是位置参数，程序不会把 `--xxx` 开关当成查询；上屏多个字时按「多字逐行展开」处理。exe 所在目录记得一并放好 `config.toml` 和 `data\`（配置文件按 exe 目录定位）。

## 配置

配置写在 **exe 同目录的 `config.toml`**，改完启动生效；设置窗口里「应用」当前运行立即生效但不写盘，「保存并重载」会写回 `config.toml` 并立刻重载（列宽、显示、字体、码表、词库都不用重启）。若文件不存在，程序用内置默认值，在设置里改好保存即会生成 `config.toml`。

```toml
# 行数区间：结果少时窗口收到 min 行，多时到 max 行（1~10；不写时都按 3 行）
view_rows_min = 1
view_rows_max = 3
dark_mode = true
always_on_top = true
ui_font = 'msyh'          # msyh 雅黑 / deng 等线 / simsun 宋体 / fangsong 仿宋 / simhei 黑体 / simkai 楷体 / segoe
                          # 也可直接写字体文件路径：C:\路径\华文宋体.ttf，或 \data\华文宋体.ttf（相对程序目录）
# row_height = 48         # 字根模式实测行高，首帧自动校准后写回，勿手改

# 汉字列：width 列宽（30~2000），size 字号（10~28），show 是否显示这一列
[hanzi]
width = 60
size = 18
show = true

# 拼音列：path 拼音码表，width 列宽（30~2000），size 字号（10~28），show 是否显示这一列
[pinyin]
path = '\data\pinyin_map.txt'
width = 80
size = 12
show = true

# 注释模式：「关键字」列宽、「注释」列宽（0 = 按窗口自动吃满）、两列字号
# match 匹配方式：exact 精确 / prefix 开头 / fuzzy 模糊
[dict_ui]
keyword_width = 100
comment_width = 332
keyword_size = 15
comment_size = 15
match = 'fuzzy'

# 反查（字根模式）的匹配方式与字根字体回退
# fallback 为 true 时，字根列的字体链与汉字列一致，字根字体里没有的字走界面字体 / 扩展区兜底
[roots]
match = 'prefix'
fallback = false

# 一套码表 = 一个表，六个键：
# column_name 表头列名 / column_width 列宽（像素，40~400）/ show 是否显示这一列
# spelling_path 拆字码表 / font_path 字根字体 / font_family 字体家族名（空 = 从字体文件读取）
[wubi86]
column_name = '五笔86'
column_width = 100
show = true
spelling_path = '\data\wubi86_spelling.txt'
font_path = '\data\文楷字根.ttf'
font_family = '文楷字根'

# 注释词库：name 释义区显示的词库名，dict_path Rime 词库（.dict.yaml），show 是否显示
[comment_en]
name = '英文主词库'
dict_path = '\data\en_cn.dict.yaml'
show = true
```

（`[wubi98]` / `[wubi06]` 与 `[wubi86]` 同格式，默认路径分别是 `\data\98wb_spelling.txt`、`\data\06wb_spelling.txt`，完整示例见 `Releases/config.toml`。）

**注意：注释只能独占一行**，不要写在值的后面（`column_width = 100  # 列宽` 这种会解析失败，该键回落到默认值）。单引号里的内容按原样保存，反斜杠不用转义。数值越界会被钳到范围内，写坏则回落到默认值。

### 路径写法

- 绝对路径：`X:\Program\WindInput\data\pinyin_map.txt`
- **相对程序目录**：`\data\pinyin_map.txt`（开头反斜杠可省，正斜杠也认）→ `<exe 目录>\data\pinyin_map.txt`
- 支持 `..` 上层目录：`..\..\data\pinyin_map.txt` → 按 exe 目录逐级向上解析（适合 exe 放在 `Tools\清风小词典\` 而数据在上级的部署方式）
- 空串：视为未配置，程序会在提示里说明

### 增加一套码表 / 一列

在 `config.toml` 里复制一整段 `[wubi86]`，改成新表名（表名随意，不能重复），填好六个键即可；只填了部分键的，其余用默认值：

```toml
[wubi07]
column_name = '五笔07'
column_width = 90
show = true
spelling_path = '\data\07_spelling.txt'
font_path = '\data\文楷字根.ttf'
font_family = '文楷字根'
```

判定规则：段里只要出现 `column_name` / `column_width` / `spelling_path` / `font_path` / `font_family` 这五个键之一，就当作一套码表（`show` 只管显隐，不参与判定）；其它段会被忽略，因此配置里可以放自己的注释段。旧版扁平写法（`view_rows`、`pinyin_path`、`wubi86_path`、`font86_path` 等）仍兼容。

### 增加一套注释词库

注释词库用 Rime 的 `.dict.yaml`（本仓库 `Releases/data/en_cn.dict.yaml` 来自清风输入法词库）。每份词库占一个表，三个键：

```toml
[comment_en]
name = '英文主词库'              # 释义区的词库名（多份词库时用来区分）
dict_path = '\data\en_cn.dict.yaml'
show = true
```

**列由词库头部的 `columns:` 决定**，列序随意调换都认：

- `comment` —— 释义，**必须有**；缺了这一列整份词库作废，提示里会说明原因
- `text` —— 字/词，`code` —— 编码，**这两个有任意一个就行**
  - 只有 `text`：只能按词查；只有 `code`：只能按编码查，且第一列显示的就是编码本身
  - 两个都有：两边都能查，第一列显示 `text`（主）+ `code`（下面的灰色小字）

判定规则：段里出现 `dict_path` / `dict_name` 就按词库收，不会误当成码表多出一列。想加第二份词库就复制一段换个表名，词库数量不限；「注释设置」窗里也能直接添加 / 删除词库。

查询顺序是「整串 → 编码 → 前缀」：先找完全相同的词（`apple` / `Apple` 都算），再按编码找，都没命中才列以它开头的若干条。只有大小写不同、释义也相同的重复词条（如 `Aggies` / `aggies`）会自动去重。

**同一个词在多份词库里都有时，合成一行显示**：每一份词库的释义各占一块，块以 `[词库名]`（棕橙色 `#CD853F`）起头，换一份词库就换行。同一份词库里同一个词有多条不同释义（如「裞」有两条）也照样各占一块。

### 命令行参数

**第一个参数是要查的词，第二个参数是打开的界面。**

```
WindInput_Dict.exe                  反查模式，空查询
WindInput_Dict.exe apple            反查模式，直接查 apple
WindInput_Dict.exe apple DICT       注释模式，直接查 apple
WindInput_Dict.exe DICT             只开注释模式，不查词（不分大小写）
```

第二个参数写 `roots` 也认，等于明确指定反查。第二个位置参数不是模式词时，所有位置参数按顺序直接拼成查询词（如 `在 人` → `在人`）。老写法 `--query 词`、`--mode dict` 仍然可用。

程序按段在文件里的**出现顺序**成列，窗口宽度自动按显示中的列宽之和重算：

```
窗口宽 = 左内边距 8 + 显示的汉字列 + 显示的拼音列 + 各套显示中的码表列宽之和（右内边距 0）
```

三个设置窗都支持逐项编辑，按钮行为一致——「取消」丢弃，「应用」只让本次运行生效，「保存并重载」写回 `config.toml` 并立即重载：

- **界面设置**（菜单 ▤）：界面字体（下拉预设，或选「自定义」直接挑字体文件）、最小 / 最大行数（1~10）
- **反查设置**（菜单 ⚙，旧称路径设置）：匹配方式、汉字 / 拼音的字号、列宽与显示，每套码表的列名 / 列宽 / 显示 / 字根文件 / 字根字体；可「＋ 添加字根」或逐条「删除」；底栏可勾「字根字体回退」
- **注释设置**（菜单 📖）：匹配方式、关键字 / 注释的字号与列宽，以及每份词库的词库名 / 路径 / 显示；可「＋ 添加词库」或逐条「删除」（词库多于 3 份时卡片区内部滚动）
  - 窗口宽度 = 左右内边距 + 关键字列宽 + 注释列宽，**改列宽窗口就跟着变宽变窄**
  - 注释模式的高度随滚动**逐屏调整**：滚到哪一屏，窗口就长/缩到那一屏的实际高度，底边固定

匹配方式三档：**精确匹配**（只认完全一致）、**开头匹配**（精确 + 以它开头）、**模糊匹配**（再加包含与按顺序跳字，按这四档质量排序）。字根模式默认「开头」、注释模式默认「模糊」，存在 `config.toml` 的 `[roots]` / `[dict_ui]` 段里。

![界面设置](docs/界面设置.png)

![反查设置](docs/路径设置.png)

## 帮助窗口

`☰` → 「帮助」打开独立窗口，正文只讲操作：检索、两种查询模式、看结果、翻页、复制、窗口与标题栏、设置、命令行参数，末尾附清风直通车的接法。`Esc` 只关帮助窗口，不会退出程序。

![帮助](docs/帮助.png)

## 数据文件格式

拆字码表（Tab 分隔；`#` 开头为注释），支持两种列数：

```
# 4 列：字 / 字根 / 编码 / U+码位（参与编码反查，也能按汉字查）
工	工	aaaa	U+5DE5

# 3 列：字 / 字根 / 编码（如 rqyy→r），没有 Unicode 列
# 这种库只按第一列汉字查，不参与编码反查；Unicode 用字本身的码位兜底
的	白勹丶	rqyy→r
```

拼音码表：

```
U+5DE5: gōng,gong  # 工
```

一行一个码位，`#` 后是注释；多音字按常用频率排序，用英文逗号分隔。

注释词库：Rime `.dict.yaml`，头部用 `columns: [text, code, weight, comment]` 声明列序，数据行按列序以 Tab 分隔；`comment` 列必须有，`text` / `code` 至少一个（详见上文「增加一套注释词库」）。

## 构建

需要 Rust 稳定版工具链（**edition 2024**，Rust 1.85 及以上；本机实测 rustc 1.100.1）。本机用的是 `x86_64-pc-windows-gnu`，MSVC 工具链同样可以编（GitHub Actions 即 windows-latest MSVC + msys2 提供的 `windres`）。

```bash
cargo build --release
```

产物：`target/release/WindInput_Dict.exe`，拷到任意目录，旁边放 `config.toml` 与 `data\` 即可运行。

体积优化已在 `Cargo.toml` 中做好（约 4.5 MB → 3.6 MB）：

- `eframe` 关闭默认特性，只留 `glow` + `clipboard`——默认那套会带 wgpu、内置字体和 wayland/x11；也不开 `system_fonts`（它会在启动时枚举并映射全部系统字体），扩展区与 emoji 改由 `src/fonts.rs` 的 `LazyFallbackFonts` 按需映射
- `rfd` 同样关默认特性（xdg/wayland 只在 Linux 生效）
- `opt-level = "z"`（改 `"s"` 反而大 390 KB）+ `lto` + `codegen-units = 1` + `strip` + `panic = "abort"`

再往后只剩两条路：UPX 压缩（可到 1.3 MB，代价是杀软启发式误报）与 nightly 的 `-Zbuild-std` + `panic_immediate_abort`（约再省 200 KB）。框架本身的大头是 egui 0.38 的 `vello_cpu`（CPU 光栅器）、`harfrust`（文本整形）、`skrifa`/`read-fonts`（字体解析），这三个是 epaint 的硬依赖，没有 feature 能关。

### 内存优化

字体与数据都不再整份拷进堆，实测（Windows 10，启动 5 秒稳态）：

| 版本 | 字根模式 WS / 私有 | 注释模式 WS / 私有 |
| --- | --- | --- |
| 旧版（字体整文件读入 + 分散 `String` 索引） | 205.5 / 175.8 MB | 243.5 / 221.2 MB |
| 当前 | 90.5 / 59.9 MB | 95.6 / 66.4 MB |

- **字体只读 mmap**：`src/fonts.rs` 用 `memmap2::Mmap` 映射界面字体与字根字体，只有实际访问到的字形页才计入工作集；`skrifa` 查 `cmap` 配合 `LazyFallbackFonts`，CJK 扩展区与 emoji 字体在真正遇到字符时才映射。同一 `(路径, 字体序号)` 在进程内缓存同一个 `Arc<FontData>`，设置窗反复「应用 / 保存并重载」不会逐字节扫 18.8 MB 的 `msyh.ttc` 或重建字形图集
- **字符串池 + 扁平索引**：`src/engine.rs` 的 `StringArena` 把短字符串 NUL 分隔压进连续缓冲，`FlatIndex<V>` 按 key 字典序排好偏移、值统一摊平；精确查找二分、前缀查找 `partition_point`。`SchemaTable.by_code` 的键直接复用 `EntryData.code` 的池偏移；拼音表与拼音反查索引同样扁平化，消除原先 6.5 万个编码键、1.8 万个拼音字符各自的两层堆分配
- **词库小写串去重**：`words_lower` / `codes_lower` 与原文相同时复用原偏移，含大写的词条才另存一份小写串
- 其余约 90 MB WS / 58 MB 私有是 egui + glow/OpenGL + Windows 运行时的固定底盘（其中 Intel OpenGL 驱动的文件映射约 14.8 MB）；三套码表加拼音表常驻约 1 MB，注释词库约 6~7 MB

## 测试

```bash
cargo test        # 61 项
```

覆盖配置解析 / 回落 / 钳制、路径解析、码表与 Rime 词库解析、拼音归一、模糊匹配与排序、界面字体选择、启动参数解析、弹窗定位与布局。

`tools/` 下是开发期的 Windows UI 自动化校验脚本（Python + ctypes，找窗口、模拟鼠标键盘、抓屏），与运行时无关；需先自行 build 出 exe，再按各脚本开头的用法手动运行（如 `python tools/key_check.py <exe路径>`）。`tools/shots_v1.py` 是最早给 v1.0 拍 README 截图的脚本，菜单与窗口结构已变，重拍前需按当前界面调整坐标。

## 目录结构

```
WindInput_Dict/
├─ Releases/                   # 发布单元：整个目录拷走即可运行
│  ├─ WindInput_Dict.exe
│  ├─ config.toml              # 配置（按 exe 目录定位）
│  ├─ data/                    # 码表、拼音表、注释词库、字根字体
│  │  ├─ wubi86_spelling.txt
│  │  ├─ 98wb_spelling.txt
│  │  ├─ 06wb_spelling.txt
│  │  ├─ pinyin_map.txt
│  │  ├─ en_cn.dict.yaml       # Rime 注释词库
│  │  └─ 文楷字根.ttf
├─ dist/                       # 历史发布 zip 归档（本地保留，不进仓库）
├─ docs/                       # README 引用的截图
│  └─ _archive/                # 开发期过程截图（不进仓库）
├─ tools/                      # 开发期 UI 校验脚本
├─ .github/workflows/release.yml  # 打 v* tag 自动构建并发布 GitHub Release
├─ build.rs                    # 把 📚 图标写进 exe 资源（windres）
├─ Cargo.toml / Cargo.lock
└─ src/
   ├─ main.rs                  # 窗口、标题栏、列表、设置/帮助窗口、交互
   ├─ config.rs                # config.toml 解析/生成、路径解析
   ├─ engine.rs                # 码表/拼音/词库加载、字符串池与扁平索引、查询
   ├─ fonts.rs                 # 字体只读 mmap、缓存与按需回退注册
   ├─ win_edge.rs              # 去掉无边框窗顶部那 1px 非客户区
   ├─ icon_data.rs             # 📚 图标：解码内嵌 PNG 供窗口图标用
   └─ book.png                 # 📚 图标源图（256×256，约 15KB）
```

## 发布

程序图标（📚）由 `build.rs` 用 windres 写进 exe 资源，构建时需 PATH 里有 `windres`（本机在 `D:\CodeBuddy\toolchains\mingw\mingw64\bin`）。

打 `v*` 标签推送后，GitHub Actions 会自动构建、校验图标资源节已嵌入、打包 `Releases/` 并发布到 Release：

```bash
git tag v1.4.3
git push origin v1.4.3
```

CI 用 msys2 装 `windres` + `gcc`，产物为 `WindInput_Dict_v1.4.3.zip`（根目录 exe + config.toml + data/）。也可本地打包：`cargo build --release` 后把 `target/release/WindInput_Dict.exe` 拷进 `Releases/`，压缩整个目录即可。

## 已知限制

- 只在 Windows 上验证（自绘无边框窗 + winit/OpenGL）
- 字根模式单次查询最多返回 500 行
- 注释模式单次最多取 200 条结果，每屏最多 8 行；同一条最多显示 6 份词库释义，单块释义最多 12 行 / 240 像素，超出截断
- 码表与拼音表在启动时全量解析进字符串池与扁平索引，启动耗时随码表体积增长（当前三套码表合计约 2.7 MB，解析后常驻约 1 MB；注释词库在后台线程加载，约 6~7 MB）
- 列表不支持拖选复制，复制请用右键
- 「帮助」窗口里按 `Esc` 只关自身；程序退出请用标题栏 `✕` 或在主窗口按 `Esc`

# WindInput_Dict

一个用于 **五笔反查** 的小工具：输入五笔编码、汉字、拼音或 Unicode 码位，同屏并列列出汉字、拼音，以及多套五笔方案（默认 86 / 98 / 新世纪）的编码与拆字字根。

纯 Rust + [windui](https://crates.io/crates/windui) 0.39.1（Direct2D 后端），单个 exe 约 **1.5 MB**，无运行库依赖。

![主窗口](docs/主窗口.png)

## 功能

- **四种查法**
  - 五笔编码：输入字母，先精确匹配，无结果再按前缀匹配（如 `rqyy`、`rq`）
  - 汉字：直接粘贴/输入汉字，多字逐行展开（如 `的是`）
  - 拼音：全拼、带声调、ü/v 都认（如 `gong`、`gōng`、`lv`、`lǜ`），多音字列出全部读音
  - Unicode：`U+7684` / `u+7684`
- **同屏多方案并列**：一套码表一列，列名与列宽都从配置读，想加几套就加几段
- **拆字字根**：每列可配自己的 TTF 与字体家族，字根字形不串列
- **空白查询显示常用字**，启动即可用
- **可挂进清风输入法**：命令直通车把上次上屏的字当参数传入，一键反查（见下文）
- 深浅色主题切换，记住上次选择

![多行示例](docs/多行示例.png)

## 使用

启动后输入框已自动聚焦，直接打字、回车查询；列表随输入实时刷新。

| 操作 | 说明 |
| --- | --- |
| 输入框内打字 | 实时查询 |
| `↑` / `↓` | 上下滚一行 |
| `PgUp` / `PgDn` | 翻一屏（一屏 = `view_rows` 行） |
| 鼠标滚轮 | 一格滚一屏；停手后自动吸附到整行，不会停在半行 |
| 左键点列表行 | 仅收回焦点到输入框（不复制） |
| **右键点列表行 → 复制** | 复制该行的汉字 + 拼音 + 各方案编码与字根 |
| `☰` 菜单 | 「设置」「帮助」（简要使用说明，含清风直通车配置）「切换深色 / 浅色」 |

也可带初始查询启动，方便做成快捷方式或命令行调用：

```bat
WindInput_Dict.exe 工          :: 位置参数直接当查询
WindInput_Dict.exe 在 人      :: 多个参数拼接
WindInput_Dict.exe --query rqyy
```

### 在清风输入法里当「小词典」用（命令直通车）

把这段加到清风输入法的**命令直通车**里，即可把**上次上屏的字**作为参数传进来，直接查出它的三套五笔编码与字根：

```
$CC("📕 小词典", proc.run("${USER_DATA}\Tools\清风小字典\WindInput_Dict.exe",last()))
```

- `$CC("菜单文字", 命令)`：加一条直通车命令，菜单里显示为「📕 小词典」
- `last()`：上次上屏的内容，会作为第一个位置参数传给 exe，程序启动即按它查询
- `${USER_DATA}`：清风输入法的用户数据目录，按你实际放置的路径改（也可换成绝对路径）

因为传进来的是位置参数，程序不会把 `--xxx` 开关当成查询；上屏多个字时按「多字逐行展开」处理。exe 所在目录记得一并放好 `config.toml` 和 `data\`（配置文件按 exe 目录定位）。

## 配置

配置写在 **exe 同目录的 `config.toml`**，改完启动生效；设置窗口保存后立即重载（列名、列宽、字体变更重启窗口后生效）。若文件不存在，程序用内置默认值（指向 `X:\Program\WindInput\data\...` 的原始码表路径），在设置里改好保存即会生成 `config.toml`。

```toml
# 主窗结果区显示几行（1~10，默认 3），窗口高度按它算
view_rows = 3
pinyin_path = '\data\pinyin_map.txt'
dark_mode = true

# 一套码表 = 一个表，五个键：
# column_name 表头列名 / column_width 列宽（像素，40~400）
# spelling_path 拆字码表 / font_path 字根字体（空 = 界面默认字体）/ font_family 字体家族名
[wubi86]
column_name = '五笔86'
column_width = 100
spelling_path = '\data\wubi86_spelling.txt'
font_path = '\data\文楷字根.ttf'
font_family = '文楷字根'
```

**注意：注释只能独占一行**，不要写在值的后面（`column_width = 100  # 列宽` 这种会解析失败，该键回落到默认值）。单引号里的内容按原样保存，反斜杠不用转义。

### 路径写法

- 绝对路径：`X:\Program\WindInput\data\pinyin_map.txt`
- **相对程序目录**：`\data\pinyin_map.txt`（开头反斜杠可省，正斜杠也认）→ `<exe 目录>\data\pinyin_map.txt`
- 空串：视为未配置，程序会在状态栏提示

### 增加一套码表 / 一列

在 `config.toml` 里复制一整段 `[wubi86]`，改成新表名（表名随意，不能重复），填好五个键即可：

```toml
[wubi07]
column_name = '五笔07'
column_width = 90
spelling_path = '\data\07_spelling.txt'
font_path = '\data\文楷字根.ttf'
font_family = '文楷字根'
```

程序按段在文件里的**出现顺序**成列，窗口宽度自动按 `列宽之和` 重算：

```
窗口宽 = 左右内边距 20 + 汉字列 60 + 拼音列 84 + 间隔 8 + 各列宽之和 + 滚动条余量 6
```

判定规则：段里只要出现上述五个键中的一个，就当作一套码表，没写的键用默认值；其它段会被忽略，因此配置里可以放自己的注释段。旧版扁平写法（`wubi86_path`、`font86_path`、`font86_family` 等）仍兼容。

设置窗口也支持逐项编辑（含列名、列宽、三个路径、字体家族），保存时写回 `config.toml`。

![设置窗口](docs/设置窗口.png)

## 数据文件格式

拆字码表（Tab 分隔，4 列；`#` 开头为注释）：

```
字 <TAB> 字根 <TAB> 编码 <TAB> U+码位
工	工	aaaa	U+5DE5
```

拼音码表：

```
U+5DE5: gōng,gong  # 工
```

一行一个码位，`#` 后是注释；多音字按常用频率排序，用英文逗号分隔。

## 构建

需要 Rust 稳定版工具链（edition 2021）与 Windows 的 MSVC 编译环境。

```bash
cargo build --release
```

产物：`target/release/WindInput_Dict.exe`，拷到任意目录，旁边放 `config.toml` 与 `data\` 即可运行。

体积优化已在 `Cargo.toml` 中做好（约 2.74 MB → 1.5 MB）：

- `windui` 关闭默认 features，只留 `d2d`（去掉 SVG 解析与 Wayland）
- `panic = "abort"`（去栈展开表）
- `opt-level = "z"` + `lto` + `codegen-units = 1` + `strip`

## 测试

```bash
cargo test        # 21 项：配置解析/回落/钳制、码表解析、拼音归一、四种查询
```

`tools/` 下是开发期的 Windows UI 自动化校验脚本（Python + ctypes，`PostMessage` / `PrintWindow`），与运行时无关：

| 脚本 | 用途 |
| --- | --- |
| `shot_settings.py` | 按标题找窗口并截图 |
| `key_check.py` | 方向键 / 翻页像素级校验 |
| `wheel_check.py` | 滚轮一格滚几行 |
| `notch_check.py` | 吸附是否落在整行 |
| `rows_check.py` | 改 `view_rows` 后窗口高度 |
| `width_ui_check.py` | 设置里改列宽能否落盘并让窗口变宽 |
| `config_check.py` | 配置读写往返校验 |

## 目录结构

```
WindInput_Dict/
├─ WindInput_Dict.exe
├─ config.toml
├─ data/                       # 码表、拼音表、字根字体
│  ├─ wubi86_spelling.txt
│  ├─ 98wb_spelling.txt
│  ├─ 06wb_spelling.txt
│  ├─ pinyin_map.txt
│  └─ 文楷字根.ttf
├─ docs/                       # 截图
├─ tools/                      # 开发期 UI 校验脚本
└─ src/
   ├─ main.rs                  # 窗口、布局、交互、事件
   ├─ config.rs                # config.toml 解析/生成、路径解析
   └─ engine.rs                # 码表加载、拼音索引、查询
```

## 已知限制

- 只在 Windows 上验证（依赖 windui 的 d2d 后端与自绘无边框窗口）
- 单次查询最多返回 200 行
- 码表与拼音表全量读入内存，启动耗时随码表体积增长（当前三套码表合计约 2.7 MB）
- 列表不支持拖选复制，复制请用右键菜单

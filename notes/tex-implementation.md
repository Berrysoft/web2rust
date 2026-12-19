# TeX 里程碑：迁移记录与验证

本文记录把 Knuth 的 raw `tex.web` 接入 web2rust 的实现、`changes/tex.ch` 的取舍，
以及对照 TeX Live 2026 `tex.exe` 的验证结果。参考探测与 Pascal 子集分析见
[`tex-reference.md`](tex-reference.md)、[`tex-pascal-subset.md`](tex-pascal-subset.md)。

> **2026-12 动态容量更新**：`changes/tex.ch` 现有 64 个 hunk。在 e-TeX 共享
> 宿主适配之外，新增运行时容量配置：`main_memory=250000`、`max_strings=15000`、
> `pool_size=200000`、`font_mem_size=100000`、`font_max`（≤255）、栈/trie/
> `dvi_buf_size=16384` 等默认值对齐 TL，可由 `texmf.cnf`/`WEB2RUST_CAP_*`
> 覆盖；29 位 halfword 支持更大的主内存。当前生成物为 `build/tex.p`
> 361,485 B、`build/tex.pool` 25,928 B、`targets/tex/src/tex.rs` 1,854,205 B；
> `cargo test -p tex` 的 7 个测试全部通过（新增环境变量容量覆盖测试）。
> 大文档 DVI 现为 2,832,168 B，与 TL 仅差时间戳。详见
> [`dynamic-capacity.md`](dynamic-capacity.md)。
> 本文下面关于旧哈希、文件大小和“33 个 hunk / 未提高字符串容量”的记载保留为
> 当时里程碑的记录；当前细节见 [`etex-implementation.md`](etex-implementation.md)
>、[`dynamic-capacity.md`](dynamic-capacity.md) 与仓库 `README.md`。

## 结果概览

- raw `sources/tex.web`（1,031,999 B，SHA-256 `c62ab513…`）经 Rust TANGLE +
  本仓库 `changes/tex.ch` 生成 `build/tex.p`（358,466 B）与 `build/tex.pool`
  （25,910 B）。**同一输入用 TeX Live 2026 `tangle.exe` 生成的 `.p`/`.pool`
  与 Rust TANGLE 输出逐字节相同**。
- `web2rust compile --program-name tex --target tex --unchecked-index` 把
  `build/tex.p` 编译成 `targets/tex/src/tex.rs`（1,840,867 B，第六轮通用版），
  `cargo build -p tex` 得到 Rust 的 `tex.exe`（Windows release 879,616 B；
  `unsafe` 仅限带 `SAFETY` 注释的 variant-record overlay 访问器与显式
  `--unchecked-index` 生成的数组索引 helper，后者另有 debug `debug_assert`；
  其余为 safe Rust）。
- 能构建并加载 **plain format**（50 个 Computer Modern 字体、14 个 hyphenation
  exception、trie 6075/181 ops）：`\hello\bye` 生成的 `hello.dvi`（216 B）在
  `-output-comment=FIXTURE-COMMENT` 下与参考 **逐字节相同**；默认输出注释的
  DVI 也与参考唯一差异是时间戳。
- **TRIP** 两阶段都跑通：stage 1 `--progname=initex --ini`（stdin `trip1.in`）
  退出码 1 并写出格式；stage 2 `--progname=tex`（stdin `trip2.in`）退出码 1，
  输出 `trip.dvi` 2920 B、`trip.log` 7306 行、`tripos.tex` 59 B、
  `8terminal.tex` 0 B。`trip.dvi` 除 10 个 preamble 时间戳字节外与参考逐字节相同；
  `tripos.tex`、`8terminal.tex` 逐字节相同；日志/stdout 除 web2rust 身份 banner、
  TeX Live 专属 TeXk 提示与内存/字符串统计行外全部相同。
- `cargo test --workspace`：**76 个测试通过**（原 66 + variant union 1 +
  TeX 6 个差异测试 + 第六轮数组/索引/写循环回归 3 个）；`cargo check --workspace --all-targets` 无警告；
  `cargo clippy --workspace --all-targets -- -D warnings` 无警告。

## 编译链路

```
sources/tex.web + changes/tex.ch
        │  Rust TANGLE（或 TeX Live tangle.exe，产物逐字节相同）
        ▼
build/tex.p ──web2rust parse──▶ build/tex.ast（紧凑 AST 快照）
        │  web2rust compile --program-name tex --target tex
        ▼
targets/tex/src/tex.rs + web2rust-runtime ──▶ target/debug/tex.exe
```

一键重建：

```powershell
pwsh -File scripts/regenerate-tex.ps1
# 可选：用 TeX Live 的 tangle.exe 作为 bootstrap driver
pwsh -File scripts/regenerate-tex.ps1 -Tangle C:\texlive\2026\bin\windows\tangle.exe
```

`build/tex.p`/`build/tex.pool`/`build/tex.ast` 是 ignored 的中间文件；重建脚本同时
生成保留的 `crates/web2rust-runtime/src/tex_pool.rs`（`TEX.POOL` 字节表），供无工作
目录 pool 的 CLI 启动内嵌兜底。改 change file 后要重跑脚本并 `cargo build -p tex`。

## 编译器扩展

为了覆盖 raw `tex.web`，Pascal 前端、语义分析、代码生成和 runtime 做了以下扩展
（都保持原有 Tangle/Weave/POOLtype 目标回归通过）：

### 前端与 AST

- `real` 类型与浮点字面量（`TokenKind::Real`、`ExprKind::Real`、`Type::Real`，
  Rust 侧 `f64`）；支持混合算术、`/`、比较、一元负号、`abs`/`round`/`odd`。
- **variant record**（`case [tag:] tag_type of ...`）：parser/AST/dump 支持固定字段
  与变体字段重叠布局；第五轮起 codegen 为每个 variant record 生成 `#[repr(C)]`
  带字段 arm 的 `union Rec_Data`，外层 `struct Rec { inner: UnsafeCell<Rec_Data> }`，
  以及直接 typed 的 `get_*/set_*` 访问器（`UnsafeCell` 允许 `&self` 写入；每个
  `unsafe` 块有 `SAFETY` 注释说明有效性与无引用逃逸）和 `from_bytes/to_bytes`；
  支持 `hh.lh`、`qqqq.b0` 这类展平字段访问。自然对齐可精确匹配 Pascal 布局时 arm
  用 `#[repr(C)]`，需要去 padding 时自动退为 `#[repr(C, packed)]`；variant record
  仍是 `Clone` 但不是 `Copy`。见 [`performance.md`](performance.md) 第 11 节。
- 普通 `record` 也生成按字段宽度小端布局的 `to_bytes/from_bytes`，可嵌入 variant
  record 或数组。
- 固定数组生成 `Box<[T]>` 而非 `Vec<T>`：元素访问使用直接 slice 指针，不携带
  Vec 容量/重分配方法；第六轮起 `ProgramState` 中长度 ≤7 的极小标量数组
  （线断行宽度/惩罚等）改为内联 `[T; N]`。显式启用 `--unchecked-index`
  （所有目标/程序同一选项）时，数组索引改用带 `SAFETY` 注释与 debug 断言的
  `__index`/`__index_mut` helper（release `get_unchecked`，见
  [`performance.md`](performance.md) 第 12 节）；Pascal `case` 的字面量标签生成 Rust `match`（范围/非常量
  标签保留比较链 fallback）；CFG lowerer 对不含 label/goto 的复合语句保留原生
  `if/while/for/match`，并进一步内联单引用状态、尾复制不超过 1200 B / 16 个
  引用的共享小状态（总增长上限 512 KiB）；第四轮把 CFG `case` 派发的
  `__pc = match __case` 重写为语句 `match`，单引用 arm 目标直接进 arm 并删状态，
  小共享 arm 目标按同一 1200 B / 16 引用 / 512 KiB 预算尾复制；内联后只剩 entry
  一个状态时去掉 `__pc` 与 `match __pc`，自转移变 `continue` 并保留 loop（见
  [`performance.md`](performance.md) 第 10 节）；第五轮 variant-record union 访问器
  与第六轮 `--unchecked-index` 索引 helper 是仅有的 `unsafe` 位置，均带 `SAFETY`
  注释；后者在 debug 构建中以 `debug_assert` 检查每次访问，且必须显式开启；
  默认构建和其他生成代码为 safe checked Rust（第 11、12 节）。
- 任意元素类型的文件（`file of record`、`file of 0..255` 等）与文件数组、无绑定
 的文件全局变量（`--target tex` 专用）。

### 生成器与运行时

- 文件：`reset/rewrite` 支持 1 参数旧语义与 3 参数 `(file, name, mode)`；
  `get/eof/put` 处理宽元素；`close`、`erstat`、`breakin`、`put`；typed file
  的 `f^` 缓冲读写；byte file 的 `write` 生成二进制 `write_char`；文件名可为
  char 数组、字符串或常量字符串（用于 `name_of_file`/`a_make_name_string`）。
- `TextFile` 新增 `Closed`、`Stdout`（TTY 输出，Windows 自动 CRLF）、动态打开
  `open_input/open_output`、元素宽度读写、`peek_buffer_*`/`set_buffer_*`、
  `write_char`、`erstat`、逐行输入/输出缓冲等。文件记录新增 8 字节输出缓冲。
  `TTY:` 输入按行惰性读取 stdin：先消费命令行注入的前缀，只有 TeX 真正需要
  终端输入时才读下一行（不再在启动时 `read_to_end` 等 stdin EOF 而卡住交互终端）。
  性能相关：输入字节由 `Rc<[u8]>` 共享（`TextFile::clone` O(1)，修复 `var`
  文件参数按行复制整个输入的 O(n²)）；输出文件有 64 KiB 缓冲并在 `flush`/
  `close`/`Drop`/宿主退出前刷新；`Session` 的 stdout 仅在交互终端逐行刷新
  （重定向时与 C stdio 一样块缓冲）。TeX 逐字符写日志/终端时，`write_char` 与
  `write_newline` 对 stdout 和已打开的 `OutputFile` 直接写入 pending 缓冲，
  避免每次单字节输出都走通用字节写路径。第三轮按 perf 剖析把
  `eof/eoln/peek/get/read_char/read_ln` 的 `TextFile::Input` 分支做成
  `#[inline(always)]` 快速路径（终端/延迟/其他 variant 落到 `#[cold]` helper），
  并把已打开 `OutputFile` 的 `write_char`/`write_newline` 快速路径内联、其余
  落回原通用字节写路径；所有 variant、懒打开、缓冲上限、CRLF 和错误处理语义
  保持不变。公平 tmpfs A/B 下这使 TANGLE/WEAVE 从约慢 0–10% 变为快于 Arch TL
  约 7–20%（见 [`performance.md`](performance.md) 第 9 节）。第四轮 case-match
  目标内联与单状态循环化简进一步把 TANGLE/WEAVE 提升到比 Arch TL 快约
  16–24% / 18–21%，完整 TeX 从 1.33× 缩到 1.15×。
- 文件名：`clean_dynamic_name` 去尾部空格/NUL、剥离 `TeXformats:` 等 area 前缀；
  输入搜索依次为当前目录、`TEXINPUTS/TEXFONTS/TEXFORMATS/WEB2RUST_TEXMF/TEXMFDIST`、
  `.tex` 自动补全；`.tfm` 优先在已知 TeX Live 常见子目录（`public/cm`、
  `public/knuth-lib`、`public/amsfonts*`、`public/lm` 等）直接查找，全部落空才
  惰性递归索引（避免为 `manfnt` 扫描整个 TFM 树）。默认 TFM 根包含 Windows TL
  2026/2025、`/usr/share/texlive/texmf-dist/fonts/tfm`，以及 Arch Linux 的
  `/usr/share/texmf-dist/fonts/tfm` 与 `/usr/share/texmf/fonts/tfm`（可用
  `WEB2RUST_TEXMF_TFM` 覆盖）。`TEX.POOL`/`plain.fmt` 有运行时兜底/默认格式映射。
- TeX 专用的宿主接口（`web2rust-runtime`）：
  - `Session::from_tex_env` 解析 TeX CLI；`TexOptions` 保存 interaction、halt、
    output-comment、output-directory、jobname、fmt/progname 等；
  - `tex_write_banner` 按 `--ini`/`-fmt`/`--progname` 输出 web2rust 身份 banner
    （`This is TeX, Version 3.141592653 (web2rust)`，INITEX 加 `(INITEX)`，生产模式
    加 `(preloaded format=…)`）；不再模拟 TeXk/`restricted \write18 enabled.`；
    `--help`/`--version` 也由本 runtime 输出 web2rust 自己的文案；
    `tex_output_comment_byte` 供 DVI preamble 使用；
  - `host_option_bool/int` 扩展键：`tex_ini`、`tex_interaction`、
    `tex_interaction_override`、`tex_halt_on_error`、
    `tex_output_comment_len`；
  - `host_terminal_width()`：启动时由 `Session::terminal_width` 提供终端列数；
    Windows 上用 `GetConsoleScreenBufferInfo` 读取可见窗口（`srWindow`）宽度，
    `WEB2RUST_TERMINAL_WIDTH` 可覆盖，stdout 非终端时返回 0 由 TeX 回退到
    编译期 72/64/32；TeX 据此设置 `max_print_line` 之外的
    `web2rust_term_width`、`web2rust_error_line`、`web2rust_half_error_line`；
  - 命令行位置参数被合成一条首行注入 TTY 输入（`init_terminal` 读取）：
    ini 模式直接给文件/命令；非 ini 模式由运行时把默认 `plain.fmt` 映射到
    `-fmt`/`--progname` 指定的格式，故日志正常回显 `**doc`；`&fmt` 显式形式原样传递；
    命令行提供输入时不向 stdout 打印 `**` 提示（与 TL 一致），而日志仍回显 `**`。
  - 工作目录没有 `TEX.POOL` 时使用内嵌的 `crates/web2rust-runtime/src/tex_pool.rs` 字节表（仅限 `TEX.POOL`
    这个名字）；`-output-directory`/`-jobname` 在文件打开层做实际路径重映射
    （日志中的显示串仍是原始 TeX 名字，见“已知差异”）。

### `changes/tex.ch`（33 个 hunk，17,339 B）

按源顺序：

1. `[stats]`：`@d stat==@/`、`@d tats==@/`，启用统计与 tracing（TRIP 的
   `tracingparagraphs`、内存报告依赖它）；
2. `[error_line]` / `[half_error_line]` / `[max_print_line]`：编译期回退值设为
   TRIP 的 64/32/72（非终端时使用；TL 普通模式默认 79/50/79，见“已知差异”）；
3. `[trie_op_size]`：500 → 35111；
4. `[input_ln]`：去掉溢出路径的唯一非局部 goto；
5. `[terminal EOF]`：EOF 提示行用 `write_ln`（TL 3.37）；
6. `[banner]`：stdout banner 改由宿主 `host_tex_banner` 输出
   （`This is TeX, Version 3.141592653 (web2rust)`；INITEX 加 `(INITEX)`，生产模式
   加 `preloaded format=`）；
7. `[interaction]`：初始化时读取 `tex_interaction`；
8. `[jump_out]`：非局部 goto 改为 `close_files_and_terminate` + 按 `history` 退出；
9. `[halt on error]`：帮助信息输出后按 `-halt-on-error` 立即结束（TL H019 语义）；
10. `[display glue set]`：采用 TL [12.186] 的直接 `abs(g)` 测试，避免 IEEE double
    低 32 位导致的 `?.?`；
11. `[a_make_name_string]`：相对输入名显示为 `./name`；
12. `[log name]`：日志名不显示 `./` 前缀；
13. `[log banner]`：日志 banner 与 stdout 一致使用 `(web2rust)` 身份，不输出
    TeX Live 的 TeXk/`restricted \write18 enabled.`/`%&-line parsing enabled.` 提示；
14. `[dvi comment]`：DVI preamble 注释尊重 `-output-comment`；
15. `[format_ident]`：INITEX 时 `(INITEX)`，生产模式由格式文件决定；
16. `[final_end]`：`history>1` 时退出码 1，否则 0；
17. `[transcript newline]`：`Transcript written on ...` 后补换行（TL 51.1333）；
18. `[main interaction]`：格式加载后，只有命令行显式给出 `-interaction` 才覆盖
    格式中 dump 的 interaction（TL H302 语义；否则 TRIP 会退回 errorstop）。

> 注：上面的编号按 `changes/tex.ch` 的 `@x` 顺序排列；其中 17/18 在文件末尾，
> 源码位置分别在 `close_files_and_terminate` 与主程序。没有照搬 Web2C 的 C stdio、
> kpathsea、动态数组或 C 格式 dump。
>
> **运行时终端宽度的一组 hunks**（`[print offsets]`、`[trick buffer]`、
> `[print width init]`、`[print width]`、`[pseudo]`、`[print width hook]`、
> `[print width filename]`、`[print width box]`、`[print width string]`、
> `[error width token]`、`[error width types]`、`[error width trick count]`、
> `[error width context]`）按源码顺序插在相应位置（共 13 个，使总数从 20 变为 33）。
> `web2rust_term_width` 默认取 `host_terminal_width()`；非 0 时：
> `term/file_offset` 按它换行，`web2rust_error_line=clamp(W,48,255)`，
> `web2rust_half_error_line=clamp(5*error_line/8,30,error_line-15)`；
> 为 0（非终端）时保持 72/64/32。`trick_buf` 扩容到 `0..255` 以容纳动态错误宽度。

## 运行方式

```powershell
cargo build -p tex
# 1) 构建/使用 plain format（工作目录需有 plain.tex、hyphen.tex、TEX.POOL 等）
target\debug\tex.exe -ini -interaction=nonstopmode tex.ini
# 2) 加载本地 tex.fmt，生成 DVI
target\debug\tex.exe -output-comment=FIXTURE-COMMENT hello
# 3) 小型格式
target\debug\tex.exe -ini -interaction=nonstopmode mini.tex
target\debug\tex.exe -interaction=nonstopmode -fmt=mini doc
target\debug\tex.exe -interaction=nonstopmode "&mini" doc
target\debug\tex.exe -interaction=nonstopmode -fmt=mini "\hello\bye"
# 4) TRIP
tex.exe --progname=initex --ini < trip1.in
tex.exe --progname=tex < trip2.in
```

字体搜索不要求设置 `TEXMF`：默认会查 `C:\texlive\2026\texmf-dist\fonts\tfm`
（以及 2025 / 常见 Linux 路径，含 Arch 的 `/usr/share/texmf-dist/fonts/tfm`）；
也可用 `WEB2RUST_TEXMF_TFM` 指向自己的 TFM 根。Linux/Arch 需安装
`texlive-basic`（提供 plain/hyphen/webmac、CM TFM 与 `texmf.cnf`）才能原生运行
plain/full；WSL 上已用该包实际跑通。

## 验证

### 自带差异测试（`cargo test -p tex`）

`targets/tex/tests/differential.rs` 有 6 个测试：

1. `mini_format_roundtrip_matches_reference_cli`：`-ini mini.tex` 构建格式；
   `-fmt=mini doc`、`&mini doc`、`-fmt=mini "\hello\bye"` 的 stdout 归一化
   web2rust/TeX Live 身份 banner 与 TL 专属 TeXk 提示后与参考夹具逐字节相同；
   并显式断言实际 banner 为 `(web2rust)`、日志/输出不含 `TeX Live`/`TeXk`；
   `&mini` 的日志除日期/格式日期外逐行相同。
2. `plain_build_and_hello_match_reference_dvi`：在装有 TeX Live TFM 的机器上
   构建 plain format（否则跳过并提示）；hello 的 stdout 归一化身份后与参考一致；
   `hello.log` 归一化日期/身份后相同；`hello.dvi` 与参考逐字节相同（SHA-256
   `08d78ea1…`）；`msg` 的 stdout/日志也对照。WSL/Arch 安装 `texlive-basic` 后
   该测试实际运行并通过（不再跳过）。
3. `trip_stage1_and_stage2_match_reference_behavior`：stage 1/2 的退出码、
   stdout/日志（归一化身份 banner、日期、dump 大小、内存/字符串统计后）逐行相同；
   `trip.dvi` 掩掉 preamble 注释后逐字节相同；`tripos.tex`、`8terminal.tex`
   逐字节相同；另外断言 trie 统计为 `273 has 9 ops out of 35111`。
4. `cli_identity_is_web2rust`：`--version`/`--help` 必须包含 web2rust 自己的身份
   （`TeX 3.141592653 (web2rust)`、`web2rust 0.1.0`），并断言不含
   `TeX Live`/`kpathsea`/`TeXk`/`write18`。
5. `command_line_input_does_not_wait_for_open_stdin`：保持 stdin 管道打开时运行
   `-ini mini.tex`，进程必须在超时内完成；回归验证“交互终端启动/收尾挂起”问题
   （`TTY:` 不再一次性读到 EOF）。
6. `terminal_width_override_controls_output_wrapping`：`WEB2RUST_TERMINAL_WIDTH=120`
   时 110 字符 `\message` 保持单行，且错误上下文（长输入行触发 Undefined control
   sequence）比默认 64 列 fallback 显示更多字符；默认非终端 72 列换行。

归一化只掩盖：身份 banner（`This is TeX[,] ...`）、TeX Live 专属的
`restricted \write18 enabled.`/`%&-line parsing enabled.` 行、日期、
`strings of total length`、`out of` 统计、`still untouched`；其余文本和二进制严格比较。

### 参考夹具回放（`tests/fixtures/tex/tools/check_fixtures.py`）

候选回放使用 `--web2rust-identity`（`--include-info`）：

```powershell
python tests/fixtures/tex/tools/check_fixtures.py --tex target\debug\tex.exe --include-info --web2rust-identity
```

该选项把参考的 TeX Live/TeXk banner 归一化为 web2rust 等价形式、去掉 TeX Live
专属的 `restricted \write18`/`%&-line` 提示，并跳过 `--help`/`--version` 文本的
逐字节比较（其内容由 `cli_identity_is_web2rust` 与自写帮助覆盖）；参考捕获不改写。
当前结果：**29 行中 19 行 PASS、10 行 FAIL；5 个 INFO 观测均与参考有差异**
（`--include-info --web2rust-identity`）。通过的行：

- CLI 8/8：`help`、`-help`、`help+额外参数`、`version`、`-version`、无参数、
  `--bogus`、`-bogus`（exit/stderr 一致；help/version 的文本属于实现自有的身份文案）；
- mini 4/5：`mini-load-fmt`、`mini-load-amp`、`mini-load-progname`、`mini-inline`
  （stdout/日志归一化身份与日期后一致）；
- plain 6/11：`plain-hello`、`plain-message`、`plain-message-batch`、
  `error-undef-nonstop`、`error-undef-halt`、`error-undef-batch`；
- trip 1/3：`trip-dvitype`（引擎产出的 DVI 通过 `dvitype` 与参考比对）。

失败行及原因：

| 行 | 原因 |
| --- | --- |
| `mini-build`、`plain-build` | 格式文件是 raw TeX 内存布局（mini：79,360 B vs TL 120,737 B；plain：329,128 B vs 303,162 B），dump 的字符串统计和格式日期/大小与 TL 不同；stdout/log 其余行为行相同。 |
| `plain-hello-job-outdir` | 文件确实写到 `out/jn.*`，DVI 正确；但输出消息/日志仍显示 TeX 内部原名 `hello.dvi`、`hello.log`，未显示 `out/jn.*`。 |
| `plain-error-undef-errorstop` | errorstop 交互提示/紧急停止时上下文行与 TL 的 Web2C 特化文案不同（其余错误信息相同）。 |
| `plain-error-missing-file` | 找不到文件时 TL 显示 `nosuchfile`（不带 `.tex`）并使用 `(Press Enter to retry, ...)` 提示；raw 路径显示 `nosuchfile.tex` + `Please type another input file name`。 |
| `plain-error-bad-outdir` | 输出目录不存在时 TL 的交互重试提示不同；错误核心信息相同。 |
| `installed-hello`、`installed-message` | 只提供安装版 TL `tex.fmt`；raw TeX 的自定义格式布局不能加载 Web2C 格式（会用内嵌 `TEX.POOL` 启动，但工作目录找不到 `tex.fmt` 时退出），这是格式二进制兼容性限制。 |
| `trip-initex`、`trip-run` | 行为/DVI/文本主体一致；仅内存与字符串统计、capacity、dump 日期/大小与 TL 动态配置不同（见下）。 |

INFO 差异（`obs-bad-interaction`、`obs-missing-fmt`、`obs-amp-missing-fmt`、
`obs-texformats-missing`、`obs-missing-file-default`）来自 TL `--progname`/kpathsea
的额外诊断与提示文案；我们实现了 `--interaction` 参数白名单警告，但尚未复刻
缺失格式/文件的全部 Web2C 交互提示。

### 真实大输入：排版 TeX82 自己的文档

在 fixture 之外，用本仓库完整工具链排版了 `tex.web` 本身织出的文档：

1. Rust WEAVE 处理 raw `sources/tex.web` → `tex.tex`（1,621,316 B，SHA-256
   `5022ea7013becc6fe8e5cbaf91c58be07044c80fcaf4e80f3fb94b5e631a5bd7`，
   与参考 WEAVE 一致）；
2. Rust TeX（plain format，`webmac.tex` 取自 TL）排版 `tex.tex`：退出码 0，
   仅若干 `Overfull \hbox` 警告，优化前 debug 构建约 51 秒，得到 **536 页 /
   2,833,704 B** 的 `tex.dvi`；
3. TeX Live `dvipdfmx` 转成 2,206,843 B、536 页 A4 的 PDF
   （ignored 的 [`out/tex-web/tex82.pdf`](../out/tex-web/tex82.pdf)）。

同一 `tex.tex` 用 TL 2026 `tex.exe` 编译也是 536 页（DVI 2,832,168 B）。两份
PDF 的 `pdftotext` 文本共 29,520 行逐行相同；抽查第 1/50/300/536 页渲染 PNG，
像素哈希完全一致。两份 DVI 的长度差来自运动优化：raw TeX 的
`dvi_buf_size=800`，TL `texmf.cnf` 默认 `dvi_buf_size=16384`；更大缓冲区让优化器
可将部分 `down3` 改写为等价的 `z3`。这是合法的 DVI 等价表示，不影响任何页面。
动态容量改动后默认 `dvi_buf_size` 已采用 TL 的 16,384：现在完整 DVI 为
2,832,168 B，除 preamble output comment 的 9 个时间戳数字字节外与 TL 参考
逐字节相同（见 [`dynamic-capacity.md`](dynamic-capacity.md)）。
复现步骤见 [`examples/tex-web/README.md`](../examples/tex-web/README.md)。

### Release profile 与耗时对比

workspace 根 `Cargo.toml` 添加：

```toml
[profile.release]
lto = true
codegen-units = 1
```

初始基线：用 [`scripts/benchmark-tex82.py`](../scripts/benchmark-tex82.py) 在同一个
`tex.tex` 上对比 Rust release 与 TeX Live 2026 `tex.exe`（只计引擎运行，不含
format 构建、WEAVE、DVI→PDF；各 5 次、交替顺序、warm-up 不计），**Rust 中位数
28.468 s，TL 0.941 s（慢 30.3×）**。

第二轮 runtime/codegen 性能优化（`Rc<[u8]>` 输入、输出与 stdout 缓冲、TFM 常见
目录快速查找、CFG 单前驱链合并）把同一基准降到 **Rust 0.795 s，TL 0.832 s
（Rust 快 4.5%）**。第三轮按 profile 继续做结构化 CFG、case→`match`、
`Box<[T]>`、单引用/小共享状态内联与逐字符输出快路径（`notes/performance.md`
第 8–9 节），Windows 同一基准复测为 **Rust 0.323 s / TL 0.855 s（快 2.65×）**；
第三轮 `TextFile` 输入/输出快路径后为 **Rust 0.339 s，TL 0.937 s（快 2.77×）**；
第四轮 case-match 目标内联与单状态循环化简后再降到 **Rust 0.300 s，TL 0.923 s
（快 3.08×，5 次交替）**；第五轮 variant-record `UnsafeCell<union>` 与 clippy
清理后为 **Rust 0.278 s，TL 0.850 s（快 3.06×，5 次交替；DVI 不变）**。WSL 公平
A/B 上第五轮完整 TeX 从 0.268→0.258 s（-3.6%；instructions -3.8%），TL 0.231 s。
release 版产出的 DVI 与 debug 版逐字节相同（2,833,704 B）；TL DVI 2,832,168 B。
原始数据在 ignored 的 `out/tex-web/benchmark-results-after-cfg2.json`、
`benchmark-results-opt2.json`、`benchmark-results-opt3.json`、
`benchmark-results-opt4.json`、`benchmark-results-opt5.json`，阶段记录与全目标
（POOLtype/TANGLE/WEAVE/TeX）结果见 [`performance.md`](performance.md) 第 9–12 节。
第六轮通用实现（Web2C C 对照落地，后经 `13e5c52` 去掉 TeX 特判）WSL/Arch tmpfs
61 轮公平 A/B：完整 TeX **0.271→0.234 s（-13.9%）**，比 Arch TL（0.239 s）中位
快约 2.5%（均值基本持平），距 Web2C C 参考（0.217 s）约 7.6%；instructions
2.577G→1.941G（-24.7%），DVI 逐字节不变。`--unchecked-index` 为通用 opt-in
选项，四个目标统一启用；`input_ln` 例程特判因不通用已撤销（代价约 1% 指令）。

## 与 TeX Live 2026 的已知差异

1. **内存与容量**：`main_memory`、字符串池、字体表、栈、trie、`dvi_buf_size`
   等已实现启动时运行时配置（默认对齐 TL；TRIP 的 `main_memory.tex/.initex=3000`
   已生效，当前 TRIP 末尾内存为 `2825 out of 3000`，字体/栈统计也与参考对齐）。
   `hash_size=15000`、`hyph_size=659` 为静态 TL 默认；`font_max` 最高 255；
   `mem_bot` 仍为 0（TRIP 的 `mem_bot.tex=1` 被忽略）；没有运行中自动扩容。
   字符串计数/多字母 `15000+0` 与 `still untouched` 等统计仍与参考有差异。
   见 [`dynamic-capacity.md`](dynamic-capacity.md)。
2. **字符串统计**：编译期 change 引入了少量额外/缺少的池字符串，dump 时
   `1307 strings ...` vs TL `1356`（mini）、`1325` vs `1374`（TRIP stage 1）、
   stage 2 结束 `47 strings` vs `44`；不影响 TeX 行为或 DVI。
3. **行宽固定为 TRIP 值** 64/32/72；TL 普通模式默认 79/50/79。因此 plain-build
   的长行换行位置与参考有几行差异（hello/message/错误行不受影响）。
4. **格式文件布局是 raw TeX 的 Pascal dump**，不是 Web2C `.fmt`：
   不能在 TL 的 `tex.exe` 与 Rust `tex.exe` 之间互相加载格式；已安装的 TL
   `tex.fmt` 无法直接使用。使用 Rust 版时需先用 `-ini` 构建自己的格式
   （如 `tex.ini`/`mini.tex`）。`TEX.POOL` 已作为生成的 Rust 字节表内嵌在
   `crates/web2rust-runtime/src/tex_pool.rs`（也可由工作目录提供）；不再需要
   保留 ignored 的 `build/tex.pool`。
5. **kpathsea 仅实现最小子集**：`TEXINPUTS/TEXFONTS/TEXFORMATS`；`TEXMFCNF`/
   `WEB2RUST_TEXMF_CNF` 只解析整数容量赋值（含 `name.program` 限定键），
   不实现完整搜索路径/魔法配置/`-no-mktex` 的行为。TFM 用
   目录索引兜底；普通 `.tex` 输入需在 cwd 或上述环境路径。
6. **CLI 只覆盖参考夹具涉及的选项**：支持 help/version（输出 web2rust 自己的
   简洁帮助与 `TeX 3.141592653 (web2rust)` / `web2rust 0.1.0` 版本行，不复制
   TeX Live/kpathsea 的帮助和版权块）、`--ini/-ini`、
   `-interaction=...`、`-fmt/--fmt`、`--progname`、`-output-comment`、
   `-halt-on-error`、`-output-directory`（仅文件落盘映射）、`-jobname`（同上）、
   `-no-mktex`/`-recorder`/`-shell-escape`/`-parse-first-line` 等仅解析接受、
   不实现对应能力（不运行 mktex、不执行 shell escape、不解析首行 `%&`）；
   Web2C 的 `-file-line-error`/`-synctex` 等未实现。未知选项按参考格式报错后继续
   （exit 由后续 TeX 运行决定）。
7. **错误/交互细节**：errorstop 提示、缺文件/坏输出目录的 TL 特化提示与 Web2C
   不完全一致；`-jobname`/`-output-directory` 只做实际文件重映射，不改变 TeX
   内部 jobname/消息中的路径。
8. **change file 最小化原则**：`changes/tex.ch` 是本仓库自写的 64 个 hunk
   （含运行时容量、终端/错误宽度与 goto-free 适配），不复制 TL 的 Web2C
   change file；因此没有 TL 的 C 实现细节、运行中自动内存扩容、`write18`、
   源特殊文件、SyncTeX 等扩展。TeX 算法本体保持 Knuth 的 `tex.web`。
9. **文件/换行**：`trip.tex` 的 `\write` 文本文件是 LF；DVI 二进制与参考一致；
   TL 的 `.log` 换行是 LF、stdout 是 CRLF，这里保持一致。
10. **DVI 时间戳**：当前默认 `dvi_buf_size=16384` 与 TL 相同，完整大文档的
    DVI 与 TL 参考只差 preamble output comment 的时间戳（9 个数字字节），
    页面文本、布局与渲染结果相同；小文档（hello、trip）同样仅时间戳不同
    （`-output-comment` 固定时逐字节相同）。旧记录中 raw `dvi_buf_size=800`
    造成 `down3` vs `z3` 等价的 1,536 B 差异已不再是当前默认行为。
    `fix_date_and_time` 在 raw 源中固定为
    1776.7.4 12:00，因此日志/PDF 元数据的日期与 TL 当前时间不同。
11. **身份文案**：stdout/日志 banner 为
    `This is TeX, Version 3.141592653 (web2rust)`（INITEX 加 `(INITEX)`，生产模式
    加 `(preloaded format=…)`），`--version` 为
    `TeX 3.141592653 (web2rust)` + `web2rust 0.1.0`；不再冒充 TeX Live 2026，也不
    输出 TeXk、`restricted \write18 enabled.`、`%&-line parsing enabled.` 或
    kpathsea 版权块。参考夹具仍是 TeX Live 捕获；候选回放时用 checker 的
    `--web2rust-identity` 归一化身份差异。
12. **终端宽度**：Windows 上 TL 的 `max_print_line`/`error_line` 固定为
    `texmf.cnf` 的 79/79/50，web2rust 在 stdout 是真实控制台时按可见窗口列数
    `W` 动态设置：普通输出在 `W` 列换行；`error_line=clamp(W,48,255)`，
    `half_error_line=clamp(5*error_line/8,30,error_line-15)`，错误上下文与
    `trick_buf` 也随之调整；`WEB2RUST_TERMINAL_WIDTH=N` 可强制指定，非终端回退
    72/64/32（因此夹具输出仍确定）。日志行宽与 stdout 同步；窗口尺寸在 TeX 启动
    时采样，运行中 resize 不会热更新。

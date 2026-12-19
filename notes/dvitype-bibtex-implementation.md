# DVItype 与 BibTeX 移植记录

本轮沿用“raw Knuth WEB + 自写 change file → Tangle → web2rust → Rust bin crate”的流程，
新增 DVItype 与 BibTeX 两个目标。目标源码全部由编译器生成，未手改；宿主适配集中在
`changes/dvitype.ch` 与 `changes/bibtex.ch`，通用能力放在 codegen/runtime，不按程序名
或例程名做优化特判。

## 文件清单

| 文件 | 大小 | SHA-256 | 说明 |
|---|---:|---|---|
| [`sources/dvitype.web`](../sources/dvitype.web) | 103,952 B | `3a2bef07d6613fdb3693b7c3a8bf39f1a220b5cdd19f74275c578be1c287d218` | TL `texk/web2c/dvitype.web` raw 源 |
| [`changes/dvitype.ch`](../changes/dvitype.ch) | 3,746 B / 109 行 | `e6da9baf550bf52bb02f2ae094793d8da5b67e3f6f0ab39445f71bddb6cf0e5c` | 自写 5-hunk 宿主适配 |
| `build/dvitype.p`（ignored） | 35,757 B / 624 行 | `2fefbb7d3be9fa44c1bfff3f74e04fdda575dfc2f803cf952be1948597c0d581` | Tangle 产物，未入库 |
| [`targets/dvitype/src/dvitype.rs`](../targets/dvitype/src/dvitype.rs) | 150,162 B / 2,906 行 | `a518378d683f10079916cf1a4670e9b6dab6e0ca55a27e6f926bdd1ac448637f` | 生成 Rust 源 |
| [`sources/bibtex.web`](../sources/bibtex.web) | 384,455 B | `04c15be36dce19be38361617f139b1b8a70aa21f97def5cdc478622941398fa0` | TL `texk/web2c/bibtex.web` raw 源 |
| [`changes/bibtex.ch`](../changes/bibtex.ch) | 11,476 B / 366 行 | `b7ab3c5e506e337b2d5b711ad68619a8a3f0288d47d7a7439d3327f61d28fe71` | 自写宿主/容量适配（非 Web2C change） |
| `build/bibtex.p`（ignored） | 161,538 B / 2,863 行 | `11af5d4d5f5324ee159c3997b47936e3937ce861e7378112144a14bf8b1356ae` | Tangle 产物，未入库 |
| [`targets/bibtex/src/bibtex.rs`](../targets/bibtex/src/bibtex.rs) | 539,640 B / 8,289 行 | `f0cc8ad56d7f61d41ea2e36aac412b9d1b0400cd0a7761aa9195d367994a4673` | 生成 Rust 源 |

两者均可由 `scripts/regenerate-dvitype.ps1` / `scripts/regenerate-bibtex.ps1` 重建；`scripts/regenerate-all.ps1`
现在按 pooltype、tangle、weave、tex、dvitype、bibtex 顺序重建全部目标。

## 新增的通用 compiler / runtime 能力

这些能力不依赖具体程序，DVItype/BibTeX 只是当前使用者：

* **二进制定位**：`TextFile::set_pos` / `cur_pos` 及 Pascal builtin `set_pos` / `cur_pos`（Pascal 常见名为
  `setpos`/`curpos`，emitter 同时接受带下划线写法）。`set_pos(f, -1)` 到文件尾，与 DVItype 的
  `dvi_length` 约定一致。
* **按字节读取到整数目标**：`read(f, x)` 现在除 `char` 外还支持 `0..255` 等单字节整数子界
  （DVItype 的 `eightbits` 与 TFM 字节读取）。
* **实数输出**：`write(real:width:precision)` 在 `TextFile`/`Session` 上生成右对齐、定小数位的
  十进制文本；新增 builtin `trunc`。DVItype 的 `resolution:12:8`、`conv:16:8`、`newmag/1000:8:3`
  与参考逐字节一致。整数宽度维持既有行为（参考 POOLtype/Tangle 的输出语义），没有为 DVItype
  改写成标准 Pascal 填充。
* **`host_option_real` 与页起始查询**：`host_option_real(name)` 返回实数选项；`host_page_start_count()`、
  `host_page_start_value(i)`、`host_page_start_present(i)` 让生成的 Pascal 读取运行时解析的页起始规格。
  它们是通用 host 查询 builtin；`-page-start` 的语法解析在 runtime 的 DVItype CLI 层完成。
* **BibTeX 命令行/文件**：`TargetKind::Bibtex`（`--target bibtex`）、`CliMode::Bibtex`、`Session::from_bibtex_env`
  解析 `AUXFILE[.aux]`、`-min-crossrefs=N`、`-terse`、`-help`、`-version`；`host_bibtex_aux_len()` /
  `host_bibtex_aux_byte(i)` 让生成程序取得不带扩展名的 aux 基名。`-terse` 通过生成程序中的
  `verbose_mode` 控制进度输出（日志仍保持完整），不是 runtime 输出过滤。
* **延迟打开的命令行输入**：`TextFile::deferred_open(path, executable_name)` 在生成程序第一次 `reset`
  时才读入命令行输入，并按 TL 的 `<path>: reason` / `<program>: ` 格式报告缺失/无法打开。DVItype
  因此能先打印 banner 与选项摘要再报错；既有 `deferred_input` 的 `fatal: web file ... not found.`
  语义保持不变。
* **Pascal 文件/数组语义**：
  * `write(f, packed array of char)` 直接写出整个字符数组（BibTeX 打印 40 字节填充文件名缓冲）。
  * 值参数支持数组类型：数组实参按值复制；字符串字面量可初始化 `packed array[...] of char` 形参
    （BibTeX 的 `pre_define('.aux        ', 4, ...)`）。
  * `var` 标量/文件参数继续 copy-in/copy-out；标量不再生成多余的 `.clone()`（修复 `clone_on_copy`，
    也减少生成代码噪声）。文件句柄 clone 共享输出状态/终端状态，copy-out 后调用方保持同步。
* **借用顺序修正**：`--unchecked-index` 的 helper 改为 `__index(index, slice)` / `__index_mut(index, slice)`，
  使索引表达式（可能调用 `self.fn_*` 并借用 `self`）先于数组基址的借用求值；写语句的参数若包含
  routine 调用，先绑定局部变量再调用输出方法。两者修复了 DVItype/BibTeX 中合法 Pascal 表达式触发
  Rust 借用冲突的问题，同时改善通用生成代码的语义顺序。checked 索引路径的行为不变。
* **查找路径**：动态输入除 `TEXINPUTS`/`TEXFONTS` 等外还读取 `TFMFONTS`、`BIBINPUTS`、`BSTINPUTS`；
  TFM 索引也支持 `TFMFONTS`/`TEXFONTS`。这使 TL 的 `bibtex.test`/`bibtex-bigauth.test` 风格环境变量
  可直接使用。
* **生成代码 lint**：允许 `clippy::needless_bool_assign`（CFG 布尔赋值产物），与既有风格 lint allow
  列表一致；性能相关 lint 仍启用。

## DVItype

### 适配范围

`changes/dvitype.ch` 仅 5 个 hunk：

1. 身份 banner 改为 `This is DVItype, Version 3.6 (web2rust)`。
2. `abort`/`bad_dvi` 写到 stderr 并 `halt(1)`；`jump_out` 从非局部 `goto final_end` 改为 `halt(1)`。
3. 增加 `show_opcodes` 全局量，`show`/`minor` 宏在 `-show-opcodes` 时为数字 opcode 追加 `{NNN}`。
4. 新增 `host_options`：从 runtime host 读取 `output_level`、`max_pages`、`resolution`、`magnification`、
   `show_opcodes` 与页起始数组；打印与 TL 相同的 `Options selected:` 摘要（含 `Resolution` 的实数格式）。
5. 主程序用 `host_options` 取代交互式 `dialog`；其余 DVI 解析、TFM 读取、postamble 校验、页选择、
   opcode 反汇编与错误处理全部来自 raw Knuth 算法。

runtime 的 `CliMode::Dvitype` 支持：

```
dvitype [OPTION]... DVIFILE[.dvi]
-dpi=REAL  -magnification=NUMBER  -max-pages=NUMBER
-output-level=NUMBER  -page-start=PAGE-SPEC  -show-opcodes  -help  -version
```

支持 `-name=value`/`--name=value`（以及唯一前缀，如 `--p=...` 作为 `page-start`）；缺省扩展名 `.dvi`；
`-help`/`-version` 为 web2rust 自己的文案。输出默认写 stdout；诊断（bad DVI、未知选项等）写 stderr。
`TFM` 通过 `TFMFONTS`/`TEXFONTS` 或 TL 默认 TFM 根查找，找不到时按参考行为报告
`---not loaded, TFM file can't be opened!` 并继续。

### 验证

* `targets/dvitype/tests/differential.rs`：3 个测试。
  * `hello.dvi`（216 B，cmr10 TFM 来自 fixture）、不带扩展名的 `hello`、`trip.dvi`（2920 B，无 TFM 路径）、
    `-show-opcodes`、`-output-level=2 -max-pages=1 -dpi=72.5 -magnification=1200 -page-start=*.*.1`、
    坏 DVI 的 stdout/stderr/exit 与参考捕获逐字节一致（仅 banner 身份串归一化）。
  * 支持 `-help`/`-version` 语义检查、无参数/未知选项/缺失文件诊断。缺失输入文件时先打印 banner 与
    `Options selected:` 选项摘要（stdout），再在 stderr 报 `<path>: No such file or directory` /
    `<program>: `（exit 1），与 TL 一致；`missing.stdout` 是参考捕获。
* 与 Windows TL 2026 `dvitype.exe` 的现场对比（banner 归一化后）：
  * `hello.dvi` 默认、`-output-level=2`、`-output-level=0`、`-show-opcodes`、组合选项：stdout/stderr/exit 全部一致。
  * `trip.dvi` 默认：一致。
  * 完整 536 页 `tex.dvi`（2,833,704 B）：`-output-level=0`（22,132 B）与 `-output-level=2`（40,938,627 B）
    输出逐字节一致；exit 均为 0。
  * `bad.dvi`：stdout 相同，stderr 均为 `Bad DVI file: First byte isn't start of preamble!!`，exit 1。

### 已知差异/限制

* banner、`-help`、`-version` 文案使用 web2rust 身份；版本号 3.6 与参考一致。
* 交互式 `dialog` 与终端 TTY 输入未启用；raw 源中的 `dialog`/`input_ln` 仍可编译，但未被调用。
* TFM 搜索使用 runtime 的轻量查找路径（环境变量 + TL 默认目录），不实现完整 kpathsea 语法。

## BibTeX

### 适配策略

BibTeX raw 源比 DVItype 大得多，且原生为交互式、固定容量、无 `term_out` 声明。我们保留全部算法，
只写了一个约 366 行的 `changes/bibtex.ch`（按源顺序约 23 个 hunk）：

* **终端与身份**：把 `term_out`/`term_in` 宏映射到声明的 `tty_out`/`tty_in` 文件变量；主程序用
  `rewrite(tty_out,'TTY:')`/`reset(tty_in,'TTY:')` 打开（runtime 的 `TTY:` 约定映射为 stdout/终端输入）；
  banner 改为 `This is BibTeX, Version 0.99e (web2rust)`。
* **命令与文件入口**：用 `host_bibtex_aux_len/byte` 取代交互式 `get_the_top_level_aux_file_name` 提示循环；
  `a_open_in`/`a_open_out`/`erstat` 使用现有 3 参数动态打开与 runtime `erstat`（删除 `extern` 声明），
  `log_file`/`bbl_file`/`aux_file[]`/`bib_file[]`/`bst_file` 等全部由程序按名字打开，runtime 的
  `TargetKind::Bibtex` 允许这些未绑定文件变量以 closed 状态初始化。
* **非局部退出**：raw 的 `overflow`/`confusion` 宏会 `goto close_up_shop`。改为调用新增的
  `fatal_cleanup`（复制主清理中的 history 汇总，写日志、关日志文件、`halt(history)`）；`goto exit_program`
  改为 `halt(1)`；主程序末尾在 `history>1` 时 `halt(history)`（否则正常 `finish`），与参考的 0/1/2/3 退出码一致。
* **其它非局部 goto**：`pop_the_aux_stack` 的 `goto aux_done` 改为设置 `aux_done_flag`，主 aux 循环检查后
  本地 `goto aux_done`；`bst_err_print_and_look_for_blank_line` 的 `goto bst_done` 改为结束当前行循环，
  由主循环自然看到 EOF 并关闭文件。没有为 BibTeX 在编译器里加入非局部 goto 支持。
* **本地类型（暂缓，以后再做）**：raw `scan_fn_def` 中唯一的 `type fn_def_loc = 0..single_fn_space`
  直接内联为匿名子界类型；按本轮决定，编译器暂不实现通用局部类型声明，已记录为通用 Pascal 子集的
  已知剩余缺口，留待以后补充。
* **容量**：raw Knuth 固定容量在 TL Web2C 中变为动态数组。本移植把常用表设为 TL 默认值或足够大的静态容量：
  `max_strings=200000`、`hash_size=200000`、`hash_prime=170003`、`buf_size=100000`、`pool_size=200000`、
  `glob_str_size=100000`；其余沿用 raw 默认（`max_cites=750`、`max_fields=17250`、`max_ent_ints/max_ent_strs=3000`、
  `wiz_fn_space=3000` 等）。去掉了 raw 对 `hash_prime>=16320` 的检查。这样 `exampl`、`bigauth`、`auxinclude`、
  `longline` 均可在静态容量下完成，且常规输出的容量行/统计与 TL 完全一致。
* **统计与输出**：启用 raw WEB 的 `stat` 宏（TL 默认亦启用），在 log 写入
  `Capacity: max_strings=..., hash_size=..., hash_prime=...` 行；打开 `-terse` 时用 `verbose_mode`
  仅抑制终端的 banner 与进度行（`The top-level auxiliary file`、`The style file`、`Database file #N`），
  警告、错误、汇总与 `.blg` 内容不变（与 TL `-terse` 一致）。
* **`-min-crossrefs`**：raw `min_crossrefs` 常量改为运行时全局量，由 `host_option_int('bibtex_min_crossrefs')`
  初始化；缺省 2。CLI 解析 `-min-crossrefs=NUMBER`。
* **嵌套 aux 进度输出**：`A level-N auxiliary file` 改为只写 log，匹配 TL 默认终端输出（raw 会同时写终端）。

### 验证

`targets/bibtex/tests/differential.rs`（4 个测试）与 `tests/fixtures/bibtex/`（41 个文件，约 285 KB）：

| 场景 | stdout | `.bbl` | `.blg` | exit |
|---|---|---|---|---|
| `exampl`（TL `bibtex.test`，含 7 个 warning） | 与参考一致* | 8,305 B 逐字节一致 | 1,206 B 逐字节一致* | 0 |
| `longline` | 一致* | 864 B 一致 | 947 B 一致* | 0 |
| `auxinclude`（嵌套 `\@input`） | 一致* | 555 B 一致 | 1,014 B 一致* | 0 |
| `bigauth`（单条 57 KB 作者列表） | 一致* | 57,694 B 一致 | 除动态扩容提示行外一致* | 0 |
| `exampl -terse` | 一致* | 一致 | 一致* | 0 |
| 缺失 bib 文件（`badbib`） | 一致* | 49 B 一致 | 1,073 B 一致* | 2 |
| 缺失 aux 文件 | 一致* | 无 | 无 | 1 |
| 缺失 style / 未定义 cite / 无 citation（手工对照） | 一致* | 一致 | 一致* | 0/2 |

\* 归一化：换行 LF/CRLF；banner 的 `(TeX Live 2026)` 与 `(web2rust)` 互换。`bigauth` 参考日志额外包含
Web2C 动态数组的 `Field filled up at ...`/`Reallocated ...` 行，本移植使用静态容量不打印这些实现细节；
测试在比较 `.blg` 时过滤这些行。其余内容（包括统计、容量行与函数调用计数）一致。

此外，`-help`/`-version`/无参数/未知选项有语义测试；`-min-crossrefs=1` 在 `exampl` 上与缺省输出一致（参考亦如此）。

### 已知差异/限制

* banner、`-help`、`-version` 为 web2rust 身份文案。
* **静态容量而非动态数组**：未移植 TL 的 `XTALLOC`/`BIB_XRETALLOC` 动态增长。超出上述容量的输入会像 raw Knuth
  BibTeX 一样报容量错误；TL `bibtex-mem.test`（1000 条 × 大量字段/entry 变量）与需要 `ent_str_size`/`glob_str_size`
  环境变量放大的用例未作为本目标验收项。`bigauth` 的大字段/大池已通过增大静态容量支持，但 `.blg`
  不含动态扩容日志行。
* 终端交互式输入（未给 aux 名称时从终端读）未实现：必须给出一个 AUXFILE 参数；`tty_in` 虽已打开为终端输入，
  但没有交互提示流程。
* 文件打开不模拟 kpathsea 的安全策略（`openout_any` 等）、`TEXMFCNF` 配置语法与大小写折叠搜索；支持
  `BIBINPUTS`/`BSTINPUTS`/`TEXINPUTS` 等环境变量与当前目录。在 Windows 上文件名大小写不敏感；在
  大小写敏感的文件系统上，输入文件名需与磁盘一致。
* 编译器剩余通用限制：局部 `type` 声明、`extern` 例行声明尚未通用支持（BibTeX 的单处依赖在 change
  file 中规避）；不支持嵌套过程/函数。这些不影响本次两个目标的验收命令。

## 验证命令

```powershell
cargo test --workspace                 # Windows debug，83 个测试
cargo test --workspace --release       # Windows release
cargo clippy --workspace --all-targets -- -D warnings
pwsh -NoProfile -File scripts/regenerate-all.ps1
```

WSL/Arch 下同样运行 `cargo test --workspace`（banner/行尾归一化后 fixture 与 Windows 通用）；DVItype/BibTeX
的 TFM、BIBINPUTS、BSTINPUTS 查找不依赖 Windows 路径。

## 后续可做事项

1. （暂缓，以后再做）通用编译器支持局部类型与 `extern` 例程声明，进一步消除 BibTeX change file 中的规避 hunk。
2. 如需完整通过 `bibtex-mem.test`/任意大规模文献库，评估为 BibTeX 引入动态数组（或进一步增大静态容量并
   处理 `ent_str_size`/`glob_str_size` 环境变量）。
3. 为 DVItype/BibTeX 增加 benchmark 记录（当前只做正确性/差分验收；两者在 release 下运行 fixture 均在
   数百毫秒内）。
4. kpathsea 兼容搜索/安全策略、BibTeX 原始交互模式。

## 对已有目标的影响

本轮通用 codegen 调整（`__index`/`__index_mut` 参数顺序、写语句调用参数先落局部变量、`var` 标量参数不再
`.clone()`、新增一项风格 lint allow）会改变已生成的 POOLtype/TANGLE/WEAVE/TeX Rust 源，因此已用
`scripts/regenerate-all.ps1` 统一重建，并重跑完整 debug/release 测试与 clippy。功能/输出校验全部通过；
没有为本轮重新跑 README/`notes/performance.md` 中的长篇基准，原有性能数字是上一轮的报告基线。

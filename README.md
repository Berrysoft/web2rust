# web2rust

把 Knuth 的 WEB 程序经 Tangle 展开后的 Pascal 子集编译到 Rust 的实验。

长期方向是保留 Tangle 作为 WEB → Pascal 的前端，由 `web2rust` 承担 Pascal → Rust 的编译器和共享 runtime；先逐个把 `pooltype`、`tangle`、`weave`、`tex`、`etex`、`dvitype`、`bibtex` 编译成 Rust，再考虑 TRIP 等验证。最终目标是为 Knuth 的 TeX 程序提供一个可工作的 Rust target，而不是重写一套 TeX Live。

**当前九个里程碑已打通：**

1. **POOLtype**：`pooltype.web` → `pooltype.p` → 手写递归下降 AST → 生成的 Rust `pooltype`，行为与 TeX Live 2026 参考版逐字节一致（34 个内容 golden）。
2. **TANGLE**：`tangle.web` → `tangle.p` → 同一个编译器生成的 Rust `tangle`。它能自举（用 Rust Tangle 处理 `tangle.web + changes/tangle.ch` 得到同一份 `build/tangle.p`），并且对 `pooltype.web`、`tangle.web`、`weave.web` 和完整 `tex.web` 生成的 `.p`/`.pool` 与参考 `tangle.exe` **逐字节相同**。
3. **WEAVE**：`weave.web` → `weave.p` → Rust `weave`。**WEAVE 4.5 只写一个 `.tex` 输出**（索引、模块名列表和目录都嵌在 `.tex` 中；没有 `.idx`）。Rust WEAVE 对 raw `weave.web`、`weave.web + TL weave.ch`、`weave.web + 我们自己的 weave.ch`、`tangle.web`、完整 `tex.web` 生成的 `.tex` 都与参考 `weave.exe` **逐字节相同**；`-p`、`-x`、缺失输入、致命容量错误和输出打开失败等路径也已对齐。
4. **TeX**：raw `tex.web` + 我们自写的 `changes/tex.ch` 经 Rust TANGLE 生成 `build/tex.p`/`build/tex.pool`（与 TeX Live 2026 `tangle.exe` 的产物逐字节相同），再编译为 Rust 的 `tex.exe`（`unsafe` 仅限带 `SAFETY` 注释的 variant-record overlay 访问器，以及由通用 `--unchecked-index` 选项为任意目标/程序生成的数组索引 helper；后者带 `SAFETY` 与 debug 断言且默认不启用，其余为 safe Rust）。它能构建/加载 **plain format** 和 **mini format**，并完整跑通 **TRIP** 两个阶段：`hello.dvi`（216 B）与参考逐字节相同；`trip.dvi`（2920 B）除 preamble 时间戳外相同，`tripos.tex`/`8terminal.tex` 逐字节相同；TRIP 日志/stdout 除 web2rust 身份 banner、TeX Live 专属 TeXk 提示与内存/字符串统计行外与参考一致。`changes/tex.ch` 也采用 TL `tex.ch` 的共享宿主适配：字符串池/内存/字体/栈等容量默认值为 TL 默认并可在运行时配置（`main_memory=250000`、`max_strings=15000`、`pool_size=200000` 等，见第 8 条）、`expand_depth=10000` 递归深度保护，以及无 `goto` 的输入缓冲溢出模块；TeX 与 e-TeX 共用同一组 hunk 并由测试校验同步。**身份文案（banner、`--help`、`--version`）全部是 web2rust 自己的**，不复制 TeX Live/kpathsea 的版本与版权文案。**终端宽度也不再固定**：Windows 上检测真实可见 console 宽度，输出换行、错误上下文宽度随之调整（见下文）。详见 [`notes/tex-implementation.md`](notes/tex-implementation.md)。
5. **DVItype**：raw `dvitype.web` + 自写 5-hunk `changes/dvitype.ch` → Rust `dvitype.exe`。支持 `-dpi`、`-magnification`、`-max-pages`、`-output-level`、`-page-start`、`-show-opcodes`、`-help`、`-version` 与默认 `.dvi` 扩展名；`hello.dvi`、`trip.dvi`、选项组合、坏 DVI、缺失输入（先打印 banner/选项摘要，再在 stderr 报 `<path>: 原因` / `<program>: `，exit 1）的 stdout/stderr/exit 与 TL 2026 一致（banner 除外），完整 536 页 `tex.dvi` 的 `-output-level=0`（22,132 B）与 `-output-level=2`（40,938,627 B）输出与参考**逐字节相同**。详见 [`notes/dvitype-bibtex-implementation.md`](notes/dvitype-bibtex-implementation.md)。
6. **BibTeX**：raw `bibtex.web` + 自写约 23-hunk `changes/bibtex.ch` → Rust `bibtex.exe`。支持 `AUXFILE[.aux]`、`-min-crossrefs=NUMBER`、`-terse`、`-help`、`-version`。`exampl`（TL `bibtex.test`）、`longline`、`auxinclude`（嵌套 `\@input`）、`bigauth`（57 KB 单条作者列表）以及缺 bib/style/aux、未定义引用等错误路径：stdout、`.bbl`、`.blg`（banner/动态扩容提示除外）与 exit code 全部对齐 TL 2026；`-terse` 与统计输出也已对齐。BibTeX 使用与 TL 缺省一致的字符串/哈希/缓冲容量与统计输出，但为静态容量（未移植动态数组增长；`bibtex-mem.test` 这类超限压力用例不在验收范围）。通用编译器对局部 `type` 声明的支持已记录为暂缓事项（BibTeX 唯一一处局部类型在 change file 中内联）；详见 [`notes/dvitype-bibtex-implementation.md`](notes/dvitype-bibtex-implementation.md)。
7. **e-TeX**：纯 e-TeX（**不是** TeX Live 的 pdfTeX-in-DVI-mode `etex`）。`sources/etex.web` 由 TeX Live 的 TIE 把 raw `tex.web` 与 `etexdir/etex.ch` 合成，再由我们自写的 `changes/etex.ch` 经 Rust TANGLE + `web2rust compile --target etex` 编译为 Rust `etex.exe`。支持 extended mode（INITEX 初始命令行行首 `*`）、`\eTeXversion`/`\numexpr`/`\detokenize`/`\unexpanded`/`\protected` 等 e-TeX 扩展原语，能构建/加载 extended-mode 的最小 format 与 `plain.fmt`；`plain hello.dvi`（216 B）与 TeX Live TeX 参考逐字节相同；并通过 TL `etexdir/etrip` 的 **e-TRIP** 两阶段（4,427 行日志除身份/日期/内存统计外与参考一致，`etrip.out` 逐字节相同）。完整 536 页 TeX82 文档压力验证（`scripts/stress-etex82.py`）通过：e-TeX 与 Rust TeX 生成的 2,832,168 B `tex.dvi` **逐字节相同**，除身份/`entering extended mode` 外日志/stdout 一致，0 错误、11 Overfull；动态容量默认值下内存 25,353/250,000、font_info 15,005/100,000，且与 TL 2026 参考 DVI 仅差 preamble 时间戳的 9 个数字字节。e-TeX 从 TL `tex.ch` 需要的容量默认值、`expand_depth` 递归保护和 goto-free 溢出模块现已是 `changes/tex.ch` 与 `changes/etex.ch` 的共同 hunk（parity test 校验逐字节同步）；`etex.ch` 只需额外处理 e-TeX log banner 与 32 位整数范围检查。不实现 pdfTeX 扩展，raw Pascal `.fmt` 不与 Web2C `.fmt` 互换。详见 [`notes/etex-implementation.md`](notes/etex-implementation.md)。
8. **动态容量（运行时可配置）**：TeX/e-TeX 的 `main_memory`、`max_strings`、`string_vacancies`、`pool_size`、`font_mem_size`、`font_max`、`buf_size`、`stack_size`、`param_size`、`nest_size`、`save_size`、`trie_size`、`dvi_buf_size` 由启动时的 `texmf.cnf`（支持 `name.program` 限定键）或 `WEB2RUST_CAP_<NAME>` 环境变量决定；默认值取 TL（`main_memory=250000`、`font_mem_size=100000`、`dvi_buf_size=16384` 等）。编译器新增通用运行时大小数组 `array[lo..host_capacity('key', default)±n] of T` 与运行时子界退化，runtime 新增容量解析（含 `TEXMFCNF`、`WEB2RUST_TEXMF_CNF`）；生成代码在 `ProgramState::new` 按容量分配 `Box<[T]>`，Pascal 容量全局量在初始化前赋值。`max_halfword` 扩到 29 位以支持 250,000 字主内存，`hash_size=15000`/`hyph_size=659` 静态对齐 TL。**这是启动时可配置容量，不是运行中自动扩容**；改 `main_memory` 会改变 `mem_top`，需重建 format。完整 536 页文档在不重编译的情况下用 `WEB2RUST_CAP_MAIN_MEMORY=30000`、`WEB2RUST_CAP_FONT_MEM_SIZE=16000`、`WEB2RUST_CAP_FONT_MAX=60` 仍通过；TRIP 用 `main_memory.tex/.initex=3000`、e-TRIP 用 `main_memory=3999`，内存/字体/栈统计与 TL 参考对齐。workspace **92 个测试**（TeX 7、e-TeX 5，含小容量 TRIP/e-TRIP 与直接环境变量覆盖）和 `clippy -D warnings` 通过，WSL/Linux 上 `tex`/`etex` 12/12 也通过。详见 [`notes/dynamic-capacity.md`](notes/dynamic-capacity.md)。
9. **pdfTeX 评估（不实施移植）**：确认 TL 的 `etex`/`pdftex` 是 pdfTeX（`\pdf*` 原语、PDF 输出、kpathsea/C 后端），与纯 e-TeX 目标不同。实测 `pdftex.web` 40,344 行 + 23 个 change 文件（TL Web2C `tex.ch` 5,171 行）+ 运行时 C/C++ 13,496 行（字体嵌入、图像、PDF 对象、压缩等），依赖 zlib/libpng/Xpdf/libmd5/kpathsea；`pdftex.defines` 有 103 个 C 函数钩子，`pdftex.web` 有至少 36 个 `^` 指针全局量与 139 个 `\pdf*` 原语。用 TL `tie`/`tangle` 生成 765,780 B 的 `pdftex.p` 后，本仓库解析器在开头 `#include "texmfmem.h"` 即停止。评估结论：**不建议在当前架构下启动完整移植**；若只需 PDF 输出，推荐继续 e-TeX + DVI→PDF（现有 536 页 PDF 已验证），若需 pdfTeX 兼容则优先复用 TL pdfTeX；仅在明确接受多 gate、数月量级和 C/C++ 依赖时才做 Gate 0 探针。详见 [`notes/pdftex-assessment.md`](notes/pdftex-assessment.md)。

**性能（2026-12 优化后）**：**第六轮按 Web2C C 对照报告落地通用优化**（自环 CFG、极小数组内联、通用二进制写循环批量写、通用 opt-in `--unchecked-index`；`input_ln` 例程特判因不通用已撤销，CFG lowerer 仅评估），在 WSL/Arch tmpfs 完整 TeX **61 轮交替公平 A/B** 中：**0.271→0.234 s（-13.9%）**，比 Arch TL 的 0.240 s 中位快约 **2.5%**（均值基本持平），距 Web2C C 参考 0.217 s 约 **7.6%**；instructions **2.577G→1.941G（-24.7%）**、branches **-39.8%**、L1 loads **-28.1%**、cycles **-14.1%**；DVI 仍为 2,833,704 B（SHA-256 `6c72cc1d…`）；相对 C 的 instructions 差距由 +48.4% 收窄到 +11.8%，branches +64.5%→-0.9%，cycles +26.8%→+8.9%。以下保留前五轮记录。release profile 开启 `lto = true`、`codegen-units = 1`；修复了 runtime 的逐行 stdout 刷新、输出文件无缓冲、`TextFile` 按值 clone 复制整个输入（O(n²)）、TFM 全树索引、CFG 逐语句分派，以及逐字符 `TextFile` 输入/输出快路径、case-match 目标内联、单状态循环化简等瓶颈；第五轮把 Pascal variant record 从 `Cell<[u8;8]>` 字节缓冲改成 `UnsafeCell<repr(C) union>`（unsafe 块均带 `SAFETY` 说明），并清零全 workspace clippy 警告。**Windows 原生基准**：最新四目标均快于 TeX Live 2026——POOLtype 1000× 185.4 ms vs 2533.3 ms（13.7×）、TANGLE `tex.web` 28.2 vs 653.8 ms（23.2×）、WEAVE `tex.web` 46.1 vs 759.9 ms（16.5×）、TeX 536 页完整排版 **Rust 0.278 s vs TL 0.850 s（快 3.06×，5 次交替；DVI 2,833,704 vs 2,832,168 B）**（Windows 上 TL TANGLE/WEAVE 有约 0.6–0.9 s 启动开销，会放大倍数）。**WSL/Arch Linux tmpfs 公平复测**（Rust 二进制、输入、输出均在 `/tmp`；TL 留 `/usr/sbin`，因其 kpathsea 前缀不能移动）：第五轮完整 TeX 31 轮交替 A/B **0.268→0.258 s（-3.6%）vs TL 0.231 s（慢 1.12×）**；硬件计数 instructions **-3.8%**、cycles **-2.4%**、task-clock **-3.4%**。TANGLE/WEAVE 最终公平复测：TANGLE tangle/weave/tex 中位 **2.75/3.77/13.68 ms vs TL 3.43/4.39/16.85 ms（0.802–0.857×，快 16.6–24.7%）**，WEAVE **4.87/6.49/32.71 ms vs TL 5.97/7.86/37.95 ms（0.816–0.862×，快 16.0–22.5%）**；POOLtype 逻辑未变（仅生成头/字面量 lint 调整），沿用第 9 节公平复测（1000× 102.8 vs 307.3 ms，快 2.99×）。详见 [`notes/performance.md`](notes/performance.md) 第 9–12 节。 **注意**：本节记录的性能基准与 DVI 大小（2,833,704 B）早于动态容量改动；当前默认 `dvi_buf_size=16384` 后完整文档 DVI 为 2,832,168 B，其余大文档性能结论仍成立（见第 8 条里程碑与 `notes/dynamic-capacity.md`）。

```
sources/*.web + changes/*.ch
        │ Rust TANGLE
        ▼
build/*.p (+ build/*.pool)           ── ignored intermediate ──
        │ web2rust parse → build/*.ast ── ignored intermediate ──
        │ web2rust compile (--target simple|tangle|weave|tex|etex|dvitype|bibtex)
        ▼
targets/*/src/*.rs                    ── kept generated Rust source ──
        │ cargo build
        ▼
target/debug/{pooltype,tangle,weave,tex,etex,dvitype,bibtex}.exe   ── ignored build output ──
```

## 现在能用什么

| 路径 | 内容 |
| --- | --- |
| [`crates/web2rust-pascal/`](crates/web2rust-pascal/) | 手写 byte lexer、手写递归下降 parser、带 span 的 AST、紧凑 AST dump。无 parser generator。 |
| [`crates/web2rust-codegen/`](crates/web2rust-codegen/) | 常量/类型/名字解析、语义检查、CFG goto lowering、前向声明、Tangle Pascal 子集 → Rust（variant-record union 访问器使用带安全说明的局部 `unsafe`；显式 `--unchecked-index` 时额外生成带 `SAFETY`/debug 断言的数组 helper，默认不生成，其余 safe）；支持 `real`、variant record、typed/宽元素文件与数组、值数组参数、字符数组整体输出、二进制定位/字节读取、实数格式化、**运行时容量数组**（`host_capacity` 上界、`Type::DynamicArray`，仅程序级全局）以及 TeX/e-TeX/DVItype/BibTeX 目标。 |
| [`crates/web2rust-runtime/`](crates/web2rust-runtime/) | `Session`、`TextFile`（输入字节游标、延迟打开输入、惰性输出文件、`Closed`/`Stdout`、动态文件名与宽元素读写、`set_pos`/`cur_pos`、实数/字符数组输出）、Simple/Tangle/Weave/Tex/Etex/DVItype/BibTeX 七套 CLI、文件命名/搜索、stdout/stderr 宿主原语、`fail`/`halt`、**运行时容量配置**（`WEB2RUST_CAP_*`、`TEXMFCNF`/`WEB2RUST_TEXMF_CNF` 整数赋值，含 `name.program` 限定键）；TeX 与 e-TeX 各自内嵌 TANGLE 字符串池作为无 `TEX.POOL` 时的兜底。无第三方依赖。 |
| [`crates/web2rust-cli/`](crates/web2rust-cli/) | `web2rust` 编译器驱动：`parse` 与 `compile`。**命令行解析使用 `clap` derive**。 |
| [`targets/pooltype/`](targets/pooltype/) | 生成的 POOLtype bin crate；`tests/differential.rs` 跑参考 golden 与现场参考差分。 |
| [`targets/tangle/`](targets/tangle/) | 生成的 Tangle bin crate；`tests/differential.rs` 回放 35 个 fixture + 3 个真实参考案例并验证自举。 |
| [`targets/weave/`](targets/weave/) | 生成的 WEAVE bin crate；`tests/differential.rs` 回放 33 个 fixture + 3 个真实参考案例，并测试自处理、致命路径和 `tex.web`。 |
| [`targets/tex/`](targets/tex/) | 生成的 Rust TeX bin crate；`src/tex.rs` 约 1.85 MB；`tests/differential.rs`（7 个测试）校验 mini 往返、plain format/hello DVI、TRIP stage 1/2（`texmf.cnf` 的 `main_memory.tex/.initex=3000` 等小容量）、运行时容量环境变量覆盖，以及共享容量与 `expand_depth` 保护来自 `changes/tex.ch`。 |
| [`targets/etex/`](targets/etex/) | 生成的 Rust e-TeX bin crate；`src/etex.rs` 约 2.26 MB；`tests/differential.rs`（5 个测试）校验 e-TeX CLI 身份、最小 extended-mode format 与 `\eTeXversion`/`\numexpr`/`\detokenize`/`\unexpanded`/`\protected`、extended-mode `plain.fmt` 构建与 hello DVI 对 TeX 参考逐字节一致、e-TRIP 两阶段日志/输出对 TL 参考的差分（夹具含小容量 `texmf.cnf`），以及 `changes/tex.ch`/`changes/etex.ch` 共享 hunk 的逐字节同步。 |
| [`targets/dvitype/`](targets/dvitype/) | 生成的 Rust DVItype bin crate；`src/dvitype.rs` 约 150 KB；`tests/differential.rs` 对照 hello/trip/选项/坏 DVI 参考捕获。 |
| [`targets/bibtex/`](targets/bibtex/) | 生成的 Rust BibTeX bin crate；`src/bibtex.rs` 约 540 KB；`tests/differential.rs` 对照 exampl/longline/auxinclude/bigauth/错误路径/terse 参考捕获。 |
| [`sources/pooltype.web`](sources/pooltype.web)、[`changes/pooltype.ch`](changes/pooltype.ch) | POOLtype 上游源与我们的 2-hunk change file。 |
| [`sources/tangle.web`](sources/tangle.web)、[`changes/tangle.ch`](changes/tangle.ch) | Tangle 上游 Knuth 源与我们自写的 change file。 |
| [`sources/weave.web`](sources/weave.web)、[`changes/weave.ch`](changes/weave.ch) | WEAVE 上游 Knuth 源与我们自写的 change file。 |
| [`sources/tex.web`](sources/tex.web)、[`changes/tex.ch`](changes/tex.ch) | Knuth raw `tex.web`（1,031,999 B，未加 TL/Web2C change）与我们自写的 64-hunk Rust 宿主适配 change file（含 TL 共享的字符串池/内存/字体等运行时容量、29 位 halfword、`expand_depth` 保护与 goto-free 溢出模块）。 |
| [`sources/etex.web`](sources/etex.web)、[`changes/etex.ch`](changes/etex.ch) | `tex.web` + TeX Live 2026 `etexdir/etex.ch` 经 TIE 合成的纯 e-TeX WEB（1,182,798 B）与自写 change file（65 hunk）：共享 hunk 与 `changes/tex.ch` 逐字节一致，另含 e-TeX log banner/`entering extended mode` 与 `\numexpr` 范围检查。 |
| [`sources/dvitype.web`](sources/dvitype.web)、[`changes/dvitype.ch`](changes/dvitype.ch) | Knuth raw `dvitype.web`（103,952 B）与自写 5-hunk change file（身份、stderr/exit、`-show-opcodes`、host 选项）。 |
| [`sources/bibtex.web`](sources/bibtex.web)、[`changes/bibtex.ch`](changes/bibtex.ch) | Knuth raw `bibtex.web`（384,455 B）与自写宿主/容量/统计适配 change file（非 Web2C change）。 |
| [`targets/*/src/*.rs`](targets/) + [`crates/web2rust-runtime/src/tex_pool.rs`](crates/web2rust-runtime/src/tex_pool.rs) / [`etex_pool.rs`](crates/web2rust-runtime/src/etex_pool.rs) | **保留在版本库中的生成 Rust 源代码**：`web2rust compile` 输出，以及 TeX/e-TeX 内嵌的 TANGLE 字符串池字节表；`cargo build` 不依赖 `build/`。 |
| [`tests/fixtures/pooltype/`](tests/fixtures/pooltype/) | POOLtype 34 个内容 golden、manifest、CLI/环境观测及 README。 |
| [`tests/fixtures/tangle/`](tests/fixtures/tangle/) | Tangle 50 个 exact golden（35 fixture + 12 CLI + 3 real）+ 14 个观测；含回放工具和 [README](tests/fixtures/tangle/README.md)。 |
| [`tests/fixtures/weave/`](tests/fixtures/weave/) | WEAVE 48 个 exact golden（33 fixture + 12 CLI + 3 real）+ 13 个观测；含回放工具和 [README](tests/fixtures/weave/README.md)。 |
| [`tests/fixtures/tex/`](tests/fixtures/tex/) | 参考 TeX Live 2026 的 10 个 case、29 个 replay 行、5 个 INFO 观测、DVI/TFM/输入/期望输出；含 [README](tests/fixtures/tex/README.md) 和 `tools/check_fixtures.py`。 |
| [`tests/fixtures/etex/`](tests/fixtures/etex/) | e-TeX 最小 extended-mode format 源 `etex.ini`、TL `etexdir/etrip` 的 e-TRIP 源/输入/参考日志与 `etrip.tfm`、小容量 `texmf.cnf`（`main_memory=3999` 等），以及 [README](tests/fixtures/etex/README.md)；plain 测试复用 TeX 夹具中的 `plain.tex`/`hyphen.tex`/`hello.tex` 和参考 `hello.dvi`，无需另存捕获。 |
| [`tests/fixtures/dvitype/`](tests/fixtures/dvitype/) | 参考 DVItype 捕获：hello/trip DVI、cmr10 TFM、缺 TFM/坏 DVI、选项与 opcode 列表的期望 stdout/stderr（10 个文件）。 |
| [`tests/fixtures/bibtex/`](tests/fixtures/bibtex/) | 参考 BibTeX 捕获：exampl/bigauth/auxinclude/longline/badbib 的 aux/bib/bst、期望 stdout/`.bbl`/`.blg`、exit code 与 terse 输出（41 个文件）。 |
| [`tests/fixtures/tangle/tools/check_fixtures.py`](tests/fixtures/tangle/tools/check_fixtures.py)、[`tests/fixtures/weave/tools/check_fixtures.py`](tests/fixtures/weave/tools/check_fixtures.py)、[`tests/fixtures/tex/tools/check_fixtures.py`](tests/fixtures/tex/tools/check_fixtures.py) | 对任意候选二进制回放/抓取 manifest 的原始字节工具（TeX 版支持日期/banner/DVI 归一化与 `--include-info`）。 |
| [`notes/tangle-reference.md`](notes/tangle-reference.md)、[`notes/tangle-pascal-subset.md`](notes/tangle-pascal-subset.md) | Tangle 参考探测报告与 Pascal 构造/语义风险分析。 |
| [`notes/weave-reference.md`](notes/weave-reference.md)、[`notes/weave-pascal-subset.md`](notes/weave-pascal-subset.md) | WEAVE 参考探测报告与 Pascal/致命路径/运行时分析。 |
| [`notes/pooltype-reference.md`](notes/pooltype-reference.md) | 参考 `pooltype.exe` 的 `eof/eoln/readln`、错误路径、字节映射和 CLI 探测报告。 |
| [`notes/tex-reference.md`](notes/tex-reference.md)、[`notes/tex-pascal-subset.md`](notes/tex-pascal-subset.md)、[`notes/tex-implementation.md`](notes/tex-implementation.md)、[`notes/dynamic-capacity.md`](notes/dynamic-capacity.md) | TeX Live 2026 CLI/输出参考探测、raw TeX 的 Pascal 子集与风险分析、本仓库 TeX 移植实现/验证/已知差异记录，以及运行时容量设计、配置、验证与限制。 |
| [`notes/dvitype-bibtex-implementation.md`](notes/dvitype-bibtex-implementation.md) | DVItype/BibTeX 的宿主适配、新增通用 compiler/runtime 能力、参考对比、已知差异与容量/动态数组限制。 |
| [`notes/etex-implementation.md`](notes/etex-implementation.md) | e-TeX 的 TIE/TANGLE 来源、`etex.ch` 对 TeX Live `tex.ch` 的显式依赖（`expand_depth`、容量、溢出模块）、runtime 内嵌 pool、验证结果与限制。 |
| [`notes/pdftex-assessment.md`](notes/pdftex-assessment.md) | pdfTeX 的源码/依赖/编译器缺口实测，DVI-mode/最小 PDF/完整兼容的分阶段代价，以及“不立即移植、优先复用 DVI→PDF 或 TL pdfTeX”的决策依据。 |
| [`notes/performance.md`](notes/performance.md)、[`scripts/benchmark-pooltype.py`](scripts/benchmark-pooltype.py)、[`scripts/benchmark-tangle.py`](scripts/benchmark-tangle.py)、[`scripts/benchmark-weave.py`](scripts/benchmark-weave.py)、[`scripts/benchmark-tex82.py`](scripts/benchmark-tex82.py)、[`scripts/stress-etex82.py`](scripts/stress-etex82.py) | 四个目标的性能基线与优化记录；可复现的 release-vs-TeX-Live 基准脚本（含输出一致性校验）；536 页 TeX82 全文档压力脚本（支持与 TL DVI 比较时间戳之外的全部字节）。 |
| [`examples/tex-web/`](examples/tex-web/) | TeX82 文档（536 页）的复现说明；生成的 [`out/tex-web/tex82.pdf`](out/tex-web/tex82.pdf)、首页/目录 PNG 与 benchmark JSON 位于 ignored 的 `out/`。 |

## 目录结构与生成物

* **手写/上游源**：`sources/*.web`、`changes/*.ch`、`crates/`、`scripts/`、`notes/`、`examples/`、`tests/fixtures/`。
* **保留的生成 Rust 源**：`targets/*/src/*.rs`（web2rust 生成）与 `crates/web2rust-runtime/src/tex_pool.rs`/`etex_pool.rs`（由 `build/tex.pool`/`build/etex.pool` 生成的字节表）。只 `cargo build` 不需要 `build/`。
* **ignored 中间文件 `build/`**：Tangle 生成的 `*.p`/`*.pool`（`pooltype.p`、`tangle.p`、`weave.p`、`tex.p`、`tex.pool`、`etex.p`、`etex.pool`、`dvitype.p`、`bibtex.p`）与 `web2rust parse` 的 `*.ast`（`pooltype.ast`、`tangle.ast`、`weave.ast`、`tex.ast`、`etex.ast`、`dvitype.ast`、`bibtex.ast`）。由 `scripts/regenerate-*.ps1` 重建，测试会读取这些文件。
* **ignored 输出 `out/`**：`tex82.pdf`、页面 PNG、benchmark JSON 等渲染/测量结果；TeX 运行也会产生 `.dvi`/`.fmt`/`.log`。
* `.gitignore` 还兜底忽略 `*.p`、`*.pool`、`*.ast`、`*.fmt`、`*.dvi`、`*.log`、`*.tex`、`*.pdf`、`*.png` 等中间/输出类型；但 `tests/fixtures/**` 是**参考捕获**（有意包含期望的 `.dvi`/`.log`/`.p`/`.pool`/`.tex` 字节），通过 `!tests/fixtures/**` 保持跟踪。
* **全新 checkout**：先运行 `pwsh -File scripts/regenerate-all.ps1` 生成 `build/`，再 `cargo test --workspace`；生成的 Rust 源已保留，因此 `cargo build` / 直接运行目标不需要先生成中间文件。

## 快速开始

需要 Rust（edition 2024；在 rustc 1.102.0-nightly 上验证）。`web2rust-cli` 使用 `clap` 做参数解析和帮助生成；`web2rust-runtime` 和生成的程序仍然只依赖 std。

```powershell
# 0. 全新 checkout / 清理后：生成 ignored 的 build/ 中间文件并重建所有目标
pwsh -File scripts/regenerate-all.ps1

# 1. 看 AST（parse 总是打印紧凑 AST；--ast 是显式可读写法）
cargo run -p web2rust-cli -- parse build/pooltype.p --ast
cargo run -p web2rust-cli -- parse build/tangle.p | Select-Object -First 30
cargo run -p web2rust-cli -- parse build/weave.p  | Select-Object -First 30
cargo run -p web2rust-cli -- parse build/tex.p    | Select-Object -First 30
cargo run -p web2rust-cli -- parse build/etex.p   | Select-Object -First 30
cargo run -p web2rust-cli -- parse build/dvitype.p | Select-Object -First 30
cargo run -p web2rust-cli -- parse build/bibtex.p | Select-Object -First 30

# 2. 重新生成 POOLtype 目标
cargo run -p web2rust-cli -- compile build/pooltype.p `
  -o targets/pooltype/src/pooltype.rs --program-name pooltype --input-extension pool --unchecked-index
cargo run -p pooltype -- tex.pool

# 3. 重新生成 Tangle / Weave / TeX 目标（分别启用它们自己的 CLI 与文件约定）
cargo run -p web2rust-cli -- compile build/tangle.p `
  -o targets/tangle/src/tangle.rs --program-name tangle --target tangle --unchecked-index
cargo run -p web2rust-cli -- compile build/weave.p `
  -o targets/weave/src/weave.rs --program-name weave --target weave --unchecked-index
cargo run -p web2rust-cli -- compile build/tex.p `
  -o targets/tex/src/tex.rs --program-name tex --target tex --unchecked-index
cargo run -p web2rust-cli -- compile build/etex.p `
  -o targets/etex/src/etex.rs --program-name etex --target etex --unchecked-index
cargo run -p web2rust-cli -- compile build/dvitype.p `
  -o targets/dvitype/src/dvitype.rs --program-name dvitype --input-extension dvi --target dvitype --unchecked-index
cargo run -p web2rust-cli -- compile build/bibtex.p `
  -o targets/bibtex/src/bibtex.rs --program-name bibtex --target bibtex --unchecked-index
cargo build -p tangle -p weave -p tex -p etex -p dvitype -p bibtex

# 4. 在临时目录里运行 Rust TANGLE 或 WEAVE（输出落在当前目录）
cargo build -p weave
$repo = (Get-Location).Path
$d = New-Item -ItemType Directory (Join-Path $env:TEMP "weave-demo")
Copy-Item sources/weave.web $d
Push-Location $d
& (Join-Path $repo 'target\debug\weave.exe') weave.web
# 生成 $d\weave.tex；stdout 打印进度，详见下文“WEAVE 里程碑细节”
Pop-Location

# 5. 全部测试（解析器、codegen、runtime、CLI、七个目标与差异回放）
cargo test --workspace
```

一键重建脚本：

```powershell
pwsh -File scripts/regenerate-pooltype.ps1       # 用本机 tangle.exe；重建 pooltype.p/.ast/.rs
pwsh -File scripts/regenerate-tangle.ps1         # 自举：重建 tangle.p/.ast/.rs 并验证不动点
pwsh -File scripts/regenerate-tangle.ps1 -Tangle C:\texlive\2026\bin\windows\tangle.exe
pwsh -File scripts/regenerate-weave.ps1          # 用 Rust Tangle 处理 weave.web+weave.ch；重建 weave.p/.ast/.rs 并自处理验证
pwsh -File scripts/regenerate-weave.ps1 -Tangle C:\texlive\2026\bin\windows\tangle.exe
pwsh -File scripts/regenerate-tex.ps1            # 用 Rust Tangle 处理 tex.web+tex.ch；重建 tex.p/.pool/.ast/.rs 并构建 tex
pwsh -File scripts/regenerate-tex.ps1 -Tangle C:\texlive\2026\bin\windows\tangle.exe
pwsh -File scripts/regenerate-etex.ps1           # 用 Rust Tangle 处理 etex.web+etex.ch；重建 etex.p/.pool/.ast/.rs 并构建 etex
pwsh -File scripts/regenerate-etex.ps1 -Tangle C:\texlive\2026\bin\windows\tangle.exe
pwsh -File scripts/regenerate-dvitype.ps1         # 用本机 tangle.exe 处理 dvitype.web+dvitype.ch；重建 dvitype.p/.ast/.rs
pwsh -File scripts/regenerate-bibtex.ps1          # 用本机 tangle.exe 处理 bibtex.web+bibtex.ch；重建 bibtex.p/.ast/.rs
pwsh -File scripts/regenerate-all.ps1             # 依次运行上面七个脚本
```

性能基准（先 `cargo build --release -p pooltype -p tangle -p weave -p tex`）：

```powershell
python scripts/benchmark-pooltype.py --runs 5   # 1x..1000x build/tex.pool
python scripts/benchmark-tangle.py   --runs 7   # tangle/weave/tex WEB + changes
python scripts/benchmark-weave.py    --runs 7   # tangle/weave/tex WEB → .tex
python scripts/benchmark-tex82.py    --runs 5   # 536 页 tex.tex → DVI（需 TL TFM/webmac）
```

Linux/Arch 下需安装 `texlive-basic` 以提供 plain 宏、CM TFM、`webmac.tex` 与 `texmf.cnf`；脚本默认选 `target/release/<name>`（Windows 为 `.exe`）并用 `PATH` 查找 TL 工具，TFM 自动搜索包含 `/usr/share/texmf-dist/fonts/tfm`。如果像本仓库的 WSL 测试那样使用自定义 `CARGO_TARGET_DIR`（如 `target/linux-wsl`），给脚本加 `--rust-*` 参数指向对应 release 二进制即可。

结果写到 ignored 的 `out/`；当前基线、各阶段耗时和根因见 [`notes/performance.md`](notes/performance.md)。

`*.p`、`*.pool`、`*.ast` 写入被 ignore 的 `build/`；`targets/*/src/*.rs` 与
`crates/web2rust-runtime/src/tex_pool.rs`/`etex_pool.rs` 是保留下来的生成 Rust 源；`out/` 存放被
ignore 的 PDF/PNG/JSON 等输出。

`web2rust compile` 接受 `--target simple|tangle|weave|tex|etex|dvitype|bibtex`（默认 `simple`）：

* `simple`：Wirth 风格的位置参数，每个输入一个参数（POOLtype）。
* `tangle`：`CliMode::Tangle`，绑定 `webfile`/`changefile`/`pascalfile`/`pool`，带 `.p/.pool` 命名、标识符选项和 Tangle 的 `-` change 捷径。
* `weave`：`CliMode::Weave`，绑定 `webfile`/`changefile`/`texfile`；只产生一个 `.tex` 输出，支持 `-p`/`-x`、延迟打开输入（使 banner 先于输入缺失诊断出现）、`stderr` 写目标以及致命路径的 history 输出。
* `tex`：`CliMode::Tex`，不按 Pascal 程序头绑定固定输入文件，文件由 TeX 自己在运行时按名字打开；生成代码使用 `web2rust-runtime` 的动态 TeX 文件和 TeX CLI/banner/格式注释宿主接口。
* `etex`：`CliMode::Etex`，与 `tex` 相同的动态文件/格式/终端模型，但默认格式名为 `etex`，banner/help/version 标识为 e-TeX；runtime 为无 `TEX.POOL` 的启动选择内嵌 `ETEX_POOL`，并输出 e-TeX 的 `entering extended mode` 语义（后者由生成的 e-TeX 程序自身判断）。
* `dvitype`：`CliMode::Dvitype`，绑定一个 `.dvi` 输入参数，支持 DVItype 的选项/页起始/输出级别/opcode 注释；TFM 文件在运行时按名打开。
* `bibtex`：`CliMode::Bibtex`，由 runtime 解析一个 AUXFILE 与 `-min-crossrefs`/`-terse`；aux/bib/bst/log/bbl 全部由生成的 BibTeX 在运行时按名打开，支持 `BIBINPUTS`/`BSTINPUTS`。

`--unchecked-index` 是独立于 `--target` 的通用编译选项（默认关闭）：开启后**任意目标/任意程序**的数组索引改用带 `SAFETY` 注释和 debug `debug_assert!` 的 `__index`/`__index_mut` helper（release 用 `get_unchecked`）；不传该选项时保持 checked 索引生成。当前七个 checked-in target 的 `scripts/regenerate-*.ps1` 统一传入该选项；这不是 TeX 专属行为。

## TANGLE 里程碑细节

### 源、出处与哈希

* `sources/tangle.web`：Knuth 的 Tangle 4.6 WEB 源，来自 TeX Live source trunk 的 `texk/web2c/tangle.web`。SHA-256 `60bb22ffeec81e10682ca903c2ccc5ba5c94eb9fe42387a01afc3173e681bf57`（130,406 字节）。
* `changes/tangle.ch`：**本仓库自写**，不是 Web2c 的 `tangle.ch`。16,994 字节 / 460 行 / 45 个 hunk；TeX Live 原版约 30 KB / 911 行。SHA-256 `c71e421d57ab207ed4f9f5ae3779cc521507a51b47030f3d7ab31b643b8219ad`。
* `build/tangle.p`（ignored 生成物）：由我们的 `tangle.ch` 处理 raw `tangle.web` 得到（bootstrap 时使用本机 TeX Live `tangle.exe`，之后由 Rust Tangle 自举验证同一字节）。48,189 字节 / 838 行；SHA-256 `7ccc17daad929767097050c33a713ff4ab2f7f2bcd1377df1e107557f2e4ea1b`。
* `build/tangle.ast`（ignored 生成物）：`web2rust parse` 生成的紧凑 AST 快照。
* `targets/tangle/src/tangle.rs`：`web2rust compile --unchecked-index` 从 `build/tangle.p` 生成；224,459 字节 / 3,844 行，**不要手改**。
* 参考二进制：`C:\texlive\2026\bin\windows\tangle.exe`，`TANGLE 4.6 (TeX Live 2026)`。

### `changes/tangle.ch` 做了什么

1. **Rust 宿主的系统适配**（我们自己的写法，不照搬 Web2c 的 C/CLI/kpathsea 补丁）：
   * 终端输出 `term_out` 映射为标准 Pascal `output`，删除 `TTY:` 初始化和终端变量声明；`break(term_out)` 变为 flush；
   * `pool` 不在初始化时 `rewrite`，由 runtime 在第一次 `write(pool,...)` 时惰性创建；没有字符串时不产生空 `.pool`，旧 pool 文件也不会被删；
   * 唯一的非局部 `goto`（`jump_out`）替换为宿主 `halt(1)`；`history > 1` 时在主程序末尾 `new_line; halt(1)`；
   * `hostoptionbool`/`hostoptionint` 两个宿主内建函数读取运行时解析出的选项。
2. **与 TeX Live Tangle 行为一致的算法/扩展 hunk**：
   * 容量提升（`buf_size=1000`、`max_bytes/max_toks=65535`、`max_names/texts=10239`、`hash_size=8501`、`stack_size=100`、`max_id_length=50`、`def_unambig_length=32`）；
   * 32 位数值宏编码（2^30 偏移/哨兵）、更大的数字扫描和溢出检查；
   * 标识符 chopping 与输出时 case/underline 选项（`-mixedcase` 默认、`-underline`、`-lowercase`/`-uppercase`、`-strict`/`-loose`）；
   * 小写运算符输出、8-bit `xchr` 映射、TeX Live 的 `[#]` parametric2 宏扩展及其括号平衡修复、字符串宏名拒绝等。
3. **没有**放进 change file 的：getopt 表、kpathsea 命名/搜索、C stdio、终端输入、C 版帮助文案等（都在 runtime/CLI 层）。

### Tangle 验证结果

* `targets/tangle/tests/differential.rs` 回放 manifest 的 **35 个手写 fixture run + 3 个真实案例**：全部 `.p`/`.pool`、exit、stderr 逐字节相同；stdout 除首行 banner 外逐字节相同；无多余/意外修改文件。
* 真实参考输出：`pooltype.web + changes/pooltype.ch` → 3,167 B `pooltype.p`（等于 `build/pooltype.p`）；`pooltype.web` 无 change → 3,277 B；raw `tangle.web` → 45,685 B `tangle.p`（SHA-256 `57f47199…`）。
* **自举/不动点**：Rust Tangle 处理 `sources/tangle.web + changes/tangle.ch` 得到 48,189 B `tangle.p`，与 `build/tangle.p` 完全相同；生成的 Rust Tangle 再运行仍相同。
* **完整 `tex.web`**（1,031,999 B，raw，无 change，手工差分）：`tex.p` 356,839 B（SHA-256 `179172ac…`）、`tex.pool` 25,916 B（SHA-256 `28a9b5fd…`），与参考相同；stdout 除 banner 外相同。
* **`weave.web`**：`weave.p` 93,570 B，SHA-256 `722add41…`，与参考相同；无 `.pool`。
* `notes/tangle-reference.md` 与 `check_fixtures.py` 记录了全部行为；严格模式会因 banner/help/version 报 stdout 差异，`.p/.pool/exit/stderr` 无差异。

### 有意的 Tangle 差异

* **banner**：`This is TANGLE, Version 4.6 (web2rust)`；参考为 `(TeX Live 2026)`。这是正常运行的 stdout 唯一已知差异。
* **`--help` / `--version`**：web2rust 自己的简洁文案；语义、流、退出码和首次出现者获胜顺序一致。
* **kpathsea / OS**：不做 `WEBINPUTS`/TEXMF 搜索；直接路径的 `.web/.ch` 规则、回退、默认/显式输出命名已实现。
* **参数传递**：`var` 参数目前 copy-in/copy-out，不是真别名（Tangle 唯一的 `var` 参数 `inputln(var f:textfile)` 在此语义下等价；未来 TeX 需要真 `&mut` 或别名分析）。值参数是真正的 `mut` 局部。
* **整数 subrange**：统一用 `i32`（Web2c 可能用更窄的 C 类型截断越界赋值）。
* **goto**：只支持 routine 内的本地 label；Tangle 的非局部 `jump_out` 已由 change file 改为 `halt`。

## WEAVE 里程碑细节

### 源、出处与哈希

* `sources/weave.web`：Knuth 的 WEAVE 4.5 WEB 源，来自 TeX Live source trunk 的 `texk/web2c/weave.web`。187,257 字节；SHA-256 `cfc60754a531e242407e184860ea3063f27f37f4e804e2ae0b27b50e29a8d352`。
* `changes/weave.ch`：**本仓库自写**（不是 Web2c 的 `weave.ch`）。11,994 字节 / 350 行 / 36 个 hunk；TeX Live 原版约 25.5 KB。SHA-256 `8beb0e36fc234bdb5fdba1afeaf5d6f0d8a80e241b886da6f6010a8af16f76bb`。
* `build/weave.p`（ignored 生成物）：用 `sources/weave.web + changes/weave.ch` 经 Tangle（Rust Tangle 或 TeX Live Tangle 结果相同）生成。95,669 字节 / 1,608 行；SHA-256 `a2899efe4cbbbc6e71947a8cc9b97834f75c3ae69f2d7ca1f1cbf2f2a8752555`。
* `build/weave.ast`（ignored 生成物）：`web2rust parse` 生成的紧凑 AST 快照；192,509 字节。
* `targets/weave/src/weave.rs`：`web2rust compile --target weave --unchecked-index` 生成；413,299 字节 / 6,150 行，**不要手改**。
* 参考二进制：`C:\texlive\2026\bin\windows\weave.exe`，`WEAVE 4.5 (TeX Live 2026)`。

### 重要事实：只有一个 `.tex` 输出

WEAVE 4.5 / TeX Live 2026 **没有 `.idx` 输出**，也不写 `.pool`，没有 `-c` 或 `-o` 选项。索引、模块名表、目录以及（有 change 时的）`\ch` 列表全部嵌在唯一的 `.tex` 中。`-x` 的作用是：

* 不记录交叉引用、不做 Phase III 索引块/模块表/目录；`.tex` 以 `\vfill\end` 结束；
* stdout 不再打印 `Writing the index...`，`Done.` 直接跟在前一阶段星号之后。

`-p` 只把开头的 `\input webmac` 换成 `\input pwebmac`，其余输出相同。两个选项都是布尔、可叠加、与顺序无关。选项表只有 `help`, `version`, `p`, `x`；没有 `-c`/`-o`/`-length` 等 Tangle 选项。命令行形态为：

```
weave [OPTION] WEBFILE[.web] [{CHANGEFILE[.ch]|-} [OUTFILE[.tex]]]
```

支持单/双横线、GNU 风格选项置换（可出现在位置参数前后）、`--`、唯一前缀缩写（如 `-h`, `-v`, `--p`）；`-` 只在 CHANGEFILE 位置表示空 change，不是 stdin。`-px` 这种捆绑不被支持（会报 unknown option）。

### `changes/weave.ch` 做了什么

我们的 change file 共 36 个 hunk，比 Web2c 版小很多，只保留两类内容：

1. **Rust 宿主的适配**：
   * `term_out` 映射到 Pascal 标准 `output`，删除 `term_out: text_file` 及其 `rewrite(term_out,'TTY:')`；
   * `jump_out`（唯一的非局部 `goto`）改为打印 `@<Print the job |history|@>`，`new_line`，再 `halt(1)`；
   * `fatal_error` 使用新增的 `stderr` 写目标：`write(stderr, #)`，随后仍执行 `error; mark_fatal; jump_out`。因此容量溢出等 fatal 消息写到 **stderr**（无换行），stdout 仍打印源码位置、fatal history 行，exit 1；这正与参考一致；
   * 新增 `no_xref` / `pdf_output` 全局，并在初始化时用 `host_option_bool('x')` / `host_option_bool('p')` 从 runtime 取得 `-x`/`-p`；
   * 主程序末尾 `new_line; if history > 1 then halt(1)`，正常/非致命错误退出码与参考一致。
2. **与 TeX Live WEAVE 行为一致的算法/扩展 hunk**（29 个取自 TL `weave.ch` 的行为部分，改写为我们的宿主适配）：
   * 大容量常量（`max_bytes=65535`、`max_names=10239`、`max_modules=4000`、`hash_size=8501`、`buf_size=1000`、`longest_name=10000`、`max_refs/max_toks=65535`、`max_texts=10239`、`max_scraps=10000`、`stack_size=2000`、`ww=3`）；
   * 8-bit `xchr` 映射、注释标记修复、`in_module_name` 的 `get_line` 保护、`no_xref` 对 `new_xref`/Phase III 的保护、`squash`/`reduce` 重写与 `k=0` 特例、TeX 部分拒绝 verbatim 等；
   * 保留 `@d banner` 改为 `This is WEAVE, Version 4.5 (web2rust)`。
3. **没有**放进 change file 的：getopt/`parse_arguments`、kpathsea 查找、`kpse_open_file`、C stdio、`term_in`/调试终端、`fexit`/`uexit`、C 版帮助/版本文案、`file of ASCIIcode`/`getc` 等 Web2c 特有改写。

### WEAVE 的输出/生命周期要点

* 输出名默认 `basename_change_suffix(web_name, '.web', '.tex')`（放当前目录；`.web` 大小写不敏感），显式 OUTFILE 用 `extend_filename(out, 'tex')`（无后缀加 `.tex`，已有后缀原样保留）；`dotted.name` → `dotted.name.tex`，`sub/basic.web` → `basic.tex`。
* **顺序**：WEAVE 在 `initialize` 中先打开/截断 `.tex` 并写入 12 字节的前导 `\input webma`（`-p` 时为 `\input pwebma`），然后打印 banner，再在 `open_input` 中 `reset(webfile); reset(changefile)`。因此：
  * 缺失 web/change 时：stdout 已有 banner；`.tex` 留下 12 字节；stderr 为 `weave.exe: fatal: web file \`NAME' not found.`；exit 1；
  * 输出目录不存在/无法打开时：stdout 为空（banner 还没打印）；stderr 为 perror 形状 `PATH: No such file or directory` + `weave.exe: `（无结尾换行）；exit 1；
  * 运行时用 `TextFile::DeferredInput`：输入文件在第一次 Pascal `reset` 时读取，从而保留上述顺序；`from_weave_env` 不预读输入。WEAVE 的错误是逐字符的，所以延迟读取时仍会按需重新从磁盘读入或在 reset 时一次性载入内存（当前实现为后者，保持语义；对大文件无影响）。
* 现有 `.tex` 会先被截断；没有 `.idx`/`.pool` 被创建。
* 错误信息与进度均在 stdout（fatal 消息在 stderr），正常退出 0，错误/致命退出 1；fatal `overflow`/`confusion` 走 `jump_out` 的 history 行。
* 我们的 `Session` 在每写一个完整 stdout 换行时 flush，保证上述“banner 先于缺失输入 fatal 可见”的次序；Tangle 走自己的路径，不受影响。

### WEAVE 验证结果

`targets/weave/tests/differential.rs`（5 个测试）回放 `tests/fixtures/weave/manifest.tsv` 的 **33 个 fixture + 3 个 real 案例**；所有运行的文件输出、exit、stderr 逐字节相同；stdout 仅首行 banner 身份串不同。并额外验证：

| 输入/选项 | 输出 | 大小 | SHA-256 |
| --- | --- | ---: | --- |
| `weave.web`（raw，无 change） | `weave.tex` | 289,330 | `6fb5cbaffd26971bfa832cfa9b0cfa87fcef8eaec7b45433f46180c65e9e9699` |
| `weave.web + tests/fixtures/weave/inputs/weave.ch`（TeX Live `weave.ch`） | `weave.tex` | 298,834 | `e0354f1f6864a19179d3cd9f2e5778472d2855c861b73853889015e227926fec` |
| `weave.web + changes/weave.ch`（我们的 change file） | `weave.tex` | 292,239 | `374ef675c7638e1234e71a03eb982a3a62e4f3aff6506137dbe05b5c4e186455` |
| 同上，`-x` | `weave.tex` | 257,700 | `5006fc614e1e06d1fb6773fb20fd8ebe65e1ceea80e40ebec4dfa37e183ed2ba` |
| 同上，`-p` | `weave.tex` | 292,240 | `d3b0fcd520310849257f98a3091d80c9398061571f68c7026b15b2fa67ecc78c` |
| `tangle.web`（raw） | `tangle.tex` | 198,097 | `b804caa0408538b0c9b32caea8984a489ac82437ab52750d237cc3e0eefc5635` |
| raw `tex.web`（1,031,999 B，手工测试） | `tex.tex` | 1,621,316 | `5022ea7013becc6fe8e5cbaf91c58be07044c80fcaf4e80f3fb94b5e631a5bd7` |

* 上表的 Rust 输出都已与参考 `weave.exe` 在同一输入/参数下比对，**逐字节相同**；`-p`/`-x`/`-p -x`/`-x -p` 以及选项在位置参数之后等变体也一致。
* `tests/fixtures/weave/tools/check_fixtures.py --weave target\debug\weave.exe`：48 个 exact 行全部只报 `stdout differs`（33 fixture+3 real 为 5 字节 banner 差，12 CLI 行为 help/version 文案差）；**没有**任何 `.tex`、exit、stderr 或文件集合差异。`--include-info` 时 4 个 info 行相同，9 个因 banner 或 argv[0] 路径/选项诊断长度不同（预期为 info）。
* **致命容量错误**（创建 4,100 个 `@*` 模块触发 `section number capacity exceeded`）：Rust 与参考均 exit 1、留下 12 字节 `.tex`；stderr 为无换行的 `! Sorry, section number capacity exceeded`；stdout 末行均为 `(That was a fatal error, my friend.)\r\n`；Rust 的 stdout 仅 banner 5 字节之差。
* **输出打开失败**（`weave.web - no/such/out`）：两边 stdout 均为空，stderr 均为 `no/such/out.tex: No such file or directory\r\nweave.exe: `，exit 1。
* **`changes/weave.ch` 自处理**：Rust WEAVE 与参考 `weave.exe` 处理同一份 `weave.web + changes/weave.ch` 得到相同的 292,239 B `weave.tex`；`scripts/regenerate-weave.ps1` 验证该字节/hash。

### 有意的 WEAVE 差异

* **banner**：`This is WEAVE, Version 4.5 (web2rust)`（参考 `(TeX Live 2026)`，短 5 字节）。这是正常/错误/致命运行 stdout 的唯一已知差异（除 help/version）。
* **`--help` / `--version`**：web2rust 自己的简洁文案（507 B / 24 B），不是参考的 576 B / 335 B kpathsea/版权块；选项语义、流和退出码一致。
* **kpathsea/OS 诊断**：不搜索 `WEBINPUTS`/TEXMF；本地直接路径与 `.web/.ch` 回退、`.tex` 命名已实现。未知选项/带参数错误的 argv[0] 路径与参考不同（参考嵌完整路径，本实现嵌自身调用路径）；部分 OS 错误文本（非 `NotFound`/`PermissionDenied`）不会逐字相同。这些在 fixture 中标记为 `info`。
* **中文/本地化错误文本**：runtime 对 `NotFound`/`PermissionDenied` 统一输出参考的英文措辞；其他 OS 错误直接使用 Rust 的本地化文本。
* **`stderr` 写目标**：为了 fatal 诊断，codegen 把 `stderr` 识别为只写宿主流（和 `output` 一样不是声明的 Pascal 文件变量）；`read(stderr,...)`、`reset(stderr)` 等会报错。
* **参数/整数限制**同 Tangle：`var` copy-in/copy-out、subrange 用 `i32`、本地 goto 等。WEAVE 只使用 `inputln(var f:textfile)` 一个 `var` 参数，因此当前等价。
* **不需要 `.idx`**：这不是差异，WEAVE 4.5 本来就不写；若工具期望 `.idx`，应更新期望。

## TeX 里程碑细节

### 源、出处与哈希

* `sources/tex.web`：Knuth raw TeX WEB 源（未套 TL/Web2C change），1,031,999 B，SHA-256 `c62ab513…`。它从 TeX Live source 的 `tex.web` 原样取得；我们的 Rust 适配全部在 `changes/tex.ch` 中。
* `changes/tex.ch`：**本仓库自写**，29,917 B / 64 个 hunk（TeX Live 自己的 `tex.ch` 约 180 KB，包含 Web2C/C 实现细节，不在此复制）。含运行时容量配置、29 位 halfword、以及共享的 `expand_depth` 保护与 goto-free 输入溢出模块（共享 hunk 与 `changes/etex.ch` 逐字节一致并由测试校验）。SHA-256 `2128e664…`。
* `build/tex.p` / `build/tex.pool`（ignored 生成物）：Rust TANGLE 处理 `tex.web + changes/tex.ch` 的产物，361,485 B / 25,928 B；**同一输入用 TeX Live 2026 `tangle.exe` 生成的 `.p`/`.pool` 与 Rust TANGLE 的输出逐字节相同**。`tex.pool` 还以 Rust 字节表形式生成到保留的 `crates/web2rust-runtime/src/tex_pool.rs`，供 TeX 运行时内嵌兜底。
* `build/tex.ast`（ignored 生成物）：`web2rust parse` 的紧凑 AST 快照（682,576 B）。
* `targets/tex/src/tex.rs`：`web2rust compile --program-name tex --target tex --unchecked-index` 的产物，1,854,205 B；**不要手改**。`cargo build -p tex` 得到 Rust 的 `tex.exe`（`unsafe` 仅限带 `SAFETY` 说明的 variant-record 访问器与通用 `--unchecked-index` 的数组索引 helper，后者另有 debug 断言且默认不启用）。
* 重建入口：`scripts/regenerate-tex.ps1`（支持 `-Tangle <path>` 用 TL `tangle.exe` bootstrap）；必须同时重建 `.p`、`.pool`、`.ast`、`.rs` 与运行时内嵌的 pool。

### `changes/tex.ch` 做了什么

64 个 hunk 按源顺序覆盖：

1. 启用 `stat`/`tats` 统计与 tracing（TRIP 的 `tracingparagraphs` 和内存报告依赖）；`trie_op_size` 500→35111；error/half-error/max-print 行宽设为 TRIP 的 64/32/72；
2. 去掉 `input_ln` 的溢出 goto、`jump_out` 的非局部 goto；按 `history` 设置退出码（正常/警告 0，错误 1）；`-halt-on-error` 在输出第一条错误的帮助后立即结束（TL H019 语义）；
3. `[display glue set]` 采用 TL [12.186] 的实数直接判断，修复 IEEE double 低 32 位导致的 `glue set ?.?`；`[terminal EOF]`、`[transcript newline]` 补齐 TL 的换行行为；
4. stdout 与日志 banner 都是 `This is TeX, Version 3.141592653 (web2rust)`（INITEX 加 `(INITEX)`，生产模式加 `(preloaded format=…)`）；不再输出 TeX Live 的 TeXk 分支、`restricted \write18 enabled.` 或 `%&-line parsing enabled.`；
5. 输入名显示 `./name`（`a_make_name_string`），日志名不带 `./`；DVI preamble 支持 `-output-comment`；
6. 格式身份由 INI/生产模式决定（`format_ident`）；`-interaction` 在初始化时读取，且**只有命令行显式给出时才覆盖格式中 dump 的 interaction**（TL H302 语义；否则 TRIP stage 2 会退回 errorstop）。
7. **运行时终端宽度**（`[print offsets]`、`[trick buffer]`、`[print width init]`、`[print width]`、`[pseudo]`、`[print width hook/filename/box/string]`、`[error width …]`）：`host_terminal_width()` 返回 Windows 可见控制台宽度（或 `WEB2RUST_TERMINAL_WIDTH` 覆盖值）；`term_offset`/`file_offset` 下限改为整数，`max_print_line` 和 `error_line`/`half_error_line` 在运行时由该宽度推导；伪打印 `trick_buf` 扩到 0..255 并按运行时 `error_line` 取模，错误上下文行随之变宽/变窄。stdout 不是终端时回退到原 TRIP 值 72/64/32，因此重定向/夹具输出不变。
8. **TL `tex.ch` 共享宿主适配**（同时为 e-TeX 所需）：按 TL [25.366] 声明 `expand_depth`/`expand_depth_count`（默认 10000）并在 `expand` 入口/出口做递归深度保护，超限报 `capacity exceeded ... expansion depth`；输入缓冲溢出模块 `<Report overflow of the input buffer, and abort>` 本身也改为 `close_files_and_terminate; halt(1)` 而无非局部 `goto`。e-TeX 的 `scan_expr` 与 `pseudo_input` 复用同一组定义；对应 hunk 在 `changes/tex.ch` 与 `changes/etex.ch` 中逐字节一致。
9. **运行时容量**（见第 8 条里程碑与 [`notes/dynamic-capacity.md`](notes/dynamic-capacity.md)）：把 13 个容量常量改成 `<Glob...>` 中初始化的整型全局量；`buffer`、`str_pool`、`str_start`、`mem`、`nest`、`save_stack`、`input_stack`、`param_stack`、`font_info`、`dvi_buf`、`trie*` 改为 `host_capacity` 运行时上界的数组（`font_max` 用物理 0..255 的字体数组 + 运行时上限）；`max_halfword` 29 位；`hash_size=15000`/`hash_prime=8501`/`hyph_size=659` 对齐 TL 静态默认；主程序在 `t_open_out` 后从 host 初始化容量，早于常量检查和 `get_strings_started`。

没有移植 Web2C 的 C 输入输出、完整 kpathsea、运行中按需扩容/内存搬迁、C `.fmt` 布局或 shell escape；TeX 的算法和盒子/页/日志文本仍来自 raw `tex.web`。

### 编译器与 runtime 扩展

* **Pascal 前端/codegen**：`real`（`f64`）与浮点字面量、variant record（`Case` 生成 `#[repr(C)] union` + `UnsafeCell` + 直接 typed `get_*/set_*`，带 `SAFETY` 注释；支持 `hh.lh`、`qqqq.b0` 这类重叠字段和嵌套记录；`from_bytes`/`to_bytes` 保持逐字节布局）、普通 record 的小端序列化、任意元素类型的文件/文件数组/无绑定文件全局变量；typed file `f^`、宽元素 `get/eof/put`、二进制 byte file `write`、`close`/`erstat`/`breakin`、字符串或字符数组形式文件名。
* **运行时容量数组**：`array[base..host_capacity('key', default)±offset] of T` 生成 `Box<[T]>`，长度在 `ProgramState::new(host)` 中由 `host.capacity` 决定；`host_capacity` 也可作为普通整数内建函数使用。仅程序级全局允许动态大小（局部/参数/record 字段仍静态并会报清晰错误）；局部变量和类型别名中只含全局变量与整数运算的子界退化为 `integer`。容量配置由 runtime 的 `capacity` 模块解析 `WEB2RUST_CAP_*`、`TEXMFCNF`、`WEB2RUST_TEXMF_CNF`，支持 `name.program` 限定键并缓存结果。详见 [`notes/dynamic-capacity.md`](notes/dynamic-capacity.md)。
* **runtime `TextFile`**：`Closed`/`Stdout`（TTY，Windows CRLF）、动态 `open_input/open_output`、宽元素缓冲读写、`write_char`/`erstat`；去 area 前缀、补 `.tex`、`TEXINPUTS/TEXFONTS/TEXFORMATS/TEXMF*` 路径搜索和 TFM 目录索引兜底（默认 TFM 根包含 Windows TL 2026/2025、`/usr/share/texlive/texmf-dist/fonts/tfm` 与 Arch 的 `/usr/share/texmf-dist/fonts/tfm`、`/usr/share/texmf/fonts/tfm`）；`TEX.POOL` 缺失时使用内嵌 pool（只需 CLI 启动时）；`TTY:` 输入按行惰性读 stdin（优先服务命令行前缀，不再启动时 `read_to_end` 等 EOF）。
* **TeX CLI/runtime**：支持 `--help/-help`、`--version/-version`（输出 web2rust 自己的帮助/版本文案：`TeX 3.141592653 (web2rust)`、`web2rust 0.1.0`，不再复制 TeX Live/kpathsea 的 help 与版权块）、`--ini/-ini`、`-interaction=…`、`-fmt/-fmt=…`、`--progname=…`、`-output-comment=…`、`-halt-on-error`、`-output-directory`/`-jobname`（仅实际输出文件落盘重映射）、`-no-mktex`/`-recorder`/`-shell-escape` 等静默接受（后几项不实现对应能力）；未知选项按 `tex: unrecognized option \`…'` 写 stderr 后继续。**终端宽度**：stdout 为真实控制台时用 Win32 `GetConsoleScreenBufferInfo` 取可见窗口列数（`srWindow`，不是屏幕缓冲区宽度），同时驱动普通输出换行（`max_print_line`）与错误上下文宽度（`error_line`/`half_error_line`）；`WEB2RUST_TERMINAL_WIDTH=N` 可强制覆盖（适合重定向/脚本/测试），非终端默认 72/64/32。命令行位置参数合成首行注入 TTY 输入：ini 模式直接给文件/命令，非 ini 模式把默认 `plain.fmt` 映射为 `-fmt`/`--progname` 指定的格式（日志仍回显 `**doc`），`&fmt` 显式形式原样传递；有命令行输入时不向 stdout 打印 `**` 提示。

### 验证结果

* **自带差异测试** `cargo test -p tex`（7 个，含 `cli_identity_is_web2rust`、`command_line_input_does_not_wait_for_open_stdin`、`terminal_width_override_controls_output_wrapping` 与 `runtime_capacity_environment_overrides_are_reported`）：
  - **mini**：`-ini mini.tex` 构建格式；`-fmt=mini doc`、`&mini doc`、inline `\hello\bye` 的 stdout 在归一化 web2rust/TeX Live 身份 banner 与 TL 专属 TeXk 提示后与参考夹具逐字节相同；显式断言确认 banner 为 `(web2rust)`，且日志/输出不含 `TeX Live`/`TeXk`；`&mini` 的日志归一化日期后相同。
  - **plain**：需要本机有 Computer Modern TFM（没有则测试自动跳过并提示；Arch/Linux 安装 `texlive-basic` 或设 `WEB2RUST_TEXMF_TFM` 即可）。构建出 50 个字体的 `tex.fmt`；`hello` 的 stdout 归一化身份后与参考一致，日志除日期外相同，**`hello.dvi` 与参考逐字节相同**（216 B，SHA-256 `08d78ea1…`）；`msg` 同理。WSL/Arch 原生已实际跑通该测试。
  - **TRIP**：stage 1/2 的退出码（均为 1）与参考一致；`trip.log` 7306 行；归一化身份/日期/dump 大小/内存与字符串统计后 stdout/日志逐行相同，`trip.dvi` 掩掉 preamble 时间戳后与参考**逐字节相同**（2920 B），`tripos.tex`（59 B）与 `8terminal.tex`（0 B）逐字节相同；trie 统计为 `273 has 9 ops out of 35111`。测试目录的 `texmf.cnf` 通过 `TEXMFCNF=.` 生效：`.initex`/`.tex` 限定键把 `main_memory`/`max_strings` 设为 3000、`font_max` 设为 75；末尾统计为 `2825 words of memory out of 3000`、`3041 words of font info for 4 fonts, out of 20000 for 75`、`7i,7n,9p,113b,38s stack positions out of 200i,40n,60p,500b,600s`，内存/字体/栈与参考一致（多字母仍为 `15000` 而不是参考的 `15000+0`，字符串计数由 pool 内容差异贡献）。
  - **交互终端不阻塞**：保持 stdin 管道打开时，`-ini mini.tex` 仍应立即完成（命令行输入不依赖 stdin EOF）；`no-args` 时才等待终端输入。对应 `command_line_input_does_not_wait_for_open_stdin`。
  - **终端宽度**：`WEB2RUST_TERMINAL_WIDTH=120` 时 110 字符 `\message` 保持单行、长错误上下文显示更多字符；默认非终端回退为 72 列换行、64 列错误上下文。对应 `terminal_width_override_controls_output_wrapping`。
* **参考夹具回放**（测试参考夹具，身份归一化）：
  ```powershell
  python tests/fixtures/tex/tools/check_fixtures.py --tex target\debug\tex.exe --include-info --web2rust-identity
  ```
  当前 **29 行中 19 行 PASS、10 行 FAIL；5 个 INFO 观测有差异**。通过：CLI 8/8；mini `mini-load-fmt`、`mini-load-amp`、`mini-load-progname`、`mini-inline`（4/5）；plain `hello`、`message`、`message-batch`、`error-undef-{nonstop,halt,batch}`（6/11）；TRIP `trip-dvitype`（1/3，DVI 经 `dvitype` 与参考一致）。不加 `--web2rust-identity` 时按参考原始字节严格比较，因身份文案不同，CLI help/version 与含 banner 的行会按预期失败。
* **完整 `tex.web` 文档（真实大输入）**：用 Rust WEAVE 把 raw `tex.web` 织成 `tex.tex`（1,621,316 B，SHA-256 `5022ea70…`），再用 Rust TeX/e-TeX + plain format 排版，**当前动态容量默认值下得到 536 页、2,832,168 B 的 `tex.dvi`**（无错误、11 Overfull `\hbox`）；与 TL 2026 参考 `tex.dvi`（2,832,168 B）相比，**除 preamble output comment 的 9 个时间戳数字字节外逐字节相同**。`scripts/stress-etex82.py` 可复现并自动检查 Rust e-TeX ≡ Rust TeX、以及 `--tl-tex-dvi` 的时间戳外一致性。环境变量压紧到 `main_memory=30000`、`font_mem_size=16000`、`font_max=60` 时同一文档仍通过（未重编译）。早先 `dvi_buf_size=800` 的 2,833,704 B 结果和 2,206,843 B 的 [`out/tex-web/tex82.pdf`](out/tex-web/tex82.pdf) 是历史生成物；PDF 文本/像素校验仍成立。详见 [`notes/dynamic-capacity.md`](notes/dynamic-capacity.md) 与 [`examples/tex-web/README.md`](examples/tex-web/README.md)。
* **Release 构建与性能**：workspace 根 `Cargo.toml` 设置 `[profile.release] lto = true`、`codegen-units = 1`；Windows 上 `cargo build --release -p tex` 的 `target/release/tex.exe` 在第六轮记录为 **879,616 B**（较第五轮 980,992 B 减小；加入 e-TeX 共享宿主适配后生成源略增，release 尺寸未重测），其 DVI 与 debug 版逐字节相同；第六轮未重测 Windows 原生耗时，以下为第五轮 Windows 基准。`scripts/benchmark-tex82.py` 在 Windows 原生同一 `tex.tex` 上（各 5 次、交替顺序、不含 format/WEAVE/PDF）对比：**优化前基线 Rust 28.468 s vs TL 0.941 s（慢 30.3×）；上一轮 0.795 s vs 0.832 s（快 4.5%）；第五轮最终 Rust 0.278 s vs TL 0.850 s（快 3.06×）**。Windows 最新四目标：POOLtype 1000× 185.4 vs 2533.3 ms（13.7×）、TANGLE `tex.web` 28.2 vs 653.8 ms（23.2×）、WEAVE `tex.web` 46.1 vs 759.9 ms（16.5×）、TeX 0.278 vs 0.850 s（3.06×；TL Windows 启动开销大）。关键收益来自 stdout/输出缓冲、`Rc<[u8]>` 输入共享、TFM 快速查找（避免首次 4.15 s 全树扫描）、CFG 单前驱链合并、case→`match`、`Box<[T]>` 数组、goto-free 子语句原生控制流、单引用/小共享状态内联、`TextFile` 输入/输出快路径、第四轮 case-match 目标内联与单状态循环化简，以及第五轮 variant record `UnsafeCell<union>` 直接访问，和第六轮的通用自环 CFG、极小标量数组内联、二进制写循环批量写及 opt-in `--unchecked-index`（四个内置 target 与任意新程序同选项）；全目标数据、阶段记录与原始结果见 [`notes/performance.md`](notes/performance.md) 第 9–12 节与 [`examples/tex-web/README.md`](examples/tex-web/README.md)。  
* **Linux/WSL 原生验证（tmpfs 公平复测）**：在 Arch Linux WSL2（`texlive-bin 2026.0-4` + `texlive-basic 2026.1-1`，cargo 1.102.0-nightly）原生构建四个 release 目标成功，`cargo test --workspace` **76 个测试全部通过**（plain 测试实际加载 Arch CM TFM 运行，不再跳过；四个 target 均以 `--unchecked-index` 生成，debug 断言生效）；第六轮通用实现 WSL 公平 A/B（61 轮，`out/linux-wsl-opt/generic-wall.json` + `generic-perf.txt`）：完整 TeX **0.27141→0.23363 s（-13.92%）**，Arch TL 0.23949 s（Rust 中位快约 2.45%，均值基本持平），Web2C C 参考 0.21707 s（Rust 慢约 7.6%）；instructions **2.577G→1.941G（-24.67%）**、branches **-39.75%**、L1 loads **-28.07%**、cycles **-14.13%**；DVI 仍为 2,833,704 B（SHA-256 `6c72cc1d…`）。`.p`/`.pool`/`.tex`/POOLtype stdout 与 Arch TL 逐字节一致。**基准约定：Rust 二进制、输入、输出都在 `/tmp`；TL 留 `/usr/sbin`**（复制到 `/tmp` 会让 kpathsea 按 `argv[0]` 找不到 `texmf.cnf`）。上一版把 Rust 二进制留在 `/mnt/d`，每次 exec 多约 2 ms，已纠正——旧表中 TANGLE/WEAVE 的 1.2–1.7× 慢和 POOLtype 小输入慢均不成立。第五轮最终 A/B（`ab-final-union-tex.json` 31 轮；`ab-final-clippy-{tangle,weave}.json` 21 轮）：完整 TeX **0.268→0.258 s（-3.6%）vs TL 0.231 s（慢 1.12×）**，硬件计数 instructions **-3.8%**、cycles **-2.4%**；TANGLE tangle/weave/tex 中位 **2.75/3.77/13.68 ms vs TL 3.43/4.39/16.85 ms**（0.802/0.857/0.812×），WEAVE **4.87/6.49/32.71 ms vs TL 5.97/7.86/37.95 ms**（0.816/0.826/0.862×）；POOLtype 逻辑未变（仅生成头/字面量 lint 调整），沿用第 9 节公平复测的 1×–1000× **0.7/1.6/11.3/39.8/102.8 ms vs TL 0.9/3.7/31.8/127.1/307.3 ms**（全部快于 TL）。完整 TeX DVI 仍为 2,833,704 vs 2,832,168 B。公平启动对照 `--version` 约 0.6–1.0 ms vs TL 0.6–0.9 ms，差异 ≤0.2 ms。完整数据、perf 剖析与脚本在 ignored 的 `out/linux-wsl-opt/tw-prof/`；WSL 绝对耗时不能与 Windows 本机数字直接比较。

### 和 TeX Live 2026 的已知差异（有意/限制）

* **运行时容量是启动时配置，不是按需扩容**：`main_memory`、`max_strings`、`pool_size`、`font_mem_size`、`font_max`、栈、trie、`dvi_buf_size` 等已由 `texmf.cnf`/`WEB2RUST_CAP_*` 在启动时决定，默认对齐 TL；`hash_size=15000`、`hyph_size=659` 是静态 TL 默认，`font_max` 受 quarterword 限制最高 255，`mem_bot` 未可配置（TRIP 仍忽略 `mem_bot.tex=1`）。改变 `main_memory` 会改变 `mem_top`，必须重建 format；不支持 Web2C 的运行中 `extra_mem`/自动重分配。TRIP/e-TRIP 在各自小容量配置下内存、字体、栈统计已与参考一致；字符串统计因本仓库 Tangle pool 多 985 B 及 `hash_extra` 未实现仍有差异（多字母显示 `15000` vs `15000+0`），测试按统计行归一化。详见 [`notes/dynamic-capacity.md`](notes/dynamic-capacity.md)。
* **字符串计数**：raw+最小 change 的字符串池与 TL 不同：mini dump `1307` vs `1356`、TRIP stage 1 `1325` vs `1374`，stage 2 结束 `47` vs `44`。只影响 dump/统计，不影响行为。
* **行宽**：非终端/夹具回退为 TRIP 的 72（error 64、half-error 32），TL 普通模式固定用 `texmf.cnf` 的 79/50/79；stdout 为真实控制台时 web2rust 使用实测 console 宽度（见下条）。因此重定向时 plain-build 的少数长行换行位置可能与 TL 79 列参考不同；普通错误/hello 不受影响。
* **格式文件不兼容**：输出的是 raw TeX 的 Pascal dump，不是 Web2C `.fmt`（mini 约 79 KB vs TL 120,737 B；完整 plain/TeX 的 `tex.fmt` 约 329 KB，e-TeX `plain.fmt` 约 335 KB；TL `tex.fmt` 303,162 B）。因此不能加载 TL 已安装的 `tex.fmt`，Rust 版与 TL 版也不能互换格式；需要先用 `-ini` 构建自己的格式。format 与 `main_memory`/`mem_top` 绑定，改主内存容量后要重建；字符串池已作为生成的 Rust 字节表内嵌在 `crates/web2rust-runtime/src/tex_pool.rs`（CLI 无 cwd `TEX.POOL` 时兜底），不再依赖被 ignore 的 `build/tex.pool`。
* **身份文案是 web2rust 自己的**：banner 为 `This is TeX, Version 3.141592653 (web2rust)`（INITEX 另有 `(INITEX)`，生产模式另有 `(preloaded format=…)`），不输出 TeXk、`restricted \write18 enabled.` 或 `%&-line parsing enabled.`；`--help`/`--version` 是自写的简洁文案（`TeX 3.141592653 (web2rust)`、`web2rust 0.1.0`），不复制 TeX Live/kpathsea 的版本、版权和完整选项表。参考捕获 `tests/fixtures/tex/cli/help.stdout`、`version.stdout` 等仍是 TeX Live 2026 原始字节，未为迁就实现而改写；回放候选时使用 checker 的 `--web2rust-identity` 归一化身份并跳过 help/version 文本的逐字节比较。
* **终端宽度自适应（相对 TL 的改进）**：TeX Live 在 Windows 上使用 `texmf.cnf` 固定的 `max_print_line=79` / `error_line=79` / `half_error_line=50`，不读取 console 实际宽度。web2rust 在 stdout 为控制台时读取可见窗口列数 `W`：普通输出在 `W` 列换行；`error_line=clamp(W,48,255)`，`half_error_line=clamp(5*error_line/8,30,error_line-15)`，错误上下文和 `trick_buf` 也随之调整；`term_offset`/`file_offset` 不再受编译期 72 上限约束。非终端（重定向/夹具）仍回退 72/64/32，保证回归输出确定；`WEB2RUST_TERMINAL_WIDTH=N` 可显式覆盖（含 stdout 被重定向时）。窗口在运行中改变尺寸不会在同一个 TeX 进程内热更新（启动时采样）；日志行宽与 stdout 同步。
* **未复刻的 TL/Web2C 细节**：kpathsea 完整配置/魔法搜索/`texmf.cnf` 解析（仅基础环境路径 + 常见 TFM 目录快速查找 + 递归索引兜底；`TEXMFCNF`/`WEB2RUST_TEXMF_CNF` 只解析整数容量赋值，含 `name.program` 限定键）；`-jobname`/`-output-directory` 只重映射实际文件，日志消息仍用 TeX 内部原名；errorstop 提示、缺文件/坏输出目录的 TL 特化交互提示；`-parse-first-line`、shell escape、SyncTeX 等扩展。这些对应夹具中 `plain-hello-job-outdir`、`plain-error-undef-errorstop`、`plain-error-missing-file`、`plain-error-bad-outdir`、`installed-*` 与 5 个 INFO 观测的失败/差异。

完整记录见 [`notes/tex-implementation.md`](notes/tex-implementation.md)；参考依据见 [`notes/tex-reference.md`](notes/tex-reference.md) 与 [`notes/tex-pascal-subset.md`](notes/tex-pascal-subset.md)。

## 当前 Pascal 子集与限制

已经支持并实际用于 POOLtype/Tangle/WEAVE/TeX：

* 顶层 `program Name(file_params)`；`label`、`const`、`type`、`var`、无参/有参 `procedure`、`function`（value/var 参数、返回类型）、`forward` 声明（用于 WEAVE 的 `outputPascal ↔ makeoutput` 互递归；实现体必须在同一层出现）；尚无嵌套 routine；
* 类型：`integer`、`char`、`boolean`、`real`（`f64`）、整数 subrange、固定数组（多维脱糖）、`record` 与 variant record（`case [tag:] tag_type of ...`；overlay 生成 `UnsafeCell<union>` 直接 typed 访问，unsafe 带 `SAFETY` 注释）、packed record/数组、`file of T`/`packed file of char` 及文件数组（宽元素 `get/put/eof` 与 typed file `f^`）；
* 语句：空、复合、`if/then/else`、`for ... to/downto`、`while`、`repeat/until`、`case ... of`（多标签、范围、`others`）、赋值（标量/数组元素/record 字段/整个 record/数组 copy）、过程/函数调用、`goto` 与 label（CFG）、`f^`/`get`；
* 表达式：整数/实数/char/boolean/字符串字面量、常量、变量/数组/record 字段/variant 展平字段/文件缓冲、用户函数/过程调用（含递归/互递归）、内建调用、算术/比较/布尔（短路）、括号、一元 `+/-/not`；
* 文件/流：`reset`, `rewrite`, `read`, `readln`, `write`, `writeln`, `eof`, `eoln`, `get`, `put`, `break`, `breakin`, `close`, `erstat`；`output` 和 `stderr` 是特殊宿主写目标；TeX 目标的文件全局变量可无绑定并由动态文件名打开；支持延迟输入（WEAVE 的 `reset` 时机）和宽元素/byte 文件；
* 宿主内建：`chr`, `ord`, `abs`, `round`, `odd`, `hostoptionbool`, `hostoptionint`, `fail`, `halt`，以及 TeX 目标的 `host_tex_banner`/`host_tex_output_comment_byte`；
* TeX 所需的变体 record、`real`、宽元素/文件数组、`close`/`erstat` 等已实现；完整 raw `tex.web` 可以 parse → compile → rustc，plain/TRIP 已跑通。

仍然存在的语言/实现限制：

* 真正 `var` 别名的代码生成（value/var 参数仍按 copy-in/copy-out；当前程序不依赖别名）；嵌套 routine、`forward` 的完整类型签名一致性检查、`with`、集合、指针、标准 `input`/终端 Debug 输入；`real` 只做基本 `f64` 运算/比较/格式化，未实现完整 Pascal 实数输出格式；
* 运行时容量（见第 8 条与 `notes/dynamic-capacity.md`）：主内存/字符串池/字体表/栈/trie/DVI 缓冲等可启动时配置，但**没有运行中自动扩容**；`hash_size`/`hyph_size` 为静态 TL 默认值，`font_max≤255`；格式是 raw Pascal dump，不兼容 Web2C `.fmt`；指针/堆/C FFI 仍未实现（pdfTeX 评估见 `notes/pdftex-assessment.md`）；
* runtime 只提供 TeX 需要的最小 kpathsea 子集、终端交互与 CLI 覆盖；`-jobname`/`-output-directory` 只重映射实际文件；errorstop/缺文件/坏输出目录的 TL 特化提示、完整 help/选项语义、shell escape 等未实现；
* POOLtype/Tangle/WEAVE/TeX/e-TeX/DVItype/BibTeX 七个目标已完成（pdfTeX 仅做了评估，不实施移植）；后续工作主要是减少上述 TeX/Web2C 差异、扩大 fixture 覆盖与真实文档流程。

## 测试与目录速查

`cargo test --workspace` 当前 **76 个测试全部通过**（原 66 个 + variant union 1 个 + TeX 差异测试 6 个 + 第六轮极小数组内联/unchecked 选项/通用写循环回归 3 个），`cargo check --workspace --all-targets` 无警告，`cargo clippy --workspace --all-targets -- -D warnings` 无警告（生成代码中的字面量 lowering style lint 在生成头显式 allow，性能 lint 保持启用并已修复）。测试需要 `build/` 里的 generated `.p`/`.ast`；全新 checkout 先运行 `pwsh -File scripts/regenerate-all.ps1`（`pascal`/`codegen`/`cli`/`tangle` 测试会读取 `build/`；`tex` 的自包含差异测试只用保留的生成 Rust 源与 fixtures）。

```powershell
cargo test --workspace                    # 全部测试
cargo test -p web2rust-pascal             # lexer/parser + POOLtype/Tangle/WEAVE AST 快照
cargo test -p web2rust-codegen            # 生成结果同步、goto CFG、forward、stderr 写、语义诊断
cargo test -p web2rust-runtime            # TextFile/输出生命周期/Tangle+Weave 命名/延迟输入
cargo test -p web2rust-cli                # clap CLI、parse/compile/报错
cargo test -p pooltype                    # POOLtype golden + 可选现场参考差分
cargo test -p tangle --test differential  # Tangle fixture/真实 golden + 自举 + 可选 tex.web hash
cargo test -p weave --test differential   # WEAVE fixture/真实 golden + 自处理 + fatal + 可选 tex.web hash
cargo test -p tex --test differential      # mini 往返 + plain/hello DVI + TRIP stage 1/2（无 TL 字体时跳过 plain）
```

Tangle/WEAVE fixture 回放工具：

```powershell
python tests/fixtures/tangle/tools/check_fixtures.py --tangle target\debug\tangle.exe
python tests/fixtures/weave/tools/check_fixtures.py  --weave  target\debug\weave.exe
python tests/fixtures/tex/tools/check_fixtures.py    --tex    target\debug\tex.exe --include-info --web2rust-identity
```

它们比较参考捕获与候选输出：Tangle/Weave 的 checker 会报告 banner 身份串与 help/version 文案差异（见上文）；TeX checker 加 `--web2rust-identity` 后归一化身份差异并保留其余逐字节比较。所有生成文件、exit、stderr 与文件集合差异都能被它抓到。`notes/tangle-reference.md`、`notes/tangle-pascal-subset.md`、`notes/weave-reference.md`、`notes/weave-pascal-subset.md` 记录了参考依据与仍值得在 TeX 阶段注意的语义风险（如 `var` 别名、整数宽度、CFG/标签、互递归）。

TeX fixture 回放需要 TFM 字体（可设置 `WEB2RUST_TEXMF_TFM` 或使用本机 TeX Live 目录）；加 `--web2rust-identity` 后当前 29 行中 19 行通过、5 个 INFO 观测有差异，具体原因和已知差异见上文“TeX 里程碑细节”与 `notes/tex-implementation.md`。`tests/fixtures/tex/` 的原始捕获与 checker 属于参考资产，不改写它们来迁就实现；候选身份差异由 `--web2rust-identity` 显式归一化。

## 下一步（按依赖顺序）

1. **TeX/e-TeX 后续**：启动时运行时容量配置已完成（见第 8 条与 `notes/dynamic-capacity.md`；不含运行中自动扩容）。后续可考虑 `hash_size`/`hyph_size` 动态化、`mem_bot`/`extra_mem` 与运行中扩容、Web2C `.fmt` 兼容或明确的格式转换策略、`-jobname`/`-output-directory` 的内部名字/路径语义、运行中响应终端 resize 与显式 CLI 行宽参数；pdfTeX 仅完成评估（`notes/pdftex-assessment.md`），不作为当前默认路线。
2. 补齐 TeX Live 特化交互与错误提示（errorstop、缺文件/坏输出目录重试文案）、kpathsea 配置/搜索、更多 CLI 选项与 INFO 观测；保持 change file 最小，不盲目移植 Web2C 的 C 实现。
3. 扩展真实文档差分（更多 plain 文档、TRIP 变体、字体/输入搜索、批量文档）并把 fixture 回放纳入持续回归；保持 Rust Tangle 与 TL Tangle 的 `.p`/`.pool` 逐字节一致性检查。
4. **性能持续跟踪**：四个目标的 release-vs-TL 基准脚本与结果已入库说明（`notes/performance.md`）；后续改动应重跑基准。第五轮后 TANGLE/WEAVE 在公平 tmpfs A/B 中快于 Arch TL 约 16–25% / 16–23%；第六轮通用实现 WSL/Arch tmpfs 61 轮 A/B 完整 TeX **0.271→0.234 s（-13.9%）**，比 Arch TL（0.239 s）中位快约 2.5%（均值基本持平），距 Web2C C 参考（0.217 s）约 7.6%，instructions -24.7%、branches -39.8%、L1 loads -28.1%；剩余差距主要是巨函数代码质量（寄存器溢出、宽度数组向量化/布局）等。第六轮的自环 CFG、极小数组、二进制写循环批量写、opt-in unchecked 索引均为通用机制（四个 target 统一启用 `--unchecked-index`，默认关闭）；TANGLE/WEAVE/POOLtype 的生成代码同样受益并全部通过测试，但其新耗时未重测（沿用第五轮 A/B）；`input_ln` 例程特判因不通用已撤销。WSL 复测必须把 Rust 二进制与输入输出都放在 tmpfs，并同会话交替；TL 留在 `/usr/sbin`。

## 复现哈希

下表 `sources/`、`changes/`、`targets/` 是保留文件；`build/`、`out/` 与 `tex.tex`/
`tex.dvi` 等是 ignored 生成物，列出哈希供重建后校验。`build/*` 可用
`scripts/regenerate-*.ps1` 重建；`tex.tex`/`tex.dvi`/`tex82.pdf` 的复现步骤见
[`examples/tex-web/README.md`](examples/tex-web/README.md)。

| 文件/输出 | SHA-256 |
| --- | --- |
| `sources/pooltype.web` | `8b4fb22c6c06e321548929c527f5892998bfe10a718f10527dadbd09ca280454` |
| `changes/pooltype.ch` | `72a7fe511f46d4ba6c20d9219ed66f0c384fc0e45fdbf3aa5fd9fd8d5d6e9107` |
| `build/pooltype.p` | `7300e65e248b4d8ed2235c923c418761d97f2aa55804cf0188ecd303497ff73b` |
| `targets/pooltype/src/pooltype.rs` | `3ed58ca31997d206e67b31efb0be6bd9affc166a610ae29e28bf6cb025851e02` |
| `sources/tangle.web` | `60bb22ffeec81e10682ca903c2ccc5ba5c94eb9fe42387a01afc3173e681bf57` |
| `changes/tangle.ch` | `c71e421d57ab207ed4f9f5ae3779cc521507a51b47030f3d7ab31b643b8219ad` |
| `build/tangle.p` | `7ccc17daad929767097050c33a713ff4ab2f7f2bcd1377df1e107557f2e4ea1b` |
| `targets/tangle/src/tangle.rs` | `5adcfee2a04493c39c6c1578ab9db84eb8fdb315ff4f848b8da42672a5382d64` |
| `sources/weave.web` | `cfc60754a531e242407e184860ea3063f27f37f4e804e2ae0b27b50e29a8d352` |
| `changes/weave.ch` | `8beb0e36fc234bdb5fdba1afeaf5d6f0d8a80e241b886da6f6010a8af16f76bb` |
| `build/weave.p` | `a2899efe4cbbbc6e71947a8cc9b97834f75c3ae69f2d7ca1f1cbf2f2a8752555` |
| `targets/weave/src/weave.rs` | `ccc96d2240f53a1d45923ef16f84166c137f651eadbc665a94004409dd6bbb99` |
| `sources/tex.web` | `c62ab513ef167e93f71a23bd34f311e243210afd7c7a0f9b779614b71e398324` |
| `changes/tex.ch` | `9ba1582d401f1c70e914f56ef1bf36a1616d53c925c01b70f7a56f3877c9a9ec` |
| `build/tex.p` | `d3ca8bd85336c9412528ffe4ed55b6d45a0b5d4d9c2b58022dfc35c945ecd69f`（358,696 B） |
| `build/tex.pool` | `578a35632843e99e6dfe930a6ff7bae9b46440746579985ea030d6a66b0e1045`（25,928 B） |
| `build/tex.ast` | `dbd68537ce72e338353ac29907d39dde290685e42aac6210fc7d5648e4913509` |
| `targets/tex/src/tex.rs` | `902717e59284a1fb9515d689392399d45a2e849277ddbe2efcbae9999cd1782d` |
| `crates/web2rust-runtime/src/tex_pool.rs` | `e7cdf06c24b1bbf33aba9f5809b44c7e120d914cdb3932139e521e6bfb10f703` |
| `out/tex-web/tex82.pdf` | 2,206,843 B / 536 页；PDF 的 `CreationDate` 取当前时间，SHA-256 随运行时间变化（一次运行：`eedd0794…`） |
| `tex.p`（Tangle 生成，完整参考运行） | `179172acbfb56a06b0b078d6637aefc405d40b1767427f9c9d4d1d20054821f2`（356,839 B） |
| `tex.pool`（同上） | `28a9b5fd6cc9543222b91a1e97b93cadfee64d8dc0f1288f9fdedde4e3a36d2d`（25,916 B） |
| `tex.tex`（WEAVE，raw tex.web） | `5022ea7013becc6fe8e5cbaf91c58be07044c80fcaf4e80f3fb94b5e631a5bd7`（1,621,316 B） |
| `weave.tex`（raw weave.web） | `6fb5cbaffd26971bfa832cfa9b0cfa87fcef8eaec7b45433f46180c65e9e9699`（289,330 B） |
| `weave.tex`（weave.web + TL weave.ch） | `e0354f1f6864a19179d3cd9f2e5778472d2855c861b73853889015e227926fec`（298,834 B） |
| `weave.tex`（weave.web + 我们的 weave.ch） | `374ef675c7638e1234e71a03eb982a3a62e4f3aff6506137dbe05b5c4e186455`（292,239 B） |
| `tangle.tex`（WEAVE raw tangle.web） | `b804caa0408538b0c9b32caea8984a489ac82437ab52750d237cc3e0eefc5635`（198,097 B） |

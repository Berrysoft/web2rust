# 性能基线与优化记录

本文按阶段记录从 POOLtype 到完整 TeX 的基准、剖析和优化。**第六轮（2026-12）最新结论**：
按 Web2C C 对照报告把优化做成**通用机制**（自环 CFG、极小数组内联、通用二进制写循环
批量写、通用 opt-in unchecked 索引；`input_ln` 例程特判因不通用已撤销，CFG lowerer
后续升级仅评估）后，WSL/Arch Linux tmpfs **61 轮交替公平 A/B**（Rust 二进制、输入、
输出均在 `/tmp`，TL 留 `/usr/sbin`）中，完整 TeX
**0.271→0.234 s（-13.9%）**，比 Arch TL 的 0.239 s 中位快约 2.5%（均值基本持平），
仍比 Web2C C 参考的 0.217 s 慢约 7.6%；instructions **2.577G→1.941G（-24.7%）**、
branches -39.8%、L1 loads -28.1%、cycles -14.1%，DVI 仍为 2,833,704 B。
相对 C 参考的 instructions 差距从 +48.4% 收窄到 +11.8%，branches 从 +64.5% 降到
-0.9%，L1 loads 从 +40.1% 降到 +0.8%，cycles 从 +26.8% 降到 +8.9%。初版曾把 DVI 写、
`input_ln` 和 unchecked 索引绑定到 TeX 目标/例程名，通用性返工（`13e5c52`）已将它们
替换为所有目标/程序共用的机制或撤销；详见第 12 节。第五轮（variant record union）在
Windows 原生四目标均快于 TeX Live 2026（完整 TeX 0.278 vs 0.850 s，快 3.06×）；
第五轮 WSL 公平复测完整 TeX **0.268→0.258 s（-3.6%）**，TL 0.231 s
（当时慢 1.12×），TANGLE/WEAVE 快于 Arch TL 约 16–25% / 16–23%；POOLtype 大输入快
2.99×。全 workspace clippy 清零
（`-D warnings` 通过；生成代码的字面量 lowering style lint 在生成头显式 allow，
性能 lint 保持启用并已修复）。**第 6 节与第 8.4 节的旧 Linux 对照存在可执行文件
位置偏差（Rust 二进制留在 `/mnt/d`，每次 exec 多约 2 ms），已由第 9 节纠正**；
第 1–5 节保留 Windows 与早期阶段记录，第 7/8 节保留按 profile 驱动的两轮 TeX 优化，
第 10 节记录第四轮，第 11 节记录第五轮与 clippy 清理，第 12 节记录第六轮与通用性返工。

## Windows 原生结果（第二轮结束时记录；最新结果见第 11.2 节）

环境：Intel Core i7-10875H（8C/16T，2.30 GHz），32 GB RAM，Windows；
Rust 1.102.0-nightly，`[profile.release] lto = true, codegen-units = 1`；
参考二进制为 `C:\texlive\2026\bin\windows\{pooltype,tangle,weave,tex}.exe`。
都是完整进程 wall-clock，输入/输出走真实文件；先 1 次不计时 warm-up，
之后中位数、交替顺序多轮。

| 目标 | 工作负载 | Rust release 中位数 | TL 2026 中位数 | Rust / TL | TL 慢多少 |
| --- | --- | ---: | ---: | ---: | ---: |
| POOLtype | `build/tex.pool`（25.9 KB，小输入） | 7.66 ms | 16.63 ms | 0.46× | —（Rust 快 2.2×） |
| POOLtype | 1,000 × pool（25.9 MB → 35.2 MB 输出） | 183.01 ms | 2432.31 ms | 0.075× | 13.3× |
| TANGLE | `tangle.web + tangle.ch`（130 KB → 48 KB `.p`） | 13.42 ms | 564.15 ms | 0.024× | 42.0× |
| TANGLE | `weave.web + weave.ch`（187 KB → 96 KB `.p`） | 15.99 ms | 559.39 ms | 0.029× | 35.0× |
| TANGLE | `tex.web + tex.ch`（1.03 MB → 358 KB `.p`） | 36.32 ms | 645.15 ms | 0.056× | 17.8× |
| WEAVE | `tangle.web`（130 KB → 198 KB `.tex`） | 18.69 ms | 615.59 ms | 0.030× | 32.9× |
| WEAVE | `weave.web`（187 KB → 289 KB `.tex`） | 22.54 ms | 582.24 ms | 0.039× | 25.8× |
| WEAVE | `tex.web`（1.03 MB → 1.62 MB `.tex`） | 75.89 ms | 746.18 ms | 0.102× | 9.8× |
| TeX | `tex.tex`（1.62 MB，536 页 DVI 2.83 MB） | **0.795 s** | **0.832 s** | **0.955×** | —（Rust 快 4.5%） |

每组用例都校验了两个引擎输出逐字节一致（POOLtype stdout；TANGLE `.p`/`.pool`；
WEAVE `.tex`）；TeX 的 DVI 内容等价性由差异测试与上一轮 `dvitype`/PDF 文本/像素
对照覆盖（见 `examples/tex-web/README.md`，两份 DVI 唯一差异是 `dvi_buf_size`
造成的等价运动压缩与 preamble 时间戳）。

说明：TL TANGLE/WEAVE 在 Windows 上有约 0.55–0.6 秒的固定启动开销（最小 38 B WEB
也约 0.56 s）；Rust TANGLE/WEAVE 启动约 7–10 ms。因此小输入下倍数很大；即使扣掉
启动开销，大输入 `tex.web` 上 Rust TANGLE 仍明显更快（Rust 36 ms，TL 约 0.65 s
总时间、其中核心约 0.1 s；见下方阶段数据）。TeX Live 的 TeX 使用已安装的 plain
format，Rust TeX 使用预先用 `-ini` 构建好的 raw-layout `tex.fmt`（格式构建不计入
两边的引擎计时）。

原始 JSON（`out/` 被 ignore，可重新生成）：

* `out/pooltype-bench/baseline.json`、`out/pooltype-bench/final.json`
* `out/tangle-bench/final.json`
* `out/weave-bench/final.json`
* `out/tex-web/benchmark-results-after-cfg2.json`（最终）；以及
  `benchmark-results.json`（上一轮基线 28.468 s）等历史文件。

## 1. POOLtype：TL 大输入更快，原因是 runtime 的 stdout 刷新

基线（`scripts/benchmark-pooltype.py`，5 次中位数）：

| 输入 | Rust 基线 | TL | 基线 Rust / TL |
| --- | ---: | ---: | ---: |
| 1×（25.9 KB） | 11.9 ms | 16.7 ms | 0.71× |
| 100×（2.59 MB） | 347.8 ms | 268.4 ms | 1.30× |
| 1,000×（25.9 MB） | 3173.6 ms | 2499.3 ms | 1.27× |

`changes/pooltype.ch` 只有 2 个 hunk：把 `xchr` 初始化改成 8-bit 恒等映射、把
`abort` 改成 runtime `fail`。它们只影响启动时的 256 字节表和错误路径，与 1M 行
稳态输出无关；**不是 change file 导致的**。

定位：`Session::write_newline` 此前在**每次**换行后调用 `flush_stdout()`。C stdio
在重定向到文件/管道时是块缓冲，只在终端是行缓冲；而 1000× 输入产生约 100 万行，
于是 Rust 版对每行做了一次系统调用。改为：

```rust
pub fn write_newline(&mut self) {
    self.write_bytes(NATIVE_NEWLINE);
    if stdout_is_terminal() { self.flush_stdout(); } // IsTerminal，缓存于 OnceLock
}
```

显式 `break(output)`、`fail`、`exit`、`finish` 仍刷新；交互终端仍逐行刷新，与 C
stdio 语义一致。另在 emitter 的输入 `reset` 前插入 `host.flush_stdout()`：WEAVE
在 reset WEB 文件前已打印 banner，输入缺失的 runtime 延迟打开 fatal 路径直接
`process::exit`，这样无需恢复逐行刷新也能保留参考需要的部分 stdout。

结果：1000× 从 3173.6 ms 降到 **183.0 ms**（比 TL 快 13.3×）；1× 7.66 ms，
所有大小都更快。该修复通用于四个目标。

## 2. TANGLE / WEAVE：输出逐字节写与输入 clone 的 O(n²)

基线（pooltype 修复后）在 `tex.web + tex.ch` 上：Rust Tangle 1817 ms vs TL 670 ms。
逐项定位并修复：

### 2.1 输出文件无缓冲（每次写一个字节一次 OS 写）

`TextFile::Output` 此前 `write_char`/`write_bytes` 直接 `File::write_all` 每字节。
TANGLE/WEAVE 写 `.p`/`.pool`/`.tex` 是逐字符调用，357 KB 输出≈35 万次写调用。
现为每个 `OutputFile` 增加 64 KiB 用户态缓冲（`pending`），满时或 `flush`/`close`/
`Drop` 时写出；新增弱引用注册表 `flush_all_output_files()`，在 `Session::finish/
exit/fail`、runtime 延迟打开 fatal 和输出打开失败路径调用，保证 `process::exit`
跳过析构时数据仍完整。运行时单元测试改为在外部读取前显式 `flush`。

Tangle 1817 → 约 905 ms。

### 2.2 `TextFile::clone` 每次复制整个输入（真正的 O(n²)）

`TextFile::Input { bytes: Vec<u8>, pos }` 派生了 `Clone`。Pascal 的 `var` 文件参数
（如 `input_ln(var f: text_file)`）在生成代码里按 copy-in/copy-out 编译，每个输入
行都 `let mut arg = self.v_webfile.clone(); ...; self.v_webfile = arg;`。于是每读
一行都复制整个剩余输入：`tex.web` 1 MB、2.5 万行 ≈ 12+ GB 内存复制；`tex.tex`
1.6 MB 更严重。

修复：输入字节改为 `Rc<[u8]>`（不可变共享），`TextFile::clone` 变成 O(1) 引用计数。
语义不变（每次 clone 仍带独立 `pos` copy-in/copy-out，回写更新原变量）。

Tangle `tex.web + tex.ch`：905 → **约 46 ms**；随后 CFG 合并降到 **36.32 ms**。
WEAVE `tex.web`：优化前约 210 ms（Rust 已快于 TL 783 ms），CFG 合并后 **75.89 ms**。

### 2.3 WEAVE

`scripts/benchmark-weave.py` 在 `tangle.web`/`weave.web`/`tex.web` 三个输入上：
Rust 18.7/22.5/75.9 ms，TL 615.6/582.2/746.2 ms；输出 `.tex` 与 TL 逐字节一致。
因此无进一步必要优化；收益来自上面的通用 runtime 与 CFG 改进。

## 3. TeX：从 30× 慢到 Windows 上比 TL 快

`scripts/benchmark-tex82.py` 计时同一个 `tex.tex`（536 页文档）：

| 阶段 | Rust release 中位数 | TL 中位数 | 倍数 |
| --- | ---: | ---: | ---: |
| 上一轮基线（runtime 未优化） | 28.468 s | 0.941 s | 30.3× 慢 |
| stdout 块缓冲 + 输出缓冲 + `Rc<[u8]>` 输入 | 5.285 s | 0.839 s | 6.30× 慢 |
| 上述 + TFM 快速查找（含 `knuth-lib`） | 1.189 s | 0.832 s | 1.43× 慢 |
| 上述 + 修正的 CFG 单前驱链合并 | **0.795 s** | **0.832 s** | **0.955×（快 4.5%）** |

关键发现：

1. **TFM 查找索引全字体树（约 4.15 s/次）**：用全函数 self-time 插桩（331 个
   `fn_*` 的 thread-local guard 栈）发现 `bopenin` 两次调用自耗时 4155 ms。
   `lookup_tfm` 在首次找不到 TFM 时会递归扫描整个
   `C:\texlive\2026\texmf-dist\fonts\tfm` 构建索引。plain format 的 50 个字体中
   `cm*.tfm` 在 `public/cm`，但 `manfnt.tfm` 在 `public/knuth-lib`；只加
   `public/cm` 仍会为 `manfnt` 触发全树扫描。现先尝试常见子目录
   （`public/cm`、`public/knuth-lib`、`public/amsfonts/cm`、`public/amsfonts`、
   `public/lm`、`public/ec`、`public/latex-fonts`、`public`），全部落空才
   惰性构建递归索引。TeX 5.285 → 1.189 s。
2. **CFG 状态机链合并**：goto lowering 给每个简单 Pascal 语句分配一个 `match`
   arm（`__pc = N`）。在 emitter 中实现 `coalesce_cfg_chains`：当目标状态只有
   唯一前驱（包括入口引用、分支与 `__pc = if` 中的裸状态号都保守计入）且当前
   状态以无条件的 `__pc = T;` 结尾时，把 T 的代码内联进当前状态并删除 T；
   不复制代码、不改变求值顺序。修正后生成的 Rust 体积约减 10%（`tangle.rs`
   231,908→199,283 B；`weave.rs` 455,541→397,402 B；`tex.rs`
   1,969,197→1,754,483 B（之后身份清理/终端宽度支持后当前为 1,757,309 B），
   并消掉大量每语句的 match 分派。TeX 1.189 → 0.795 s；
   Tangle/Weave 也进一步变快。
3. 变体 record 访问器现在对 1/2/4 字节字段生成直接 little-endian load/store 并
   标 `#[inline(always)]`（安全、无循环），单独测得对 TeX 总时间无可分辨收益
   （5.286 vs 5.285 s），保留为更直接、可读的代码。
4. 实验过用 `Arr<T>`（内部 `get_unchecked`）去掉数组边界检查：只从 5.27 s 降到
   5.18 s（约 2%），不值得引入 unsafe，已回退（最终生成代码仍是安全 Rust，使用
   `Vec` 与常规索引）。因此最终收益主要来自消除 I/O/拷贝问题与 CFG 链合并，
   而不是靠关闭安全检查。

最终 Rust TeX 生成的 DVI 仍为 2,833,704 B；TL DVI 2,832,168 B（`dvi_buf_size`
差异导致的等价运动压缩，前一轮已通过文本/渲染/`dvitype` 验证）。

## 4. 验证

* `cargo test --workspace`：72 个测试全部通过（debug）；`cargo test --release -p
  pooltype -p tangle -p weave -p tex` 也全部通过。
* `cargo check --workspace --all-targets` 无警告。
* TeX 参考夹具回放（`--web2rust-identity` 归一化 web2rust 身份文案）仍为
  **19 PASS / 10 FAIL / 5 INFO-DIFF**（与优化前一致；失败仍是格式布局/统计、
  TL 特化提示等已知行为差异，不是性能改动引入）。
* 所有性能脚本都内置输出一致性校验；Tangle/Weave 的 `.p`/`.pool`/`.tex` 与 TL
  逐字节相同，POOLtype stdout 与 TL 逐字节相同。

## 5. 复现

```powershell
cargo build --release -p pooltype -p tangle -p weave -p tex
python scripts/benchmark-pooltype.py --runs 5 --json out/pooltype-bench/final.json
python scripts/benchmark-tangle.py   --runs 7 --json out/tangle-bench/final.json
python scripts/benchmark-weave.py    --runs 7 --json out/weave-bench/final.json
python scripts/benchmark-tex82.py    --runs 5 --json out/tex-web/benchmark-results-after-cfg2.json
```

`benchmark-tex82.py` 需要本机 TFM 与 `webmac.tex`（默认取 TeX Live 2026 路径，
或 `--webmac`/`WEB2RUST_TEXMF_TFM` 指定）；其余三个脚本需要对应的 TL 参考
二进制（`--tl-*` 可覆盖路径）和 `build/` 中间文件（先 `pwsh scripts/regenerate-all.ps1`）。

后续若继续追求 TeX 绝对速度，可研究：更系统的 CFG 多前驱小状态内联/尾复制、
安全范围内的数组边界消除、把 `maincontrol`/tokenizer 状态机改为更直接的循环结构，
以及把动态内存/容量改成接近 Web2C 的布局；Windows 原生平台上四个目标的相对性能
目标已达成，WSL/Arch Linux 上完整 TeX 仍慢于 Arch TL（见下节），且所有生成代码
保持 safe Rust。

## 6. WSL/Arch Linux 原生复测

> **第三轮更正**：本节 POOLtype/TANGLE/WEAVE 的 `/mnt/d` 数字以及第 8.4 节旧表
> 都把 Rust 二进制留在 virtiofs，短进程被 exec 偏差扭曲；完整 TeX 的 tmpfs
> 对照（已复制二进制）基本公平，但旧数据仅作历史。公平 tmpfs 复测与最终
> TANGLE/WEAVE 结果见第 9 节。

环境：Arch Linux WSL2（`7.3.4.1-microsoft-standard-WSL2`），cargo/rustc
`1.102.0-nightly`；`texlive-bin 2026.0-4` + `texlive-basic 2026.1-1`（提供
plain/hyphen/webmac、CM/knuth-lib TFM、`texmf.cnf` 与安装格式）；工作区位于
`/mnt/d` virtiofs。Rust release 二进制构建在 ignored 的 `target/linux-wsl/release`，
TL 参考为 `/usr/sbin/{pooltype,tangle,weave,tex}`（TeX Live 2026/Arch Linux）。
两边都使用该工作区/Arch TL 的原生数据，不再借用 Windows TL 文件。

**测试**：`cargo build --release -p pooltype -p tangle -p weave -p tex` 成功（~17 s）；
`cargo test --workspace` **72 个测试全部通过**，包括此前因缺 TFM 被跳过的
`plain_build_and_hello_match_reference_dvi`（`hello.dvi` 与参考逐字节一致）。
`cargo test -p tex --test differential -- --nocapture` 不再输出 skipping。

所有脚本内置输出一致性校验通过：POOLtype stdout 与 TL 逐字节相同，TANGLE 的
`.p`/`.pool` 与 WEAVE 的 `.tex` 逐字节相同。下表为 release 构建、交替顺序多轮、
进程 wall-clock 中位数；脚本结果在 ignored 的 `out/linux-wsl-native/`。

### POOLtype（`scripts/benchmark-pooltype.py`，5 次）

| copies | 输入 | Rust release | Arch TL | Rust / TL |
|---:|---:|---:|---:|---:|
| 1 | 25.9 KB | 6.3 ms | 14.8 ms | 0.43× |
| 10 | 259 KB | 14.7 ms | 118.6 ms | 0.12× |
| 100 | 2.59 MB | 98.7 ms | 1,188.0 ms | 0.083× |
| 400 | 10.36 MB | 386.1 ms | 4,724.2 ms | 0.082× |
| 1000 | 25.90 MB | 971.6 ms | 11,914.7 ms | 0.082×（快 12.3×） |

### TANGLE / WEAVE（各 7 次）

| 工具 | 用例 | Rust release | Arch TL | Rust / TL |
|---|---|---:|---:|---:|
| TANGLE | `tangle.web + tangle.ch` | 12.7 ms | 46.1 ms | 0.28× |
| TANGLE | `weave.web + weave.ch` | 15.1 ms | 65.7 ms | 0.23× |
| TANGLE | `tex.web + tex.ch` | 43.6 ms | 300.3 ms | 0.15×（快 6.9×） |
| WEAVE | `tangle.web` | 19.0 ms | 99.4 ms | 0.19× |
| WEAVE | `weave.web` | 24.7 ms | 143.3 ms | 0.17× |
| WEAVE | `tex.web` | 101.5 ms | 769.7 ms | 0.13×（快 7.6×） |

### TeX

mini format（`bench_tex_mini.py`，构建 7 次/加载输出 15 次，使用 fixture
`mini.tex`/`doc.tex`，归一化身份后 stdout 完全一致）：

| 操作 | Rust release | Arch TL | Rust / TL |
|---|---:|---:|---:|
| `-ini mini.tex` 构建格式 | 11.32 ms | 22.52 ms | 0.50× |
| `-fmt=mini doc` 加载并输出 | 11.06 ms | 17.54 ms | 0.63× |

完整 536 页文档（`scripts/benchmark-tex82.py`；Rust 用 fixture plain 源构建自己的
raw `tex.fmt`，TL 用 `texlive-basic` 安装格式；两边使用 `/usr/share/texmf-dist`
的 TFM 与 `webmac.tex`，不借用 Windows 数据）。先在工作区 `/mnt/d`（virtiofs）
上跑 9 次交替：

| 引擎 | 中位数 | 均值 | DVI |
|---|---:|---:|---:|
| Rust release | 1.096 s | 1.094 s | 2,833,704 B（SHA-256 `6c72cc1d…`） |
| Arch TL `/usr/sbin/tex` | 0.807 s | 0.808 s | 2,832,168 B |

为排除 virtiofs I/O 的干扰，把 Rust/weave 二进制、输入、输出和临时文件全部放到
WSL `/tmp`（`df -T` 确认为 tmpfs，内存文件系统）重新运行 15 次交替：

| 引擎 | 中位数 | 均值 | 最小–最大 | DVI |
|---|---:|---:|---:|---:|
| Rust release（`/tmp`） | 1.053 s | 1.053 s | 0.972–1.150 s | 2,833,704 B |
| Arch TL `/usr/sbin/tex`（`/tmp`） | 0.305 s | 0.303 s | 0.277–0.349 s | 2,832,168 B |

即避开 virtiofs 后，**Rust 慢 3.45×**（9 次 `tmpfs` 预跑同样是 0.985 s vs 0.271 s，
即 3.63×，量级一致；15 次为最终值）。这验证了 I/O 确实压低了 TL 在 `/mnt/d`
上的表现（TL 从 0.807 s 降到 0.305 s，而 Rust 从 1.096 s 到 1.053 s 变化很小），
但**不是**导致 Linux 上 Rust/TL 关系反转的原因：在纯内存 I/O 下 Arch TL 的核心
计算仍明显快于当前 Rust 生成的 TeX。与 Windows 原生 Rust 0.795 s vs TL 0.832 s
相反；Windows 本机数字不能与 WSL 直接比较。两边均输出 536 页，DVI 的 1,536 B
长度差仍是已知 `dvi_buf_size` 差异；`tex.tex`（1,621,316 B，SHA-256
`5022ea70…`）逐字节一致。后续若针对 Linux 优化，应优先分析 Rust 生成的 TeX
解释器/CFG 代码本身（例如 maincontrol/tokenizer/数组访问），而不是仅看 I/O 或
Windows 进程启动开销。`/tmp` 的结果在 ignored 的 `out/linux-wsl-native/tex82-tmp.json`。

另一次独立 15 次复跑把边界条件写死并验证：Rust `tex`/`weave` 先复制到 tmpfs
（复制前后 SHA-256 一致：`tex` `c63b68f1…`、`weave` `ee48988f…`），TL 用
`/usr/sbin/tex`（解析到 `/usr/bin/tex`，位于 `/dev/sdc` ext4 根文件系统，非
virtiofs），工作目录和全部输入/输出均在 tmpfs。结果 Rust 0.942 s vs TL 0.269 s
（3.50×），与上面的 3.45× 一致；JSON 为
`out/linux-wsl-native/tex82-tmp-bin.json`。

## 7. WSL/Linux 性能剖析（为什么完整 TeX 慢）

### 采样方法

WSL 内核的 `perf_event_paranoid=2` 且无免密 sudo，`cargo flamegraph` 默认的
`perf record --call-graph dwarf` 会尝试打开硬件 `cpu/cycles/Pu` 事件而失败
（`Access to performance monitoring ... limited`）。没有修改发行版 sysctl；
改用允许的 **用户态软件事件 + 仅用户态调用链**：

```bash
# 带调试信息/帧指针的 release 构建（仅用于剖析，写入 ignored target）
CARGO_TARGET_DIR=$PWD/target/linux-wsl-profile \
CARGO_PROFILE_RELEASE_DEBUG=true RUSTFLAGS="-C force-frame-pointers=yes" \
cargo build --release -p tex --bin tex

# stage 输入/格式都在 /tmp，Rust tex 二进制也复制到 /tmp
perf record -e cpu-clock -F 997 --all-user --user-callchains -g \
  --call-graph dwarf,32768 -o perf.data -- /tmp/.../tex -interaction=nonstopmode tex
perf script -i perf.data --no-inline -F ip,sym,srcline > perf-script-lines.txt
/usr/sbin/flamegraph --perfdata perf.data -o flamegraph-tex.svg
```

536 页 `tex.tex`（SHA-256 `5022ea70…`）在 WSL tmpfs 上采集到 **854 个样本**
（997 Hz，0 lost），`perf script` 同时给出调用栈与内联后的源码行；按最内层
样本归因，函数百分比含其内联代码。产物在 ignored 的
`out/linux-wsl-native/`：`flamegraph-tex.svg`、`perf-tex.data`、
`perf-script-lines.txt`、`perf-tex-report.txt`。

### 结论：不是 I/O，慢在生成代码本身

样本分布：`targets/tex/src/tex.rs` 生成代码占 **77.06%**（普通行 44.50%、
无行号指令 16.63%、`match __pc` 行 15.93%）；Rust core/alloc 内联辅助函数
**20.26%**（`mod.rs` 8.55%、`int_macros.rs` 4.92%、`cell.rs` 3.40%、
`index.rs` 3.40%）；runtime `text_file.rs` 仅 **1.87%**，libc/memmove 等
<1%。`write_bytes_output`（含内联）1.41%，I/O 不是瓶颈（与 `/tmp` 实测一致）。

热函数（外函数包含内联辅助代码，前 10 个共 **75.66%**）：

| 函数 | 样本占比 | 作用 |
|---|---:|---|
| `<tex::ProgramState>::fn_maincontrol` | 15.93% | TeX 主控制循环 |
| `<tex::ProgramState>::fn_getnext` | 15.11% | 输入 tokenizer |
| `<tex::ProgramState>::fn_trybreak` | 11.48% | 断行可行性搜索 |
| `<tex::ProgramState>::fn_getnode` | 6.91% | 节点分配/归还链表 |
| `<tex::ProgramState>::fn_linebreak` | 6.44% | 段落断行 |
| `<tex::ProgramState>::fn_hpack` | 4.92% | hbox 打包 |
| `<tex::ProgramState>::fn_scandimen` | 4.10% | 尺寸扫描 |
| `<tex::ProgramState>::fn_macrocall` | 3.98% | 宏展开 |
| `<tex::ProgramState>::fn_hlistout` | 3.75% | hlist 输出 |
| `<tex::ProgramState>::fn_mlisttohlist` | 3.04% | math list 转换 |

#### 主因 1：CFG 扁平化成 `__pc` 状态机，每个 basic block 都过间接跳转表

生成代码中每个热点函数都是 `loop { match __pc { ... } }`；每个状态块结束时
把下一个状态写入 `%r12b`/`%r13b/%r13d` 再跳回统一分发头（例如 `fn_getnext`：
`movzbl %r12b,%eax; dec; cmp $0xf0; ja; movslq table; add; jmp *%rax`）。
按机器码地址严格归因：

- 落在 `match __pc {` 行：**136/854 = 15.93%**；
- 落在分发核心（含表装载/间接跳转）、跳回分发头的 `jmp`、写入新状态的
  `mov $imm,%r12b/%r13d`：合计 **185/854 = 21.66%**；
- 另有 16.63%（142/854）样本落在 `tex.rs:0`（无行号），抽查多为状态/寄存器
  搬运 `mov`、分发 `lea` 等，未全部计入上面的 21.66%。

TL 的 Web2C C 代码由直接 `goto`/switch 控制流执行，而这里每个基本块转移都
要：写状态 → 跳回分发头 → 范围检查 → 跳转表加载 → 间接跳转。这能解释
`fn_maincontrol`/`fn_getnext`/`fn_trybreak`/`fn_getnode` 等函数自身的巨大
self 时间；也说明为什么问题分散在所有热点函数，而不是某一两个 runtime API。

#### 主因 2：`Vec` 索引/边界检查和 `Rec_memoryword` 的 `Cell<[u8;8]>` 访问开销

`v_mem`/`v_eqtb` 等是 `Vec<Rec_memoryword>`，每次 `mem[i]` 都经过
`Vec::index` → `as_slice` → slice bounds check；`Rec_memoryword` 是
`Cell<[u8;8]>` 的字节数组，getter/setter（如 `get_int`/`set_hh_lh`）每次
`Cell::get`/`copy_from_slice`/`set`（`set` 走 `mem::replace` + 拷贝）。按
`perf script` 源码行归因的最低可辨认占比：

| 辅助路径（内联帧） | 样本占比 |
|---|---:|
| `Vec::as_slice`（`alloc/src/vec/mod.rs:1784`） | 3.75% |
| `RawVecInner::non_null`（`alloc/src/raw_vec/mod.rs:635`） | 1.76% |
| slice 索引/边界检查（`core/src/slice/index.rs`，含无行号样本） | 3.40% |
| **Vec 索引路径小计** | **8.90%** |
| `Cell<[u8;8]>::get`（`core/src/cell.rs:560`）+ `cell.rs` 无行号样本 | 3.40% |
| `core::mem::replace<[u8;8]>`（`core/src/mem/mod.rs:978`） | 1.17% |
| `copy_nonoverlapping<u8>`（`core/src/ptr/mod.rs:565`） | 1.17% |
| **Cell memoryword 访问小计** | **5.74%** |
| `i32::wrapping_add/sub` 等（`core/src/num/int_macros.rs`） | 4.92% |

`wrapping_add/sub` 本身是单条整数加法（TL C 也有对应算术），不一定是额外
开销；但它说明热点里大量算术/访问是以内联 helper 形式出现。真正对应 C
直接 union/数组访问、而 Rust 侧额外付出的，主要是 Vec 索引/边界检查与
`Cell<[u8;8]>` 的整字读改写路径（约 **14.6%** 样本）。例如 `fn_getnode` 的
`v_mem[((l_q as i64)-0) as usize].get_hh_rh()` 等表达式反复生成边界检查，
并且每个 2 字节 halfword 字段都要经由 8 字节 `Cell` 数组读取/更新。

#### 次因/代码形状：生成函数和分支链膨胀

- `fn_maincontrol` 机器码 **59,831 B**；`fn_prefixedcommand` 31,826 B；
  `fn_mlisttohlist` 30,293 B；`fn_linebreak` 28,585 B；`fn_trybreak`
  18,540 B；整个 `.text` 约 1.14 MB（TL `/usr/bin/tex` 整个文件仅 405 KB，
  但包含的功能/链接方式不同，不能直接等同）。大函数会增大 L1i/分支预测压力。
- 生成源码中有 104 处 `let __case_...`，Pascal `case` 被展开成线性
  `if (__case == ...) || ...` 链，最长一行在 `fn_maincontrol` 的
  `tex.rs:28207` 达 **10,608 字符**（只这一行直接命中 6 个样本；所有长
  `__case_` 行合计 18/854 = 2.11%）。因此“巨大 if 链”确实是生成的代码
  质量问题，但按当前 profile 它不是最大头，优先度低于状态机分发和
  Vec/Cell 访问。

### 下一步优化优先级（基于 profile）

1. **去掉全函数级 `__pc` 分发**：让 codegen 尽量直接生成结构化 `loop`/
   `if`/`break`/`continue`，只在真正的 Pascal `goto` 目标处做状态转移，
   或至少减少分发次数、避免每个 basic block 都回统一跳转表。
2. **降低 memoryword/数组访问开销而不引入 unsafe**：减少重复
   `Vec` 索引（局部变量/切片引用）、把 `Rec_memoryword` 的 getter/setter
   从整字 `[u8;8]` 拷贝改成更窄的字段操作（或 `Cell<u64>`/按布局直接字段），
   优先验证 `fn_getnode`/`fn_trybreak`/`fn_getnext`/`fn_maincontrol`。
3. **缩小生成代码**：优化 Pascal `case` 的线性 if 链为 `match`/跳转表或
   其他紧凑形式、谨慎控制内联与函数体积；用 profile 验证 icache/分支收益。

当前 TL 为 0.305 s（约 Rust 0.942–1.053 s 的 1/3.0–1/3.5）；上面 1+2 两项
合计直接覆盖约 **36%** 样本（21.7% 状态机 + 14.6% Vec/Cell），是比继续优化
I/O 更值得投入的方向。

## 8. 第二轮优化（2026-12）：结构化 CFG、状态内联/尾复制与输出快路径

第 7 节 profile 指向的代码生成瓶颈已按功能拆成 5 个独立提交，仍全部是安全
Rust（无 `unsafe`）：

- `ad9a7b9` `perf(codegen): lower literal case arms to Rust match`
- `90944f8` `perf(codegen): store fixed arrays as boxed slices`
- `84e3634` `perf(codegen): keep goto-free statements structured inside CFGs`
- `7a366a3` `perf(codegen): inline single-reference states and duplicate small targets`
- `0921b4c` `perf(runtime): add fast paths for per-character output`

### 8.1 改了什么

1. **`case` → Rust `match`**：所有臂标签都是 selector 类型的简单字面量时，直接
   生成 `match`（CFG case 状态也生成 `let __case = ...; __pc = match __case {...}`），
   由 LLVM 建跳转表；范围标签、非字面量标签或 `char`/`boolean` 的非简单字面量
   仍走原比较链 fallback。生成长行问题消失。
2. **固定数组 `Vec<T>` → `Box<[T]>`**：全零初始化用
   `vec![...; len].into_boxed_slice()`；元素访问是直接 slice 指针，不再携带
   `Vec` 的容量/重分配 helper。生成代码只用到索引/赋值/长度，不需要 `push`。
3. **CFG 内保留原生结构化语句**：新增 `stmt_has_goto_or_label`；只有子树里确实
   有 Pascal label/goto 的语句才逐块展开。其余不含 goto 的
   `if/while/for/case/compound` 作为单个 CFG 状态用 `capture_simple_stmt` 原生
   Rust 生成，不再每语句过 `__pc` 分派。
4. **CFG 状态内联与尾复制**（`7a366a3`）：
   - 第一阶段：若状态 T 的全部引用里只有唯一一处 `__pc = T;`，把该赋值直接替换成
     T 的代码体（可位于 `if`/`else` 分支内），迭代到不动点；case-match 的
     `=> T` 引用被保守计入引用数且不做文本替换。该阶段把 `getnext` 等热点中
     可单入的块消化进分支，生成源码 1,655,732 → 1,576,715 B。
   - 第二阶段：对长度为 2..=16 处引用、代码 ≤1200 B 的小目标状态做尾复制（把
     每处 `__pc = T;` 替换成 T 的代码，删除 T），总增长预算 512 KiB。迭代按
     状态编号处理；引用计数必须等于 `__pc = T;` 文本出现次数才动手（含 case
     臂引用的目标跳过），避免拆分语义。全部改动的最终 `tex.rs` 为
     1,732,729 B / 26,885 行（仍小于优化前 1,757,309 B）。
5. **逐字符输出快路径**（runtime）：`TextFile::write_char` 对 `Stdout` 直接写，
   对已打开 `OutputFile` 且 pending 未满时直接 `push`；`write_newline` 同样对
   Output 直接 `push(b'\n')`。文件懒打开、缓冲刷新和错误处理保留原路径。

早先没有独立 A/B 的探索（已记录、最终保留或回退）：

- `Rec_memoryword`/`Rec_twohalves` 改成整字 `Cell<u64>`/`Cell<u32>` 位域
  （`ab-variant.json`）：0.534 → 0.543 s（**慢 1.6%**），已回退；byte-array
  `Cell<[u8;8]>` 的整字读在热点上已被 LLVM 优化得较好。
- `variant_write_int` 改成逐字节标量 store（`ab-bytestore.json`）：0.391 → 0.393 s
  （**慢 0.4%**），已回退。
- `panic = "abort"` release 构建（仅环境变量试验，`ab-panicabort.json`）：
  0.302 → 0.299 s（约 1%，噪声内），不入库。
- 尾复制阈值 1600/20（`ab-tail1600.json` 0.308 → 0.309 s）、3000/32
  （`ab-tail3000.json` 0.309 → 0.311 s）都因代码膨胀/icache 回退；短小共享目标
  额外放宽（64 B/300 B）无收益（`ab-shortshared.json` / `ab-short300.json`）。
  最终取 1200 B / 16 refs / 512 KiB。

### 8.2 结果

#### WSL/Arch Linux tmpfs 同会话 A/B（最终）

基线由 `git archive HEAD`（优化前 `a232918`）在 `/tmp` 构建，优化版二进制、
`tex.tex`、format 与输出均在 `/tmp` tmpfs；TL 为 `/usr/sbin/tex`（Arch
`texlive-bin 2026.0-4` + `texlive-basic 2026.1-1`）。11 轮交替，warm-up 不计：

| 引擎 | 中位数 | 均值 | min–max |
| --- | ---: | ---: | ---: |
| 优化前 Rust 基线（`a232918`） | 0.768 s | 0.767 s | 0.757–0.780 s |
| 本轮优化后 Rust | **0.297 s** | **0.297 s** | 0.289–0.306 s |
| Arch TeX Live | 0.222 s | 0.223 s | 0.216–0.230 s |

相对 TL：**优化前慢 3.46× → 优化后慢 1.34×**；Rust 自身 **快 2.59×**。DVI 仍为
Rust 2,833,704 B / TL 2,832,168 B，与优化前一致。原始数据：
`out/linux-wsl-opt/ab-baseline-final.json`；完整 stdout 见复现记录。

成对中间阶段（均为同一 A/B 脚本相邻对照，环境绝对值有漂移，看比值即可）：

| 阶段 | old → new 中位数 | 结论 |
| --- | ---: | --- |
| 单引用分支内联修复后（`ab-inline2.json`） | 0.533 → **0.394 s** | 最大单项，约 -26% |
| 递归内联嵌套单引用（`ab-inliner2.json`） | 0.391 → **0.375 s** | -4.1% |
| 小共享状态尾复制 150 B（`ab-tailsmall.json`） | 0.374 → 0.362 s | 少量目标 |
| 尾复制 500 B（`ab-tail500.json`） | 0.362 → **0.342 s** | -5.7% |
| 尾复制 1200 B（`ab-tail1200.json`） | 0.343 → **0.310 s** | -9.6%，最佳 |
| 输出逐字符快路径（`ab-writefast.json`） | 0.308 → **0.301 s** | -2.5% |

其余 A/B JSON 均在 `out/linux-wsl-opt/`（`ab-*.json`）；临时构建的中间二进制在
`out/linux-wsl-opt/bins/`（ignored）。

#### Windows 原生复测

`python scripts/benchmark-tex82.py --runs 5 --json out/tex-web/benchmark-results-opt2.json`
（同一 `tex.tex`、各 5 次交替、不含 format/WEAVE/DVI→PDF）：
**Rust 中位数 0.323 s（均值 0.322 s）vs TeX Live 2026 0.855 s（均值 0.853 s），
Rust 快 2.65×（Rust/TL = 0.378×）**；DVI 2,833,704 vs 2,832,168 B。相比第 3 节
上一轮 0.795 s vs 0.832 s（快 4.5%）继续显著下降。

### 8.3 本轮后的 profile 与剩余差距

`out/linux-wsl-opt/profile-tail1200/`（加入输出快路径之前；344 个 `cpu-clock`
样本，方法同第 7 节）：

- 外层函数：`fn_getnext` 13.66%、`fn_maincontrol` 10.76%、`fn_hpack` 8.43%、
  `fn_trybreak` 8.14%、`fn_getnode` 5.23%、`fn_hlistout` 4.65%、
  `write_bytes_output` 4.07%、`fn_linebreak` 3.78%、`fn_flushnodelist` 3.49%、
  `fn_movement` 3.49%。
- 类别：`tex.rs` 有行号 62.21%、`tex.rs:0` 14.24%、std inline helper 18.60%、
  runtime `text_file` 4.07%。
- `match __pc` 行合计只有 **19/344 = 5.52%**（第 7 节约 21.7%），但
  `tex.rs:0`（状态胶水/序言/调用相关）仍 14.24%；helper 里 `i32` wrapping
  21 个样本（6.1%）、`Cell` getter/byte 数组 21 个（6.1%）、Cell setter 的
  `copy_from_slice`/`mem::replace` 19 个（5.5%）；`text_file` 14 个（4.1%，
  输出快路径后已降）。
- 剩余差距**不是单一热点**：`getnext`/`maincontrol` 仍有带 goto 的大状态机
  （本轮到 1200 B/16 refs 的尾复制已达收益平台，继续 1600/3000 反而变慢），
  以及 `Cell<[u8;8]>` memoryword 访问与内联 wrapping helper；后两者尝试替代布局
  未获收益，说明其中相当部分是必要 load/store 与算术本身。进一步明显收益更可能
  来自完整循环结构化/relooper、tokenizer/maincontrol 状态机重写或在安全范围内
  减少数组边界检查，而不是简单加阈值。

### 8.4 其他目标的 tmpfs 复测（已更正，见第 9 节）

> **更正（第三轮）**：本节原先的 TANGLE/WEAVE“1.17–1.68× 慢”以及 POOLtype 小输入
> 慢的表，是只把工作目录移到 `/tmp`、却把 Rust 可执行文件留在 `/mnt/d` 的结果：
> WSL 每次从 virtiofs exec 该二进制多约 2 ms 固定 wall 时间，而 TL 留在 Linux 根
> 文件系统；这与算法/runtime 无关。按 9.1 节公平协议（Rust 二进制也复制到 `/tmp`）
> 重测，第三轮前基线 TANGLE/WEAVE 仅慢约 0–10%，POOLtype 各档均快；第三轮后
> TANGLE/WEAVE 都反超 TL。正确对照见 9.1、9.4、9.6 与 README；旧表不再引用。
> 第 6 节 `/mnt/d` 记录同样只作历史归档。

### 8.5 验证与产物

- Windows：`cargo test --workspace` 与 `cargo test --release --workspace` 均
  **72 个测试通过**；`scripts/regenerate-all.ps1` 全部目标重建成功并自举/回放；
  `cargo build --release -p pooltype -p tangle -p weave -p tex` 成功。
  Windows release 二进制（第三轮 runtime 改动后）：POOLtype 187,904 B、
  TANGLE 315,904 B、WEAVE 389,120 B、TeX 1,017,856 B（DVI 与 debug 一致
  2,833,704 B）。
- WSL/Arch：同样 `cargo test --workspace` **72 个测试通过**（plain format 实际
  运行，6 个 `differential` 测试通过）；四个 release 目标构建成功；TANGLE/WEAVE
  基准脚本的 `.p`/`.pool`/`.tex` 校验通过。
- 生成源码最终大小/SHA-256（已同步 README 哈希表）：
  - `targets/pooltype/src/pooltype.rs` 15,114 B / `b78edc11…`
  - `targets/tangle/src/tangle.rs` 191,793 B / `90768d7b…`
  - `targets/weave/src/weave.rs` 380,285 B / `12e7a154…`
  - `targets/tex/src/tex.rs` 1,732,729 B / `192b39d0…`
- 复现：`pwsh scripts/regenerate-all.ps1`；Windows benchmark 见 8.2；WSL tmpfs
  A/B 可用临时脚本流程（复制 release 二进制与输入到 `/tmp`，交替清输出运行），
  JSON 已在 `out/linux-wsl-opt/`；profile 见 `out/linux-wsl-opt/profile-tail1200/`
  与 `target/linux-wsl/profile_tex.sh`（ignored 工具）。

## 9. 第三轮（2026-12）：tmpfs 执行位置偏差纠正与 TextFile 输入/输出快路径

### 9.1 先纠正：Rust 二进制留在 `/mnt/d` 造成的假慢

第 6、8.4 节把工作目录/输入输出移到 `/tmp`，却让 Rust 可执行文件仍在工作区的
`target/linux-wsl/release/`（`/mnt/d` virtiofs），而 TL 在 Linux 根文件系统的
`/usr/sbin`。WSL 每次从 virtiofs exec 这个二进制会多出约 **2 ms 固定 wall 时间**：

- 同一 Rust TANGLE `--version`：从 `/mnt/d` 执行约 2.8 ms；复制到 `/tmp` 后约
  0.7 ms；TL `/usr/sbin/tangle` 约 0.6–0.9 ms。1000 次 bash loop：Rust 复制到
  `/tmp` 0.707 ms/次（user 0.181 ms）vs TL 0.640 ms/次（user 0.103 ms）；
  Rust WEAVE 0.736 vs TL 0.628 ms。该偏差不是 Rust 启动代码：`panic=abort`、
  非 PIE 的实验构建在 tmpfs 下也都 0.62–0.70 ms，与普通 build 的 tmpfs 副本相同，
  因此没有采纳任何链接/启动改动。
- TL 二进制不能复制到 `/tmp`：kpathsea 按 `argv[0]` 推导 `texmf.cnf` 前缀，复制后
  会报找不到配置并定位不到 WEB 文件。**公平协议：Rust 二进制、输入和输出全部放
  `/tmp`；TL 留 `/usr/sbin`；同一目录清输出交替运行时；每个引擎先 warm-up 并校验
  与 TL 输出逐字节一致。** 下面的 15/21 轮 A/B 都照此执行。

按此协议重测**第三轮开始前**的 Rust 基线（`ab-final-*.json` 的 baseline 列）：
TANGLE `tangle/weave/tex` = 3.76/4.93/19.55 ms vs TL 3.84/4.87/18.47 ms（0.980/1.012/1.059×）；
WEAVE = 7.82/10.28/46.32 vs 7.47/9.78/42.62 ms（1.047/1.051/1.087×）。
即之前基线只是 **0–9% 慢**，不是第 8.4 节的 1.17–1.68×。POOLtype 公平重测
（`fair-pooltype-baseline.json`）1×–1000× 为 0.7/2.2/13.3/43.5/109.6 ms vs TL
0.9/3.7/32.9/126.5/303.2 ms（0.79/0.60/0.40/0.34/0.36×），**各档本来都快**，
“小输入慢 3.44×”也是同名偏差。第 6、8.4 节旧表仅保留为历史记录，不再作结论。

### 9.2 公平 perf 方法与第三轮前剖析

环境仍为 WSL Arch、`perf_event_paranoid=2`（硬件计数器被拒）。可行方法：

- `CARGO_TARGET_DIR=target/linux-wsl-profile CARGO_PROFILE_RELEASE_DEBUG=true
  RUSTFLAGS="-C force-frame-pointers=yes" cargo build --release -p tangle -p weave`；
- 把 **profiling 二进制也复制到 tmpfs**，在私有 `/tmp` 目录用真实输入重复
  60×（TANGLE `tex.web+tex.ch`）或 45×（WEAVE raw `tex.web`）调用；
- `perf record -e cpu-clock -F 997 --all-user --user-callchains -g
  --call-graph dwarf,32768 -o /tmp/.../perf.data -- bash -c 'for i in ...; do ...; done'`；
- `perf script --no-inline -F comm,ip,sym,dso,srcline` 导出，按 `comm` 过滤，把
  `core/std` 的内联 helper 归因给第一个 generated/runtime 调用者，生成
  `flamegraph.svg`；用 `dso` 区分主程序/`libc`/`ld.so`。
- TL 二进制是 stripped 的，无法给 TL 函数级归因；TL 用于公平 wall/user 对照。

第三轮前公平 profile（`out/linux-wsl-opt/tw-prof/tangle-tex-pre/` 1109 样本、
`weave-tex-pre/` 2334 样本，均无 `/mnt/d` loader 偏差）：

| 指标（self 用户 CPU 占比） | TANGLE | WEAVE |
| --- | ---: | ---: |
| generated / runtime / rust-std / libc | 62.1% / 23.5% / 13.0% / 1.4% | 64.1% / 21.7% / 13.8% / 0.4% |
| 输入链（`fn_getline` inclusive） | **31.4%**（`eoln` 13.1%，`inputln` 16.1%） | **22.9%**（`eoln` 9.4%，`inputln` 11.7%） |
| 输出相关函数 self 合计 | **约 23.4%**（getoutput 9.8、sendout 5.6、flushbuffer 3.3、write_char 4.7） | **约 35.0%**（write_char 9.2、translate 7.2、getoutput 6.3、makeoutput 4.8、flushbuffer 4.6、outname 3.0） |
| PC 分发（`match __pc`+case+其他） | 6.9% | 7.0% |
| rust-std 细分 | wrapping 7.1、ptr/mem 2.8、Option 2.1、memmove 1.2 | wrapping 8.2、ptr/mem 3.0、Option 1.2、Cell 0.7 |

关键归因：

- `eoln` 单独占 13.1%/9.4%（十行左右的 enum match + `bytes.get(*pos)`），
  `inputln` 里还有内联的 `peek/get/read_ln`（约 7.3%/5.5%）和 `Option` helper
  （2.1%/1.2%，来自 `bytes.get`/换行判断）；输入路径是两工具共同最大块。
- `write_char` 4.7%/9.2% 包含内联的 `RefCell::borrow_mut`、`Option<File>` 检查、
  `pending.len()<CAP` 和 `Vec::push`；`flushbuffer` 的逐字符循环（TANGLE
  `tangle.rs:1176`、WEAVE `weave.rs:1982`）是主要调用点。WEAVE 输出链
  （translate/getoutput/makeoutput/outname/flushbuffer/write_char）整体约 35%，
  明显比 TANGLE 重。
- `wrapping/int` 是内联到 generated 代码的普通加法/取模（idlookup 哈希、
  program_body 等），TL C 也做同样算术，**不是 helper 调用开销**；`Cell` 只占
  0.2–0.7%（几乎都在 write_char 的 RefCell 内），不存在 TeX 的 variant memoryword 问题。
- 启动在公平条件下仅差约 0.1–0.2 ms，不是 TANGLE/WEAVE 的优化目标。

### 9.3 改动

- `86624ae` `perf(runtime): inline TextFile input fast paths`：
  `eof/eoln/peek/get/read_char/read_ln` 拆成 `#[inline(always)]` 的
  `TextFile::Input` 快速分支 + `#[cold] #[inline(never)]` 的终端/延迟/其他
  variant helper；快速分支用显式 `index < bytes.len()` 后直接索引（`eoln` 判
  CR/LF，`peek` 越界返回 0xff，`read_char` 读后前进，`read_ln` 保留 CRLF 成对
  消耗语义）。生成的 `fn_inputln` 循环因此能内联并复用输入指针/长度。
- `8d236de` `perf(runtime): inline already-open output fast paths`：
  `write_char`/`write_newline` 只保留“已打开 `OutputFile` 且 pending 未满”的
  小 `#[inline(always)]` 快速路径；stdout、懒打开、缓冲满和错误处理经
  `#[cold]` helper 落回原 `write_bytes_output`，语义不变。

### 9.4 结果

以下 Rust A/B 中两个 Rust 二进制都在 tmpfs、同一会话交替清输出运行；值是中位数。
**输入 fast path 单独**（15 轮，基线=9.2 的第三轮前二进制）：

| 工具/负载 | 基线 | +输入快路径 | Rust 变化 | TL |
| --- | ---: | ---: | ---: | ---: |
| TANGLE `tangle.web` | 4.03 ms | 3.33 ms | **-17.4%** | 4.26 ms |
| TANGLE `weave.web` | 5.45 ms | 4.60 ms | **-15.6%** | 5.17 ms |
| TANGLE `tex.web` | 19.96 ms | 17.15 ms | **-14.1%** | 18.76 ms |
| WEAVE `tangle.web` | 6.73 ms | 6.11 ms | **-9.2%** | 6.98 ms |
| WEAVE `weave.web` | 9.47 ms | 8.96 ms | **-5.4%** | 8.62 ms |
| WEAVE `tex.web` | 46.04 ms | 41.81 ms | **-9.2%** | 41.64 ms |

**输出 fast path 单独**（15 轮，基线=已含输入快路径的二进制）：

| 工具/负载 | 基线 | +输出快路径 | Rust 变化 | TL |
| --- | ---: | ---: | ---: | ---: |
| TANGLE `tangle.web` | 3.42 ms | 3.22 ms | -5.8% | 3.82 ms |
| TANGLE `weave.web` | 4.78 ms | 4.49 ms | -6.1% | 4.88 ms |
| TANGLE `tex.web` | 16.91 ms | 17.09 ms | +1.1%（噪声） | 19.04 ms |
| WEAVE `tangle.web` | 6.37 ms | 5.56 ms | **-12.7%** | 6.79 ms |
| WEAVE `weave.web` | 8.45 ms | 8.12 ms | -3.9% | 8.73 ms |
| WEAVE `tex.web` | 40.82 ms | 38.57 ms | **-5.5%** | 42.23 ms |

**最终 21 轮 A/B**（基线=第三轮前；final=86624ae+8d236de）：

| 工具/负载 | 基线 | final | TL | 基线/TL | final/TL | Rust 提速 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| TANGLE `tangle.web` | 3.76 ms | 3.38 ms | 3.84 ms | 0.980× | **0.881×** | 1.11× |
| TANGLE `weave.web` | 4.93 ms | 4.49 ms | 4.87 ms | 1.012× | **0.922×** | 1.10× |
| TANGLE `tex.web` | 19.55 ms | 16.53 ms | 18.47 ms | 1.059× | **0.895×** | 1.18× |
| WEAVE `tangle.web` | 7.82 ms | 6.00 ms | 7.47 ms | 1.047× | **0.804×** | 1.30× |
| WEAVE `weave.web` | 10.28 ms | 9.07 ms | 9.78 ms | 1.051× | **0.927×** | 1.13× |
| WEAVE `tex.web` | 46.32 ms | 39.07 ms | 42.62 ms | 1.087× | **0.917×** | 1.19× |

即第三轮前 TANGLE/WEAVE 约慢 0–9%，最终在公平 tmpfs A/B 中**快于 Arch TL 约
7–20%**（时间比 0.804–0.927×）；WSL 绝对毫秒数跨会话会漂移 ±20–30%，以同会话
交替比值为准。JSON：`out/linux-wsl-opt/tw-prof/ab-input-*.json`、
`ab-output-*.json`、`ab-final-tangle.json`、`ab-final-weave.json`。

**完整 TeX（11 轮 A/B，`ab-final-tex.json`）**：第三轮前 0.3304 s → 第三轮后
0.3266 s（-1.1%，噪声内），TL 0.2455 s；final/TL=1.330×（仍慢 1.33×），DVI
仍为 Rust 2,833,704 B / TL 2,832,168 B。runtime 快路径没有改变 TeX 的主要
瓶颈（TeX 热点在状态机/memoryword 等，见第 8 节），仅确认无回归。

**Windows 原生最终复测**（`out/tex-web/benchmark-results-opt3.json` 与
`out/linux-wsl-opt/tw-prof/win-final-*.json`）：TeX 0.3386 s vs TL 0.9370 s
（Rust 快 2.77×，TL/Rust=0.361×）；POOLtype 1000× 192.9 vs 2721.9 ms（14.1×）；
TANGLE `tex.web` 26.2 vs 715.8 ms（27.3×）；WEAVE `tex.web` 47.7 vs 831.0 ms
（17.4×）。Windows TL 的 TANGLE/WEAVE 启动约 0.6–0.9 s，倍数不能与 Linux
直接横比。

**POOLtype tmpfs 公平复测**（`fair-pooltype-{baseline,final}.json`，5 轮）：
1×–1000× 的 final 为 0.7/1.6/11.3/39.8/102.8 ms vs TL 0.9/3.7/31.8/127.1/307.3 ms
（0.84/0.43/0.36/0.31/0.33×，所有档都快于 TL；第三轮前基线也已是 0.79× 起）；
1000× 相对 TL 快 2.99×。旧第 8.4 节小输入较慢的结论作废。

### 9.5 快路径之后的 profile 与剩余方向

同一 60/45 次、997 Hz 方法重录（`tangle-tex/`、`weave-tex/`；快路径后的
profiling 二进制也在 tmpfs）：`cpu-clock` 样本数 TANGLE 1109→878（-21%）、
WEAVE 2334→1665（-29%）；runtime 占比 **23.5%→10.4%** / **21.7%→8.8%**，
`Option` helper 2.1%→0.2%，`eoln`/`write_char` 不再出现在顶层 self 符号中
（`write_char` 现在内联进 `fn_flushbuffer`）；生成源码占比升至 77.3%/75.8%。
绝对样本上 PC 分发几乎没变（TANGLE 77→78 个，WEAVE 163→158 个），因此它在
新占比中约 **8.9%/9.5%**，是剩余最明确的非算法开销：下一轮值得把当前 inliner
有意跳过的 case `=> T` 目标也纳入小状态内联/尾复制，并对 `getnext`/`translate`/
`getoutput`/`makeoutput` 做循环结构化；之后再考虑安全的嵌套数组
`Box<[Box<[i32]>]>`（`v_bytemem/v_tokmem`）扁平化/行切片提升与真实序列化算法
自身的开销。`wrapping/int` 现在 7.1%/9.5%，仍是普通算术，不是优先项。

### 9.6 验证与产物

- 测试：Windows `cargo test --workspace` 与 `cargo test --release --workspace`
  均 **72 个通过**；WSL `cargo test --workspace` **72 个通过**（6 个 TeX
  differential 实际执行，plain 测试加载 Arch TFM）；TeX fixture 回放仍为
  **19 PASS / 10 FAIL / 5 INFO-DIFF**（与优化前一致）；A/B 脚本对每个负载校验
  Rust 与 TL 的 `.p`/`.pool`/`.tex`/POOLtype stdout 逐字节一致。
- 生成源码未因 runtime 改动变化（哈希同第 8.5 节/README）；Windows release
  二进制大小：POOLtype 187,904 B、TANGLE 315,904 B、WEAVE 389,120 B、
  TeX 1,017,856 B。WSL 对应 release：427,088 / 560,712 / 656,736 / 1,345,824 B。
- 提交：`86624ae`（input fast paths）、`8d236de`（output fast paths），随后文档
  更新；所有改动仍为 safe Rust。
- 复现：公平 A/B 脚本与 perf 脚本在 ignored 的
  `out/linux-wsl-opt/tw-prof/{ab_tw.py,measure.py,profile.py,summary_tw.py,analyze_tw.py}`；
  第三轮前/后 profile 在 `tangle-tex-pre/`、`weave-tex-pre/`、`tangle-tex/`、
  `weave-tex/`（`perf.data`、`perf-script-dso.txt`、`flamegraph.svg`）；benchmark
  JSON 在 `ab-*.json`、`fair-*.json`、`win-final-*.json`、`measure.json`、
  `ab-final-tex.json` 与 `out/tex-web/benchmark-results-opt3.json`。TL 无法复制到
  tmpfs，故任何 TANGLE/WEAVE/POOLtype 短进程基准都应把 Rust 可执行文件也复制到
  被计时的工作文件系统后再比较。

## 10. 第四轮：case-match 目标内联与单状态循环化简（2026-12）

### 10.1 改动

第三轮末 `notes/performance.md` 9.5 指出剩余最明确的非算法开销是 PC/case 分发：
生成的 CFG 为 `case` 语句发出

```rust
let __case: Ty = selector;
__pc = match __case {
    pat => target,
    _ => otherwise,
};
```

再用外层 `loop { match __pc { ... } }` 跳到 target 状态，每次命中 case 都要
`__pc` 往返一次。第四轮分两个纯 codegen 提交（不改 runtime，不加 `unsafe`）：

- **`2c7d7a0` `perf(codegen): inline case-match target states`**：解析这种生成格式，
  把整个 case 表达式改成语句 `match`，把可直接执行的 arm target 体放进
  `pat => { ... }`，不再设置 `__pc`、不再让外层循环调度一次。
  * **单引用目标**（唯一引用就是该 `=> T`）：无复制内联，并删除 T 状态。
  * **共享目标**：`T` 体 ≤1200 B 且引用 ≤16，或 ≤64 B 的极短目标（如 `break;`），
    在总增长 512 KiB 预算内按 arm 尾复制；仅当该 match 的 arm 已覆盖 T 的全部引用时
    才删除 T 状态。自环状态（体内有 `__pc = T;`）跳过，避免无限展开/无谓膨胀。
  * 该 pass 在原有单引用/小共享文本内联之前执行，arm 内暴露出的 `__pc = U;`
    随后继续被原 inliner 折叠，因此 TANGLE/WEAVE/TeX 的 case 分支目标可连锁内联。
- **`5bf8270` `perf(codegen): simplify single-state CFG loops`**：当内联后只剩
  entry 一个状态，且代码里的裸状态号只指向 entry 时，直接输出其循环体：
  `__pc = entry;` 变 `continue;`，保留 `loop { ... }` 以维持 `break` 语义，
  删除 `let mut __pc`、`match __pc` 和 `_ => unreachable!()`。多状态或含其它
  状态号时保持原状态机；`crates/web2rust-codegen/tests/compile.rs` 的 goto
  单测同时覆盖“单状态折叠为普通 loop”和“真正有回边的多状态仍用 CFG 状态机”。

生成结果（相对第三轮末 `8b24127`）：外层状态 arm 数 TANGLE **134→41**、
WEAVE **122→54**、TeX **584→277**；`match __pc` 出现次数 **17→12 / 25→18 /
86→70**；新语句 `match __case` 分别 13 / 17 / 113 处。生成源码大小：
TANGLE 191,793→206,287 B（+7.6%，case 体被放进 arm 后少量布局增长）、
WEAVE 380,285→372,063 B（-2.2%）、TeX 1,732,729→1,730,905 B（+0.2%）；
行数 3,648→3,829 / 6,293→6,068 / 26,885→26,658；POOLtype 源码未变。

### 10.2 公平 A/B（WSL/Arch Linux tmpfs）

方法同第 9 节：Rust 二进制、输入、输出都复制到 `/tmp`，TL 留 `/usr/sbin`；
`ab_tw.py` 每轮交替 base/final/TL，校验输出逐字节一致，31 轮取中位。
base = 第三轮末 `bins/outputfast-{tangle,weave}`。完整 JSON：
`out/linux-wsl-opt/tw-prof/ab-final-case-{tangle,weave}.json`。

| 工具/负载 | 第三轮末 base | 第四轮 final | TL | base/TL | final/TL | final 提升 |
|---|---:|---:|---:|---:|---:|---:|
| TANGLE tangle.web | 3.18 ms | **2.96 ms** | 3.67 ms | 0.867× | 0.805× | 1.076× |
| TANGLE weave.web | 4.32 ms | **4.10 ms** | 4.74 ms | 0.913× | 0.865× | 1.056× |
| TANGLE tex.web | 16.30 ms | **14.96 ms** | 18.33 ms | 0.889× | 0.816× | 1.090× |
| WEAVE tangle.web | 5.51 ms | **5.24 ms** | 6.36 ms | 0.867× | 0.825× | 1.051× |
| WEAVE weave.web | 7.52 ms | **7.32 ms** | 8.70 ms | 0.864× | 0.841× | 1.027× |
| WEAVE tex.web | 37.95 ms | **35.06 ms** | 41.30 ms | 0.919× | 0.849× | 1.082× |

TANGLE/WEAVE 全部负载现在快于 Arch TL：**15.6–24.2% / 17.8–21.2%**。
阶段对照（21 轮，JSON `ab-case-*.json`、`ab-case2-*.json`）：单引用 case-target
内联（相对第三轮末）TANGLE 3.30→3.20 / 4.57→4.43 / 16.61→15.38 ms（-3.0% /
-3.1% / -7.4%），WEAVE 5.63→5.38 / 7.89→7.36 / 38.52→35.45 ms（-4.4% / -6.7% /
-8.0%）；小共享 case 目标尾复制在其上主要为 0–4% 的额外小收益（WEAVE tex 噪声内）。
单状态 loop 化简再复测 31 轮（`ab-loop1b-*.json`）为 TANGLE -0.3% / -2.4% /
-0.6%，WEAVE -0.6% / -1.5% / +0.8% 噪声，主要价值是去掉无用的 `__pc`/match
并缩小生成码；表中 31 轮最终值已包含两提交的合计效果，结论以最终 A/B 为准。

完整 TeX 11 轮（`ab_tex.py`，JSON `ab-final-case-tex.json`）：
第三轮前已保存的 `baseline-tex` 中位 **0.3246 s**，第四轮 **0.2793 s**
（-14.0%，1.162× 加速；第三轮 runtime 快路径对 TeX 仅约 1%），TL **0.2422 s**；
base/TL 1.341× → final/TL **1.153×**（仍慢 15.3%，较第三轮末约 1.33× 明显收窄）。
最终 DVI 仍为 **2,833,704 B**，TL 2,832,168 B；无回归。

### 10.3 profile（`cpu-clock`、997 Hz、DWARF/frame pointers）

与第三轮末（runtime 快路径后、case 内联前）的 `tangle-tex-precase/`、
`weave-tex-precase/` 对比；最终在 `tangle-tex/`、`weave-tex/`：

- TANGLE `tex.web`：样本 **878→763**（-13.1%；profile 进程 elapsed 1.18→1.06 s，
-10.2%）；WEAVE `tex.web`：**1665→1528**（-8.2%；1.90→1.79 s，-5.8%）。
- 最终 line 占比：TANGLE generated **76.15%**、runtime 10.75%、rust-std 11.40%、
  libc 1.44%；WEAVE generated **76.18%**、runtime 9.16%、rust-std 14.14%、
  libc 0.39%。
- 与 PC/case 相关的样本行：TANGLE `match __pc` **0.39%**、`match __case` 3.41%、
  `let __case` 0.13%、`__pc` 赋值 1.97%；WEAVE `match __pc` **0.46%**、
  `match __case` 3.14%、`let __case` 1.70%、`__pc` 赋值 3.73%。第 9.5 节估计的
  约 9% PC/case 分派已降到剩余的约 4–5%（外加 2–4% `__pc` 赋值）；剩余
  `match __case` 主要是算法自身的 Pascal `case` 选择，而不是状态机跳转。
- 剩余 top self 函数：TANGLE `inputln` 19.27%、`getnext` 15.07%、`idlookup`
  13.76%、`getoutput` 9.57%、`sendout` 8.39%、`flushbuffer` 6.95%、
  `scanrepl` 3.80%；WEAVE `inputln` 13.02%、`getnext` 12.17%、`idlookup` 11.91%、
  `flushbuffer` 9.62%、`makeoutput` 8.18%、`translate` 7.85%、`getoutput` 6.41%、
  `outname` 4.71%。热路径已是算法/输入输出本身。

### 10.4 Windows 原生基准（第四轮最终 release）

`out/tex-web/benchmark-results-opt4.json`，TeX 536 页完整排版 5 次交替：
**Rust 0.300 s vs TL 0.923 s（3.08×，比值 0.325；第三轮为 0.339 vs 0.937，
2.77×）**；DVI 2,833,704 vs 2,832,168 B。其余三目标（JSON
`win-final-case-{tangle,weave,pooltype}.json`；TL 在 Windows 上含显著固定启动开销，
倍数仅供同机参考）：

| 目标/负载 | Rust | TL Windows | Rust/TL |
|---|---:|---:|---:|
| POOLtype 1× / 10× / 100× / 400× / 1000× | 9.0 / 10.7 / 32.6 / 90.2 / **239.2 ms** | 18.2 / 42.8 / 322.9 / 1154.5 / **3098.7 ms** | 0.49 / 0.25 / 0.10 / 0.08 / 0.08× |
| TANGLE tangle.web / weave.web / tex.web | 13.8 / 14.0 / **25.4 ms** | 630.1 / 654.8 / **753.9 ms** | 0.022 / 0.021 / 0.034× |
| WEAVE tangle.web / weave.web / tex.web | 16.0 / 17.9 / **50.2 ms** | 719.1 / 688.9 / **883.0 ms** | 0.022 / 0.026 / 0.057× |

Windows release 二进制大小：POOLtype 187,904 B、TANGLE 319,488 B、WEAVE 386,048 B、
TeX **991,232 B**（第三轮 1,017,856 B；第四轮 case 内联/loop 化简改变了下游优化与
布局）。WSL 对应 release：427,088 / 561,488 / 652,984 / 1,318,472 B。

### 10.5 验证与产物

- 测试：Windows `cargo test --workspace` 与 `cargo test --release --workspace`
  均 **72 个通过**；WSL `cargo test --workspace` **72 个通过**（6 个 TeX differential
  实际执行，plain 测试加载 Arch TFM）；`cargo check --workspace --all-targets`
  无 warning。TeX fixture 回放仍为 **19 PASS / 10 FAIL / 5 INFO-DIFF**（身份/预期
  差异，与之前一致）。A/B 每个负载校验 `.p`/`.pool`/`.tex`/POOLtype stdout 与
  TL 逐字节相同；TeX release DVI 与之前相同（2,833,704 B）。
- 生成源码大小/SHA-256：`targets/tangle/src/tangle.rs` 206,287 B /
  `87f65277927fff24583bb4ab9ec08ba334d3ea095c362218d3c53fca5e5777df`；
  `targets/weave/src/weave.rs` 372,063 B /
  `1eabf9910f64eaf144dd0ac8fe819064f1cb8351acdcfbadf97134ce03f73565`；
  `targets/tex/src/tex.rs` 1,730,905 B /
  `e49dec88587d5389848a71a370447a8a533b3cb872480d4fea299a7a4bc83f76`；
  `targets/pooltype/src/pooltype.rs` 未变（15,114 B /
  `b78edc11ff66e0f199c5a40495e7fb35cd8b56c90adf8f1ed5f64c8479cb1fc1`）。
- 提交：`2c7d7a0`（case-match 目标内联/小共享尾复制）、`5bf8270`（单状态 CFG
  loop 化简 + 单测），随后文档更新；全部为 safe Rust。
- 产物：公平 A/B JSON `ab-final-case-{tangle,weave}.json`、`ab-case-*.json`、
  `ab-case2-*.json`、`ab-loop1*.json`、`ab-final-case-tex.json`；Windows JSON
  `win-final-case-*.json` 与 `out/tex-web/benchmark-results-opt4.json`；
  profiles 在 ignored `out/linux-wsl-opt/tw-prof/{tangle-tex-precase,weave-tex-precase,
  tangle-tex-case1,weave-tex-case1,tangle-tex,weave-tex}/`；阶段二进制在
  `tw-prof/bins/{case1-*,case2-*,loop1-*}`，脚本 `dispatch_stats.py` 用于按生成
  源码行统计分派占比（`dispatch_old.py` 为用旧源码行号对照 pre-case profile）。

### 10.6 后续方向

case 目标内联与单状态 loop 化简已把外层 `match __pc` 压到约 0.4–0.5%，完整 TeX
仍慢约 15%，主要剩下多状态 CFG 循环/通用循环结构化（`getnext`/`translate`/
`makeoutput` 等仍有闭环状态）、算法自身的 `case` 选择与数组访问、`memoryword`
及动态容量/内存布局。后续若继续做 case/循环，可评估对多状态循环做受控
relooper/结构化，或针对安全嵌套数组 `Box<[Box<[i32]>]>`（`v_bytemem/v_tokmem`）
做扁平化/行切片布局；每次仍需先保证公平 tmpfs A/B 与 profile 复测，继续保持无
`unsafe`、全部测试与逐字节输出校验通过。

## 11. 第五轮：variant record → `UnsafeCell<union>` 与全项目 clippy 清零（2026-12）

### 11.1 改动（`0d67e7d`）

第四轮 profile 将 `Rec_memoryword` 的 `Cell<[u8;8]>` 字节缓冲列为最大单
项非算法开销（约 12–13% 样本）。用户明确允许放宽初始“全 safe”要求后，
把 Pascal `case` variant record 直接编译成 Rust `union`：

- `Rec_memoryword`/`Rec_twohalves` 现在各是
  `#[repr(C)] struct { inner: UnsafeCell<Rec_*_Data> }`；`_Data` 是按 Pascal
  variant arm 生成的 `#[repr(C)] union`，每个 arm 是一个带固定字段的字段结构，
  另有 `raw: [u8; size]` 用于 `from_bytes`/`to_bytes` 的逐字节序列化。
  `two_halves` 的 `rh` 固定在 offset0、`lh`/`b0,b1` 重叠在 offset2；
  `memory_word` 的 `int`/`gr`/`hh`/`qqqq` 全部重叠在 offset0（`gr` 为 f64，
  因此 8 字节；`int`/`hh`/`qqqq` 各 4 字节）。
- 若 arm 自然对齐下的 Rust 布局恰好等于 Pascal 偏移与记录大小，arm 用
  `#[repr(C)]`（TeX 的两个 variant record 全部如此，`Rec_memoryword` 对齐 8），
  否则自动退为 `#[repr(C, packed)]` 并把整个 union 对齐降为 1，确保
  `size_of`/offset 与逐字节布局一致；普通 record 生成 `*_Layout` packed 镜像
  作为 union arm 内字段（`qqqq.b0` 等）。
- `get_*/set_*` 现在直接读写 union 字段，例如
  `unsafe { (*self.inner.get()).arm0.f_int }`、`set_hh_lh` 直接写
  `arm2.f_hh.arm0.f_lh = value as u16`；`qqqq.b*` 经 packed layout 镜像直接
  读写单字节；不再有 `Cell<[u8;8]>` 的整字复制、`copy_from_slice` 或
  `mem::replace`。整个嵌套 record 的 getter/setter 走 `from_data/copy_data`
  或 `read_raw/write_raw`（后者用 `addr_of_mut!` + `copy_nonoverlapping`，
  不创建指向 union 内的引用）。
- 每个 `unsafe` 块均有 `// SAFETY:` 注释：`inner` 始终由该 record 拥有且
  已用 `from_bytes`/`from_data`/`Default` 初始化；union 全部字段是 `Copy`
  的纯整数/浮点/字节/数组（无引用、无 drop、无无效位模式）；所有访问只经
  `UnsafeCell::get()` 得到的裸指针，读写均按值复制/原地写，绝不把内部引用
  逃逸；外层 `ProgramState` 单线程串行使用。`#[repr(C)]` 布局与 `from_bytes`/
  `to_bytes` 保证重叠字节和文件格式不变；新单测
  `variant_records_are_generated_as_unsafe_cell_unions` 检查生成形态与
  `SAFETY` 注释，测试总数 72→73。

### 11.2 性能复测

**WSL/Arch Linux tmpfs 公平 A/B（`ab-final-union-tex.json`，31 轮交替，
base=第四轮末 `bins/loop1-tex`，final=union+clippy `target/linux-wsl/release/tex`，
TL=`/usr/sbin/tex`）**：

| 引擎/指标 | base（Cell 字节缓冲） | final（union） | 变化 |
|---|---:|---:|---:|
| 完整 TeX 中位 | 0.268 s | **0.258 s** | **-3.6%** |
| 完整 TeX 均值 | 0.271 s | **0.263 s** | **-3.0%** |
| Arch TL 中位/均值 | 0.231 / 0.234 s | 同左 | final/TL 慢 **1.12×**（base 1.16×） |

**硬件计数（`out/linux-wsl-opt/union_bench.py`，`perf stat -r 10` 同会话交替
staged 完整 tex82，DVI 均 2,833,704 B）**：

- instructions：**2,677,740,972 → 2,577,193,397（-100,547,575，-3.76%）**
- cycles：**1,193,909,696 → 1,165,283,337（-28,626,359，-2.40%）**
- task-clock：292.61→282.66 ms（-3.40%）；同组 31 次 wall 均值
  264.17→256.59 ms（1.0295×，-2.87%）

union 主要影响 TeX 的 memoryword 访问；对 TANGLE/WEAVE 复测
（`ab-final-clippy-*.json`，21 轮，base=第四轮末 `loop1-*`）无回归：
TANGLE tangle/weave/tex 2.86→2.75 / 3.89→3.77 / 13.53→13.68 ms（TL
3.43/4.39/16.85，final/TL 0.802/0.857/0.812×）；WEAVE 4.92→4.87 /
6.71→6.49 / 32.94→32.71 ms（TL 5.97/7.86/37.95，0.816/0.826/0.862×）。
Windows 最新（`win-final-union-*.json`、`benchmark-results-opt5.json`）：
TeX **0.278 vs TL 0.850 s（3.06×，DVI 不变）**；POOLtype 1000× 185.4 vs
2533.3 ms（13.7×）；TANGLE tangle/weave/tex 16.7/18.4/28.2 ms vs
566.1/575.7/653.8 ms；WEAVE 20.0/21.1/46.1 ms vs 614.5/598.7/759.9 ms
（Windows 绝对耗时会随机器状态波动，倍率参照同会话 TL；主结论以公平 WSL
A/B 与硬件计数为准）。

### 11.3 profile 变化

`profile-union/`（5993 Hz，union 最终码，1797 样本）与 `profile-round4-hi/`
（旧 Cell 码，2301 样本）比叶子组成：

- 旧码：generated 77.66%、rust-std 21.16%（`cell.rs` 7.04%、`copy_nonoverlapping`
  3.69%、`mem::replace` 2.00%、`int_macros` 7.13%）、runtime 0.78%；
- union 码：generated **90.60%**、rust-std **8.07%**（`int_macros` 6.73% 为
  实际 wrapping 算术；`cell.rs` 0.11%、`mod.rs` 0.83%，原先的 Cell/字节
  复制行消失）、runtime 0.83%。

两次高采样 profile 的样本总数不同（高频采样开销/调度噪声，不能直接当 CPU
时间比），性能结论以 11.2 的 A/B 与 `perf stat` 指令/周期计数为准。union 后
Top self 函数仍为算法热点：`getnext`14.30%、`maincontrol`12.74%、
`trybreak`11.19%、`getnode`8.63%、`hlistout`5.95%、`hpack`5.18%、
`linebreak`4.28%、`flushnodelist`3.39%、`movement`2.78%、`macrocall`2.67%、
`endtokenlist`2.62%；剩余多状态 CFG/case 分派、安全数组边界、`wrapping`
算术与超大函数布局仍是下一步方向。

### 11.4 clippy 全项目清理（`d9c5154`）

基线 `cargo clippy --workspace --all-targets` 失败：按 lint 头计 **24,712 条**
（bin+test 重复；其中生成 targets 24,687 条，源码 crate 25 条）。处理原则：

- **源码 crate（全部修掉）**：`web2rust-runtime` 的 `collapsible_if`（let-chain）、
  `needless_range_loop`（`peek_buffer_bytes` 改 `iter_mut().enumerate()`）、
  `manual_pattern_char_comparison`；`web2rust-pascal`/`codegen`/`cli` 的
  `while_let_loop`、`collapsible_if`、`useless_format`、`manual_flatten`、
  `manual_slice_fill`、`map_identity`、`manual_range_contains` 等已直接修正。
- **生成代码的性能相关 lint（照着 clippy 修）**：
  `clippy::needless_borrow`（生成 `open_input/open_output` 去掉多余的
  `&__fname`）、`clippy::unnecessary_cast`（`round()` 对已是 f64 的操作数不再
  生成 `as f64`）；相关 emitter fix 一并重新生成全部 target。
- **生成代码的字面量 lowering style lint（显式 allow）**：生成 crate 头加入带
  注释的 `#![allow(...)]`（`double_parens`、`identity_op`、`let_and_return`、
  `needless_ifs`、`collapsible_if`、`blocks_in_conditions`、`manual_range_contains`、
  `manual_range_patterns`、`assign_op_pattern`、`unnecessary_operation`、`eq_op`、
  `collapsible_match`、`manual_clamp`、`never_loop`、`if_same_then_else`、
  `only_used_in_recursion`、`self_assignment`、`wrong_self_convention`），并在
  生成头注明 **performance lint 保持启用**，以便后续继续被 clippy 捕获。
- 结果：`cargo clippy --workspace --all-targets -- -D warnings` **exit 0、无任何
  warning/error**；`cargo check --workspace --all-targets` 同样无警告。测试：
  Windows debug/release **73 通过**、WSL **73 通过**；TeX fixture 回放仍
  **19 PASS / 10 FAIL / 5 INFO-DIFF**。

### 11.5 产物、大小与哈希

- 源码（最终）：`targets/pooltype/src/pooltype.rs` 15,800 B / 314 行 /
  `bc856cad2684bbda16269236e143f407d99609937c0f07ab96d37edce6ebf1fe`；
  `targets/tangle/src/tangle.rs` 206,973 B / 3,852 行 /
  `2944b3537049e60197855dc3a0ebc7e4a647a29889c96290cc5862e06907b6ad`；
  `targets/weave/src/weave.rs` 372,749 B / 6,091 行 /
  `7b6fffd2e849f019448a83196f8a9741d1014d05b9aa59597366b281015a33de`；
  `targets/tex/src/tex.rs` 1,738,847 B / 26,839 行 /
  `1b6002d8ee93643f1c3cf169b35e754a33d4598fde2c7ecb6896c3f6d9330b57`。
- Windows release 二进制：POOLtype 187,904 B、TANGLE 319,488 B、WEAVE 386,048 B、
  TeX **980,992 B**（union 后 991,232→980,992）。WSL release：
  427,088 / 561,488 / 652,984 / **1,305,616 B**。
- 产物（ignored）：`out/linux-wsl-opt/profile-union/`（`perf.data`、
  `perf-script-lines.txt`、`record.log`）；硬件计数脚本
  `out/linux-wsl-opt/union_bench.py`；`tw-prof/ab-final-union-tex.json`、
  `ab-final-clippy-{tangle,weave}.json`、`win-final-union-{tangle,weave,pooltype}.json`、
  `out/tex-web/benchmark-results-opt5.json`；`out/clippy.json`（基线）与
  `out/clippy2.json`（清零后）。
- 提交：`0d67e7d`（union variant record）、`d9c5154`（clippy + 生成目标），
  随后文档更新。唯一新增 `unsafe` 位于生成的 variant-record union 访问器，
   全部带 `SAFETY` 注释；第六轮新增的 TeX unchecked 索引助手见第 12 节。

## 12. 第六轮（2026-12）：Web2C C 指导的**通用**优化与通用性返工

第五轮后的直接 perf 对照（[`web2c-c-regression.md`](web2c-c-regression.md)，提交
`bd5040b`）把剩余差距定位到数组边界检查、逐字节 DVI/输入 I/O 与 CFG 自环分派。
第一次按建议顺序落地时，有三处实现为了尽快验证收益而绑定了 TeX：`writedvi`
例程名特判、`inputln` 例程名快路径、只在 `--target tex` 启用的 unchecked 索引。
复核时确认这违背 web2rust 作为**通用 WEB→Rust 编译器**的目标：四个 binary 不是
全部未来程序，不能按目标或例程名过拟合。提交 `13e5c52` 做了通用性返工，最终
工作树只保留与目标/例程名无关的机制。本节先说明通用机制与返工，再给出最终
数据和审计结果；早期提交保留在历史中供追溯。

### 12.1 通用性原则与最终机制

| 机制 | 通用性 | 最终实现 | 提交 |
| --- | --- | --- | --- |
| 自环 CFG 状态内层循环 | 所有目标、所有带 goto 的 Pascal 程序 | `wrap_self_loop_states`：按状态自转移/break/continue 结构判定 | `35b758e` |
| 极小标量数组内联 | 所有目标/程序 | `ProgramState` 中 ≤7 元素的标量数组生成 `[T; N]`，其余保持 `Box<[T]>` | `8d3ebb4` |
| 二进制写循环批量写 | 所有目标/程序 | `try_emit_bulk_binary_write_for` 识别通用 AST 模式 `for i := a to b do write(f, arr[i])`（`f` 为简单 byte file 变量，`arr` 为简单 integer/char 数组），调用运行时 `write_i32_bytes`/`write_bytes` | `a0aeee2` 初始，`13e5c52` 替换 DVI 特判 |
| unchecked 数组索引 | 所有目标/程序，显式 opt-in | `--unchecked-index` / `CodegenOptions::unchecked_array_index`；由同一 helper lowering 处理所有非文件数组 | `63f76bb` 初始 TeX-only，`13e5c52` 泛化 |
| `input_ln` 批量读 | **已撤销（不通用）** | 原先仅用于 TeX 的例程名/全局名快路径与 `read_line_bulk` 已删除 | `7f48dd2` → 在 `13e5c52` 撤销 |
| 长期 CFG lowerer 升级 | 仅评估 | E8 反例 + 标签计数证明剩余差距不是状态迭代次数，暂不扩大复制/内联 | 12.7 |

**为什么撤销 `input_ln` 快路径**：它要求函数名恰为 `inputln`、全局变量恰为
`buffer/xord/first/last/maxbufstack`、返回值/参数形状特定；这实际上是给 TeX
源码写死了一个快速实现，而不是编译器优化。TANGLE/WEAVE 也各有自己的
`input_ln`，形状不同，无法公平共享。通用替代需要做结构化的“按行读取循环”
识别或给 Pascal 增加显式批读 builtin（并改 change file），本轮不复用这个
不通用方案。删除它的代价见 12.5，约占相对旧版 1 个百分点的 instructions，
换来所有程序同一套机制。

**为什么保留通用 write-loop 识别**：它不依赖例程名、变量名或目标，只要求
Pascal AST 形状 `for i := first to last do write(outfile, data[i])`，其中
`outfile` 是简单 byte file 变量、`data` 是简单 integer/char 数组；循环变量、
数组下界、升/降序都按程序实际声明处理，不匹配就回退到普通循环。任何 WEB
程序的这种循环都会命中（回归测试只用任意命名的合成程序，不依赖 TeX）。

**为什么 unchecked 索引是显式 opt-in**：边界检查去掉后，release 正确性依赖
程序满足 Pascal 数组下标不变量；这对任意新程序不能默认假定。故默认构建保持
checked 索引；`--unchecked-index` 是所有目标/程序都可用的同一选项，debug 构建
仍保留 `debug_assert!`。仓库四个生成 target 的 `scripts/regenerate-*.ps1` 都
统一传入该选项，所以 checked-in 四个 binary 都用同一策略，没有目标差别。

### 12.2 自环 CFG 状态改为直接内层循环

`emitter.rs` 的 `wrap_self_loop_states` 在 CFG 链合并、case/单引用/小共享状态
内联之后，对仍需 `match __pc` 的多状态函数扫描每个 arm。若 arm 含直接
`__pc = self;`、且不含任何 `break;` / `continue;`（这些可能提前离开外层分派或
属于无法静态区分的嵌套循环），就生成带标签的内层循环，把直接自转移改成
`continue 'cfg_state_N;`，并让非自转移在 arm 末尾 `break` 回外层分派。若 arm
本身以无条件自转移结尾则不再多塞不可达 `break`，避免生成不可达警告。

该 pass 对四个目标一律生效；TeX 生成 68 个自环状态标签，DVI 逐字节不变。增量
instructions -128.9M（-5.0%）、branches -31.2M、L1 loads -21.6M。E8（把含
`break` 的 arm 也改成标签循环）此前测得 **+4.6M instructions** 的反效果，故保留
“含 break/continue 就走通用分派”的保守边界；更复杂 CFG 升级评估见 12.7。

### 12.3 小固定数组内联为 `[T; N]`

对所有目标的 `ProgramState`，**极小标量数组**（`integer`/子界/`real`/`char`/
`boolean` 元素且长度 ≤7）生成 `[T; N]` 字段与 `[default; N]` 初始化，取代
`Box<[T]>`/`vec![]`；较大表仍为 `Box<[T]>`。TeX 中内联的是 12 个宽度/惩罚/小栈
数组：`totalstretch`、`totalshrink`、`activewidth`、`curactivewidth`、`background`、
`breakwidth`、`minimaldemerits`、`bestplace`、`bestplline`、`helpline`、`linestack`、
`curmark`。

阈值是实测确定的，不是照搬 E4 的 18 个数组：

* 在带边界检查的基线上，内联全部 ≤32 元素数组反而 **+9.2M instructions**；只内联
  `8..=32` 的 6 个数组 **+81.0M**；只内联极小（≤7）数组 **-71.0M instructions**、
  -45.9M loads。原因是 `dig`/`pstack`/`readopen`/`texformatdefault`/`pagesofar`/
  `writeopen` 内联进 `ProgramState` 后会加剧与 `v_mem` 等热字段的别名/重载问题，
  而线断行用的宽度数组收益远大于此。
* 在 unchecked 索引实现后再次测试“全部 ≤32”对“极小 ≤7”：instructions 仅再
  -0.84M，但 cycles **+3.55M**，基本中性，故最终统一保留 ≤7 阈值。

增量 -71.0M instructions（-2.9%）、branches -21.8M、L1 loads -45.9M、cycles
-2.4%；同会话 wall 中位 0.2480→0.2419 s（-2.4%）。回归测试
`tiny_scalar_arrays_are_inlined_in_program_state` 检查 6 元素内联、8 元素仍装箱。

### 12.4 通用二进制写循环批量写（取代 DVI 例程特判）

TeX Live 的 change file 用 `WRITE_OUT`/`fwrite` 取代 Pascal `write_dvi` 的逐字节
循环。早期实现按 `--target tex` + 例程名 `writedvi` + 全局名 `dvibuf/dvifile`
发射批量写；通用性返工把它换成所有程序共享的 loop-idiom 优化：

```text
for i := first to last do write(outfile, data[i]);
```

当 `outfile` 是简单 byte-file 变量（`file of 0..255`）、`data` 是简单
`integer`/`char` 数组、循环体仅这一条无格式 `write` 时，发射器会把整个循环
降为一段批量调用而不是逐元素 `write_char`：

* `integer`/子界数组 → `TextFile::write_i32_bytes(&data[first-base..=last-base])`；
* `char` 数组 → `TextFile::write_bytes(&data[...])`；
* 先检查空范围 `first <= last`（或降序 `>=`），并保留普通 `for` 循环结束后
  循环变量的值语义（`end.wrapping_add(1)`/`wrapping_sub(1)`；空范围保持
  `first`）；数组下界 `base` 用原有公式换算；
* 其余情况（多条语句、文本格式化、`writeln`、width/precision、非简单文件变量/
  数组、非 byte file）原样交给普通 `emit_for`，所以诊断、求值顺序和其他程序
  行为不变。

运行时 `write_i32_bytes` 只在已打开输出/缓冲容量足够时把 chunk 一次转换追加，
否则退到通用 `write_bytes_output`；`write_bytes` 原本就存在。该模式在任何
程序/目标上都生效，TeX 的 `writedvi` 只是恰好匹配。通用性回归测试
`simple_binary_write_loops_are_batched_generically` 用任意名称的合成 Pascal
程序验证批量调用、下界换算、循环变量更新，以及“多一条 write 就不批量”的回退。
TeX 生成代码中 `writedvi` 现在由普通 `emit_for` 自动识别：

```rust
let __for_start_2099: i32 = (p_a);
let __for_end_2100: i32 = (p_b);
l_k = __for_start_2099;
if __for_start_2099 <= __for_end_2100 {
    self.v_dvifile.write_i32_bytes(&self.v_dvibuf[...]);
    l_k = (__for_end_2100).wrapping_add(1);
}
```

在初始实现中，DVI 批量写相对逐字节循环测得 instructions -66.0M、branches
-19.4M、L1 loads -30.4M；最终 TeX 仍走该通用路径，DVI 逐字节不变（2,833,704 B，
SHA-256 `6c72cc1d…`）。在四个现有程序中只有 TeX 的源码恰好包含这种循环，
TANGLE/WEAVE/POOLtype 没有匹配到；这是源码形状差异，不是目标特判。

### 12.5 `input_ln` 批量读：撤销与代价

初版为 TeX 的 `inputln` 注入了 `ReadLineBulk`/`read_line_bulk` 快路径（仅当
`--target tex` 且例程形状/全局名匹配时），一次性扫描行、映射 `xord` 并更新
`last_nonblank/maxbufstack`，超长行/终端/format 溢出回退原循环。虽然它带来
约 -30.0M instructions（-1.3%，初版增量）和 -22.1M loads，但如 12.1 所述这是
例程名/全局名特判，不是通用编译优化；`13e5c52` 删除了 emitter 快路径和运行时
`ReadLineBulk`/`read_line_bulk`，让所有程序统一走普通逐字符循环。

最终通用版相对初版（特判版）的 TeX 实测代价：instructions
1.9226G→**1.9414G（+18.8M，+0.98%）**，L1 loads 556.5M→**575.4M（+18.9M）**，
cycles 1.0041G→**1.0064G（+0.23%，在波动内）**，wall 中位在各自 61 轮会话中
0.22706→**0.23363 s**（会话不同，C 参考从 0.21261→0.21707 s、TL 从
0.23979→0.23949 s，故绝对时间不可直接相减；相对 TL 的优势从约 5.3% 缩到约
2.45%）。这是为通用性接受的代价；若未来要做，方向应是通用的按行输入循环
识别或显式批读 builtin，而不是恢复例程名特判。

### 12.6 边界检查 → 通用 opt-in unchecked 索引

最终实现为：

* `CodegenOptions` 新增 `unchecked_array_index: bool`（默认 `false`），CLI 新增
  `web2rust compile --unchecked-index`；与 `--target` 无关。
* 开启时，在 `ProgramState` 生成 `__index`/`__index_mut` 两个私有泛型助手：
  debug 构建每次访问执行 `debug_assert!(index < slice.len())`，release 使用
  `get_unchecked`/`get_unchecked_mut`；`unsafe` 块都有 `SAFETY` 注释，说明调用方
  显式 opt-in，数组下标由 Pascal 程序不变量保证，debug 断言与测试套件验证该
  不变量。
* 读路径用 `&self.v_field`、写路径用 `&mut self.v_field` 分离；`Place.write` 保留
  可写路径链，record 字段/嵌套选择器继续传递；`var` 参数用可写路径。文件句柄
  数组（`inputfile/readfile/writefile`）保留 checked 索引，因为需要对元素调用
  `&mut` 方法；批量写里的数组 slice 仍是 checked slice（每 chunk 一次）。
* `scripts/regenerate-pooltype/tangle/weave/tex.ps1` 全部传入
  `--unchecked-index`，四个 checked-in target 采用同一策略；不传该选项时任何
  程序（包括 TeX）都生成 checked 索引。

最终四个 target 的 helper 调用数：POOLtype 118、TANGLE 774、WEAVE 1,583、
TeX 6,158；TeX 仍保留 37 处 checked/手动 slice 访问（文件句柄数组及批量写）。

**安全性边界**：这是本轮唯一扩大 unsafe 面的优化，且必须显式开启。没有形式化
证明覆盖任意畸形输入；release 依赖程序满足 Pascal 数组下标不变量（与 Web2C C
的 unchecked Pascal 数组约定同类）。审计手段：全部 76 个 debug 测试（四个目标
的 `debug_assert` 均生效，含 POOLtype 34 项/TANGLE/WEAVE fixtures 和 TeX
differential/TRIP）通过；TANGLE/WEAVE/POOLtype/TeX 的 checked-in 生成源与
`regenerate-all` 一致；TeX fixture checker 在 debug/release 下均为
19 PASS / 10 FAIL（已知行为差异）/ 5 INFO-DIFF 且无断言触发；标准 DVI
哈希/大小不变。默认构建仍为 safe checked Rust；若需要更强保证，可继续做按数组
范围证明或编译期的范围检查消除，而不是默认打开该开关。

### 12.7 长期 CFG lowerer 升级评估

按实验报告的建议，本轮**只评估、不继续改 CFG 结构**：

1. E8 已证明把带 `break` 的自环 arm 也改成标签循环是负收益（+4.6M instructions）；
2. 之前对 `trybreak` 的 C/Rust 标签计数一致（entry=205,521、state 2=1,472,585、
   state5=117,121、state47=112,324），说明剩余差距不是多执行算法步骤，而是
   巨型函数中的寄存器溢出、标量宽度数组（C 用 SSE 向量化）与代码布局；
3. 更大范围的跨状态尾复制/热边内联会成倍复制 `trybreak`/`maincontrol` 的
   CFG arm（当前内联已有 1200 B/16 引用/512 KiB 预算），预计先增加代码体积、
   指令缓存压力与编译时间，收益不确定；重写为结构化控制流需要新的 CFG 数据流
   与降级框架，超出本轮“在既有 lowerer 上做通用收益”的范围。

因此把 12.2 的保守自环优化作为本轮 CFG 最终形态；后续若继续，应先把宽度数组
等数据表示/向量化和函数布局作为独立实验，再考虑热边复制。

### 12.8 最终公平 A/B 数据（通用实现）

条件：Arch Linux WSL2（`texlive-bin 2026.0-4`、`texlive-basic 2026.1-1`），
Rust release 二进制、输入、输出都在 `/tmp/c-ref-bench/<label>`；TL 为
`/usr/sbin/tex`（kpathsea 前缀不能移动），C 参考为 `/tmp/c-ref-bench/cref/tex`
（设置 `TEXMFCNF=/etc/texmf/web2c`）。用
`out/linux-wsl-opt/exp_bench.py base generic cref tl --runs 61 --no-perf --json
out/linux-wsl-opt/generic-wall.json` 做交替顺序 61 轮 wall；用同一脚本
`--runs 1 --json out/linux-wsl-opt/generic-perf.json` 生成 `generic-perf.txt`
的 `perf stat -r8` 硬件计数。墙钟每轮删除 `tex.dvi`/`tex.log` 后重新排版同一份
536 页 `tex.tex`；所有运行 rc=0。

| 指标 | 基线 `bd5040b` | 通用最终版 | Web2C C 参考 | Arch TL |
| --- | ---: | ---: | ---: | ---: |
| wall 中位数（61 轮） | 0.27141 s | **0.23363 s** | 0.21707 s | 0.23949 s |
| wall 均值 | 0.27737 s | **0.24129 s** | 0.21913 s | 0.24125 s |
| wall 最小值 | 0.26546 s | **0.22848 s** | 0.21317 s | 0.23363 s |
| task-clock (perf -r8) | 302.57 ms | 260.62 ms | 240.63 ms | 265.71 ms |
| instructions | 2,577.19M | **1,941.40M** | 1,736.24M | 1,843.22M |
| cycles | 1,171.93M | **1,006.39M** | 924.08M | 1,017.62M |
| branches | 513.62M | **309.47M** | 312.31M | 319.68M |
| branch-misses | 9.763M | **9.266M** | 8.685M | 8.666M |
| L1-dcache-loads | 800.03M | **575.44M** | 571.18M | 595.02M |
| L1-dcache-load-misses | 9.416M | **9.335M** | 8.460M | 14.958M |
| DVI 字节数 | 2,833,704 | **2,833,704** | 2,832,168 | 2,832,168 |

（C/TL 的 DVI 比 Rust 少 1,536 B，是 preamble 时间戳与 `dvi_buf_size` 800→16384
造成的等价运动压缩差异，属于既有已知差异；Rust 与基线 DVI 完全一致。
`perf stat` 的 C/TL 计数在不同轮次有约 0.2–0.4% 的环境波动，本表取
`generic-perf.txt` 同轮读数。task-clock 是 perf 的单次子进程 CPU 时间，受当时
系统负载影响；wall 排序以 61 轮交替中位数为准。）

关键比例（以通用最终表计算）：

* **通用最终 vs 基线**：wall 中位 0.27141→0.23363 s（**-13.92%**），mean -13.01%，
  min -13.93%；instructions -24.67%（-635.8M）、branches -39.75%、L1 loads
  -28.07%、cycles -14.13%、task-clock -13.86%；WSL release 二进制
  1,305,616→**1,112,992 B**（-14.75%）。
* **通用最终 vs Web2C C 参考**：wall 中位 +7.63%、mean +10.11%、min +7.19%；
  instructions +11.82%、cycles +8.91%、branches **-0.91%**、L1 loads **+0.75%**、
  branch-misses +6.69%、L1 misses +10.34%。对照本轮基线：instructions 差距
  从 +48.44% 收窄到 +11.82%，branches 从 +64.46% 降到 -0.91%，L1 loads 从
  +40.07% 降到 +0.75%，cycles 从 +26.82% 降到 +8.91%，wall 中位从 +25.04%
  收窄到 +7.63%（同轮 61 轮交替序）。
* **通用最终 vs Arch TL**：wall 中位 0.23949→0.23363 s（**-2.45%**，TL 比 Rust
  慢约 2.5%），mean +0.02%（基本持平），min -2.20%；instructions Rust 仍多
  5.33%，但 branches 少 3.19%、L1 loads 少 3.29%、cycles 少 1.10%（TL L1 misses
  14.96M vs Rust 9.33M）。对照初版特判实现（相对 TL wall 快约 5.3%），泛化后
  仍保有约 2.5% 的中位优势，但已不显著；这是撤销 `input_ln` 特判的代价。

### 12.9 验证、源码与产物

* `cargo test --workspace`（Windows debug）**76 个测试全部通过**；
  `cargo test --release --workspace`（Windows release）**76 个全部通过**；
  WSL/Arch `cargo test --workspace` **76 个全部通过**（含 plain TFM 实跑）。
  `cargo clippy --workspace --all-targets -- -D warnings` 无警告；
  `scripts/regenerate-all.ps1` 全目标重建并确认生成源同步。四个 target 均以
  `--unchecked-index` 生成，所有 debug 测试中数组断言均生效。
* TeX fixture checker（release 与 debug 各跑一次，`--include-info
  --web2rust-identity`）均 **19 PASS / 10 FAIL / 5 INFO-DIFF**，与优化前相同；
  debug 构建的 `debug_assert` 全部通过，未出现数组越界断言。
* 标准完整排版 DVI：**2,833,704 B**，SHA-256
  `6c72cc1dcb43fa9c20d69f3ef05f25ca86da3dbd818599f582735660d11f4d32`；
  与基线完全相同。
* 最终源码（通用版）：`targets/pooltype/src/pooltype.rs` 20,356 B / 346 行 /
  `3ed58ca3…`；`targets/tangle/src/tangle.rs` 224,459 B / 3,844 行 /
  `5adcfee2…`；`targets/weave/src/weave.rs` 413,299 B / 6,150 行 /
  `ccc96d22…`；`targets/tex/src/tex.rs` 1,840,867 B / 26,745 行 /
  `5abf38e4…`。
* 最终 release 二进制：WSL `generic/tex` **1,112,992 B**（SHA-256
  `b288e0de5a3b0ac5c96b1ce5cb0c31af48694d1abb3ddc7f110e3de9a03c6b13`）；
  Windows `target/release/`：POOLtype 187,904 B、TANGLE **282,624 B**、WEAVE
  **317,440 B**、TeX **879,616 B**。Windows 第六轮只重建并跑测试/夹具，未重新
  计 Windows 原生耗时；公平 A/B 在 WSL/Arch tmpfs 完成。
* 新增 unsafe 仅限显式 `--unchecked-index` 下的 `__index`/`__index_mut`（均带
  `SAFETY` 注释与 debug 断言）以及既有 variant-record union 访问器；默认构建
  和未启用该选项的程序保持 checked 索引。
* 通用性/开发产物（ignored）：`out/linux-wsl-opt/impl{1-loop,2c-arrays,3-dvi,
  4-input,5-index}.json`、`generic-wall.json`、`generic-perf.json`、
  `generic-perf.txt`、旧版 `final-*.json`、`exp_bench.py`；实验源码/二进制在
  `out/linux-wsl-opt/exp-bins/`、`out/tex-*.rs`。
* 提交：`35b758e`（自环 CFG）、`8d3ebb4`（极小数组）、`a0aeee2`（初版 DVI 批量
  写，后由 `13e5c52` 的通用 loop idiom 取代）、`63f76bb`（初版 TeX unchecked，
  后由 `13e5c52` 泛化）、`7f48dd2`（初版 `input_ln` 快路径，已在 `13e5c52`
  撤销）、`13e5c52`（通用性返工）、文档更新提交。

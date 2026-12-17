# 性能基线与优化记录

本轮从最便宜的 **POOLtype** 开始逐级测到 **TANGLE → WEAVE → TeX**，先确认
Web2Rust 与 TeX Live 2026 谁快，再定位慢在 runtime 还是代码生成，并复测。
**Windows 原生**结论：四个目标现在都已快于或接近 TeX Live；Tex 从上一轮 30× 慢
降到略快于 TL 的 536 页完整排版。**WSL/Arch Linux 原生**复测结论见第 6 节：
POOLtype/TANGLE/WEAVE 与 mini format 仍快于 Arch TL，但 536 页完整 TeX 慢于
Arch TL（`/tmp` tmpfs 避开 virtiofs 后慢 3.45×）。

## 最终结果（Windows 原生，同一工作负载，release 构建）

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

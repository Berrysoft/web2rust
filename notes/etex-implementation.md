# e-TeX 里程碑：纯 e-TeX 的 WEB → Rust 移植与验证

本文记录在 web2rust 中新增 `--target etex` / `targets/etex` 的实现、来源、
对 TeX Live `tex.ch` 的依赖、验证结果与已知限制。

## 结果概览

- **纯 e-TeX**（`etex.web` + 我们的宿主 change file），不是 TeX Live 里那个
  “pdfTeX 以 DVI 模式运行并带 e-TeX”的 `etex` 可执行文件。没有实现 pdfTeX
  扩展、kpathsea 全配置或动态内存数组。
- 来源链路：

  ```
  raw Knuth sources/tex.web
        + TeX Live 2026 texk/web2c/etexdir/etex.ch（e-TeX 2.6 扩展）
          │ TeX Live TIE -m
          ▼
  sources/etex.web（1,182,798 B / 29,025 行，SHA-256 7886a6d5…）
        + 我们自写的 changes/etex.ch
          │ Rust TANGLE（与 TL tangle.exe 产物逐字节相同）
          ▼
  build/etex.p（429,939 B）+ build/etex.pool（27,884 B）
          │ web2rust compile --program-name etex --target etex --unchecked-index
          ▼
  targets/etex/src/etex.rs（2,246,938 B / 32,613 行）
          │ cargo build -p etex
          ▼
  target/debug/etex.exe（或 target/release/etex.exe）
  ```

- `cargo test -p etex`：**5 个测试通过**（最小 extended-mode format + 原语、
  CLI 身份、extended-mode `plain.fmt` + hello DVI 与 TeX 参考逐字节一致、
  e-TRIP 两阶段日志/输出差分、`changes/tex.ch` 与 `changes/etex.ch` 共享 hunk
  逐字节一致性）。
- **e-TRIP** 两阶段通过：INITEX 由 stdin 的首行 `*etrip` 进入 extended mode、
  执行 e-TRIP 的故意错误并仍 dump `etrip.fmt`（exit 1）；生产运行
  `&etrip etrip` 产生 4,427 行 `etrip.log`、220 B `etrip.dvi`、41 B
  `etrip.out`。日志在只屏蔽身份/日期/内存统计后与 TL 参考逐行一致，
  `etrip.out` 逐字节相同。e-TRIP 是 e-TeX 的完整 torture/validation 用例，
  覆盖 marks/groups、扩展原语、表达式、trace/show、`\readline`、`\scantokens`、
  `\everyeof`、保存/恢复等行为。
- `plain` e-TeX 运行能加载 50 个 Computer Modern 字体、14 个 hyphenation
  exception、trie 6075/181 ops；`hello.dvi` 216 B 与 TeX Live TeX 参考
  `tests/fixtures/tex/cases/plain/expected/hello.dvi` **逐字节相同**；stdout
  比 TeX 多 e-TeX 自己的 `entering extended mode` 行与 e-TeX banner。

## `etex.ch` 是否依赖 TeX Live 的 `tex.ch`？

**是，实测有两处核心依赖；此外容量默认值和溢出路径也需要注意。** 不能只把
TeX Live 的 `etex.ch` 套在 raw `tex.web` 上就完成。经你指出后，这三类共享
宿主适配现在**同时放进 `changes/tex.ch`**（raw TeX 目标也使用）和
`changes/etex.ch`（e-TeX 目标使用），并由 parity test 校验两个 change 文件中
的共享 hunk 逐字节一致。

从 TeX Live 自己的构建规则可以看到分层（`texk/web2c/etexdir/am/etex.am`）：

```
etex.web = tie(tex.web, etexdir/etex.ch)
etex.ch  = tie(etex.web, tex.ch0, tex.ch, zlib-fmt.ch, ...,
               etexdir/tex.ch1, etexdir/tex.ech, tex-binpool.ch)
```

即 `etexdir/etex.ch` 是对 Knuth `tex.web` 的 e-TeX 算法扩展，本身不含 Web2C 的
宿主适配；真正编译 Web2C 版时还会再套 TL 的 `tex.ch` 等 change file。
我们的 `sources/etex.web` 是第一步的纯 e-TeX WEB，没有套 TL 的 `tex.ch`。
用我们的宿主适配直接处理时发现：

1. **`expand_depth_count` / `expand_depth` 由 TL `tex.ch` 声明并维护。**
   - e-TeX `etex.ch` 的 `scan_expr` 直接使用
     `incr(expand_depth_count); if expand_depth_count>=expand_depth then ...`，
     但 `etex.ch` 中没有这两个变量的声明，也没有对普通宏展开 `expand` 的递归保护。
   - 这些在 TL `tex.ch` 中提供：`[25.366]` l.7672/l.7678 在 `expand` 入口/出口
     增减计数，`@!expand_depth:integer` 与 `expand_depth_count` 的声明/初始化，
     `setup_bound_var (10000)('expand_depth')`，以及相关 `inf_pool_*` 等上限。
   - 首次编译 `etex.p` 时的实际错误就是
     `undefined variable expanddepthcount`。
   - 我们把声明、初始化（`expand_depth:=10000`，与 TL 默认一致）、以及 `expand`
     的递归深度保护放进了 `changes/tex.ch` 的 `[print offsets]`、`[interaction]`、
     `[expand depth enter/leave]` hunk；`changes/etex.ch` 保留逐字节相同的副本。
     raw TeX 目标现在也有相同的深度保护。
2. **raw TeX 的固定字符串池容量装不下 e-TeX 的 pool。**
   - e-TeX 的 `etex.pool` 有 27,884 B；raw `tex.web` 的
     `max_strings=3000, string_vacancies=8000, pool_size=32000` 在加载阶段触发
     `! You have to increase POOLSIZE.`。
  - TL `tex.ch` 的默认值（`setup_bound_var`）是 `pool_size=200000`、
    `string_vacancies=75000`、`max_strings=15000`。我们在 `changes/tex.ch` 的
    `[string capacities]` 中采用这三个默认值，`changes/etex.ch` 保留相同副本；
    当时是编译期常量；后续动态容量阶段已改成启动时从 `texmf.cnf`/环境变量
    读取的运行时全局变量（数组也按该值分配），见
    [`notes/dynamic-capacity.md`](dynamic-capacity.md)。
3. **e-TeX 的 `pseudo_input` 复用了输入缓冲区溢出模块。**
   - raw TeX 里的 `<Report overflow of the input buffer, and abort>` 只被
     `input_ln` 使用；e-TeX 新增的 `pseudo_input` 也使用它。我们原先的 TeX 适配
     只把非局部 `goto final_end` 从 `input_ln` 内联替换掉，模块定义本身仍是
     raw WEB 的 `goto`。e-TeX 用到该模块定义时编译报错
     `goto 9999 targets a label that is not declared in this routine`，
     因此现在把模块定义本身在 `changes/tex.ch` 和 `changes/etex.ch` 的
     `[input overflow module]` 中都改成 `close_files_and_terminate; halt(1)`。
   - 编译器的诊断也已细化：真正未声明的 label 报
     `goto N targets an undeclared label`；在过程内 `goto` 程序级 label 是合法
     Pascal 非局部 goto，但本 Rust 后端不支持，报
     `non-local goto N is not supported: label N is declared in the program block,
     not in this routine ...` 并编译失败。`crates/web2rust-codegen/tests/compile.rs`
     覆盖这两种诊断。TL Web2C 同样不等价于“接受非局部 goto”：C 没有这种
     goto，TL `tex.ch` 的 `[3.31]`/`[3.35]`/`[6.81]` 用 change file 在源码层
     消去它们。
4. **纯 e-TeX 的 `etex.ch` 不依赖 Web2C 的 C stdio / kpathsea / 动态数组实现。**
   - 这些是 TL `tex.ch` 里 Web2C 宿主集成部分（文件打开、内存数组分配、格式
     锁定、外壳转义等）。我们的 Rust runtime 用自己的 typed files、内存数组与
     CLI 提供同类宿主能力；TeX 已有的宿主适配（`changes/tex.ch`）移植到
     `etex.web` 后即可通过 Tangle 与 web2rust compile。
   - 现在 `changes/tex.ch` 有 37 个 hunk（原 33 个 + 共享容量、溢出模块与两个
     `expand` 保护；声明/初始化并入已有 hunk），`changes/etex.ch` 有 38 个：
     除 `[log banner]`（e-TeX 的日志身份与 `entering extended mode` 行）和
     e-TeX 独有的 `[numexpr integer range]` 外，其余 hunk 与 `changes/tex.ch`
     **逐字节相同**。`targets/etex/tests/differential.rs` 的 parity test 解析
     两个文件的 `@x [tag] … @z` hunk 并强制此约束。

> 注意：TL 安装的 `etex.exe`（Windows/Arch 上均为 pdfTeX 的包装/别名）不是
> 纯 e-TeX。它的 `--version` 输出 pdfTeX，`--help` 是 pdftex 用法，还带
> pdfTeX 扩展。因此本目标的对照基准是 `etex.web` 的 e-TeX 语义与 TeX 的
> DVI/plain 参考，而不是把 TL `etex.exe` 的 stdout/log 当作纯 e-TeX 参考。

## 实现

### `sources/etex.web` 与 `changes/etex.ch`

- `sources/etex.web`：由 TeX Live 2026 的 `tie.exe -m` 处理
  `sources/tex.web` 与 TL `texk/web2c/etexdir/etex.ch` 得到，保留全部上游
  e-TeX 版权与版本宏（`eTeX_version_string` 为 `-2.6`）。
- `changes/etex.ch`（22,252 B / 576 行 / 38 hunk）：自写宿主适配，**不是**
  TL 的 `etex.ch` 副本。它含有 `changes/tex.ch`（20,489 B / 542 行 / 37 hunk）的
  全部共享宿主 hunk（逐字节相同），另加：
  - `[log banner]`：e-TeX 日志身份和 e-TeX 专有的 `if eTeX_ex then ...
    'entering extended mode'` 行（终端 banner 仍由 host runtime 输出，hunk 与
    TeX 相同）；
  - `[numexpr integer range]`：e-TeX 的范围检查
    `if (f>infinity)or(f<-infinity)` 中，32 位 `f > 2^31-1` 永远为假，Rust
    会对该比较发出 `unused_comparisons` 警告；只保留可触发（`min_integer`）的
    `f < -infinity` 一半，数值行为不变。
- 共享部分（现同时进入 `changes/tex.ch`）包括：`[string capacities]`（TL 默认
  `max_strings=15000`、`string_vacancies=75000`、`pool_size=200000`）；
  `[input overflow module]`；`[print offsets]`/`[interaction]` 中的
  `expand_depth`/`expand_depth_count` 声明与初始化，以及
  `[expand depth enter/leave]`（从 TL `tex.ch` `[25.366]` 移植的递归保护）。
- 其他 hunk 是已有的终端宽度、错误上下文宽度、`jump_out`、`\dump`/格式身份、
  `-halt-on-error`、相对文件名 `./` 显示、banner/log 身份等宿主适配在
  e-TeX 源码上的对应调整。
- **编译器本身不需要新增 Pascal 语言特性**：e-TeX 新增过程/数组/`goto` 都能
  被现有 web2rust 编译；只在 `TargetKind`/`CliMode` 中增加了 `Etex`，把
  `etex` 作为 TeX 家族动态文件目标处理。生成 Rust 的公共 clippy 允许列表
  增加 `clippy::single_match`（e-TeX 的 `scan_glue` 生成单分支 `case`，属于
  Pascal→Rust 的字面 lowering 风格）；七个 checked-in target 都已重新生成，
  其余六个生成产物各只多这一行 allow。
- **共享适配也更新了 raw TeX target**：`changes/tex.ch` 新增共享容量、溢出
  模块和 `expand_depth` 保护后，`build/tex.p` 变为 358,696 B（SHA-256
  `d3ca8bd8…`）、`build/tex.pool` 25,928 B（`578a3563…`）、
  `targets/tex/src/tex.rs` 1,841,553 B（`902717e5…`）；pool 增大的原因之一是
  新增字符串 `"expansion depth"` 使字符串池编号后移。TL 2026 `tangle.exe`
  对 `tex.web + changes/tex.ch` 的输出与 Rust TANGLE 仍逐字节相同。
  `cargo test -p tex` 的 6 个测试全部通过（mini/plain/TRIP/CLI/终端宽度），
  `hello.dvi` 216 B 与 `trip.dvi` 等行为不变。e-TeX 侧的 `etex.p`/`etex.pool`/
  `etex.rs`/`etex_pool.rs` 产物与本轮之前逐字节相同（共享 hunk 原本已在
  `changes/etex.ch` 中，只是现改为与 `changes/tex.ch` 同文）。

### Runtime：CLI、banner、内嵌 pool

- `TexOptions` 增加 `etex: bool`；`CliMode::Etex` 与 `CliMode::Tex` 共用
  `from_tex_like_env` 的参数解析，但：
  - 默认格式名为 `etex`（`-fmt`/`--progname` 仍可覆盖）；
  - `--version` 输出 `e-TeX 3.141592653-2.6 (web2rust)`；
  - `--help` 的引擎名是 e-TeX；未知选项前缀为 `etex:`；
  - INI banner 为
    `This is e-TeX, Version 3.141592653-2.6 (web2rust) (INITEX)`；
    加载格式时为
    `This is e-TeX, Version 3.141592653-2.6 (web2rust) (preloaded format=…)`；
  - 终端输出中是否出现 `entering extended mode` 不是 runtime 硬编码，而是
    生成的 e-TeX 程序根据 `eTeX_ex` 自己打印；这与 TeX 的 `entering extended mode`
    检查一致。
- `crates/web2rust-runtime/src/etex_pool.rs`：从 `build/etex.pool` 生成的
  `ETEX_POOL` 字节表（135,700 B 的 Rust 源，约 27,884 字节数据），由
  `scripts/regenerate-etex.ps1` 重建。
- `TextFile::open_input` 在 `cleaned == "TEX.POOL"` 的兜底分支根据
  `ETEX_MODE` 选择 `etex_pool::ETEX_POOL` 或 `tex_pool::TEX_POOL`；`ETEX_MODE`
  由 `Session::from_tex_like_env(etex=true)` 在启动时设置。磁盘上若存在同名
  `TEX.POOL`，仍按既有查找优先级先尝试磁盘文件。
- 其余 TeX 文件、格式、输出目录、jobname、DVI 注释、终端宽度等接口与 TeX
  目标共用；没有新增第三方依赖。

### 生成与脚本

- `scripts/regenerate-etex.ps1`：Rust TANGLE 处理 `sources/etex.web +
  changes/etex.ch` → `build/etex.p/.pool`；`web2rust parse` 写
  `build/etex.ast`；`web2rust compile --target etex` 写
  `targets/etex/src/etex.rs`；生成 `crates/web2rust-runtime/src/etex_pool.rs`；
  `cargo build -p etex`。
- `scripts/regenerate-all.ps1` 已把 `regenerate-etex.ps1` 插在 TeX 之后；共七个
  重建脚本。`scripts/regenerate-etex.ps1 -Tangle <TL tangle.exe>` 也已验证
  （TL tangle 4.6 的 `etex.p`/`etex.pool` 与 Rust TANGLE 逐字节相同）。
- `.gitattributes` 把 `tests/fixtures/etex/**`、`targets/etex/src/etex.rs`、
  `crates/web2rust-runtime/src/etex_pool.rs` 标为 `-text`（按字节保真）。
- README 与 Cargo workspace 更新到七个 target。

## 验证

### 编译源一致性

- `tie.exe -m sources/etex.web sources/tex.web <TL>/texk/web2c/etexdir/etex.ch`：
  `No errors were found`；生成的 `sources/etex.web` 为 1,182,798 B /
  29,025 行，SHA-256 `7886a6d5f080cc7be3d0b8c91da9755f6ecab53deee2bcdc798de73236d368a0`。
- Rust TANGLE 4.6（web2rust）与 TeX Live 2026 `tangle.exe` 分别处理同一
  `sources/etex.web + changes/etex.ch`：
  `etex.p` 429,939 B SHA-256 `143dec7138425fa2f2ba738476f93d19bfca51143beefff81fe7ecfa0032e7f5`，
  `etex.pool` 27,884 B SHA-256 `e54c705ef2eda68af97014dfcb1bf59bcf9131a24c844a947b42e9b160be3aea`，
  两份均**逐字节相同**。
- `web2rust compile --program-name etex --target etex --unchecked-index
  build/etex.p` 成功，产物 `targets/etex/src/etex.rs` 2,246,938 B /
  32,613 行，SHA-256 `487c262c84a184162bce7d3e4aa48dfaf4a87c586a0878b6c1f610653b1e9326`；
  无警告。生成时 `etex.pool` 同时写入 runtime 的 `etex_pool.rs`。

### 自带测试（`cargo test -p etex`，5 个）

1. `cli_identifies_etex_and_keeps_tex_usage_shape`
   - `--version`：exit 0，`e-TeX 3.141592653-2.6 (web2rust)` / `Knuth's e-TeX`；
     无 `TeX Live`、`pdfTeX`。
   - `--help`：exit 0，`Usage: etex …`、`-fmt=FMTNAME`、`-ini`、`web2rust
     implementation of e-TeX`；无 TL 身份/`kpathsea`/`write18`。
   - 无参数：exit 1，e-TeX `(preloaded format=etex)` banner、`**`、终端 EOF
     消息，stderr 空。
   - `--bogus`：exit 1，stderr `etex: unrecognized option \`--bogus'`，随后
     正常无参数启动到 EOF。
2. `minimal_extended_format_roundtrip_exercises_etex_primitives`
   - 从 `tests/fixtures/etex/etex.ini`（最小、无字体 format 源）在临时目录执行
     `etex -ini -interaction=nonstopmode "*\input etex.ini \dump \endinput"`；
     `TEXFORMATS=.`。初始命令行行首 `*` 使 INITEX 进入 e-TeX extended mode。
   - 断言 exit 0、stderr 空；stdout 以 e-TeX `(INITEX)` banner + `entering
     extended mode` 开头，包含 `(./etex.ini)`、`Beginning to dump on file
     etex.fmt`、`No pages of output.`、`Transcript written on etex.log.`；
     `etex.fmt` 存在且非空；日志含 `entering extended mode` 与 dump 记录；
     无 `! ` 错误。
   - 加载该 format 运行 `etex -interaction=nonstopmode "\hello\bye"`（默认
     `etex.fmt`）：exit 0、stderr 空；stdout 含 `(preloaded format=etex)`、
     `entering extended mode`、`No pages of output.`；`\message` 输出
     ```
     version=2; numexpr=5; detokenize=\foo bar; unexpanded=\baz ; protected=macro:->\keep
     ```
     即验证 `\eTeXversion`=2、`\numexpr 2+3`=5、`\detokenize`、`\unexpanded`
     和 e-TeX `\protected` 在 `\edef` 中不展开 `\keep`。若未进入 extended mode，
     这些控制序列会未定义并导致非零退出/错误输出。
   - 说明：`\message` 只写终端，不写入 transcript；因此该断言检查 stdout，
     日志只断言 `entering extended mode`、`**\hello\bye` 且无错误。
3. `plain_format_builds_and_hello_dvi_matches_tex_reference`
   - 没有安装 Computer Modern TFM 时跳过（与 TeX 目标的 plain 测试相同）。
   - 从 `tests/fixtures/tex/cases/plain/work` 复制 `plain.tex`、`hyphen.tex`、
     `hello.tex`，用 `etex -ini -interaction=nonstopmode "*\input plain \dump
     \endinput"` 构建 `plain.fmt`（此即 e-TeX 的 extended-mode plain format）。
   - 断言 exit 0、stderr 空；banner/`entering extended mode`、预加载 plain 文本、
     dump 记录；`plain.log` 中字体/hyphenation 统计与 TeX 版相同：
     `14787 words of font info for 50 preloaded fonts`、`14 hyphenation
     exceptions`、`Hyphenation trie of length 6075 has 181 ops`。
   - 运行 `etex -interaction=nonstopmode -fmt=plain -output-comment=FIXTURE-COMMENT
     hello`：exit 0、stderr 空；stdout 有 e-TeX banner、`entering extended mode`、
     `[1]`、`Output written on hello.dvi (1 page, 216 bytes).`；DVI 与
     `tests/fixtures/tex/cases/plain/expected/hello.dvi` **逐字节相同**；
     `hello.log` 含 `entering extended mode` 与输出记录。
4. `etrip_matches_tex_reference_apart_from_banner_dates_and_memory_statistics`
   - 夹具 `tests/fixtures/etex/etrip/`：取自 TL `texk/web2c/etexdir/etrip/` 的
     `etrip.tex`、`etrip.pl`、`etrip2.in`、`etrip3.in`、`etripin.log`、
     `etrip.log`、`etrip.out`；`etrip.tfm` 是用 TL 2026 `pltotf.exe` 从
     `etrip.pl` 生成后保留的 3,116 B TFM，测试不依赖外部 `pltotf`。
   - Stage 1：`etex --progname=einitex --ini`，stdin 为 `etrip2.in`（`*etrip`）。
     断言 exit 1（e-TRIP 故意错误；format 仍写出）、stderr 空、`etrip.fmt`
     非空；`etrip.log` 在屏蔽首行 banner/日期、format 日期与内存统计后与
     `etripin.log` 完全一致（41 行）。
   - Stage 2：`etex --progname=etex`，stdin 为 `etrip3.in`（`&etrip etrip`）。
     断言 exit 1（故意错误）、stderr 空；4,427 行 `etrip.log` 在屏蔽首行
     banner/日期、三行 `Memory usage before/after/...` 与末尾容量统计块后与
     TL 参考 `etrip.log` 逐行一致；`etrip.out` 41 B 逐字节相同；`etrip.dvi`
     为 220 B（日志记录 3 pages）。
   - 规范化仅屏蔽参考中随实现/配置变化的部分：banner 身份+日期、format
     日期、`Memory usage...` 行、字符串/内存/字体/断词/栈统计行。完整
     transcript 的其他内容（包括故意错误消息、show/trace 输出、e-TRIP 的
     `\message`、e-TeX 功能结果）不屏蔽。
5. `shared_host_hunks_match_between_tex_ch_and_etex_ch`
   - 从两个 change file 解析 `@x [tag] … @z` hunk；除 `[log banner]` 外，
     `changes/tex.ch` 的每个 hunk 必须与 `changes/etex.ch` 同 tag 的 hunk
     逐字节一致；`changes/etex.ch` 只允许额外有 `[numexpr integer range]`。
   - 这把“共享适配只维护一份语义、两个文件保持一致”变成自动回归，
     防止以后只改其中一个。

### 手工验证记录

- 首次用初始行 `*\input plain \dump \endinput` 构建 plain format：
  stdout 为 e-TeX `(INITEX)` banner、`entering extended mode`、plain 加载日志
  与 `Beginning to dump on file plain.fmt`；`plain.fmt` 写出成功。
- 首次加载 `etex.fmt` 的最小 format：stdout 为 e-TeX `(preloaded format=etex)`
  + `entering extended mode`；`\hello\bye` 无错误。
- 加载 plain format 后 `hello.dvi` 与 TL TeX 参考逐字节相同（见上）；
  `-output-comment=FIXTURE-COMMENT` 的 216 B DVI 也相同。
- e-TRIP 实测提示：两版 `etrip.log` 都是 4,427 行；屏蔽前仅 9 行不同：首行
  banner 身份/日期，以及 8 行内存/容量统计（三行 `Memory usage
  before/after/untouched`；末尾统计块中的 strings、string characters、
  words of memory、multiletter control sequences、hyphenation exceptions
  五行；其中多字控制序列使用数 408 vs 409 也与容量/统计口径有关）。其余
  4,418 行（含全部功能输出、show/trace 与故意错误）逐行相同；`etrip.out`
  逐字节相同。
- `--version`/`--help` 与无参数行为见测试；`cargo clippy
  --workspace --all-targets -- -D warnings` 无警告；`cargo test --workspace`
  **92 个测试全部通过**（在 e-TeX 阶段的 89 个基础上，动态容量阶段新增
  codegen/runtime/TeX 各 1 个测试）。WSL/Arch 上 `cargo test -p tex -p etex`
  12/12 通过（TeX 7、e-TeX 5）；plain 测试实际加载
  `/usr/share/texmf-dist/fonts/tfm` 下的 TFM，hello DVI 与参考
  逐字节一致。`cargo test -p etex --release` 也 5/5 通过（走 release 的
  `--unchecked-index` 路径）。

### 真实文档压力验证（536 页 TeX82）

`scripts/stress-etex82.py` 用 Rust WEAVE 从 `sources/tex.web` 生成完整
`tex.tex`（1,621,316 B，SHA-256 `5022ea70…`），分别以 e-TeX extended-mode
`plain.fmt` 和 Rust TeX `tex.fmt` 排版，并与 Rust TeX 及 TeX Live 参考比较。

- e-TeX（release，动态容量默认值即 TL 默认值）：**536 页**、
  `tex.dvi` **2,832,168 B**；排版约 0.26–0.32 s（构建 `plain.fmt` 约
  0.036–0.058 s）。重生成的 Rust TeX 结果相同（同为 536 页、2,832,168 B）。
  - 与 Rust TeX 生成的完整 `tex.dvi` **逐字节相同**；`tex.log` 正文与 stdout
    在去掉首行身份 banner 和 e-TeX 的 `entering extended mode` 行后完全相同。
  - 退出码 0、stderr 空；无错误（`! ` 0 条），11 条 Overfull `\hbox`
    警告与 TeX 一致。
  - 与 TL 2026 TeX 参考 `tex.dvi`（2,832,168 B，SHA-256 `705cd609…`）相比，
    **除 DVI 前导 output comment 里的 9 个时间戳数字字节外逐字节相同**；
    `scripts/stress-etex82.py --tl-tex-dvi <path>` 会自动验证这一点。
    （在动态容量改动之前，`dvi_buf_size=800` 曾产生 2,833,704 B 的差异；
    现在默认 16,384 与 TL 一致，尺寸与内容都对齐。）
- 额外以 `\tracingstats=1\input tex` 得到结束时容量使用（默认配置）：

  ```
   95 strings out of 12912
   561 string characters out of 170524
   25353 words of memory out of 250000
   1078 multiletter control sequences out of 15000
   15005 words of font info for 52 fonts, out of 100000 for 255
   14 hyphenation exceptions out of 659
   9i,8n,8p,122b,59s stack positions out of 300i,50n,60p,3000b,4000s
  ```

  这些默认值来自下一步的动态容量实现（`main_memory=250000`、
  `font_mem_size=100000`、`font_max` 物理上限 255 等），使用率降到
  内存 10.1%、font_info 15.0%、多字母控制序列 7.2%。
- 用环境变量把容量压回接近旧 raw 上限：`WEB2RUST_CAP_MAIN_MEMORY=30000`、
  `WEB2RUST_CAP_FONT_MEM_SIZE=16000`、`WEB2RUST_CAP_FONT_MAX=60`，
  不重新编译即可构建/加载 format 并完成同一 536 页文档，结果仍为 536 页、
  2,832,168 B、0 错误、同样 11 Overfull 警告，统计显示
  `25353 words of memory out of 30000`、
  `15005 words of font info for 52 fonts, out of 16000 for 60`。
  这说明容量确实在运行时分配并生效，而不是把生成代码中的常量整体调大。
  动态容量的实现、配置方式和限制见 [`notes/dynamic-capacity.md`](dynamic-capacity.md)。

### 全量再生成

`pwsh -File scripts/regenerate-all.ps1` 依次运行七个脚本成功；上一轮加入
`clippy::single_match` allow 时六个原有生成目标各只多一行。本轮把共享适配
加入 `changes/tex.ch` 后，`regenerate-tex.ps1` 更新了 TeX 的 `.p`/`.pool`/
`.ast`/`.rs` 和 `tex_pool.rs`，e-TeX 侧产物不变。`scripts/regenerate-etex.ps1`
分别用 Rust TANGLE 和 `-Tangle C:\texlive\2026\bin\windows\tangle.exe` 运行，
产物相同；更新后的 `tex.web + changes/tex.ch` 也用 TL `tangle.exe` 交叉验证为
与 Rust TANGLE 逐字节相同。

## 已知限制与有意差异

- **不是 pdfTeX**：TL 安装的 `etex` 可执行文件是 pdfTeX 的 DVI 模式包装，
  带 pdfTeX 扩展、pdftex banner 和 kpathsea 行为；本目标是 `tex.web +
  etexdir/etex.ch` 的纯 e-TeX。因此两者 CLI 身份/版本文案、banner、错误前缀
  不同，且本目标没有 `\pdf*` 原语、PDF 输出、`\write18` 等。
- **格式文件不兼容**：输出是 raw TeX 风格的 Pascal `\dump`（`etex.fmt`），
  不是 Web2C 的 `.fmt`；不能与 TL `etex`/pdfTeX 或 Rust TeX 的 `.fmt` 互换。
  必须先用本目标的 `-ini` 构建 format。TL `etex` 的 `plain.fmt` 也不能直接
  加载到本目标。
- **容量是启动时可配置的，不是运行中自动增长的**：主内存（`main_memory`）、
  字符串池、字体表、`trie`、栈和缓冲区的数组长度由启动时的 `texmf.cnf`/
  环境变量决定，并在同一次运行中固定；没有实现 Web2C 的 `extra_mem`/按需
  `realloc` 或运行中扩容。`hash_size=15000`、`hyph_size=659` 是静态 TL 默认
  值，`font_max` 受 quarterword 字体号限制最高 255（TL 的 500 需要改节点
  存储布局）；详见 [`notes/dynamic-capacity.md`](dynamic-capacity.md)。
  修改 `main_memory` 会改变 `mem_top`，必须重建 format；字符串/字体等
  容量变小到放不下已有 format 时也会按 TeX 的 `bad_fmt`/capacity 规则拒绝。
- **未移植 TeX Live 的外层宿主扩展**：kpathsea 仅使用现有 TeX runtime 的
  有限搜索/回退；`TEXMFCNF`/`WEB2RUST_TEXMF_CNF` 只解析整数容量赋值
  （含 `name.program` 形式），不支持完整 `texmf.cnf` 的搜索路径/表达式、
  shell escape、命令行
  `%&-line` 解析、mktex 自动生成格式等（与现有 TeX 目标的限制一致）。
- **e-TeX 功能验证范围**：最小 format 验证了 extended mode 激活、`\eTeXversion`、
  `\numexpr`、`\detokenize`、`\unexpanded`、`\protected`；plain 构建验证了
  完整字体/断词/排版路径与 DVI 字节；**e-TRIP 两阶段**通过（见测试 4），
  对扩展原语、表达式、marks/groups、保存恢复、trace/show、错误恢复及
  e-TRIP 的故意错误路径做了整体验证。仍未覆盖的是 TL `etex` 包装层特有的
  pdfTeX 扩展/选项（本目标有意不实现）以及所有容量超限错误路径的穷举；
  小容量 `main_memory=3999` 的 e-TRIP、`main_memory=3000` 的 TRIP 和
  显式环境变量覆盖均已通过。
- **`etex.ch` 里的 `\numexpr` 范围检查**做了上述安全简化；这是为 Rust 编译
  警告做的最小调整，不改变 32 位可表示整数的结果。
- `--unchecked-index` 仍是显式 opt-in 的通用 codegen 选项（七个 checked-in
  target 的重建脚本都传入）；不传时使用 checked 索引。

## 复现命令

```powershell
# 1. 可选：从 raw tex.web 重新合成 sources/etex.web（需 TL source 的 etexdir/etex.ch）
& 'C:\texlive\2026\bin\windows\tie.exe' -m sources/etex.web sources/tex.web `
  'C:\path\to\texlive-source\texk\web2c\etexdir\etex.ch'

# 2. 重建 e-TeX 的 Pascal/池/AST/生成 Rust/runtime 池并构建
pwsh -File scripts/regenerate-etex.ps1
# 可选：用 TL tangle 作为驱动做交叉验证
pwsh -File scripts/regenerate-etex.ps1 -Tangle C:\texlive\2026\bin\windows\tangle.exe

# 3. 测试
cargo test -p etex
cargo test --workspace
```

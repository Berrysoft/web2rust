# TeX/e-TeX 动态容量：启动时可配置的数组与容量

> 结论先说清楚：这里实现的是 **运行时可配置（runtime-configurable）的容量**：
> 每次进程启动时从 `texmf.cnf` 或环境变量决定主内存、字符串池、字体表、
> 栈、trie 和 DVI 缓冲区的实际数组长度；同一次运行中容量固定，**没有**
> Web2C `extra_mem`/按需 `realloc` 那样的运行中自动扩容。format 构建/加载
> 的约束见下文。改动前，完整 536 页 TeX82 文档用掉 raw `mem_max=30000` 的
> 84.5% 和 `font_mem_size=20000` 的 75%；现在默认容量与 TeX Live 一致，
> 且可以用环境变量压回 `main_memory=30000`、`font_mem_size=16000` 完成同一
> 文档，无需重新编译。

## 1. 动机与实测

`scripts/stress-etex82.py` 排版完整 `tex.web` 文档（536 页，2,832,168 B DVI）
并打印 `\tracingstats=1` 的末尾统计。

| 容量 | raw TeX / 改动前 | 动态容量默认（TL 默认） | 536 页文档使用量 |
| --- | ---: | ---: | ---: |
| `mem_max`（`main_memory`） | 30,000 | 249,999（`main_memory=250000`） | 25,353 / 250,000（10.1%） |
| `font_mem_size` | 20,000 | 100,000 | 15,005 / 100,000（15.0%） |
| `font_max` | 75 | 255 | 52 / 255（20.4%） |
| `max_strings` | 3,000 | 15,000 | 95 strings（余量按 `max_strings-init_str_ptr` 显示为 12,912） |
| `pool_size` | 32,000 | 200,000 | 561 chars，余量 170,524 |
| `buf_size` | 500 | 3,000 | 栈位置 122b |
| `stack_size` | 200 | 300 | 9i |
| `nest_size` | 40 | 50 | 8n |
| `param_size` | 60 | 60 | 8p |
| `save_size` | 600 | 4,000 | 59s |
| `trie_size` | 8,000 | 20,000 | plain 用 6,075，未触顶 |
| `dvi_buf_size` | 800 | 16,384（TL 默认） | 完整文档 DVI 与 TL 仅差时间戳 |
| `hash_size` | 2,100 | 15,000（静态） | 1,078 / 15,000 |
| `hyph_size` | 307 | 659（静态） | 14 / 659 |

改动前那次压力运行（`mem_max=30000`、`font_mem_size=20000`、`dvi_buf_size=800`）
得到 536 页、2,833,704 B DVI，内存 25,353/30,001（84.5%）、font_info
15,005/20,000（75.0%）。把 `dvi_buf_size` 提到 TL 默认的 16,384 后，DVI 变成
2,832,168 B，且除 DVI preamble 中 output comment 的时间戳数字外与 TL 2026
参考逐字节相同。

用环境变量压紧容量、**不重新编译**再跑同一文档：

```text
WEB2RUST_CAP_MAIN_MEMORY=30000
WEB2RUST_CAP_FONT_MEM_SIZE=16000
WEB2RUST_CAP_FONT_MAX=60
```

仍是 536 页、2,832,168 B、0 错误、11 条 Overfull；统计变为
`25353 words of memory out of 30000`、
`15005 words of font info for 52 fonts, out of 16000 for 60`。

## 2. 运行时配置

`crates/web2rust-runtime/src/capacity.rs` 在进程首次查询时解析并缓存配置：

1. `WEB2RUST_TEXMF_CNF`：显式 `texmf.cnf` 文件路径列表（按平台路径分隔符）；
2. `TEXMFCNF`：目录列表，每个目录下的 `texmf.cnf`；
3. `WEB2RUST_CAP_<NAME>`：直接环境变量，优先级最高，例如
   `WEB2RUST_CAP_MAIN_MEMORY=30000`、`WEB2RUST_CAP_DVI_BUF_SIZE=8192`。

`texmf.cnf` 只收集整数赋值（`%` 后为注释，重复键后者覆盖前者，忽略非整数和
搜索路径等其他设置）。支持：

- 无限定键：`main_memory = 3999`；
- 程序限定键：`main_memory.tex = 3000`、`main_memory.initex = 3000`。
  活动程序名取 `--progname`，否则为目标的默认 `tex`/`etex`（e-TRIP 的
  `--progname=einitex`、TRIP 的 `--progname=initex/tex` 都会匹配对应后缀）；
  没有限定键时回退到无限定键。直接环境变量覆盖程序限定键和无限定键。

`Session::capacity(name, default)` 把活动程序名传给
`capacity::capacity_for(...)`。生成代码中的 Pascal 内建函数
`host_capacity('name', default)` 编译为 `host.capacity("name", default)`。

### 支持的关键字与默认值

`main_memory` 表示可用主内存字数；动态数组上界是 `main_memory-1`，
`mem_max := mem_top := main_memory-1`，所以统计打印 `out of <main_memory>`。
其余键直接作为数组的高界（数组长度 `high - base + 1`）。

| key | 默认 | Pascal 数组 |
| --- | ---: | --- |
| `main_memory` | 250000 | `mem`（0..cap-1） |
| `max_strings` | 15000 | `str_start`（0..cap） |
| `pool_size` | 200000 | `str_pool`（0..cap） |
| `string_vacancies` | 75000 | 无数组，控制字符串预留检查 |
| `buf_size` | 3000 | `buffer`（0..cap） |
| `stack_size` | 300 | `input_stack`（0..cap） |
| `param_size` | 60 | `param_stack`（0..cap） |
| `nest_size` | 50 | `nest`（0..cap） |
| `font_mem_size` | 100000 | `font_info`（0..cap） |
| `font_max` | 255 | `font_*`/`char_base` 等字体数组（物理上界 255） |
| `save_size` | 4000 | `save_stack`（0..cap） |
| `trie_size` | 20000 | `trie`、`trie_c/o/l/r/hash`（0..cap）、`trie_taken`（1..cap） |
| `dvi_buf_size` | 16384 | `dvi_buf`（0..cap；须为 8 的倍数） |

`font_max` 会夹到 `font_base..max_quarterword`（0..255）；raw TeX 的
`char_node` 字体号只有一个 quarterword，TL 的 `font_max=500` 需要改节点
布局，不在本次范围内。其余默认值取自 TL `tex.ch` 的 `setup_bound_var`。

### 仍然是静态的容量

- `hash_size=15000`（`hash_prime=8501`）、`hyph_size=659`：数组大小和
  `eqtb` 区域偏移/format 常量检查绑定在一起，本次只把它们从 raw 保守值
  提升到 TL 默认值，没有运行时配置；`hash_extra` 未实现。
- `trie_op_size=35111`、`max_in_open=6`（TL 为 15）、`font_base=0`、
  `mem_bot=0`、`mem_min=0` 等保持静态。TRIP 的 `mem_bot.tex=1` 因此仍被
  忽略；在已测的 3,000 字容量下 TRIP 仍能通过并显示 `2825 out of 3000`。
- 没有实现 `extra_mem_top`/`extra_mem_bottom`、运行中扩容、format 的
  `inf_*` 上限与 Web2C 的完整动态数组重分配。

## 3. 编译器与 runtime 扩展

### 3.1 `array[lo..host_capacity(...)]`

`crates/web2rust-codegen/src/analysis.rs` 增加
`Type::DynamicArray { base, key, default_hi, offset, element }`。数组上界
支持：

```pascal
array[0..host_capacity('pool_size',200000)] of packed_ASCII_code
array[0..host_capacity('main_memory',250000)-1] of memory_word
array[1..host_capacity('trie_size',20000)] of boolean
```

上界表达式可以是 `host_capacity('key', default)` 加/减整数常量；低界仍须是
常量。处理发生在普通数组/子界解析之前，因此下标仍是 32 位整数，元素类型
照常检查。

动态数组只允许做**程序级全局变量**：局部变量、参数和 record 字段仍要求
静态大小，违规会在编译期报错；`Type::DynamicArray` 不参与字节布局、不
`is_storable`、不可比较/复制。普通数组的所有路径（下标、元素读写、记录
内静态数组等）不变。

运行时构造 `ProgramState::new(host)` 时，动态数组分配为：

```rust
vec![<element default>; (host.capacity("key", default) as i64 + offset - base + 1).max(1) as usize]
    .into_boxed_slice()
```

即 Rust 侧同样是按运行时容量创建的 `Box<[T]>`，而不是把生成代码里的
长度写死。`host_capacity` 同时作为普通整数表达式内建函数，供 Pascal 侧
容量全局变量初始化使用。

### 3.2 运行时的容量变量

`changes/tex.ch`（及共享同样 hunk 的 `changes/etex.ch`）：

- 删除 raw 的容量常量声明，在 `<Glob...>` 声明
  `max_strings`、`string_vacancies`、`pool_size`、`font_max`、`mem_max`、
  `mem_top`、`buf_size`、`stack_size`、`param_size`、`nest_size`、
  `font_mem_size`、`save_size`、`trie_size`、`dvi_buf_size` 为 `integer`。
- 主程序在 `t_open_out` 之后、`initialize`/常量自检和 `get_strings_started`
  之前，用 `host_capacity(...)` 按上表默认值初始化这些变量。
- 原来的容量常量表达式（例如 `0..buf_size`、`0..nest_size` 的局部变量）
  仍可引用这些整型全局变量：`TypeEnv` 允许**只由全局变量和整数运算组成的
  子界上界**在类型解析时退化为 `integer`；未声明标识符仍按原来的常量错误
  报错。函数参数/局部变量因此无需逐个改写。
- 真正需要运行时长度的数组改成 3.1 的动态数组声明，键和默认值与初始化
  代码一致。
- `max_halfword` 从 65,535 扩到 268,435,455（TL 的 29 位 halfword），
  使节点链接/指针字段能够寻址 250,000 字的主内存。生成的 variant
  record 会按字段范围把 `two_halves` 的 halfword 字段存为 32 位；Rust
  union 仍能容纳，`tj` 的测试与 DVI 都通过。`min_halfword` 仍为 0，
  `hi`/`ho` 仍是恒等映射。

未改 `changes/tex.ch` 的算法代码；数组越界、capacity 溢出、format dump
等行为仍由原 TeX 逻辑控制。

## 4. 分配顺序与 format 兼容性

- 动态数组的 `Box<[T]>` 在 `ProgramState::new` 中分配；此时已经能查到宿主
  配置。容量全局变量在主程序开始处赋值，早于 `ready_already` 检查、raw
  常量自检、`initialize` 与 INITEX 的 pool 读取。
- `mem_top` 被 format 常量检查要求与当前值**相等**（raw `undump` 中的
  `if x<>mem_top then goto bad_fmt`）。因此改变 `main_memory` 后必须用相同
  容量重新 `-ini` 构建 format；仅改 `max_strings`/`pool_size`/`font_mem_size`
  等则只要 format 中的用量不超过当前容量即可加载（raw `undump_size` 只做
  “不超过当前容量”的检查）。`font_max` 变小到小于 format 的 `font_ptr` 也会
  按 raw `undump_size(font_base)(font_max)` 规则拒绝。
- 这说明 format 与主内存容量是耦合的；`plain.fmt`/`etrip.fmt`/`trip.fmt`
  的测试都在同一容量环境下构建和加载。`e-TRIP` 小配置与 `TRIP` 小配置在
  各自流程内保持一致。

## 5. 可复现验证

```powershell
# 全部测试与静态检查
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# 默认容量；并和 TL 2026 参考 DVI 比较（忽略 preamble 时间戳）
python scripts/stress-etex82.py `
  --tl-tex-dvi target/linux-wsl/bench-tex82-native/tl-run/tex.dvi `
  --work-dir out/recon/etex-stress-dynamic `
  --json out/recon/etex-stress-dynamic.json

# 运行时压紧容量（不重编译二进制）
$env:WEB2RUST_CAP_MAIN_MEMORY = '30000'
$env:WEB2RUST_CAP_FONT_MEM_SIZE = '16000'
$env:WEB2RUST_CAP_FONT_MAX = '60'
python scripts/stress-etex82.py --work-dir out/recon/etex-stress-cap30000 `
  --json out/recon/etex-stress-cap30000.json
Remove-Item Env:WEB2RUST_CAP_MAIN_MEMORY, Env:WEB2RUST_CAP_FONT_MEM_SIZE, Env:WEB2RUST_CAP_FONT_MAX
```

### 已验证的结果

- **全量测试与静态检查**：`cargo test --workspace` **92 个测试全部通过**；
  `cargo clippy --workspace --all-targets -- -D warnings` 无警告；WSL/Arch 上
  `CARGO_TARGET_DIR=target/linux-wsl cargo test -p tex -p etex` 12/12 通过
  （TeX 7、e-TeX 5，含小容量 TRIP/e-TRIP 与 Linux 上的环境变量容量测试）。
- **完整文档压力**：默认容量与紧容量都得到 536 页、2,832,168 B、0 错误、
  11 Overfull；e-TeX 与 Rust TeX 的 DVI、日志/stdout（去 banner 后）一致。
  与 TL 参考 DVI 只在 preamble output comment 的时间戳数字上不同（9 字节；
  尺寸相同，两者 2,832,168 B）。
- **TRIP 小容量**：`tests/fixtures/tex/cases/trip/work/texmf.cnf` 的
  `.initex`/`.tex` 限定键现在被读取：`main_memory=3000`、`max_strings=3000`、
  `font_max=75`、`font_mem_size=20000` 等与 TL 参考一致。当前输出的末尾统计：
  `2825 words of memory out of 3000`、`372 multiletter control sequences out of
  15000`、`3041 words of font info for 4 fonts, out of 20000 for 75`、
  `7i,7n,9p,113b,38s stack positions out of 200i,40n,60p,500b,600s`——除
  `+0` 的 `hash_extra` 后缀、字符串统计与 `2` vs `1` 个 hyphenation
  exception 外，内存/字体/栈容量都与参考相同。测试对统计行归一化，非统计
  日志、DVI、`tripos.tex`/`8terminal.tex` 仍通过原差分。
- **e-TRIP 小容量**：新增 `tests/fixtures/etex/etrip/texmf.cnf`（因本仓库
  Tangle pool 比 Web2C 大 985 B，`pool_size` 用 40,000 以容纳
  `string_vacancies=8000`），e-TRIP 测试设置 `TEXMFCNF=.`。当前统计：
  `3165 words of memory out of 3999`、`3796 words of font info for 5 fonts,
  out of 20000 for 75`、`10i,15n,8p,137b,79s stack positions out of
  200i,40n,60p,500b,600s`，与参考相同；`408/15000` vs 参考 `409/15000+0`
  的多字母序列、字符串计数（`23 strings/139 chars` vs `19/145`）仍因
  pool 内容/统计口径不同而只做统计行屏蔽。4,427 行非统计日志、`etrip.out`
  和 220 B DVI 全部通过。
- **直接环境变量覆盖**：`targets/tex/tests/differential.rs` 的
  `runtime_capacity_environment_overrides_are_reported` 在 plain 构建与运行
  时设置 `main_memory=30000`、`font_mem_size=16000`、`font_max=60`，断言
  `\tracingstats` 的实际统计分别显示 `out of 30000` 和
  `out of 16000 for 60`。
- **配置解析单元测试**：`web2rust-runtime` 的 `capacity::tests` 覆盖注释、
  重复键、非整数值忽略、限定键解析。

## 6. 限制与后续

- **不是运行中自动扩容**：数组长度在进程启动时决定；没有 `realloc`/内存
  压缩/节点搬迁。若需要“不管多大都自动长”的语义，下一步要移植 TL 的
  `extra_mem_bottom/top` 与动态重分配，并处理 format 与节点地址变化。
- **静态布局部分**：`hash_size`/`hyph_size` 目前是 TL 默认静态值；`font_max`
  最高 255；`max_in_open=6`；`hash_extra` 未做。这些属于下一步可选的
  Web2C 兼容工作，不影响本次已实现的 12 个容量键。
- **texmf.cnf 只是容量子集**：不做变量展开（如 `main_memory = 8*...`）、
  搜索路径、`name.program` 的完整 kpathsea 别名/大小写规则；直接环境变量
  可绕过。`mem_bot` 未可配置。
- **format 约束**：改变 `main_memory` 必须重建 format；`font_max` 不能小于
  format 中已有 `font_ptr`；更多细节见第 4 节。
- **只改造了 TeX 与 e-TeX 的容量数组**：POOLtype/TANGLE/WEAVE/DVItype/BibTeX
  的容量仍按各自静态实现运行；编译器动态数组能力是通用的，但未给它们加入
  运行时配置。

# TeX 直接 perf 瓶颈：与 Web2C 生成的 C 代码对照及实验验证

本笔记对应 2026-12-19 的对比调查。目标不是再改一轮生成器，而是用一份可运行的
Web2C C 参考实现定位：在 union/CFG/clippy 之后，Rust 版 TeX 的剩余开销究竟来自
哪些语义/代码生成差异。

## 1. C 参考实现

从 [`TeX-Live/texlive-source`](https://github.com/TeX-Live/texlive-source) 检出
`texk/web2c`（提交 `42dcabfb9a5aa838d75984229e45553f0cf89e28`），用 TeX Live 的
`tie`/`tangle` 按真实构建顺序处理 `tex.web`、`tex.ch`、enctex/tex-binpool change，
再用 TeX Live 的 Web2C 转换器（`web2c`、`fixwrites`、`splitup`、`makecpool`）生成
`tex0.c`/`texini.c`/`texd.h`/`texcoerce.h`，以 `gcc -O2` 链接本机 kpathsea、zlib、libm。

这是一个来自实际 Web2C C 后端的参考实现，而不是手写近似：

- 产出 DVI 大小与 TeX Live 完全一致（2,832,168 B），`cmp -l` 只有 preamble 的 2 个
  时间戳字节不同；
- 完整 tex82 运行 31 轮交替：C 参考 0.2171 s（mean），Arch TeX Live 0.2371 s；
  硬件计数 C 1.736G instructions，TL 1.843G instructions。即本机重编译的 C 参考比
  发行版 TL 还快约 8%，用它对 Rust 是更严格的“C 后端上限”参照。

构建/运行脚本与产物（均在 ignored 的 `out/` 下）：

- `out/tl-texgen/`：`tex.p`、`tex0.c`、`texini.c`、`texd.h`、`tex-c`、`build_c.sh`；
- `out/linux-wsl-opt/c_ref_bench.py`：base（现行 Rust `target/linux-wsl/release/tex`）、
  C 参考、TL 的公平 A/B（全部在 `/tmp`，格式分别构建，30+ 轮交替）；
- `out/linux-wsl-opt/exp_bench.py`：实验变体 A/B（31 轮交替 + `perf stat -r 8`）。

TL `tex.ch` 的真实语义差异也已进入对照：TL 保留了 TL 自己的 C 替换（`write_dvi`
换成 `WRITE_OUT` 批量 `fwrite`、`input_ln` 换成 `texmfmp.c` 的 C 行读取循环、
`dvi_buf_size=16384`、`buf_size=200000`，以及 `texmfmem.h` 的 `memory_word` 定义）。

## 2. 基线差距

同一份完整 tex82 工作负载，Rust（union + clippy 最新版）与 Web2C C：

| 指标 | C 参考 | Rust 基线 | Rust 相对 C |
|---|---:|---:|---:|
| instructions | 1,736.2M | 2,577.2M | **+48.4%** |
| branches | 312.3M | 513.6M | +64.4% |
| branch misses | 8.69M | 9.76M | +12.3% |
| L1-dcache loads | 571.2M | 800.0M | +40.1% |
| L1-dcache load misses | 8.61M | 9.28M | +7.8% |
| cycles | ~930–937M | ~1,167–1,175M | ~+25% |
| wall mean（同会话） | 0.217 s | 0.268 s | **+23.5%** |
| wall mean vs TL | 0.217 vs 0.237 | 0.268 vs 0.237 | Rust +13.2% vs TL |

静态对照：C `tex` text 段 406,771 B，Rust 1,048,078 B（2.6×）。在热点
`trybreak` 上，C 1,225 条静态指令、Rust 3,398 条；`trybreak` 的 C 静态代码源只
14.7 KB，Rust 生成源 51.8 KB（大量重复的字段访问、`__pc` 状态赋值和局部变量）。

## 3. 按函数定位：回归集中在哪

用 `perf record -e instructions:u -c 200000` 采样（C 1.736G 样本、Rust 2.577G
样本；采样误差约 1–2%），按符号折算指令数的差距前 25 项（`out/linux-wsl-opt/
report-c.txt`、`report-rust.txt`）：

| Rust 函数 | Rust 估算 | C 估算 | 差值 |
|---|---:|---:|---:|
| `fn_trybreak` / `ztrybreak` | 366M | 116M | **+251M** |
| `fn_maincontrol` / `maincontrol` | 346M | 170M | **+176M** |
| `fn_writedvi`（C 在 `fwrite`/TL macro） | 68M | ~0M | **+68M** |
| `fn_hpack` / `zhpack` | 144M | 85M | +59M |
| `fn_getnode` / `zgetnode` | 155M | 97M | +59M |
| `fn_scankeyword` / `zscankeyword` | 72M | 27M | +45M |
| `fn_inputln` / C `input_line` | 78M | 43M | +35M |
| `fn_linebreak` / `zlinebreak` | 85M | 50M | +35M |
| `fn_getavail` / `getavail` | 56M | 29M | +28M |
| `fn_mlisttohlist` / `mlisttohlist` | 48M | 23M | +25M |
| `fn_backinput` / `backinput` | 70M | 45M | +25M |
| `fn_scandimen` / `zscandimen` | 49M | 24M | +25M |
| `fn_hlistout` / `hlistout` | 113M | 95M | +18M |
| `fn_flushnodelist` / `zflushnodelist` | 55M | 41M | +14M |
| `fn_freenode` / `zfreenode` | 42M | 31M | +11M |
| `fn_getnext` / `getnext` | 349M | 371M | **-22M** |

注意符号归属受内联影响：C 保留 `effectivechar` 等独立符号，Rust 把它们内联进了
`trybreak`/`maincontrol` 等；这不改变总指令数。`fn_getnext` 反而已经比 C 略少，
说明“所有 CFG/case 都慢”并不成立，问题集中在特定形状。

## 4. 语义差异盘点（从 C 源码逐项对照）

1. **数组访问有边界检查、`Box<[T]>` 元数据重载**
   - C：`memoryword *zmem`，`mem[p].hh.v.RH` 是裸指针寻址，无任何检查；
     `mem`/`eqtb`/`fontinfo` 等是全局指针/数组。
   - Rust：`Box<[Rec_memoryword]>` 字段，索引为
     `self.v_mem[((idx as i64) - 0) as usize]`；每次访问是 fat pointer 的
     len/ptr 加载 + compare/jcc/panic 分支。小函数 `getavail` 的 C 快路径约
     11 条指令、Rust 约 23 条（多出两次 bounds check 与差点直接调用
     `panic_bounds_check` 导致的 push/pop）。
   - 实测：基线 800M L1 loads / 513.6M branches；C 571M / 312M。Rust 多出的
     201M branches 基本等于每个数组访问一次额外的边界分支。
2. **CFG 用 `loop { match __pc }` 而不是 C 的 native goto**
   - 69/331 个生成函数带 `__pc`；热点里 `trybreak` 8 个状态、`maincontrol` 11 个、
     `scandimen` 7 个、`linebreak` 11 个。
   - `trybreak` 的循环回边（如处理活动节点宽度的 `lab22` 自环）被编译成写
     `__pc`、跳回 loop 顶、跳表 dispatch；C 是直接 `goto lab22`。
   - 大规模状态机使所有跨状态局部变量被迫在栈槽中存活；`trybreak` 的
     `fn fn_trybreak(...) {` 行在 profile 里占 21% 样本（LLVM 把大量 spill/reload
     归到变量声明行），而 C 能把这些值留在寄存器/SSE 中。
   - C 对 6 个宽度的连续数组（`activewidth`/`curactivewidth`/`breakwidth`/
     `background`）会做 SSE/SLP 向量化（如 `movdqu`/`movups` 一次处理 4/2 个
     width）；Rust 这些数组是不同 `Box<[i32]>` 字段，热循环里是标量访问。
3. **TL `write_dvi` 被 TL 的 C 代码替换为批量 `fwrite`**
   - C 的 `writedvi(a,b)` 是 `WRITE_OUT` 宏：一次 `fwrite(&dvibuf[a], b-a+1)`；且
     `dvi_buf_size=16384`。
   - Rust 仍是 WEB 的 `write_dvi` 循环：每个字节调用
     `TextFile::write_char`（RefCell borrow + pending push），DVI buffer 仅 801
     字节（~2.8MB DVI → ~3500 次 flush）。
   - 这是最明确的“change-file 语义差异”，不是普通代码生成器语句翻译。
4. **TL `input_ln`/`input_line` 的 C 行读取实现**
   - C 在 `texmfmp.c` 里用 `GETC` 直接填 `unsigned char buffer[]`，循环紧凑；
   - Rust 是生成的 `inputln`：逐字符 `TextFile::peek()/eoln()/get()` 调用，写入
     `Box<[i32]>` 的 `buffer`，并保留每个字符的 `xord` 查表。
5. **数组类型宽度：C `unsigned char` vs Rust `i32`**
   - C 的 `buffer`、`strpool`、`dvibuf`、`xord` 是 `unsigned char` 数组；
     Rust 生成 `Box<[i32]>`（4× 内存）。
   - 但指令数本身（load/store 次数）不会因 32→8 位自动减少，且工作集大多在
     L1/L2；需要实验确认（见下，结论是**不是主因**）。
6. **小固定数组的存储位置**
   - C 的这些宽度/状态数组是静态全局数组，Rust 是 `ProgramState` 里的
     `Box<[i32]>`（堆分配 + 每次取字段指针）；小数组可内联进结构体。
7. **其余差异**
   - Rust union 的 `two_halves` 是 `u16` 字段、C 的 `halfword` 是 32-bit
     `integer`；二者是不同但各自自洽的 `memory_word` 表示（TL `texmfmem.h`
     与 Pascal 原始 record 定义布局也不同）。union accessor 在 E2 之后已内联为
     直接 load/store，不是独立函数调用。
   - Rust `v_dvibuf` 等固定大小/长度来自当前生成器静态上界，C 从
     `texmf.cnf` 取 `buf_size=200000`/`dvi_buf_size=16384`。
   - Rust 的 `TextFile` 是目前唯一文件抽象；C 直接用 stdio FILE*。

## 5. 六个受控实验

所有实验都从当前提交的基线生成源出发（`out/tex-e5-combined.rs` 等中间源保存
在 ignored 目录），独立构建 Rust release；每个变体都运行完整 tex82，且 DVI
SHA-256 与基线逐字节相同（`6c72cc1d...d32`）。指令/branch/load/cycle 来自
`perf stat -r 8`（指令数完全确定，cycle/task-clock 有约 1–3% 噪声）；wall 为同
会话 31 轮交替的 mean。

| 实验 | 做法 | instructions | 相对上一层 | 关键其他指标 |
|---|---|---:|---:|---|
| 基线 | — | 2,577.2M | — | branches 513.6M；loads 800.0M；cycles ~1.17G |
| **E2 unchecked index** | `self.v_field[idx]` 全改为 raw pointer `*field.as_mut_ptr().add(idx)`；方法体加 `unsafe`（仅诊断用） | **2,070.0M** | **-507.2M (-19.7%)** | branches **-186.7M (-36%)**；loads -170.2M；cycles -10.7%；wall -10.0% |
| **E4 inline small arrays** | 18 个 ≤33 元素的标量 `Box<[T]>` 改为 `[T; N]` 内联在 `ProgramState` | **2,043.4M** | **-26.6M (-1.3%)** | loads -26.8M；cycles -1.2%；wall -1.9% |
| **E1 bulk DVI write** | 运行时新增 `write_dvi_buffer(&[i32])`（E7 起改为 `&[u8]`），一次转换整段交给 `write_bytes`；替换逐字节 `write_char` | **E1 单独：-64.5M (-2.5%)**；在 E4 之上 **-58.7M (-2.9%)** | — | E1 单独 branches -19.0M、loads -30.1M、cycles -1.9%；wall -1.7~-2.6% |
| **E6 self-loop CFG** | 对 no-break、有自环的 `match __pc` arm（trybreak 2/48、maincontrol 3/5/14、mlisttohlist 1、macrocall 2/22/72、hlistout… 等）包一层 inner loop，`__pc = self` 改 `continue` | **1,832.8M** | **-151.9M (-7.7%)** | branches -21.2M；loads -14.9M；cycles -4.3%；wall **-5.2%** |
| **E7 narrow byte arrays** | `xord`/`buffer`/`strpool`/`dvibuf` 从 `Box<[i32]>` 收窄为 `Box<[u8]>` 并插入 `as i32`/`as u8` | **1,829.2M** | -3.6M (-0.2%) | branches -1.1M；loads 持平；cycles 持平；wall 噪声内（-0.6%） |
| **E8 扩展 self-loop 到含 break 的 arm** | 再包 `scankeyword` state4、`getnext` state4，并把函数退出 `break` 改为 `break 'cfg` | **1,833.7M** | **+4.6M (+0.25%)** | 负结果：无净收益 |

关键结论与解释：

- **最大回归 = 数组边界检查/`Box<[T]>` 索引开销。** 仅 E2 一项就砍掉 507M
  instructions（占基线-C 差距 841M 的 60%）、187M branches、170M L1 loads，
  cycles -10.7%，wall 约 -10%。它把 `hpack`、`getnode`、`mlisttohlist`、`getavail`
  等函数的差距基本抹平（E2 后 `hpack` 87M vs C 85M、`getnode` 104M vs 97M、
  `mlisttohlist` 28M vs 23M）。`getavail` 的 C/Rust 反汇编对比直接展示：C 快路径
  无 push/pop、一次 `zmem` 加载、无比较分支；Rust 每次索引都有 len 比较 + 两次
  元数据重载，且 panic 分支迫使保存 callee-saved 寄存器。
- **CFG 自环状态机 = 第二大回归。** 只对无 `break` 的自环 arm 做局部 inner-loop
  变换，就减少 152M instructions、5% wall；`trybreak` 从 ~359M 降到 ~282M（-77M），
  `maincontrol` 从 ~300M 降到 ~222M（-78M）。但剩余 `trybreak` 仍约 282M vs C 116M
  （C 质量高且包含 volatile/SSE/code layout 优势）；详见 §6。
- **DVI 写是明确且独立的语义差异。** C 的 `WRITE_OUT` 一次 fwrite；Rust 生成器
  的 `write_dvi` 是逐字节 `write_char`，DVI buffer 更小。E1 验证其代价约 2.5%
  instructions / 1.9% cycles。
- **小数组内联是安全且可观的代码布局优化。** 18 个数组内联后 -26.6M
  instructions、-26.8M loads；它不能和 E2 的“去掉 bounds check”混为一谈，但
  证明 C 的全局小数组 vs Rust 的 Box 字段确实有成本。
- **窄数组不是主因（负结果）。** 虽然 C 用 byte 数组、Rust 用 i32 数组是明显的
  静态差异，E7 显示全程序指令仅降 0.2%、wall 无变化；工作集在缓存内，load/store
  次数未变，额外的 `as i32/as u8` 抵消了带宽收益。不要把它列为优先优化。
- **不是所有自环都值得包。** E8 对含 `break` 的 arm（`scankeyword`、`getnext`）
  做带标签的 inner-loop，反而略增指令，说明“通用地包自环”会引起额外标签/分支
  结构和寄存器分配副作用；必须限制在无退出 break 的干净 arm 或做更细的 CFG 分析。

### 控制流语义核对：不是 Rust 多执行了算法步骤

对 C `trybreak` 的 goto 标签与 Rust CFG 状态计数（`out/linux-wsl-opt/
instrument_states.py` 与 `out/tl-cinst` 的 C 计数器）对比：

| 语义位置 | C 计数 | Rust 状态计数 |
|---|---:|---:|
| 函数入口 | 205,521 | 205,521（state95/entry） |
| 活动节点宽度自环 `lab22` | 1,472,585 | 1,472,585（state2） |
| `lab60` | 117,121 | 117,121（state5） |
| `lab30` | 112,324 | 112,324（state47） |
| `lab10` | 205,521 | — |

三个热循环标签与 Rust 对应 CFG 状态的执行次数逐位相同，函数调用次数也相同
（205,521）。所以剩余 `trybreak` 差距不是控制流语义多做迭代，而是**同一迭代
内的指令质量**：状态机跨状态 live range、栈 spill/reload、标量数组访存与
C 的寄存器/SSE 代码差异。

## 6. 组合后的剩余差距

把 E2+E4+E1（E5）与 E6 叠加，再叠加 E7：

| 指标 | C 参考 | E6 | E7（E6+窄数组） | E7 vs C |
|---|---:|---:|---:|---:|
| instructions | 1,736.2M | 1,832.8M | **1,829.2M** | **+5.35%** |
| branches | 312.3M | 288.4M | 287.3M | **-8.0%** |
| L1 loads | 571.2M | 561.6M | 561.6M | -1.7% |
| cycles | ~930–937M | ~958–982M | ~961–968M | ~+2–4% |
| wall mean（同会话） | 0.2206–0.2202 s | 0.2255 s | 0.2255 s | **+2.2%** |
| wall median（同会话） | 0.2167–0.218 s | 0.2222 s | 0.2223 s | +2.6% |

- 相对基线，E7 共减少 **748M instructions（-29.0%）**、226M branches（-44.1%）、
  238M L1 loads（-29.8%）。
- E7 已经把 Rust 与 C 的 wall 差距从 **+23.5% 压到 +2.2%**；按同会话 C/TL
  比例（C 比 TL 快约 8%），这个实验组合的 wall 应比 Arch TL 快约 5–6%（E7
  尚未与 TL 同会话实测，故只作推算）。
- 剩余指令差距约 93M（+5.35%），函数归属（E7 估算）：
  - `trybreak` +~166M（仍为 2.4× C；但见 §5 控制流计数一致、剩余为跨状态
    循环和寄存器分配/向量化问题）；
  - `maincontrol` +~52M；
  - `scankeyword` +~35M、`scandimen` +~26M、`inputln` +~21M、`backinput`
    +~26M、`mlisttohlist` +~10M、`scanint` +~8M、`linebreak` +~9M；
  - 负向抵消：`getnext` 约 -20M、`hlistout` -16M、`hpack` -6M、`getnode` +8M、
    `endtokenlist` 等函数的归属随内联变化。
- 这份剩余差距中，`inputln` 的 20M 左右可直接归因于 C 手写 `input_line` 的
  紧凑字符循环（TL change-file 语义），其余主要是 CFG 形状（`trybreak`/
  `maincontrol`/`scandimen`）和 LLVM 对热循环的寄存器/向量化决策。

## 7. 建议的下一步（按收益/风险）

1. **先做安全的通用优化**：
   - 在生成器中把已知小固定数组（Copy 标量、长度小）内联为 `[T; N]`，实现
     E4（安全、收益确定、无语义风险）；
   - 生成器检测“无函数退出 `break` 的自环 `__pc` arm”并生成直接 inner loop，
     实现 E6 的核心（收益最大且不需要新增 unsafe；需要正确处理标签/局部变量
     的作用域）。
2. **把 CFG 进一步从 `__pc` 状态机推向直接控制流 / 尾复制**：
   - 对 `trybreak` 39→16 等热跨状态边做受控 edge inlining/tail duplication；
     `trybreak` 的 C/Rust 标签计数已证明语义一致，优化目标就是减少状态切换时
     的寄存器溢出和标量 width 循环，而不是算法。
   - 评估把 6 元素 `scaled` 数组改为局部连续副本/固定数组，让 LLVM 能像 C 一样
     SLP 向量化。
3. **DVI 与输入 I/O 的 C 级语义**：
   - 采用批量 `write_dvi`（E1，直接写 `dvibuf` 字节切片，不再逐字节
     `write_char`），并按 C 的 `dvi_buf_size` 调整缓冲；
   - 为 `input_ln` 增加批量/直接字符缓冲读取，避免每字符多次 `TextFile` 方法
     调用（C `input_line` 的 `GETC` 循环是剩余约 20M 的来源之一）。
4. **边界检查需要专门的、带安全审计的索引策略**：
   - E2 的 507M 收益最大，但实验版用 `as_mut_ptr()` 读/写并整函数 `unsafe`，
     只能作为上界，不能直接入库；
   - 可行方向：在发射器里识别可证明安全的范围（循环前一次性校验、常量索引、
     局部复制出 slice），生成 `get_unchecked` 并附 `SAFETY` 注释；或对少量经
     审计的热循环做同样的优化。必须逐项保证不越界，不能简单全局关闭检查。
5. **不要优先做窄数组。** E7 已证伪它是主要瓶颈；保留 i32 语义更简单。
6. **长期**：完整 TeX 的 `trybreak`/`maincontrol`/`scandimen` 仍远大于 C 的对应
   函数（状态机 + LLVM 代码布局/寄存器分配），若要把 Rust 做到 C 同等速度，
   需要把 CFG lowerer 升级为更接近 goto 的结构化控制流，或对多状态循环做受控
   relooper/尾复制；单靠微调 accessor 已到头。

## 8. 产物与复现

- C 参考构建：`out/tl-texgen/`（`build_c.sh`；`tex-c`），TL 源码在
  `out/texlive-source/`（ignored）；
- 基线 C/Rust/TL 公平 A/B：`out/linux-wsl-opt/c-ref-bench.json`、`c_ref_bench.py`；
- 实验二进制与源：`out/linux-wsl-opt/exp-bins/{base,cref,e1-dvi,e2-index,e4-inline,
  e5-combined,e6-selfloop,e7-narrow,e8-morecfg}-tex`；中间源
  `out/tex-e2-transformed.rs`、`out/tex-e5-combined.rs`、`out/tex-e6-selfloop.rs`、
  `out/tex-e7-narrow.rs`；
- 实验脚本：`out/linux-wsl-opt/{unchecked_raw_experiment.py,inline_small_arrays.py,
  selfloop_elim.py,narrow_arrays.py,selfloop_breaks.py,instrument_stats.py,
  instrument_states.py,exp_bench.py}`；
- 指令采样报告与反汇编：`out/linux-wsl-opt/report-{c,rust,e2,e5,e6}.txt`、
  `dis_fn_*.txt`、`r_*.ann`；JSON 结果 `e1-dvi.json`、`e2-index.json`、
  `e4-inline.json`、`e5-combined.json`、`e6-selfloop.json`、`e7-narrow.json`、
  `e8-morecfg.json`；C 标签计数在 `out/tl-cinst/`。

所有实验产物都在 ignored 目录；工作树只新增本笔记。

## 9. 生产落地结果与通用性返工（2026-12 第六轮）

本报告提出后，按建议顺序把实验实现进生成器/运行时；复核时发现初版有三处为了
快速验证而绑定 TeX 目标/例程名的写法（`writedvi` 特判、`inputln` 快路径、仅
`--target tex` 的 unchecked 索引），不符合 web2rust 的通用编译器定位。提交
`13e5c52` 做了通用性返工；最终工作树只保留与目标/程序名无关的机制。完整数据、
安全审计与复现见 [`performance.md`](performance.md) 第 12 节。

1. **E6 自环 CFG → 内层循环**（`35b758e`）：在 emitter 中实现
   `wrap_self_loop_states`，对所有目标/程序生效；TeX 生产版本包裹 68 个状态，
   增量 instructions -128.9M（-5.0%），branches -31.2M，cycles -4.4%。仍严格跳过
   含 `break;`/`continue;` 的 arm——E8 的 +4.6M 反例仍成立，因此没有扩展到所有
   自环状态。
2. **E4 小固定数组内联**（`8d3ebb4`）：所有目标的 `ProgramState` 中对长度 ≤7 的
   标量数组内联为 `[T; N]`，更长的保持 `Box<[T]>`。阈值由实测决定：在带 checked
   索引的基线上，内联全部 ≤32 的 18 个数组反而 +9.2M，只内联 8..32 的 6 个数组
   +81.0M；≤7 只有 -71.0M instructions（-2.9%）、loads -45.9M。实现 unchecked
   索引后“全部 ≤32”相对“≤7”也仅 -0.84M instructions、cycles +3.55M，因此保留
   ≤7。
3. **E1 DVI 批量写 → 通用二进制写循环识别**（初版 `a0aeee2`；`13e5c52` 泛化）：
   不再按 `writedvi`/`dvibuf` 名称或 TeX 目标特判，而是识别通用 AST 模式
   `for i := a to b do write(outfile, data[i])`（简单 byte-file 变量 + 简单
   integer/char 数组 + 单条无格式 write），降为一次
   `write_i32_bytes`/`write_bytes` 批量调用，保留空范围、降序与循环变量结束值
   语义；其他形状回退普通循环。TeX `writedvi` 只是恰好匹配该模式。初版 DVI
   批量写测得 instructions -66.0M（-2.8%）、branches -19.4M、loads -30.4M；
   DVI 逐字节不变。
4. **新增 `input_ln` 批量读 → 已撤销（不通用）**（初版 `7f48dd2`；`13e5c52`
   删除）：初版按 `inputln` 例程名、特定全局名/参数形状注入快路径，并只在
   `--target tex` 生效；这不是通用编译器优化，TANGLE/WEAVE 的同名例程形状也不同。
   已删除 emitter 快路径与运行时 `ReadLineBulk`/`read_line_bulk`，所有程序回到
   普通逐字符循环。相对初版特判实现，最终通用版 instructions
   1.9226G→1.9414G（+18.8M，+0.98%）、L1 loads 556.5M→575.4M（+18.9M）、
   cycles +0.23%（波动内）；相对 TL 的 wall 中位优势从约 5.3% 缩到约 2.45%。
   未来若做，应走通用的按行输入循环识别/显式 builtin，而不是程序名特判。
5. **E2 边界检查 → 通用 opt-in unchecked 索引**（初版 `63f76bb`；`13e5c52`
   泛化）：新增 `CodegenOptions::unchecked_array_index` 与 CLI
   `--unchecked-index`，对所有目标/程序一视同仁；开启时生成带 `SAFETY` 注释与
   debug `debug_assert` 的 `__index`/`__index_mut`，读写路径分离，文件句柄数组
   仍 checked。四个 target 的 `regenerate-*.ps1` 统一传入该选项；默认构建保持
   safe checked 索引。最终 helper 调用数：POOLtype 118、TANGLE 774、WEAVE 1,583、
   TeX 6,158；TeX 剩 37 处 checked/手动 slice。全部 76 个 debug 测试（四个目标
   `debug_assert` 生效）、debug/release TeX 夹具与 DVI 校验均通过。未采用实验版
   “整函数 unsafe + `as_mut_ptr` 同时读写”的上界写法；没有形式化证明覆盖任意
   畸形输入，release 依赖程序满足 Pascal 数组下标不变量（与 C 参考的 unchecked
   Pascal 数组约定同类）。
6. **长期 CFG lowerer 升级（仅评估）**：E8 反例、C/Rust `trybreak` 标签计数
   一致以及当前代码规模表明，剩余差距主要来自巨函数代码质量（寄存器溢出、标量
   宽度数组向量化、布局），而非额外的状态迭代；本轮不扩大尾复制/热边内联，详见
   `performance.md` 12.7。
7. **E7 窄数组**仍未实现（反例，收益仅约 0.2%）。

最终**通用实现**同会话 WSL/Arch tmpfs 61 轮交替 A/B（`generic-wall.json` 与
`generic-perf.txt`）：完整 TeX 相对本轮基线 `bd5040b` wall 中位
**0.27141→0.23363 s（-13.92%）**，instructions **2.577G→1.941G（-24.67%）**，
branches **-39.75%**，L1 loads **-28.07%**，cycles **-14.13%**；对 Web2C C
参考的 instructions 差距从 +48.44% 降到 +11.82%，branches +64.46%→-0.91%，
cycles +26.82%→+8.91%，wall 中位 +25.04%→+7.63%；对 Arch TL wall 中位快约
2.45%（0.23949 vs 0.23363 s，均值基本持平）。标准 DVI 仍为 2,833,704 B /
`6c72cc1dcb43fa9c20d69f3ef05f25ca86da3dbd818599f582735660d11f4d32`。
初版特判实现的对照数字保留在 `out/linux-wsl-opt/final-wall.json` 与
`final-perf.txt` 中，仅用于说明撤销特判的代价。

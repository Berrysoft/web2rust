# pdfTeX 评估：它是什么、为什么不是下一个直接移植目标

> 评估日期：2026-12-20。结论：**不建议在当前 `web2rust` 架构下立即开始完整
> pdfTeX 移植**。如果目标只是把 TeX/e-TeX 文档输出为 PDF，继续使用现有
> e-TeX + DVI → PDF（`dvipdfmx` 或自写小型 DVI→PDF）成本低得多；只有
> “对齐 pdfTeX/LaTeX 生态的 `\pdf*` 语义与输出”成为硬需求时，才值得立项，
> 且应作为一个独立工程按阶段 gate，而不是作为 e-TeX 之后的下一个里程碑。

本文所有数字来自本仓库 `out/texlive-source/texk/web2c` 下的 TeX Live 2026
源码；`build/pdftex-probe/` 是我们用 TL `tie`/`tangle` 做的只读探针（ignored）。

## 1. 先说清对象：TL 的 `etex` 只是 pdfTeX 的 DVI 模式包装

- TeX Live 2026 的 `etex.exe --version` 输出
  `pdfTeX 3.141592653-2.6-1.40.29 (TeX Live 2026)` / kpathsea；WSL 下
  `/usr/bin/etex` 最终指向 `/usr/bin/pdftex`。它不是纯 Knuth e-TeX。
- pdfTeX 自己同时支持 PDF 输出和 DVI 输出（`-output-format=dvi` /
  `\pdfoutput=0`）；TeX Live 用同一个 C 程序、不同的 format/包装名提供
  `etex`/`pdfetex`/`pdftex` 等服务。
- 本仓库的 e-TeX 目标（`sources/etex.web` + `changes/etex.ch`）是**纯
  e-TeX**：有 e-TeX 扩展原语，没有 pdfTeX 的 `\pdf*` 原语、PDF 输出或
  pdfTeX CLI/身份。e-TRIP 通过证明的是纯 e-TeX 行为，不等于任何 pdfTeX
  兼容性。
- `pdftex.web` 自身已经包含 e-TeX（源码中存在 `eTeX_version_string`、
  `etexdir` 特征），所以“做 pdfTeX”不是替换我们的 e-TeX，而是在 e-TeX 上
  再接一整层 pdfTeX 源码、Web2C 宿主层和 C/C++ 后端。

## 2. 源码规模与依赖（TL 2026 实测）

### 2.1 WEB/change 规模

| 项 | 数字 |
| --- | ---: |
| `pdftexdir/pdftex.web` | 40,344 行 / 1,578,581 B（Tangle 生成的 `pdftex.pool` 为 41,538 B、1,849 个字符串） |
| 本仓库 `sources/etex.web`（对照） | 29,026 行 / 1,182,798 B |
| `pdftexdir/pdftex.ch` | 476 行 / 16,041 B |
| TL Web2C `tex.ch` | 5,171 行 / 180,559 B |
| 非 synctex 的 change/辅助文件（共 15 个） | 7,665 行 |
| synctex change 文件 | 另有 8 个 |
| `pdftex_ch_srcs` 总输入 | **24 项** = `pdftex.web` + 23 个 change/辅助文件 |
| `pdftex.defines` | 151 行，**103 个以 C 实现的 function/procedure 声明** |
| `\pdf*` 原语 | **139 个**不同字面量（font expand、image、annot、dest、obj、color stack、file dump 等） |
| `pdftex.web` 中的 `^` 指针 | 至少 36 个程序级 `^` 指针全局变量（`pdf_mem`、`pdf_buf`、`obj_tab`、`dest_names`、20+ 个 `pdf_font_*`/`vf_*` 等）；全文共 565 个 `^` 字符（含 index 标记） |

### 2.2 C/C++ 后端与外部库

`pdftexdir/am/libpdftex.am` 列出 27 个 C/C++/头文件（不含 `MAC`/Mingw 额外
regex 实现）。实际统计 `pdftexdir/` 的 C/C++/头文件：

| 范围 | 文件数 | 行数 | 字节 |
| --- | ---: | ---: | ---: |
| 全部 C/C++/头文件（含 `ttf2afm`、`pdftosrc`、`epdf` 工具） | 35 | 16,065 | 509,741 |
| 去掉 2 个独立工具（`ttf2afm.c`、`pdftosrc.cc`） | 33 | 14,732 | 466,670 |
| 再去掉头文件，仅运行时 C/C++（22 个） | 22 | **13,496** | **423,351** |

主要模块：`writet1.c`（1,728 行，Type1 字体嵌入）、`writettf.c`（1,464 行，
TrueType）、`pdftoepdf.cc`（1,143 行，C++/Xpdf 嵌入 PDF）、`utils.c`（1,559）、
`mapfile.c`（958，字体 map）、`writejbig2.c`（835）、`writepng.c`（678）、
`avl.c`（797，AVL 对象表）、`writefont.c`（723）、`tounicode.c`（557）、
`writeimg.c`（550）、`writejpg.c`（421）、`writet3.c`（430）、`pkin.c`（426）、
`writeenc.c`、`writezip.c` 等。

构建依赖（`pdftexdir/am/pdftex.am`）：

- **zlib**（Flate 压缩；`zlib-fmt.ch`、`writezip.c`）；
- **libpng**（PNG 图像；`writepng.c`）；
- **Xpdf**（PDF 对象解析/嵌入；`pdftoepdf.cc` 包含 `XRef.h`/`PDFDoc.h` 等 C++
  头）；
- **libmd5**（`pdftex_ldadd` 显式链接的 TL 内部库）；
- **kpathsea**（文件查找与配置；pdfTeX 是 Web2C 程序，不是独立 WEB 程序）；
- synctex 解析器（`synctexdir/synctex_parser.c` 约 341 KB，另有 7 个 C 文件）；
- C++ 链接器（`nodist_EXTRA_pdftex_SOURCES = dummy.cxx`，`pdftoepdf.cc`）；
- Mingw 下还需内部 regex 实现。

这不是“给 Rust runtime 加几个函数”能覆盖的依赖面：仅运行时 C/C++ 就有
13,496 行，且字体子集化、Type1/TrueType/Type3、PDF 对象/压缩/图像编解码
都需要 ABI 级集成或等量重写。

## 3. 为什么现有 web2rust 工具链还不能直接吃下它

### 3.1 实际探针：TIE + Tangle 能生成 `pdftex.p`，但我们的前端在开头就停下

用 TL 2026 `tie` 把 `pdftex.web` 与上面的 24 项输入合集，再 TL `tangle`：

```text
build/pdftex-probe/pdftex.p       13,149 行 / 765,780 B
build/pdftex-probe/pdftex.pool    41,538 B（1,849 个字符串）
```

`pdftex.p` 里仍有 Web2C 专用构造：

- `#include "texmfmem.h"`（内存字 C 布局）；
- `ifdef('TEXMF_DEBUG')` 出现 154 次；
- `wordfile=gzFile`、`pdftexdir/pdftex.defines` 的 103 个 C 函数映射；
- 478 个 procedure、168 个 function；99 个 `^` 标记。

直接跑当前解析器：

```text
$ cargo run --quiet -p web2rust-cli -- parse build/pdftex-probe/pdftex.p
error: unexpected character 0x23
30:1: #include "texmfmem.h";wordfile=gzFile;...
```

也就是说，在用上一点点 pdfTeX 逻辑之前，当前管线就需要先解决：

1. **TL Web2C 插件层，而不是我们的 64-hunk 宿主层**：pdfTeX 的
   `tex.ch`（5,171 行）/`pdftex.ch`（476 行）/encTeX/synctex/partoken 等
   23 个 change 不是为本项目写的；它们留下 `#include`、`@define`、
   `ifdef`、外部符号和 Web2C 内存类型。要么移植/重写这些宿主层，要么给
   web2rust 加一个 Web2C 兼容前端；无论哪条路都远超“再加几个数组”。
2. **指针、堆和动态数组语义**：`pdftex.web` 至少有 36 个程序级 `^` 指针全局量；
   PDF 后端大量使用 C `xmalloc`/`xrealloc` 与指针数组。当前编译器只有
   启动时固定长度的 `Type::DynamicArray`（本次动态容量新增，仍是
   `Box<[T]>`，无指针、无重新分配、无释放/别名/union；也不能做 C FFI）。
   pdfTeX 在 `pdftex.web` 里还使用 `^` 指针记录/字段（`obj_entry`、
   `dest_name_entry`、字体映射等），不是把 36 个数组长度调大就能替代。
3. **Web2C 内存布局与格式**：`texmfmem.h` 决定 `memory_word`、`eqtb` 等
   二进制布局；当前 Rust variant record 布局是为纯 TeX 目标自己的格式服务，
   不能与 Web2C `.fmt` 互通，也没有 `xmalloc_array`/`xrealloc` 对应物。
4. **103 个 C 钩子**：`pdftex.defines` 声明了 103 个由 C 实现的
   function/procedure（字体字符标记、kerning/protrusion 查询、`writepdf`、
   `pdfmarkchar`、`texbopenin`、`vfbopenin`、`pdfassert` 等）。即使只走
   “DVI 模式核心”，这些符号也必须被 Rust 实现或 C FFI 提供；不是可选
   插件。139 个 `\pdf*` 原语覆盖 PDF 对象、颜色栈、annotation、destination、
   文件时间/大小/转储、字体展开、图像等，不能靠一个“写 PDF 的尾巴”补齐。

### 3.2 与现有 TeX/e-TeX 的差距对比

| 维度 | 当前纯 e-TeX | pdfTeX |
| --- | --- | --- |
| WEB 源 | 29,026 行，且用我们自己的 65-hunk change file | 40,344 行 + TL Web2C 的 23 个 change；TIE 后 `pdftex.p` 13,149 行仍含 Web2C 语法 |
| 编译器输入 | 已适配的 Pascal 子集（无指针/堆/C） | 指针全局、外部 C 符号、Web2C `#include`/`ifdef`、动态数组和 C 类型 |
| 运行时依赖 | 纯 std，无第三方 crate；内嵌 pool | zlib、libpng、Xpdf（C++）、libmd5、kpathsea、synctex、部分 regex/C++ |
| 后端代码 | 无 PDF；输出 DVI | 13,496 行运行时 C/C++ + 139 个 `\pdf*` 原语 + 字体/图像/压缩/对象层 |
| 可复用部分 | DVI、TeX 行为、e-TeX 算法、部分 variant record | 只有 e-TeX 之前的 TeX 算法与少量 Pascal 构造；不能直接复用我们的格式/内存层 |

## 4. 可选路线与代价

### 路线 A：保留 e-TeX + DVI，PDF 由 DVI→PDF 生成（推荐）

- 现在已有可工作的例子：完整 536 页 TeX82 文档经 Rust TeX → DVI →
  TeX Live `dvipdfmx` → `tex82.pdf`；`pdftotext` 29,520 行与 TL 路径完全一致，
  抽查 4 页渲染像素哈希一致（见 `examples/tex-web/`）。
- 这满足“把 TeX/e-TeX 文档变成 PDF”的产品目标，不需要 pdfTeX 的 `\pdf*`
  语义；缺点是没有微排版/字体展开、`\includegraphics`/PDF 对象等 pdfTeX
  功能，且 PDF 依赖外部 `dvipdfmx`。
- 可选的独立小项目：在 Rust 中写一个 **DVI→PDF 转换器**（类似 DVItype
  的 DVI 解析 + PDF writer/Type1 嵌入；或复用已有 Rust PDF 库，如果项目
  愿引入第三方依赖），保持 TeX 引擎不动。这比移植 pdfTeX 小一个数量级以上；
  功能范围需明确（只支持 CM/Type1 字体、不处理 PDF 嵌入等）。

### 路线 B：需要 pdfTeX 兼容时，复用 TL pdfTeX 而不是重写

- 如果业务目标是“和 pdfTeX/LaTeX 的 PDF 输出/原语一致”，最经济的做法是
  直接调用/封装 TL `pdftex`（或把它作为独立可执行文件），不要让本仓库的
  Rust 引擎伪装成 pdfTeX：我们的 banner、CLI 和格式都不与 pdfTeX 兼容，
  而 pdfTeX 的真实价值恰恰在 139 个 `\pdf*` 原语、字体/图像/PDF 兼容性。
- 在 Rust 里链接 `libpdftex`/C FFI 也要面对 Web2C 的 C 内存布局、全局变量、
  `setjmp`/错误恢复与 C++ Xpdf；仅当有强需求才值得评估，且需要重新设计
  当前无第三方依赖的 runtime / 生成代码边界。

### 路线 C：自研“精简 pdfTeX-like”输出层（不建议当作 pdfTeX 兼容）

- 在现有 e-TeX 上增加一部分常见 `\pdf*` 原语和 PDF writer（页面、字体、
  图像、基本压缩），可做出“像 pdfTeX 的有限子集”。这比移植原版 pdfTeX
  可控，但**语义兼容性不完整**，需要长期追逐 LaTeX/microtype/PDF inclusion
  等生态特性；容易变成“重写一个新引擎”的长期负担。
- 如果决定做，必须先冻结支持范围并用真实文档（包括 LaTeX 文档、字体/
  图像用例）定义验收；不要宣称“pdfTeX compatible”。

### 路线 D：原生移植 pdfTeX（如果确实要做）

按可验证的 gate 拆，而不是一次性开写：

1. **Gate 0 — 组装与前端可行性 spike**（先只做探针）：
   - 决定 change-file 策略：直接接收 TL Web2C 的 `pdftex.web` + 23 个 change，
     还是把 pdfTeX 算法重新切成本项目自己的 host change；
   - 给编译器增加 `#include`/`ifdef`/`@define` 级别的 Web2C 兼容或预处理；
   - 解析 `pdftex.p`（含 36 个 `^` 指针全局、C 类型 include）并统计需要
     支持但当前没有的构造；输出一份能够编译的 DVI-mode 骨架（甚至先只
     做 `--help`/初始化，不做排版）。
   - **exit criteria**：`web2rust parse` 能完整通过 `pdftex.p`，或明确列出
     必须新增的通用语言特性；否则不应承诺后续。
2. **Gate 1 — 运行时/内存模型**：
   - 指针/堆/动态数组（`new`/`dispose`、`xmalloc_array`/`xrealloc`、
     `memory_word` C 布局）或等价安全抽象；
   - 103 个 C 钩子的第一批（启动/字体/IO 基础），以及错误恢复/`pdfassert`；
   - DVI-mode 初始化/结束、format dump/load；目标：小型文档在 DVI 模式
     输出 DVI，先不写 PDF。
3. **Gate 2 — 最小 PDF 后端**：
   - PDF 对象/xref/页面/字体 Type1/Type3/TrueType 嵌入、Flate（zlib）、
     基本图像（PNG/JPEG）；`\pdfoutput=1` 输出的最小文档与 pdfTeX 对照
     逐字节或结构级验证；此时应已接受 C/C++ 依赖或承担 Rust 重写成本。
4. **Gate 3 — 兼容性**：
   - 其余 `\pdf*` 原语（颜色栈、annotation、destination、文件时间/大小、
     font expansion、PDF inclusion/Xpdf、ToUnicode、JBIG2 等）、SyncTeX、
     encTeX、全部 TL pdftex 测试与真实 LaTeX 包。

**工作量判断**：Gate 0 就是一个需要新增语言/前端能力的开放式 spike；
Gate 1 的指针/堆/C FFI 与 103 个 C 钩子、Gate 2 的 13,496 行 C/C++ 后端
功能（字体/图像/压缩/PDF 对象）分别都是独立工程。相对现有纯 e-TeX 移植 +
动态容量，这不是“再一个里程碑”，而是**需要以月为单位、多个 gate 的独立
项目**；其中很大一部分工作是在补齐 pdfTeX 的 C/C++ 与 Web2C 生态，而不是
在复用本轮 TeX/e-TeX 的成果。若不能接受这个规模，应直接选路线 A 或 B。

## 5. 建议

- **当前目标下不实施 pdfTeX 移植**，也不把 `etex` 目标改名为 `pdftex`；
  e-TeX 继续保持纯 e-TeX 身份与 e-TRIP 验证。
- **若需要 PDF**：保留 TeX/e-TeX → DVI，使用现有 `dvipdfmx` 管线；如有
  “完全自包含”需求，单独立项做一个小范围 Rust DVI→PDF 转换器（先支持
  项目现有 CM/Type1 字体与 536 页文档，列出非目标）。
- **若需要 pdfTeX 兼容性**：优先把 TL pdfTeX 作为外部程序/工具链复用；
  只有在明确接受上述多 gate 成本、C/C++ 依赖（zlib/libpng/Xpdf/kpathsea 等）
  与许可义务（pdfTeX/Web2C/xpdf 的版权与 GPL 条款需单独评估）后，才启动
  原生移植的 Gate 0。
- **如需先做一个小实验**：建议只做“Gate 0 探针”——用 TL `tie`/`tangle`
  生成 `pdftex.p`，评估编译器要新增多少通用能力；不要先投入 PDF writer
  或 C 代码重写，因为那会掩盖前端/内存模型的真实成本。

## 6. 复现探针

```bash
# 1. 组装 change file（24 项输入；shell 中按 pdftex.am 的 pdftex_ch_srcs 顺序）
tie -c build/pdftex-probe/pdftex-final.ch `
  out/texlive-source/texk/web2c/pdftexdir/pdftex.web `
  out/texlive-source/texk/web2c/pdftexdir/tex.ch0 `
  out/texlive-source/texk/web2c/tex.ch `
  out/texlive-source/texk/web2c/tracingstacklevels.ch `
  out/texlive-source/texk/web2c/partoken-102.ch `
  out/texlive-source/texk/web2c/partoken.ch `
  out/texlive-source/texk/web2c/locnull-optimize.ch `
  out/texlive-source/texk/web2c/showstream.ch `
  out/texlive-source/texk/web2c/zlib-fmt.ch `
  out/texlive-source/texk/web2c/enctexdir/enctex1.ch `
  out/texlive-source/texk/web2c/enctexdir/enctex-pdftex.ch `
  out/texlive-source/texk/web2c/enctexdir/enctex2.ch `
  out/texlive-source/texk/web2c/unbalanced-braces.ch `
  out/texlive-source/texk/web2c/synctexdir/synctex-{def,mem,e-mem0,e-mem1,rec0,rec1,e-rec0,pdf-rec2}.ch `
  out/texlive-source/texk/web2c/pdftexdir/pdftex.ch `
  out/texlive-source/texk/web2c/pdftexdir/char-warning-pdftex.ch `
  out/texlive-source/texk/web2c/tex-binpool.ch

# 2. Tangle（TL tangle；输出 pdftex.p / pdftex.pool）
cd build/pdftex-probe
cp ../../out/texlive-source/texk/web2c/pdftexdir/pdftex.web .
tangle pdftex.web pdftex-final.ch pdftex.p

# 3. 当前解析器的第一处失败
cd ../..
cargo run --quiet -p web2rust-cli -- parse build/pdftex-probe/pdftex.p
```

实测：`tie` 无错误；`tangle` 输出 765,780 B `pdftex.p` / 41,538 B `pdftex.pool`
（1,849 strings）；`web2rust parse` 在 `pdftex.p:30` 的
`#include "texmfmem.h"` 处失败。源码行数/文件依赖的统计脚本见本次评估
工具输出；`build/pdftex-probe/` 与 `out/texlive-source/` 均为 ignored。

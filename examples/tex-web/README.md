# TeX82 文档：由本仓库的 Rust WEAVE + Rust TeX 排版

本目录只保留复现说明；生成物都在被 `.gitignore` 忽略的 `out/tex-web/` 中。
[`tex82.pdf`](../out/tex-web/tex82.pdf) 是 **Knuth 的 raw `sources/tex.web`** 经本仓库
工具链排版后得到的 PDF：

```
sources/tex.web
   │  target/debug/weave.exe（Rust WEAVE，raw tex.web）
   ▼
tex.tex  (1,621,316 B, SHA-256 5022ea70…)
   │  target/debug/tex.exe（Rust TeX，由同一份 tex.web 经 Tangle→Pascal→Rust 编译而来）
   │  加载本地 plain format（50 个 CM 字体）
   ▼
tex.dvi  (2,833,704 B，536 页；旧 dvi_buf_size=800 下生成)
   │  TeX Live 2026 dvipdfmx（仅做 DVI→PDF 转换）
   ▼
tex82.pdf  (2,206,843 B，536 页 A4，PDF 1.7)
```

没有使用 TeX Live 的 TeX 引擎来产生 DVI；TeX Live 只提供了 `webmac.tex` 宏包、
Computer Modern TFM 指标（供 Rust TeX 加载）以及最后一步的 `dvipdfmx`。

> **动态容量更新**：当前默认 `dvi_buf_size=16384`（TL 默认）下，同一份
> `tex.tex` 生成的 `tex.dvi` 为 2,832,168 B、536 页，与 TL 参考仅差 preamble
> output comment 的时间戳数字；这里保留的 `tex82.pdf` 是由旧的 2,833,704 B
> DVI 转出的历史生成物，页面内容与校验结论不变。可用
> `python scripts/stress-etex82.py --tl-tex-dvi <TL tex.dvi>` 复现当前结果。

预览：[第 1 页](../out/tex-web/tex82-page-1.png)、[最后一页（目录）](../out/tex-web/tex82-page-536.png)。

## 复现

在仓库根目录（PowerShell；需要安装有 TeX Live 2026 的 CM TFM、`webmac.tex` 与
`dvipdfmx`）。下面全程使用 **release** 构建；排版步骤不依赖 ignored 的 `build/`
（`TEX.POOL` 已内嵌）；只有最后的 benchmark 脚本需要 `build/tex.pool`，可先运行
`pwsh -File scripts/regenerate-all.ps1` 生成：

```powershell
cargo build --release -p tex -p weave

$root = (Get-Location).Path
$work = Join-Path $env:TEMP 'tex82-build'
Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory $work | Out-Null
# plain format 源文件 + TEX.POOL（工作目录里已有 tex.ini / plain.tex / hyphen.tex）
Copy-Item "$root\tests\fixtures\tex\cases\plain\work\*" $work
# TEX.POOL 由 Rust TeX 内嵌的生成 Rust 字节表兜底，不需要复制
# TeX82 文档使用的 plain 宏包
Copy-Item 'C:\texlive\2026\texmf-dist\tex\plain\knuth-lib\webmac.tex' $work

Push-Location $work
# 1) 构建 plain format（release 约 0.3 秒）
& "$root\target\release\tex.exe" -ini -interaction=nonstopmode tex.ini
# 2) Rust WEAVE 把 raw tex.web 织成 tex.tex
& "$root\target\release\weave.exe" "$root\sources\tex.web"
# 3) Rust TeX 排版 tex.tex（release 约 0.8–0.9 秒），得到 536 页 tex.dvi
& "$root\target\release\tex.exe" -interaction=nonstopmode tex
# 4) TeX Live 的 dvipdfmx 转 PDF（约 2 秒），输出到 ignored 的 out/tex-web/
New-Item -ItemType Directory -Force "$root\out\tex-web" | Out-Null
dvipdfmx -o "$root\out\tex-web\tex82.pdf" tex.dvi
# 可选：渲染预览页
pdftoppm -f 1 -l 1 -r 110 -png "$root\out\tex-web\tex82.pdf" "$root\out\tex-web\tex82-page-1"
pdftoppm -f 536 -l 536 -r 110 -png "$root\out\tex-web\tex82.pdf" "$root\out\tex-web\tex82-page-536"
Pop-Location
```

也可以直接用 TeX Live 2026 的 `tex.exe` 对同一份 `tex.tex` 做参照：

```powershell
$ref = Join-Path $env:TEMP 'tex82-tlref'
New-Item -ItemType Directory -Force $ref | Out-Null
Copy-Item 'C:\texlive\2026\texmf-dist\tex\plain\knuth-lib\webmac.tex' $ref
# 先在上面的 $work 里运行过 Rust WEAVE 得到 tex.tex，再复制它
Copy-Item (Join-Path $work 'tex.tex') $ref
Push-Location $ref
& 'C:\texlive\2026\bin\windows\tex.exe' -interaction=nonstopmode tex
Pop-Location
```

## 验证结果

- Rust WEAVE 生成的 `tex.tex` 为 1,621,316 B，SHA-256
  `5022ea7013becc6fe8e5cbaf91c58be07044c80fcaf4e80f3fb94b5e631a5bd7`，
  与参考 WEAVE 输出一致。
- Rust TeX 运行退出码 0（只有若干 `Overfull \hbox` 警告，没有错误），
  （优化前的 debug 构建）约 51 秒写出 `tex.dvi`：**536 页，2,833,704 B**，日志末尾为
  `Output written on tex.dvi (536 pages, 2833704 bytes).`。
- `dvipdfmx` 退出码 0，写出 **2,206,843 B / 536 页 A4** 的 PDF
  （SHA-256 `eedd0794097a8c33563c581de897fbb55a0cd3304b5faf4c3819ec2c0d447195`）。
- 用 TeX Live 2026 的 `tex.exe` 对同一份 `tex.tex` 编译，也是 536 页
  （`tex.dvi` 2,832,168 B）。两份 PDF 的 `pdftotext` 文本共 29,520 行，
  **逐行完全相同**；抽查第 1、50、300、536 页的渲染 PNG，像素哈希完全一致。
- 两份 DVI 的 1,536 字节长度差来自 DVI 运动压缩选择：raw TeX 的
  `dvi_buf_size=800`，而 TeX Live 的 `texmf.cnf` 配置为 `dvi_buf_size=16384`；
  更大的缓冲区允许优化器把一些 `down3` 改写成等价的 `z3`，页面内容与位置不变。
  这与 TeX 的排版算法正确性无关，渲染验证也证实了等价性。
- `tex82.pdf` 的 PDF 元数据 `Creator` 时间为 raw TeX `fix_date_and_time` 的固定值
  `1776.07.04:1200`（与 TRIP/参考夹具中用 date 归一化处理的是同一来源）；页面内容
  不含该日期。

## Release 构建与耗时对比

根 `Cargo.toml` 的 workspace release profile 设为：

```toml
[profile.release]
lto = true
codegen-units = 1
```

`cargo build --release -p tex`（首次全量 LTO 构建约 30 秒）生成
`target/release/tex.exe`：980,992 B。
release 版在同一 `tex.tex` 上生成的 `tex.dvi` 与 debug 版**逐字节相同**
（2,833,704 B，SHA-256
`6c72cc1dcb43fa9c20d69f3ef05f25ca86da3dbd818599f582735660d11f4d32`）。

对比脚本：[`scripts/benchmark-tex82.py`](../../scripts/benchmark-tex82.py)。
它只计时“引擎读取 tex.tex、排版、写出 DVI”这一步，不含 format 构建、WEAVE 和
DVI→PDF；每次计时前删除旧输出，两引擎各做一次不计时的 warm-up，随后按
Rust→TL / TL→Rust 交替顺序各跑 5 次。机器为 Intel Core i7-10875H（8 核 16 线程）
/ 32 GB RAM / Windows，单进程运行、未绑核。

```powershell
python scripts/benchmark-tex82.py --runs 5 --json out/tex-web/benchmark-results-opt5.json
```

### 优化后结果（当前）

5 轮中位数（单位：秒）：

| 引擎 | 5 次运行（秒） | 中位数 | 均值 |
| --- | --- | ---: | ---: |
| Rust release | 0.278, 0.275, 0.283, 0.275, 0.287 | **0.278** | 0.279 |
| TeX Live 2026 `tex.exe` | 0.877, 0.867, 0.850, 0.848, 0.849 | **0.850** | 0.859 |

即第五轮（variant-record `UnsafeCell<union>` + clippy 清理）后 Rust release 比
TeX Live 快约 **3.06×**（0.327× 时间；第四轮为 3.08×，第三轮为 2.77×），DVI 大小仍为
Rust 2,833,704 B / TL 2,832,168 B（1,536 B 差异见上文，来自 `dvi_buf_size`
的等价运动压缩）。原始数据在
[`benchmark-results-opt5.json`](../out/tex-web/benchmark-results-opt5.json)
（ignored 的 `out/tex-web/` 下）。

### 优化前基线（供对比）

本轮开始前同一脚本测得 Rust release 中位数 **28.468 s**、TeX Live 0.941 s
（Rust 约慢 30.3×）。主要瓶颈依次是：每行 flush stdout、输出文件无缓冲、
`TextFile` 按值 clone 复制整个输入缓冲、首次 TFM 查询扫描整个 TeX Live 字体树
（约 4.15 s）、以及为每个简单语句单独分派的 CFG 状态机。修复后逐阶段降到
5.285 s → 1.189 s → 0.795 s；完整的全目标（POOLtype/TANGLE/WEAVE/TeX）对比、
根因和基准方法见 [`notes/performance.md`](../../notes/performance.md)。上述
5.285/1.189/0.795/0.339/0.300 s 是该文档中逐轮的历史阶段；第五轮后当前值为
0.278 s（`notes/performance.md` 第 11 节）。

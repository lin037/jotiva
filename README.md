<p align="center">
  <img src="src/assets/jot.svg" alt="Jotiva" width="76" height="76">
</p>
<h1 align="center">Jotiva</h1>
<p align="center"><strong>在工作窗口旁随手记，打开本地 Markdown 继续写</strong></p>
<p align="center">免费、开源的跨平台桌面 Markdown 笔记与写作软件（macOS · Windows · Linux）</p>
<p align="center">
  <a href="https://lin037.github.io/jotiva/"><strong>官网</strong></a> ·
  <a href="https://github.com/lin037/jotiva/releases/latest"><strong>下载安装</strong></a> ·
  <a href="docs/HelloJotiva.md">示例笔记</a> ·
  <a href="docs/user-guide.md">使用手册</a> ·
  <a href="docs/shortcuts.md">快捷键</a> ·
  <a href="docs/themes.md">主题定制</a> ·
  <a href="README.en.md">English</a>
</p>
<p align="center">
  <a href="docs/user-guide.md#安装"><img src="https://img.shields.io/badge/macOS-14%2B-343940?logo=apple&amp;logoColor=white" alt="macOS 14+"></a>
  <a href="docs/user-guide.md#安装"><img src="https://img.shields.io/badge/Windows-x64-2B579A" alt="Windows x64"></a>
  <a href="docs/user-guide.md#安装"><img src="https://img.shields.io/badge/Linux-x86__64-83561B?logo=linux&amp;logoColor=white" alt="Linux x86_64"></a>
  <a href="https://github.com/lin037/jotiva/actions/workflows/ci.yml"><img src="https://github.com/lin037/jotiva/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://v2.tauri.app/"><img src="https://img.shields.io/badge/Tauri-2-14788A?logo=tauri&amp;logoColor=white" alt="Tauri 2"></a>
  <a href="https://rust-lang.org/"><img src="https://img.shields.io/badge/Rust-B5411A?logo=rust&amp;logoColor=white" alt="Rust"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-426c5a" alt="MIT 许可证"></a>
</p>

<p align="center">
  <a href="docs/assets/screenshots/macos-themes-zh.webp"><img src="docs/assets/screenshots/macos-themes-zh.webp" alt="macOS 上的 HelloJotiva.md。左上蓝晒浅色展示表格，右上墨与钢深色展示代码，下方默认浅色展示流程图，右下是 Material 深色待办便签。" width="960"></a>
</p>

## 编辑器性能

| 正文首次显示 | 首次输入可见 | 首次保存完成 |
| :---: | :---: | :---: |
| **17.9 ms** | **50.1 ms** | **138.6 ms** |

用**约 1 MiB 的 Markdown 文档**测试编辑器。三项都从打开文档时开始计时，不含应用启动。首次保存以浏览器完成文件写入为准。

Apple M3 · Chrome 158 · 预热 1 次后取 5 次中位数 · [原始数据（2026-12-12）](website/data/first-edit-2026-12-12.json) · [测试方法](https://github.com/lin037/jot-md-engine/blob/main/benchmarks/README.zh-CN.md)

## 平台支持与快速开始

| 平台 | 支持版本与窗口挂载说明 |
| --- | --- |
| **macOS** | macOS 14+（Universal 通用版，支持 Apple 芯片与 Intel）。在「设置 → 窗口关联」授权辅助功能权限后即可挂载便签。 |
| **Windows** | Windows x64（需 Microsoft Edge WebView2）。支持从列表选择目标窗口，或直接把文档拖到目标窗口上挂载。 |
| **Linux** | Linux x86_64。在兼容 EWMH 的 X11 会话中支持窗口挂载；原生 Wayland 会话可使用独立便签与主窗口。 |

1. 从 [最新正式版](https://github.com/lin037/jotiva/releases/latest) 下载对应系统的安装包，安装步骤见[使用手册](docs/user-guide.md#安装)。
2. 下载并解压[随版本发布的示例包](https://github.com/lin037/jotiva/releases/latest/download/HelloJotiva.zip)，在 Jotiva 打开 `docs/HelloJotiva.md`。截图中的[示例笔记](docs/HelloJotiva.md)和[待办便签](docs/assets/hello-jotiva/明日.md)可在仓库中查看。

下文介绍当前源码中的功能。安装包可用功能以对应的发布说明为准。

## 产品演示（1 分 14 秒）

[![播放 Jotiva 产品演示 · 让书写跟上思考](docs/assets/films/jotiva.png)](https://lin037.github.io/jotiva/watch/)

[播放横屏版 · 16:9](https://lin037.github.io/jotiva/watch/) · [播放竖屏版 · 9:16](https://lin037.github.io/jotiva/watch/portrait/) · [素材署名](docs/assets/films/CREDITS.md)

## 主要功能

### 1. 便签速记

在当前窗口按 `Option+Shift+Space`（macOS）或 `Alt+Shift+Space`（Windows / X11）新建贴靠便签。按 `Ctrl+Shift+Space` 新建独立便签。Wayland 下可从托盘菜单新建。

- **登录后在后台启动**。在[启动与托盘](docs/user-guide.md#启动与托盘)中开启登录自启动，也可以为「打开工作区」设置全局快捷键。
- **随窗显隐**。未置顶的便签在切走时隐藏，切回原窗口时重新出现。移动原窗口时，便签保留在屏幕上的原位置。同一窗口可以挂多张便签。按 `Esc` 折叠便签，点图钉跨窗口置顶。
- **从便签找回当时的窗口**：按 `⌘K` / `Ctrl+K` 查找，可切换「全部」「便签」「工作区」。选中一张已挂载便签，Jotiva 会直接带你回到它绑定的那个窗口；原窗口关闭后，可在「窗口便签 → 未打开的应用」里找回便签。
- **把便签用到正文里**。选「在主窗口编辑」可继续写同一份文件。要把便签插入另一篇文档，按 `⇧⌘Y` / `Ctrl+Shift+Y` 打开「素材便签」，选中后按回车。

### 2. AI 智能归档与本地工作区

Jotiva 直接读写本机硬盘上的 `.md`、`.markdown` 和 `.txt` 文件，并把「常驻项目（工作区）」和「临时速记（归档）」分开管理：

- **先记下来，再整理归档**。新便签保存在「归档 → 未归档」。AI 智能归档默认关闭。启用后，可为指定文件夹填写用途说明，再按建议确认是否移动。Jotiva Cascade 下载后可离线使用，也可配置在线服务。
- **工作区与本地文件**。把文件夹拖入工作区即可编辑原文件。移除工作区文件夹只会移除侧栏入口。UTF-8 的 TXT 文件默认按纯文本打开，可单独设置 [Markdown 和 TXT 的默认打开方式](docs/user-guide.md#默认打开方式与-txt)。
- **多窗口编辑与冲突处理**。同一文件不同位置的修改会尝试自动合并；遇到无法合并的改动时，可选择「另存副本并重新加载」。

### 3. 键盘操作

- **写完回到原窗口**。在贴靠便签里写完后，按 `⇧⌘R`（macOS）或 `Ctrl+Shift+R`（Windows / Linux），焦点立刻回到原工作窗口，继续在浏览器或 IDE 里操作。
- **在编辑区和侧栏之间切换**。按 `F6` 循环切换焦点，也可直接聚焦正文、工作区或归档。macOS 用 `Option+1` / `Option+2` / `Option+3`，Windows / Linux 用 `Alt+1` / `Alt+2` / `Alt+3`。
- **按键随手打开内置终端**：需要预览博客或跑脚本时，按 `` Ctrl+Shift+` `` 直接在当前文档所在目录呼出终端，切换文档不断连；自动化脚本还能通过环境变量 `JOTIVA_INBOX_DIR` 把生成的 Markdown 直接送进「未归档」。
- **命令面板与自由改键**：按 `⌘⇧P` / `Ctrl+Shift+P` 打开命令面板，常用快捷键均可在「设置 → 快捷键」中按个人习惯改键。

### 4. Markdown 即时预览

不管是小便签还是主窗口，底层都采用同一套自研编辑器：由 CodeMirror 处理输入与撤销，由 Rust/Wasm 引擎在后台线程做增量解析。

- **干净的原位编辑（Live Preview）**：不用开左右分栏。只有光标移进的段落才展开 Markdown 标记，移开立刻恢复排版；直接点击表格改单元格、勾选方框完成待办。想看完整源码时，按 `⌘/` 或 `Ctrl+/` 一键切换。
- **公式、图表与大纲**。支持行内和块级 LaTeX 公式、代码块自动换行、章节折叠与大纲跳转。Mermaid 流程图、时序图和甘特图跟随明暗主题，流程图可按正文宽度自动折行。
- **预览标签与独立窗口**。单击文件时复用预览标签，双击或开始编辑即可保留。右键选择「在新窗口打开」，可以并排对照两篇文档。
- **长文编辑**。编辑器优先更新当前视口，切换标签时保留阅读位置、选区和撤销历史。可开启打字机模式，让输入时的光标跟随到编辑区中部附近。
- **表格列宽**。拖动表头分隔线，或选中分隔线后按左右方向键调整。[列宽设置](docs/user-guide.md#表格列宽)保存在本机。
- **文档导出**。导出 [PDF 或分页 PNG](docs/user-guide.md#导出-pdf-与图片) 前可逐页预览。长图 PNG 可单独设置宽度和倍率。安装 Pandoc 官方发行版后，还可导出 [Word 文档和 LaTeX 工程](docs/user-guide.md#导出-word-与-latex)。

### 5. 按目录管理图片

不同文档对图片的存放要求往往不同。Jotiva 支持为不同文件夹单独设置图片规则，子目录自动继承最近一层上级目录的配置：

- **跟随文档（默认）**：粘贴截图或插入图片时，自动存进文档旁的相对子目录（如 `_assets` 或按文档名建子目录），移动文档时带着目录一起走即可。
- **固定共用目录**：适合博客或大型工程，把所有图片集中存到指定目录（如 `../assets`），自动生成相对路径引用。
- **HTTP 图床上传**：粘贴图片时自动上传到你的图床或自定义接口，直接插入返回的在线链接。
- **自动体积优化**：本地存图支持同名自动编号，并可开启静态 PNG / JPEG 自动压缩，不改变分辨率（仅在体积更小时采用，动图保持原样）。

---

## 主题与排版

切换主题时会保留个人排版设置。正文可以使用本机字体，也可以[导入 TTF 或 OTF 字体](docs/user-guide.md#选择和导入正文字体)，仅在 Jotiva 内使用。

- **可分享的 `.css` 主题**：内置**默认**、**墨与钢**、**Material** 与**蓝晒**四套明暗主题，也支持导入单文件 `.css` 主题；同名重新导入即可热更新，所有打开的窗口与终端即时换色。
- **个人排版**。可调整基础字号、正文字体、H1–H6 标题比例、横线稿纸与强调色。全局 CSS 微调也会跨主题保留。

---

## 参与贡献与许可证

从源码构建或参与开发，可先看以下文档。

- [开发者指南](docs/developer-guide.md) · [架构导航](ARCHITECTURE.md) · [架构与设计说明](docs/architecture.md) · [测试与发布验证](docs/verification.md) · [贡献指南](CONTRIBUTING.md)
- 如果 Jotiva 对你的日常记录或写作有帮助，欢迎点亮右上角的 **Star**，也欢迎到 [GitHub Discussions](https://github.com/lin037/jotiva/discussions) 交流，或在 [Issues](https://github.com/lin037/jotiva/issues/new/choose) 反馈问题。

Jotiva 基于 [MIT 许可证](LICENSE) 开源。

<p align="center">
  <img src="src/assets/jot.svg" alt="Jotiva" width="76" height="76">
</p>
<h1 align="center">Jotiva</h1>
<p align="center"><strong>在工作窗口旁随手记，打开本地 Markdown 继续写</strong></p>
<p align="center">免费、开源的跨平台桌面 Markdown 笔记与写作软件（macOS · Windows · Linux）</p>
<p align="center">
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
  <img src="docs/assets/screenshots/macos-themes.webp" alt="macOS 上的 Jotiva 英文界面，展示默认浅色、墨与钢浅色、蓝晒深色和一张窗口便签" width="960">
</p>

## 平台支持与快速开始

| 平台 | 支持版本与窗口挂载说明 |
| --- | --- |
| **macOS** | macOS 14+（Universal 通用版，支持 Apple 芯片与 Intel）。在「设置 → 窗口关联」授权辅助功能权限后即可挂载便签。 |
| **Windows** | Windows x64（需 Microsoft Edge WebView2）。支持从列表选择目标窗口，或直接把文档拖到目标窗口上挂载。 |
| **Linux** | Linux x86_64。在兼容 EWMH 的 X11 会话中支持窗口挂载；原生 Wayland 会话可使用独立便签与主窗口。 |

1. 从 [最新正式版](https://github.com/lin037/jotiva/releases/latest) 下载对应系统的安装包，安装步骤见[使用手册](docs/user-guide.md#安装)。
2. 下载并解压 [HelloJotiva.zip](https://github.com/lin037/jotiva/releases/latest/download/HelloJotiva.zip)，在 Jotiva 打开中文示例 `docs/HelloJotiva.md`，试试表格、待办和配图。也可以[先在 GitHub 预览](docs/HelloJotiva.md)。

下文介绍当前源码中的功能。安装包可用功能以对应的发布说明为准。

## 产品演示（2 分 06 秒）

https://github.com/user-attachments/assets/ea493f74-81ef-4c1c-a88b-c0b335f949dd

<sub>素材署名：[Gymnopédie No. 1](https://incompetech.com/music/royalty-free/index.html?Search=Search&isrc=USUAN1100787)（Erik Satie 作曲、Kevin MacLeod 演奏，有剪辑及混音），Boat Under The Bridge（Hendrick Tomas，调色及裁剪），均按原片署名标注为 [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)。音效来自 [Kenney](https://kenney.nl/assets/interface-sounds) 和 Joseph Sardin（BigSoundBank）。</sub>

## 主要功能

### 1. 便签速记

在要参考的窗口按 `Option+Shift+Space`（macOS）或 `Alt+Shift+Space`（Windows / Linux）新建贴靠便签，或按 `Ctrl+Shift+Space` 新建全局便签。

- **登录后在托盘待命**。开启[登录自启动](docs/user-guide.md#启动与托盘)后，Jotiva 等你打开工作区或使用快捷键时再创建相应窗口。

- **跟窗显隐，不挡视线**：同一软件的不同窗口可以挂不同便签，一个窗口也能挂多张。切到别处时，未置顶的便签自动藏起；切回原窗口时自动现身。按 `Esc` 可折叠成一行摘要，点图钉可跨窗置顶；侧栏里的已有文档也能直接挂到窗口旁对照看。
- **从便签找回当时的窗口**：按 `⌘K` / `Ctrl+K` 查找，可切换「全部」「便签」「工作区」。选中一张已挂载便签，Jotiva 会直接带你回到它绑定的那个窗口；原窗口关闭后，可在「窗口便签 → 未打开的应用」里找回便签。
- **在主窗口续写**。在便签菜单选「在主窗口编辑」，继续写同一个 Markdown 文件。

### 2. AI 智能归档与本地工作区

Jotiva 直接读写本机硬盘上的 `.md`、`.markdown` 和 `.txt` 文件，并把「常驻项目（工作区）」和「临时速记（归档）」分开管理：

- **先记下来，再整理归档**。新便签保存在「归档 → 未归档」。AI 智能归档默认关闭。启用后，可为指定文件夹填写用途说明，再按建议确认是否移动。Jotiva Cascade 下载后可离线使用，也可配置在线服务。
- **用现有的文件夹开始**。把代码库、博客或笔记目录添加到「工作区」，即可直接编辑磁盘上的文件。从工作区移除目录只会移除侧栏入口。
- **多窗口编辑与冲突处理**。同一文件不同位置的修改会尝试自动合并；遇到无法合并的改动时，可选择「另存副本并重新加载」。

### 3. 键盘操作

- **写完回到原窗口**。在贴靠便签里写完后，按 `⇧⌘R`（macOS）或 `Ctrl+Shift+R`（Windows / Linux），焦点立刻回到原工作窗口，继续在浏览器或 IDE 里操作。
- **在编辑区和侧栏之间切换**。按 `F6` 循环切换焦点，也可直接聚焦正文、工作区或归档。macOS 用 `Option+1` / `Option+2` / `Option+3`，Windows / Linux 用 `Alt+1` / `Alt+2` / `Alt+3`。
- **按键随手打开内置终端**：需要预览博客或跑脚本时，按 `` Ctrl+Shift+` `` 直接在当前文档所在目录呼出终端，切换文档不断连；自动化脚本还能通过环境变量 `JOTIVA_INBOX_DIR` 把生成的 Markdown 直接送进「未归档」。
- **命令面板与自由改键**：按 `⌘⇧P` / `Ctrl+Shift+P` 打开命令面板，常用快捷键均可在「设置 → 快捷键」中按个人习惯改键。

### 4. Markdown 即时预览

不管是小便签还是主窗口，底层都采用同一套自研编辑器：由 CodeMirror 处理输入与撤销，由 Rust/Wasm 引擎在后台线程做增量解析。

- **干净的原位编辑（Live Preview）**：不用开左右分栏。只有光标移进的段落才展开 Markdown 标记，移开立刻恢复排版；直接点击表格改单元格、勾选方框完成待办。想看完整源码时，按 `⌘/` 或 `Ctrl+/` 一键切换。
- **完整支持技术写作**：原生支持行内与块级 LaTeX 数学公式、代码块（可切自动换行或横向滚动）、自动跟随浅/深色主题换色的 Mermaid 图表（流程图、时序图、甘特图等）、章节折叠与右侧文档大纲。
- **长文编辑**。编辑器优先更新当前视口，切换标签时保留阅读位置、选区和撤销历史。可开启打字机模式，让输入时的光标跟随到编辑区中部附近。
- **文档导出**。通过「文件 → 导出…」预览实际分页并导出 PDF、分页 PNG 或长图 PNG。安装 Pandoc 后可导出 Word 和 LaTeX 工程。 [查看导出说明](docs/user-guide.md#导出-pdf-与图片)

### 5. 按目录管理图片

不同文档对图片的存放要求往往不同。Jotiva 支持为不同文件夹单独设置图片规则，子目录自动继承最近一层上级目录的配置：

- **跟随文档（默认）**：粘贴截图或插入图片时，自动存进文档旁的相对子目录（如 `_assets` 或按文档名建子目录），移动文档时带着目录一起走即可。
- **固定共用目录**：适合博客或大型工程，把所有图片集中存到指定目录（如 `../assets`），自动生成相对路径引用。
- **HTTP 图床上传**：粘贴图片时自动上传到你的图床或自定义接口，直接插入返回的在线链接。
- **自动体积优化**：本地存图支持同名自动编号，并可开启静态 PNG / JPEG 自动压缩，不改变分辨率（仅在体积更小时采用，动图保持原样）。

---

## 主题定制与个人排版解耦

换主题时，最怕把调好的字号和行距冲掉。Jotiva 把「主题配色」与「个人排版习惯」分开保存：

- **可分享的 `.css` 主题**：内置**默认**、**墨与钢**、**Material** 与**蓝晒**四套明暗主题，也支持导入单文件 `.css` 主题；同名重新导入即可热更新，所有打开的窗口与终端即时换色。
- **排版习惯跨主题保留**：基础字号、正文字体、H1–H6 标题比例、横线稿纸、强调色以及「全局样式微调（Custom CSS）」独立保存，怎么换主题都不影响你的阅读习惯。

---

## 参与贡献与许可证

从源码构建或参与开发，可先看以下文档。

- [开发者指南](docs/developer-guide.md) · [架构导航](ARCHITECTURE.md) · [架构与设计说明](docs/architecture.md) · [测试与发布验证](docs/verification.md) · [贡献指南](CONTRIBUTING.md)
- 如果 Jotiva 对你的日常记录或写作有帮助，欢迎点亮右上角的 **Star**，也欢迎到 [GitHub Discussions](https://github.com/lin037/jotiva/discussions) 交流，或在 [Issues](https://github.com/lin037/jotiva/issues/new/choose) 反馈问题。

Jotiva 基于 [MIT 许可证](LICENSE) 开源。

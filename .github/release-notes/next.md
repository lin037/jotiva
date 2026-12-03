Jotiva 现在可以在本机推荐归档目录，也可以把 Markdown 全文导出为 PDF、分页图片或长图。本版还改进了随窗便签、文件恢复和工作区操作，并将编辑器升级到 `@jot-md/editor 0.5.1`。

## 新功能

- **本地智能归档**。在「设置 → AI 智能归档 → 本地模型」下载 Jotiva Cascade，启用归档并保存，即可在本机使用。设置中也可检查更新或移除模型。
- **文档导出**。从「文件 → 导出…」或文件和标签的右键菜单进入，预览纸张、方向和分栏，导出全文为 PDF、分页 PNG 或长图 PNG。
- **后台导出任务**。可从窗口底部查看各项进度、取消或重试，完成后可直接打开文件或查看保存位置。
- **全局速记与随窗速记**。按 `Ctrl+Shift+Space` 新建全局便签。要贴靠到当前窗口，macOS 按 `Option+Shift+Space`，Windows / Linux 按 `Alt+Shift+Space`。
- **素材便签栏**。在主编辑器按 `⌘⇧Y`（macOS）或 `Ctrl+Shift+Y`（Windows / Linux）打开，按来源筛选或搜索，再用回车或拖拽把内容插入正文。
- **复制文件到目标目录**。把 Markdown 或文本拖入工作区、归档文件夹，或选中文件夹后粘贴，Jotiva 会创建并打开副本，重名时自动编号。
- **恢复缺失文档**。在「归档 → 待恢复」可重新定位原文件，或将保存的正文副本恢复到「未归档」。
- **多套图片上传配置**。全局和各目录可分别选择图床配置，支持 multipart POST 和原始图片 PUT，设置时可预览请求与最终的 Markdown 链接。

## 编辑器升级

- **打字机模式**可在「设置 → 编辑选项 → 编辑器偏好」开启，输入时让光标跟随到编辑区中部附近。
- **即时预览看图器**可按正文顺序浏览图片、缩放、查看原始尺寸并复制图片的 Markdown，点击图片两侧仍可编辑源码。
- **代码与公式源码高亮**会按需加载语言支持并适配浅色和深色主题，行内 HTML 支持 `<br>` 换行和受控的 `<img>` 标签。
- **Mermaid 自适应布局**已用于编辑器和导出，适合折行的长流程图可以随宽度重新排布，超高图可在编辑器中切到概览。
- **链接与表格**支持在正文和单元格内编辑链接，并用 `Cmd/Ctrl+点击` 或 `Cmd/Ctrl+Enter` 打开，同时改善表格选区、方向键导航、列操作和单横杠分隔行识别。
- **标题与文末编辑**可用 `⌘1`–`⌘6`（macOS）或 `Ctrl+1`–`Ctrl+6`（Windows/Linux）设置标题级别，光标会落在标记之后。在文末已闭合的代码块、公式块或 Mermaid 块最后一行按 `↓`，即可继续写正文。
- **长文与滚动**改善大纲跳转、批量替换、列表内图片缩进，以及大型表格和异步图表渲染时的视口稳定性。

[编辑器组件完整变更](https://github.com/lin037/jot-md-engine/compare/v0.4.1...v0.5.1)

## 优化与修复

- **便签布局与抽屉**。保存便签的位置和折叠状态，macOS 重新识别到宿主时可恢复布局，靠右收拢后可逐张切换或还原整组。
- **折叠便签操作**。折叠时也能改名、置顶、打开「更多」和选择挂载目标，展开后保留原来的编辑状态。
- **工作区与查找**。文件树空白处可打开右键菜单，目录可行内新建和改名，统一查找可筛选便签和文档。
- **快捷键与标签页**。可直接按组合键查找已有绑定，标签页可按栏位顺序双向循环，快速切换时优先打开最终选中的文档。Windows / Linux 在「便签」查找中可按 `Ctrl+Alt+1`–`Ctrl+Alt+9` 打开正在使用的便签。
- **在线归档与移动确认**。Jev SystemOne 和 OpenAI Chat 分别保存连接配置，Jotiva 先展示目录建议，确认移动前保存当前编辑。
- **图片与外观**。支持保存和显示本地 SVG，修复工作区相对图片解析，更新应用单色图标，并让 Windows/Linux 标题栏标志可随主题配色或隐藏。
- **大型资料库与文件冲突**。为便签恢复和全文检索增加缓存与索引优化，发生外部修改冲突时可先另存当前编辑，再重载磁盘文件。

## 下载与升级

已使用签名更新渠道的 macOS、Windows 和 Linux AppImage 用户可在「设置 → 软件更新」检查更新。也可从此页的 **Assets** 下载对应平台的安装包，Linux DEB 用户请在这里获取新版 `.deb`。

[使用手册](https://github.com/lin037/jotiva/blob/main/docs/user-guide.md) · [快捷键参考](https://github.com/lin037/jotiva/blob/main/docs/shortcuts.md) · [反馈问题](https://github.com/lin037/jotiva/issues/new/choose)

---

## English

Jotiva can now suggest archive folders entirely on your device and export full Markdown documents as PDFs, paginated images, or a single long image. This release also improves quick notes, document recovery, and workspace navigation, and upgrades the editor to `@jot-md/editor 0.5.1`.

### New features

- **Local AI Filing**. Download Jotiva Cascade under **Settings → AI Filing → Local model**, enable filing, and save to get folder suggestions offline. You can also check for updates or remove the model there.
- **Document export**. Open **File → Export…** or use the file or tab context menu to preview paper size, orientation, and columns, then export the full document as a PDF, paginated PNGs, or one long PNG.
- **Background export jobs**. Check progress, cancel or retry a job, and open the result or reveal it in your file manager from the bottom of the window.
- **Global and window-attached quick notes**. Press `Ctrl+Shift+Space` to create a global note. To attach a note to the current window, use `Option+Shift+Space` on macOS or `Alt+Shift+Space` on Windows / Linux.
- **Reference notes**. Press `Cmd+Shift+Y` on macOS or `Ctrl+Shift+Y` on Windows / Linux to open the panel, search or filter by source, then press Enter or drag a note to insert it.
- **Copy files into a folder**. Drop Markdown or text files onto a workspace or archive folder, or select the folder and paste. Jotiva opens the copies and numbers duplicate filenames.
- **Recover missing documents**. Use the recovery section under **Archive** to locate the original file or restore a saved copy to **Unfiled**.
- **Multiple image upload profiles**. Choose different profiles globally or by folder, use multipart POST or raw image PUT, and preview requests and Markdown links while configuring them.

### Editor updates

- **Typewriter mode** keeps the caret near the middle of the editor as you type and can be enabled in **Settings → Editor**.
- **The Live Preview image viewer** browses images in document order, zooms or displays them at their original size, and copies image Markdown. Clicking either boundary of an image still reveals its source.
- **Code and LaTeX source highlighting** adapts to light and dark themes, and inline HTML supports `<br>` line breaks and controlled `<img>` tags.
- **Adaptive Mermaid layouts** work in the editor and export renderer. Eligible flowcharts can wrap to fit the available width, and tall diagrams have an overview in the editor.
- **Links and tables** support editing links within cells and opening them with `Cmd/Ctrl+Click` or `Cmd/Ctrl+Enter`, with improved selection, arrow-key navigation, column operations, and single-hyphen delimiter rows.
- **Heading shortcuts and block navigation**. Set heading levels with `Cmd+1`–`Cmd+6` on macOS or `Ctrl+1`–`Ctrl+6` on Windows/Linux. The caret lands after the heading marker. Press `↓` from the last line of a closed code, math, or Mermaid block to continue writing.
- **Long documents** benefit from more stable outline jumps and scrolling, faster bulk replacement, corrected image indentation in lists, and steadier rendering for large tables and diagrams.

[Full editor changes](https://github.com/lin037/jot-md-engine/compare/v0.4.1...v0.5.1)

### Improvements and fixes

- **Quick note layouts and the dock** preserve positions and folded states and let you switch between docked notes or restore the whole group. On macOS, layouts can also return when Jotiva recognizes a host window again.
- **Folded notes** can be renamed, pinned, attached, or opened in the More menu while retaining their editor state.
- **Workspace and search** add a context menu to empty areas of the file tree, inline folder creation and renaming, and unified search filters for notes and documents.
- **Shortcuts and tabs** let you find bindings by pressing a key combination and cycle tabs in display order, with rapid switches opening the final selection. On Windows / Linux, use `Ctrl+Alt+1`–`Ctrl+Alt+9` to open active notes from the Notes search tab.
- **Online filing and confirmation** keep Jev SystemOne and OpenAI Chat settings separate, show a folder suggestion, and save current edits before a confirmed move.
- **Images and appearance** add local SVG support, fix relative image paths, update the app icon, and let Windows and Linux themes style or hide the title-bar mark.
- **Large libraries and file conflicts** benefit from cached note restoration and search indexes. When an external edit conflicts with yours, you can save a copy before reloading the file from disk.

### Downloads and upgrading

On macOS, Windows, and Linux AppImage installations configured for signed updates, check **Settings → Software updates**. You can also download your platform’s installer under **Assets** below. Linux DEB users can download the new `.deb` there.

[User Guide](https://github.com/lin037/jotiva/blob/main/docs/en/user-guide.md) · [Shortcuts](https://github.com/lin037/jotiva/blob/main/docs/en/shortcuts.md) · [Report an issue](https://github.com/lin037/jotiva/issues/new/choose)

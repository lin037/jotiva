# Jotiva 架构与实现说明

[开发者指南](developer-guide.md) · [测试与发布](verification.md) · [English](en/architecture.md)

本文档概括 Jotiva 的跨平台边界、编辑器与窗口调度模型、防冲突保存机制以及 Jev 归档协议，供贡献者快速建立全局认知。

---

## 1. 桌面平台边界

Jotiva 将**文档实体（文档 ID）**与**系统窗口句柄**彻底解耦：即使宿主应用窗口关闭，对应便签依然保留完整身份与正文，可以重新挂载到其他窗口，或在主窗口、独立文档窗口中打开同一份文件。

业务层统一通过 `src-tauri/src/platform/contract.rs` 中的 `HostBackend`、`FileManager` 等抽象与系统交互，平台差异收敛在 `src-tauri/src/platform/{macos,windows,linux}/` 与共用的 `platform/tauri_std/` 中：

| 能力 | macOS | Windows | Linux |
| --- | --- | --- | --- |
| **窗口与 WebView** | AppKit 标题栏，主窗叠加系统红绿灯 | 自绘标题栏与控制按钮、WebView2 | 自绘标题栏、WebKitGTK |
| **浮窗与宿主追踪** | `NSPanel`、Spaces、Accessibility（能明确识别宿主窗口时可跨重启恢复挂载） | Win32 枚举、前景与关闭监听（运行期内关联） | X11/EWMH 枚举与事件监听；原生 Wayland 仅使用独立便签 |
| **文件管理器定位** | Finder 选中目标文件 | Windows Shell 定位并选中 | Tauri opener 调用桌面文件管理服务 |
| **原子文件替换** | Darwin 文件交换 | `ReplaceFileW` | Linux `renameat2` |
| **密钥与凭据存储** | macOS 钥匙串 | Windows 凭据管理器 | Secret Service（配合 `secret-tool` 与 `zenity`） |

---

## 2. 窗口调度与编辑器生命周期

- **单入口多视图**：`src/main.ts` 通过 Tauri 窗口标签载入主窗口（`main`）、设置（`settings`）、共用便签浮窗（`quick`）、独立便签浮窗（`quick-<id>`）、独立文档窗口（`document-<id>`）和贴靠目标选择器（`attach-<id>-<owner>`）。查找和便签抽屉复用便签浮窗的 WebView，主窗口搜索使用标题栏内的下拉面板。两处共用「全部」「便签」「工作区」筛选，正在使用的状态由便签窗口提供。
- **低内存与快切标签**：主窗口同一时间仅运行当前激活标签的编辑器实例与 Worker；切走标签前先冲刷待保存内容，并保留撤销历史、选区、滚动位置与编辑模式（即时预览 / 源码）。每个独立文档窗口持有独立的编辑会话。
- **时序安全与资源回收**：`desktop/quick_flow.rs` 通过递增的 `epoch` 编号协调速记窗口状态切换，WebView 准备好对应视图后带回同一 `epoch` 确认，丢弃过期响应。同一张便签折叠时保留窗口、标题栏、宽度与屏幕锚点，隐藏正文与状态栏。同一张便签保持折叠时，编辑器、Worker 和撤销历史一直保留。隐藏窗口超过空闲期后可释放 WebView，仍可从菜单栏、系统托盘或已注册的全局热键重新唤起。

---

## 3. 增量解析、保存与防冲突合并

1. **输入先显示，后台增量解析**：用户输入立即反馈在编辑器中，由 `editor.worker.ts` 内的 Rust/Wasm 引擎增量解析并优先投影视口附近内容；停止输入片刻后的延时保存会等待 Worker 确认正文后再提交给后端。
2. **原子写入与冲突保护**：Rust 端通过文档 ID 校验期望修订号与磁盘当前内容，先在同目录写入临时文件再执行原子替换；若元数据提交失败则尝试恢复原文件，并保留原文件的 `CRLF` / `LF` 换行风格。
3. **多窗口同步与冲突恢复**：同一文档在多个窗口打开时，若各窗口修改了互不重叠的区域，前端会尝试自动合并（`document-sync.ts`）；若存在重叠冲突或被外部应用修改，前端提供「**另存编辑并重载**」，将未保存修改安全存至「归档 → 未归档」后再加载磁盘最新版本。

---

## 4. 本地数据布局

应用状态目录由 Tauri 的 `app_data_dir()` 决定（例如 macOS `~/Library/Application Support/io.github.lin037.jot.desktop/`、Windows `%APPDATA%\io.github.lin037.jot.desktop`、Linux `$XDG_DATA_HOME/io.github.lin037.jot.desktop`，未设置 `XDG_DATA_HOME` 时使用 `~/.local/share`）。

| 路径 | 用途 |
| --- | --- |
| `notes/inbox/*.md` | 「未归档」中的 Markdown 文件（新建窗口便签时即创建空文件）。 |
| `notes/recent-files-v1.json` | 最多 256 份无窗口关联的外部文件登记信息，仅保存路径、ID、修订号、更新时间与校验值。超过上限的历史记录重启后可通过重新打开原文件登记。 |
| `notes/<id>.json` | 修订号、标题、路径、来源和正文校验值。正常文档从磁盘读取正文。首次保存待完成或原文件失联时，记录可保留用于恢复的正文。 |
| `notes/window-bindings.json`、`notes/sources.json` | 窗口关联状态与手动登记来源；`notes/closing-sources/` 记录解除中状态以便重启续接。 |
| `note-layouts.json` | 按来源和便签保存折叠状态、位置及当时的屏幕范围，恢复时按当前屏幕换算。 |
| `workspace.json`、`folders.json` | 工作区根目录列表（展开目录时按级懒读取）及归档目录显示名、说明与分类开关。 |
| `appearance.json`、`settings.json` | 当前主题、排版偏好、全局样式微调及快捷键覆写配置。 |
| `themes/` | 导入的 CSS 主题文件。 |
| `filing.json` | AI 归档开关、归档方式和在线服务配置（API 密钥保存在系统凭据库）。 |

大资料库还会在 Tauri 的 `app_cache_dir()/note-records-v1/` 缓存记录页。可以清理该目录，Jotiva 会用原始记录和磁盘文档重建。已登记文件在打开资料库和使用搜索时会与磁盘核对，原文件暂不可读时保留记录，文件重新可读后可继续同步。

启动时按编号记录优先合并外部文件索引。索引和下一可用 ID 原子写入后，仅移除与已知无正文元数据逐字节相符的旧记录。归档、窗口关联、恢复正文和无法识别的记录保留。编辑产生的单独记录在下次启动时合并。移动和删除文件前先还原需要参与回滚的单独记录。

桌面端通过 `surface.table.widthStorage` 接入 IndexedDB，按文档 ID 加载手动调整。最多保留最近修改的 1,024 张表。章节、表头指纹和列数用于匹配。本地联调方式见[开发者指南](developer-guide.md#联调本地编辑器)。正式构建使用锁定的 npm 版 `@jot-md/editor 0.6.0`。

正文不含竖线时跳过列宽读取，后续插入表格仍可保存。导出时，组件的静态渲染器按快照解析同一组键，只读手动比例并按纸张宽度排版。重复表头无法区分或列数不匹配时使用自动布局。

---

## 5. AI 归档交互流程

```mermaid
sequenceDiagram
    actor U as 用户
    participant E as 编辑器
    participant R as Rust 后端
    participant J as 在线服务或本地模型
    U->>E: 点击「AI 智能归档」
    E->>R: 保存正文，提交文档 ID 与修订号
    R->>R: 校验开关、正文与参与分类的目录列表
    R->>J: 将文档摘录与候选目录交给所选分类方式
    J-->>R: 返回一个候选目录或暂无建议
    alt 有匹配目录
        R-->>E: 展示建议目录
        U->>E: 确认移动
        E->>R: 执行归档移动
        R->>R: 校验目标目录，移动磁盘文件并保留文档 ID
    else 无匹配目录
        R-->>E: 提示文档仍在原位置
    end
```

- OpenAI Chat 使用系统提示词和 JSON Schema 约定输出，通过 `choice` 匹配候选目录 ID。默认使用 temperature 0 和 top_p 1。服务明确拒绝某个采样参数时，仅省略该参数。结构化模式可回退到严格工具调用或 JSON 模式，结果使用同一结构校验。Jev SystemOne 发送 `questions.destination` 类型为 `choice` 的问题，并读取 `answers.destination.choice`。两种协议都提供候选目录名称、用途说明和归档偏好，并用 `other` 表示无匹配。系统凭据按协议保存。
- 远程地址强制 HTTPS（仅 `127.0.0.1` 与 `[::1]` 允许 HTTP），不跟随重定向，单次请求超时 25 秒，对超时、连接失败或 502/503/504 会在 750 毫秒后重试一次。相关实现位于 [settings/filing.rs](../src-tauri/src/settings/filing.rs)。
- 本地模型按候选目录读取同层最多三份已有文档的短摘录，跳过当前文档。推理和参考摘录均在本机内存中处理。无推荐时保留原位置，推荐后仍由用户确认移动。
- 模型权重按需安装到 Tauri 的 `app_local_data_dir()/filing-models/`。启用本地模式且已安装模型时，应用会在启动时和之后每六小时检查发布版本。用户确认下载后，应用验证 GitHub 提供的 ZIP SHA-256、模型清单和文件，并试加载新模型后才切换版本。参考 [本地模型发布配置](developer-guide.md#本地归档模型)。

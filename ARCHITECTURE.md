# Jotiva 架构导航

Jotiva 用 Tauri 承载多个 WebView。每个窗口有自己的编辑器和撤销历史，Rust 持有文档身份、磁盘修订号和宿主窗口关联。同一个文档可以同时在主窗、独立文档窗和便签浮窗中打开。

```mermaid
flowchart LR
    V["views · 窗口组装"] --> F["features · 跨窗业务"]
    V --> E["editor · 编辑会话"]
    F --> U["ui · 控件"]
    V --> A["api · 命令与事件"]
    F --> A
    E --> A
    A --> C["commands · Tauri 入口"]
    C --> L["library · 存储线程"]
    C --> D["desktop · 窗口状态"]
    D --> P["platform · 原生适配"]
    C --> N["ai / net · 模型请求"]
    L --> FS["Markdown、元数据、索引"]
```

## 从窗口找到实现

| 窗口 | 生命周期和代码入口 |
| --- | --- |
| `main` | 启动时创建，复用已有窗口。工作区负责标签、文件树、终端及退出确认。标签切换先排队保存当前编辑器，见 `src/views/workspace/navigation.ts`。 |
| `quick` | 热键和宿主激活事件驱动隐藏、摘要、编辑、搜索和靠边抽屉。Rust 发出带 `epoch` 的视图，WebView 完成渲染后回传同一编号，过期确认会被丢弃。见 `desktop/quick_flow.rs` 和 `desktop/dock.rs`。 |
| `document-<id>` | 按文档 ID 复用独立编辑窗口。关闭前等待保存，后端用修订号识别来自另一窗口的并发写入。见 `windows.rs` 和 `src/views/document/`。 |
| `settings` | 按需打开，复用已有窗口并切到请求的设置页。每类设置由 `src/views/settings/` 下的模块管理。 |

`quick-<id>` 复用 quick 视图，可以独立折叠、置顶和回收 WebView。选择宿主时还会创建临时选择窗。宿主关闭与应用退出时，`desktop/layouts.rs` 按稳定来源 ID 保存布局；重启后由平台重新识别宿主，再映射到本次会话的窗口 ID。入口组装见 [startup.rs](src-tauri/src/startup.rs)，窗口标签见 [windows.rs](src-tauri/src/windows.rs)。

## 改一个命令或事件

1. 在领域模块或 `commands/` 声明 Rust 命令，在 `commands/mod.rs` 注册。前端参数名按 Tauri 的 camelCase 规则编码。
2. 同步修改 `src/api/{notes,windows,settings}.ts` 中的签名及调用方。二进制图片请求使用请求体和 headers，文件名、版本及模式单独传递。
3. 广播事件在 `src-tauri/src/events.rs` 和 `src/api/events.ts` 命名并声明载荷。跨窗口通知使用 `onDesktopEvent`，发给指定窗口的消息使用 `onWindowEvent`。需要保证首次投递的命令先登记监听器，再读取 Rust 暂存队列。
4. 共享菜单、笔记列表和文件夹对话框放在 `features/`。原生标题栏及窗口动作放在 `desktop/`，基础控件放在 `ui/`。异步串行队列、过期请求检查与订阅清理位于 `lib/`。

## 状态所有权与锁顺序

- `Library` 的单个工作线程拥有 Notes、Workspace、Folders、Layouts、Filing、Appearance 和 Images。通过 `app.library(|data| ...)` 提交同步事务；返回值拥有自己的数据。移动文件、更新路径索引与保存元数据处于同一事务。具体磁盘失败的恢复策略由 `library/file_actions.rs` 和 `storage.rs` 实现。
- 窗口内存状态归 `Mutex<Desktop>`。同时需要窗口状态与笔记状态时，顺序为 **Desktop → Library**，只在这段交叠范围内计算内存视图。存储事务禁止获取 Desktop、回调窗口线程或嵌套调用 Library。需要写盘的布局先从 Desktop 取快照，释放锁后再保存。
- 窗口显示、通知、系统凭据弹窗和 HTTP 请求在状态操作完成后执行。快捷键设置在主线程串行应用，修改系统注册及持久化期间释放 Settings 锁。终端会话和更新下载有各自的状态所有者。
- 大目录扫描在阻塞任务里执行。归档事务先取得摘录、候选目录和修订号，在发送及重试前校验权限与版本；网络响应返回后还要等用户确认才移动文件。多个窗口同时保存同一版本时，仅一个写入可以成功。

## 扩展原生平台

`platform/contract.rs` 定义七个跨平台 trait。按编译目标选择的 `Native` 必须实现相应签名。新增跨平台能力时，修改契约、三个适配器和调用方，在三个目标上构建。

| 契约 | 管理的能力 |
| --- | --- |
| `HostBackend` | 宿主识别、权限、焦点跟踪和恢复。 |
| `WindowPlatform` | 放置、置顶空间、平铺和关闭原生窗口。 |
| `DesktopIntegration` | Tauri builder、标题栏、剪贴板、文件对话框、坐标和字体。 |
| `ShortcutBackend` | 系统热键注册、撤销和录制。 |
| `FileManager` | 在文件管理器中显示、移动、复制、移入废纸篓及恢复。 |
| `StorageBackend` | 独占重命名、原子替换、文件身份和平台元数据。 |
| `CredentialStore` | 按应用、用途和端点读写操作系统凭据。 |

AppKit 的 C 声明集中在 `platform/macos/ffi.rs`。Windows 和 Linux 共用的 Tauri 行为在 `platform/tauri_std/`。新平台命令的注册和条件编译可参照 `commands/native.rs`。

## 新增一个结构化 AI 工具

在 `src-tauri/src/ai/tasks/` 添加模块并在 `tasks/mod.rs` 声明。下面这个工具提取任务名称。模型可通过函数调用或消息正文返回同一份 JSON。

```rust
use crate::ai::tool::{StructuredMode, arguments, chat_request, define_ai_tool};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Task { title: String }

define_ai_tool!(ExtractTask, "task", Task, |_: &Value| json!({
    "type": "object",
    "properties": { "title": { "type": "string" } },
    "required": ["title"],
    "additionalProperties": false
}));

pub(crate) fn request(text: &str, model: &str, mode: StructuredMode) -> Value {
    chat_request::<ExtractTask>(&json!(model), "提取一项待办", &Value::Null, text, mode)
}

pub(crate) fn result(response: &Value) -> Option<String> {
    let task = arguments::<ExtractTask>(&response["choices"][0]["message"])?;
    if task.title.trim().is_empty() { return None; }
    Some(task.title)
}
```

归档任务是可运行的参考。OpenAI Chat 首选 JSON Schema。服务返回 400、422、501 或仅回复普通文本时，依次尝试工具调用和 JSON 提示词。每次发送前重新校验请求条件，成功解析后按端点和模型在本次运行内记住模式。Chat 返回候选键、短理由和置信度；低置信度时文档留在原目录。Jev 只读取 SystemOne 的 `answers.destination`。其选择题说明在 `systemone_destination.md`，Chat 的系统提示词另存于 `chat_destination.md`。自定义完整端点接收 Chat 消息并返回结构化正文。已有任务见 [filing.rs](src-tauri/src/ai/tasks/filing.rs)。

## 本地验证

| 命令 | 覆盖范围 |
| --- | --- |
| `pnpm build`、`pnpm test:unit` | TypeScript、Vite、模块边界、注册命令与参数名称、事件名称及单文件上限。 |
| `pnpm test:rust` | 当前目标的领域逻辑、保存冲突、布局恢复和存储一致性。 |
| `pnpm test:web` | 通过 Playwright WebKit 操作窗口、编辑器、标签、文件树与模拟 IPC。 |
| `pnpm test:theme`、`pnpm test:shortcuts` | 主题、键位冲突以及实际键盘操作。 |
| `pnpm test:filing` | 合成样本、回环 HTTP、凭据替身、设置与确认流程。此组合包含 macOS Objective-C 探针。 |

测试依赖与平台专用验收见 [开发指南](docs/developer-guide.md) 及 [三端 CI](.github/workflows/ci.yml)。

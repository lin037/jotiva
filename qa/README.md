# QA 目录

日常回归从项目根目录运行 `pnpm test:unit` 和 `pnpm test:web`。后者会先构建前端，再运行文档窗口和界面套件。环境安装、各平台前置条件和单项命令见[验证指南](../docs/verification.md)。

| 目录 | 用途 | 入口或使用方 |
| --- | --- | --- |
| `unit/` | 前端单元测试 | `pnpm test:unit` |
| `web/` | Playwright WebKit 回归，覆盖编辑器、界面、文件树、快捷键与主题 | `pnpm test:web` 运行默认套件，`test:shortcuts`、`test:theme`、`test:capacity` 等命令运行专项 |
| `macos/` | AppKit 原生回放、归档 HTTP 客户端和安装包检查 | CI 运行存储、快捷键和本地归档检查。多屏与空间切换按需运行 `python3 -m qa.macos.window_flows.replay` |
| `linux/` | X11、Wayland 桌面回放和 Debian 安装包文件关联检查 | CI 运行 `smoke.py` 与 `package.py`，发布流程也调用 `package.py` |
| `windows/` | WebView2 桌面回放，以及配套的 PowerShell 输入和资源管理器操作 | 在 Windows 桌面运行 `node qa/windows/smoke.mjs` |
| `probes/` | 供 Windows 和 Linux 烟雾测试注入 WebView 的共用 JavaScript | 由两端的 `smoke` 脚本复制到临时测试包 |
| `integrations/` | 需要外部服务的手动联调 | `pnpm test:filing:live` 调用真实归档接口 |
| `performance/` | 原生桌面性能、资料库搜索索引和编辑器首键采样 | `pnpm test:performance`、`pnpm test:performance:interaction`、`pnpm test:performance:launch`、`pnpm test:performance:search`，详见[测量口径](performance/README.md) |

新增 Web 界面用例时，按功能放入 `web/cases/`，在 `web/ui.py` 选择默认执行或通过参数单独执行。需要访问已构建页面的套件共用 `web/harness.py`，模拟 Tauri 调用的脚本放在 `web/fixtures/`。平台专用的驱动、探针和夹具跟随对应的平台或专项。

macOS 回放和性能测试从 `macos/harness.py` 导入隔离应用的构建与进程管理函数。单独调试时，从项目根目录运行对应的 Python 模块，例如 `python3 -m qa.macos.run --build-only`。

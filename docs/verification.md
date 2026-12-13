# 测试验证与签名发布指南

[开发者指南](developer-guide.md) · [架构说明](architecture.md) · [English](en/verification.md)

本文档面向参与深度回归测试的贡献者与项目维护者，涵盖日常检查、Playwright WebKit 集成套件、三端桌面回放以及正式发布与签名配置。执行以下命令前，请先运行 `pnpm install --frozen-lockfile`。

---

## 1. 基础检查（每次改动）

| 检查项 | 命令 | 覆盖范围 |
| --- | --- | --- |
| 类型与构建 | `pnpm build` | TypeScript 类型检查与 Vite 生产打包。 |
| 前端单测 | `pnpm test:unit` | 强调色对比度、按钮文字与搜索高亮可读性。 |
| Rust 静态检查 | `cargo fmt --check --manifest-path src-tauri/Cargo.toml` 与 `cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | 代码格式与 Clippy 零警告校验。 |
| Rust 行为测试 | `pnpm test:rust` | 文件原子写入、冲突/回滚、迁移、窗口状态与快捷键。 |

Word 和 LaTeX 的补充测试需要 [Pandoc 官方发行版](https://github.com/jgm/pandoc/releases/tag/3.9.0.2)。CI 固定使用 3.9.0.2 并校验 SHA-256。部分 Linux 发行版将数据文件单独存放，沙箱内无法读取 Word 模板。

GitHub Actions 会在 Pull Request 和推送到 `verify/**` 分支时自动运行前端构建、三端 Rust 检查、macOS WebKit 集成测试以及 Ubuntu X11／Wayland 桌面回放。[查看 CI 工作流](https://github.com/lin037/jotiva/actions/workflows/ci.yml)

---

## 2. WebKit 集成测试

首次运行前配置 Python 测试环境与 Playwright WebKit：

```sh
python3 -m venv .venv
source .venv/bin/activate
python3 -m pip install -r qa/web/requirements.txt
python3 -m playwright install webkit
pnpm test:web
```

`pnpm test:web` 会先执行 `pnpm build`，再顺序运行 `test:web:editor` 与 `test:web:ui`。单独运行以下子套件前，请确保已执行过 `pnpm build`（如需指定浏览器可执行文件，可设置 `WEBKIT_EXECUTABLE`）：

`document-windows.py` 与 `ui.py` 默认读取应用的 `dist/`。验证本地组件时，可在临时应用副本中使用本地组件包构建，再给两个命令加上 `--dist /path/to/copy/dist`。这样可以单独跑 `--plain-text-source --export` 和 `--table-widths`，保留当前应用的依赖和构建。

| 命令 | 检查重点 |
| --- | --- |
| `pnpm test:web:editor` | 多窗口合并与冲突保留、标签撤销历史、速记恢复与 Worker 回收（支持拆跑 `python3 qa/web/document-windows.py --sync` / `--history` / `--resume`）。 |
| `python3 qa/web/document-windows.py --first-input` | 默认编辑回归已包含。核对两万行正文在 Worker 就绪前后输入的按键和最终保存全文，无表格样本不打开列宽库。 |
| `python3 qa/web/document-windows.py --tab-soak` | 单独运行 500 次键盘切换，输出两方向的中位数、P95、可见章节、Worker 数和挂载行数。最后主动滚动再往返一次。 |
| `pnpm test:web:ui` | 文件树、窗口选择器、焦点导航，以及辅助功能未授权/撤权/重试流程。 |
| `python3 qa/web/document-windows.py --plain-text-source` | 验证 TXT 列表行末回车只插入换行，切换预览和重开后原文不变。 |
| `python3 qa/web/ui.py --table-widths` | 验证 5,000 行表格的虚拟渲染、拖动联动、重开恢复、缩放、A4/A3 预览比例、重置和重复表头。 |
| `pnpm test:web:visual` | 截图核对标题光标与滚动条外观（需在固定系统、缩放与负载环境下运行）。 |
| `pnpm test:theme` | 主题安装、同名更新、改名，以及全局 CSS 格式化、保存与跨窗口同步。 |
| `pnpm test:shortcuts` | 窗口键位分派、焦点导航、快捷键搜索/录入/保存与恢复默认。 |
| `pnpm test:capacity` | 大目录扫描、文件树分页、多标签与长文滚动性能。 |
| `pnpm test:filing` | 使用本地回环服务校验 Jev 分类、超时、错误、密钥管理与确认移动（无需真实密钥）。 |
| `pnpm test:filing:live` | 可选的真实接口校验：在 `.env` 配置 `JEV_API_KEY` 或 `JEV_API_TOKEN`（自定义端点须设置 `JOT_JEV_ENDPOINT` 与 `JOT_JEV_API_KEY` 两个环境变量）。 |
| `python3 qa/web/document-windows.py --history-compat` | 升级诊断：模拟缺少历史快照接口时已保存正文的切标签兼容性。 |

---

## 3. 原生桌面回放（三端烟雾测试）

### 桌面性能基线

在 macOS 运行 `pnpm test:performance` 测量输入、切换文档、来源分页与保存，每项同时校验操作结果。单项复测可用 `pnpm test:performance --case switch`，将 `switch` 换成 `input`、`source` 或 `save` 即可测量其他路径。[测量口径与基线](../qa/performance/README.md)

运行 `pnpm test:performance:interaction --release --case launch` 测量从进程启动到工作区、首篇正文可操作的时间。`--case burst` 测量密集切换后最终标签的等待，`--case render` 核对长文首行、编辑就绪和首尾跳转时实际进入视口的文本。

### Windows 桌面回放
在已安装 Microsoft Edge 与 WebView2 Runtime 且**桌面未锁屏**的 Windows 环境下，先运行 `pnpm build`，再执行 `node qa/windows/smoke.mjs`。脚本使用隔离配置与 350 行中文 CRLF 测试文件，自动覆盖标签拖拽挂载、长文编辑与快捷键、多窗口同步、宿主关闭解绑以及资源管理器文件选中。

### Linux 桌面回放
Ubuntu 24.04 或 WSL Ubuntu 除基础构建依赖外，需额外安装 `xvfb xauth dbus-x11 openbox xdotool zenity weston thunar fonts-noto-cjk`。运行 `pnpm build` 后执行：

```sh
GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 LIBGL_ALWAYS_SOFTWARE=1 \
  xvfb-run -a dbus-run-session -- python3 qa/linux/smoke.py
WEBKIT_DISABLE_DMABUF_RENDERER=1 LIBGL_ALWAYS_SOFTWARE=1 \
  xvfb-run -a dbus-run-session -- python3 qa/linux/smoke.py --wayland
```

验证 `.deb` 安装包文件关联时，运行 `xvfb-run -a dbus-run-session -- python3 qa/linux/package.py <安装包路径.deb>`。

### macOS 桌面回放
需在**已登录且未锁屏**的 macOS 桌面运行，执行期间请暂停键鼠操作并按系统提示授权测试二进制（共享缓存位于 `qa/.cache/target`）：

| 场景 | 命令 |
| --- | --- |
| 常驻窗口跨应用搜索，校验便签下方的进程与窗口编号 | `python3 -m qa.macos.run --smoke --quick-key u --sticky-host` |
| 日常原生验收 | `pnpm test:macos:smoke`（默认热键冲突时可用 `python3 -m qa.macos.run --smoke --quick-key u`） |
| 登录启动、托盘恢复、按需唤起与主进程 RSS | `pnpm test:performance:login` |
| 磁盘写入、外部冲突与重启恢复 | `pnpm test:macos:storage` |
| 快捷键录制、菜单与全局冲突 | `pnpm test:macos:shortcuts` |
| 拖入或粘贴文件到工作区和归档目录 | `python3 -m qa.macos.folder_import` |
| 仅编译隔离测试包 | `python3 -m qa.macos.run --build-only` |
| 多窗口便签层级与联动 | `python3 -m qa.macos.sibling_windows`（可加 `--main-open`）、`python3 -m qa.macos.window_flows.replay capture documents` |
| 双屏、全屏宿主与空间切换 | `python3 -m qa.macos.window_flows.replay displays fullscreen`、`python3 -m qa.macos.window_flows.replay spaces --space-display 1` |
| 冷/热唤起与 WebView 重建 | `python3 -m qa.macos.run --quick-key u` |

---

## 4. 正式发布、签名与自动更新（维护者）

1. 同步 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock` 中的 `jot` 和 `src-tauri/tauri.conf.json` 的版本号，发布说明放在 `.github/release-notes/vX.Y.Z.md`。在同仓库的一个 PR 中提交代码、测试、版本号和双语说明。完整 CI 通过后合入 `main`，给合并提交打标签 `vX.Y.Z`。发布工作流核对该 PR 的 CI 结果和已测试的 Git 文件树，证据缺失或不匹配时停止。合并和发版不会重复跑完整 CI。
2. 如需先验收签名包，将 `JOTIVA_SIGNED_RELEASE` 设为 `true`，对该标签运行 [Release packages](../.github/workflows/release.yml)，关闭 `publish`。核对源码提交、`SHA256SUMS`、`latest.json` 中各平台的下载地址和签名，以及 `HelloJotiva.zip` 中的示例与配图。
3. 用隔离数据验证全新安装和从上一版升级，重启后核对版本、笔记和偏好设置。将同一批验收过的文件和发布说明上传到 GitHub Release，再检查公开更新渠道。重新勾选 `publish` 运行工作流会重新构建安装包。

### GitHub Actions 签名凭据清单

Tauri 更新签名用于应用内更新。macOS Developer ID 与 Windows 发布者签名分别由 `JOTIVA_MACOS_SIGNED_RELEASE`、`JOTIVA_WINDOWS_SIGNED_RELEASE` 控制，设为 `true` 才启用。只启用 Tauri 更新签名时，macOS 使用本地签名，Windows 使用无发布者签名的安装包。

| 用途 | 仓库 Variables / Secrets 配置 |
| --- | --- |
| **Tauri 更新签名** | Variable `JOTIVA_UPDATER_PUBLIC_KEY`（公钥）；Secrets `TAURI_SIGNING_PRIVATE_KEY`、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`（离线备份私钥，后续版本保持一致）。 |
| **macOS 签名与公证** | Secret `JOTIVA_MAC_CERTIFICATES`（含 Developer ID Application 与 Installer 的 Base64 `.p12`）、`JOTIVA_MAC_CERTIFICATE_PASSWORD`；Variables `APPLE_SIGNING_IDENTITY`、`JOT_INSTALLER_IDENTITY`、`APPLE_TEAM_ID`；Secrets `APPLE_ID`、`APPLE_PASSWORD`（应用专用密码）。 |
| **Windows 代码签名** | Secrets `JOTIVA_WINDOWS_CERTIFICATE`（Base64 PFX）、`JOTIVA_WINDOWS_CERTIFICATE_PASSWORD`；若改用云/硬件签名服务需替换工作流中的导入步骤。 |

> 用同一台 Mac、相同应用标识和安装路径验证原地升级。使用本地签名时，macOS 可能要求重新授权辅助功能。要验证 Developer ID 发布包的授权延续，旧版和新版还需属于同一签名团队。

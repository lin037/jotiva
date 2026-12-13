# Jotiva 官网

[官网](https://lin037.github.io/jotiva/) · [English](README.en.md)

中文版位于 `/jotiva/`，英文版位于 `/jotiva/en/`。两个页面由[同一份模板](page.mjs)生成。编辑器组件的演示站可以在同一 GitHub Pages 账号下独立使用 `/jot-md-engine/` 路径。

## 构建与预览

在 Jotiva 仓库根目录运行以下命令。

```sh
pnpm install --frozen-lockfile
node website/build.mjs
python3 -m http.server 5180 --bind 127.0.0.1 --directory website/dist
```

打开[中文版](http://127.0.0.1:5180/)或[英文版](http://127.0.0.1:5180/en/)。如需验证官网和组件演示站之间的跳转，将两份构建结果分别放在同一站点下的 `jotiva` 和 `jot-md-engine` 目录。页面的规范网址使用 `https://lin037.github.io`。

本地构建只生成静态文件。官网相关改动合入 `main` 后，[发布工作流](../.github/workflows/pages.yml) 会将 `website/dist/` 部署到 GitHub Pages。也可以在 `main` 上手动运行该工作流。服务器需要支持 JavaScript 模块和 WebAssembly。访客无需安装桌面应用即可试用编辑器。

## 编辑器与快捷键体验

网页使用桌面端锁定的 `@jot-md/editor` 版本、独立的 Worker 和随包提供的 WASM。[samples.js](samples.js) 提供六篇示例文档。草稿和撤销记录只保存在当前页面的内存中。刷新或切换语言前，请先点击**保存 .md** 保留副本。

快捷键体验区模拟桌面操作，不会读取已打开的窗口、调用 AI 服务或注册系统快捷键。修改[桌面快捷键](../docs/shortcuts.md)时，请同步检查 [shortcuts.js](shortcuts.js)。

页面根据浏览器提供的系统信息选择快捷键和安装包，无法识别时默认使用 macOS。手动切换系统后，两处会同步更新。只有在体验区已启用并获得焦点时，页面才会处理匹配的按键。也可以点击、轻触或滚动浏览。

## 下载、视频与性能数据

中英文页面从根目录 `package.json` 读取桌面版本号。只有该版本成为 [GitHub 最新发布版](https://github.com/lin037/jotiva/releases/latest) 后才会部署，避免下载链接提前生效。每次发布请对照实际文件核对两种语言下的六个安装包链接。

README 封面打开[横屏播放页](https://lin037.github.io/jotiva/watch/)，也可以单独打开[竖屏播放页](https://lin037.github.io/jotiva/watch/portrait/)。两个页面均使用浏览器原生视频控件。请保留播放页链接，GitHub 的 `?raw=1` 文件链接可能触发下载。

构建时从 `website/assets/` 复制中英文横版，从 `docs/assets/films/` 复制中英文竖版。每个播放页只加载所选影片。四部宣传片都使用虚构的图书交换活动资料。背景图由 `晨曦雪山映湖光.png` 压缩而成。

`data/` 中的快照来自编辑器的首次编辑、静态表格测试和桌面端的 WebKit 标签切换测试。页面上三项主要指标显示中位数，均从编辑器已运行时的同一起点计时，不含应用启动耗时。长文测试使用独立样本。替换快照时，请同时核对测试环境、测试方法和中英文说明。

# WxReader（Rust 复刻版）

基于 **tao + wry** 的微信读书自动阅读器桌面客户端，参照原 Python（PySide6 + cefpython3）项目 `WxReader0` 全量复刻。

## 功能

- 内嵌 WebView 加载微信读书（`https://weread.qq.com`），顶部工具栏 + 底部状态栏。
- 自动阅读：定时节拍驱动页面滚动，选中文本时暂停，滚到底部自动翻章，全书读完提示并触发通知接口。
- 选项设置：滚动速度（1-100）、调节步幅（1-10）、读完通知 GET 接口（含连通性测试）。
- 定时阅读：按每天开始/结束时间自动开启/关闭自动阅读。
- 笔记导出：将阅读笔记保存为本地 Markdown 文件。
- 对话框：帮助、关于、赞助（收款码）。
- 系统托盘：左键激活主窗口，右键菜单「帮助 / 退出」。
- 配置持久化：窗口位置尺寸、最近访问页面、各项设置自动落盘到系统配置目录。

## 技术栈

| 组件 | 说明 |
| --- | --- |
| [tao](https://github.com/tauri-apps/tao) | 跨平台窗口与事件循环 |
| [wry](https://github.com/tauri-apps/wry) | 跨平台 WebView（工具栏条/状态栏条/内容页/按需弹窗多个子 WebView） |
| [tray-icon](https://github.com/tauri-apps/tray-icon) | 系统托盘与右键菜单（muda） |
| [rfd](https://github.com/PolyMeilex/rfd) | 原生文件保存对话框 |
| [serde / serde_json](https://serde.rs) | 配置序列化 |
| [reqwest](https://github.com/seanmonstar/reqwest) | 读完通知 GET 请求 |
| [include_dir](https://crates.io/crates/include_dir) | 编译期将 `resources` 打包进可执行文件 |

## 快捷键

| 按键 | 说明 |
| --- | --- |
| F1 | 打开帮助 |
| F2 | 打开关于 |
| F3 | 打开赞助 |
| F4 | 回到首页 |
| F5 | 刷新页面 |
| F6 | 显示/隐藏工具栏 |
| F8 | 导出笔记 |
| F9 | 切换主题（原版本暂不可用） |
| F10 | 切换自动阅读 |
| F11 | 切换全屏 |
| F12 | 打开选项 |
| `=` / `+` | 加快滚动速度 |
| `-` | 降低滚动速度 |
| Alt+Q | 退出 |

## 构建与运行

```bash
# 开发运行
cargo run

# Release 构建（LTO、strip、opt-level=3）
cargo build --release
```

`resources` 目录在编译期通过 `include_dir` 内嵌进二进制，**发布产物仅需单个 `wxreader.exe`**，无需附带外部资源目录；拷贝到任意位置均可独立运行。

Windows 为主目标平台，代码结构预留跨平台能力；非 Windows 下提示音等平台专属能力留有预留。

## 配置文件

配置存放于系统配置目录下的 `WxReader/WxReader.json`：

- 配置目录：`dirs::config_dir()/WxReader`
- 文件：`WxReader.json`

键名与原 Python 版本保持一致，便于迁移旧配置。

## 目录结构

```
src/
├── main.rs      # 入口，模块声明
├── app.rs       # 主事件循环、多 WebView 管理、状态与动作分发、定时器
├── bridge.rs    # IPC 消息定义、动作枚举、快捷键映射
├── config.rs    # 配置持久化与默认值
├── shell.rs     # 工具栏条、状态栏条、按需弹窗页面的 HTML/CSS/JS
├── reader.rs    # 内容 WebView 封装、注入垫片与脚本
├── tray.rs      # 系统托盘与右键菜单
├── notify.rs    # 通知 GET 请求与提示音
├── assets.rs    # 编译期内嵌资源的读取（图标/HTML/图片/脚本）
└── i18n.rs     # 中文文案包
resources/       # 图标、HTML、收款码、注入脚本等静态资源
```

## 架构说明

- **多个子 WebView 分区**：工具栏条、状态栏条各自为独立窄条子 WebView，只占自身矩形；中间区域由内容页 WebView 独占，直接接收点击与滚动；模态弹窗按需创建、关闭即销毁，平时不遮挡内容页。
- **IPC**：前端通过 `window.ipc.postMessage(JSON)` 上报，Rust 解析为消息枚举后经事件代理回主线程分发；后台定时器线程通过代理发送节拍事件。
- **注入脚本**：初始化脚本由桥接垫片 + 原 `resources/js/inject.js` 组成，垫片把 `updateState / sendAction / savedNotes` 与快捷键上报转发到 Rust IPC。
- **资源内嵌**：图标、SVG、HTML、收款码图片等全部在编译期打包进 exe，运行时不访问外部 `resources` 目录。

## 正文抓取（听读原型）

为后续 AI 听读铺垫：微信读书网页版正文绘制在 Canvas 上、文字不进 DOM。注入脚本包裹 2D 上下文的 `fillText / strokeText`，在文字上屏前截获明文，按基线行距合并段落、清洗零宽字符后经 IPC 回传 Rust 落盘（配置目录 `captured_chapter.txt`）。

- 已验证：对话与叙述段落可正确分段，段内折行合并，零宽字符清除。
- 已知限制：长章完整遍历仍在适配，当前以可视区与已渲染内容为主；遍历的翻页/滚动模型与结束判定需按真实页面进一步校准。

## 说明

- 「主题切换」沿用原版本状态：因官方 API 隐藏，暂不可用。
- 本仓库为原项目的 Rust 技术复刻，功能与交互以原项目为准。

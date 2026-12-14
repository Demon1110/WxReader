# WxReader（Rust 复刻版）

基于 **tao + wry** 的微信读书自动阅读器桌面客户端，参照原 Python（PySide6 + cefpython3）项目 `WxReader0` 全量复刻。

## 功能

- 内嵌 WebView 加载微信读书（`https://weread.qq.com`），顶部工具栏 + 底部状态栏。
- 自动阅读：定时节拍驱动页面滚动，选中文本时暂停，滚到底部自动翻章，全书读完提示并触发通知接口。
- 设置面板：按「阅读设置 / 推送设置 / 高级设置」页签组织。阅读设置含滚动速度、调节步幅、听读语速与定时阅读；推送设置管理读完通知 GET 接口（含连通性测试）；高级设置可编辑节拍、网络地址、本地 API 与 CDP 连接并写回 `config.yaml`。
- 定时阅读：按每天开始/结束时间自动开启/关闭自动阅读。
- 笔记导出：将阅读笔记保存为本地 Markdown 文件。
- 全书导出 EPUB：阅读页点击工具栏下载按钮，抓取章节目录并逐章获取正文，在宿主侧组装为 EPUB 文档落盘；首页仅状态栏提示，不触发导出。封面图由宿主侧下载并内嵌为独立封面页（优先取封面章内嵌图，回退书目封面）；正文内插图不逐章嵌入，空章以占位文本兜底。
- 对话框：帮助、关于、赞助（收款码）。
- 系统托盘：左键激活主窗口，右键菜单「帮助 / 退出」。
- 内置脚本运行时：兼容 Tampermonkey 元数据与 GM API，支持键值存储、样式注入、菜单命令、跨域请求、系统剪贴板写入、资源读取、文件下载、通知与页面 `fetch` 请求/响应拦截（可转发宿主代发绕过 CORS）；远程 `@require`/`@resource` 受开关控制并本地缓存（7 天 TTL），SPA 路由切换自动重新装配；「设置 → 脚本管理」面板按表格列出脚本，支持单条启停、总开关、面板内添加、双击条目编辑、本地导入与日志入口。
- 配置持久化：窗口位置尺寸、最近访问页面、各项设置自动落盘到系统配置目录。

## 技术栈

| 组件 | 说明 |
| --- | --- |
| [tao](https://github.com/tauri-apps/tao) | 跨平台窗口与事件循环 |
| [wry](https://github.com/tauri-apps/wry) | 跨平台 WebView（工具栏条/状态栏条/内容页/按需弹窗多个子 WebView） |
| [tray-icon](https://github.com/tauri-apps/tray-icon) | 系统托盘与右键菜单（muda） |
| [rfd](https://github.com/PolyMeilex/rfd) | 原生文件保存对话框 |
| [serde / serde_json / serde_yaml](https://serde.rs) | 配置与 IPC 序列化 |
| [reqwest](https://github.com/seanmonstar/reqwest) | 读完通知 GET 请求 |
| [include_dir](https://crates.io/crates/include_dir) | 编译期将 `resources` 打包进可执行文件 |
| [tiny_http](https://crates.io/crates/tiny_http) | 本地 HTTP 触发 API 服务 |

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

### 打包发布

Windows 打包脚本封装了 release 构建、产物复制、内嵌资源自检与 SHA256 校验和生成：

```powershell
# 标准打包：输出 dist\WxReader-<版本>-windows-x64.exe 及同名 .sha256
pwsh -File scripts/package-windows.ps1

# 跳过 cargo 构建，直接打包已有 release 产物
pwsh -File scripts/package-windows.ps1 -SkipBuild

# 打包后用 UPX 压缩（体积更小，部分杀软可能误报）
pwsh -File scripts/package-windows.ps1 -Upx

# 覆盖版本号（默认取 Cargo.toml 的 version）
pwsh -File scripts/package-windows.ps1 -Version 0.1.0
```

脚本会在打包前校验关键资源（注入脚本、应用图标、默认示例脚本、关于页）已编入 exe，
并在 `dist\` 下生成同名 `.sha256` 校验和供下载后核对。`dist\` 已加入 `.gitignore`。

Windows 为主目标平台，代码结构预留跨平台能力；非 Windows 下提示音等平台专属能力留有预留。

## 配置文件

运行时数据目录：`dirs::data_local_dir()/WxReader`（Windows 下为 `C:\Users\<用户>\AppData\Local\WxReader`），配置与运行时数据均存放在此，不写入可执行文件运行目录。包含以下文件：

### 全局静态配置 `config.yaml`

可调参的默认值与行为阈值，编译期内嵌一份模板作为兜底；首次启动若配置目录缺失，会自动落盘一份模板。修改后重启生效，缺失或留空的字段回退内置默认。

主要分组：

- `window`：首次启动默认位置/尺寸、窗口最小尺寸。
- `layout`：工具栏、状态栏高度。
- `timing`：自动阅读节拍、定时检查节拍、翻章等待秒数。
- `cdp`：调试端口地址/端口、连接与读取超时、目录展开等待、鼠标点击间隔。
- `api`：本地 HTTP 触发 API 开关、监听地址与端口。
- `reader`：首页与阅读页前缀、默认速度/步幅/语速及各自允许区间。

### 运行时偏好 `WxReader.json`

随使用改动、即时落盘的状态：窗口位置尺寸、最近访问页面、当前速度/步幅/语速、通知接口、定时设置等。键名与原 Python 版本保持一致，便于迁移旧配置。

### 抓取正文 `captured_chapter.txt`

章节接口拦截并解码出的当前章正文，调试落盘文件，同样位于运行时数据目录。

### WebView2 用户数据 `webview/`

浏览器 Cookie、Local Storage、IndexedDB、缓存等由 WebView2 持久化到数据目录下 `webview/EBWebView/`；多个 WebView 共享同一上下文与数据目录。数据目录与 exe 位置解耦，切换 debug/release 或移动 exe 后登录态不再跟随丢失。Cookie 受 WebView2 DPAPI 加密保护，不做文件层跨目录迁移；首次在固定目录启动后需重新登录一次，之后持久记住。

## 目录结构

```
src/
├── main.rs            # 入口：加载全局配置、注入 CDP、启动事件循环
├── app/               # 应用装配与事件处理
│   ├── mod.rs         # 主窗口、多 WebView 装配、事件循环与 IPC 分发
│   ├── action.rs      # 行为方法：自动阅读、听读连读、翻章、弹窗、笔记导出
│   └── layout.rs      # 子 WebView 矩形排布与状态推送
├── core/              # 无界面核心逻辑
│   ├── bridge.rs      # IPC 消息定义、动作枚举、快捷键映射
│   ├── config.rs      # 运行时偏好持久化与默认兜底
│   ├── settings.rs    # 全局 YAML 配置加载与区间钳制
│   ├── i18n.rs        # 中文文案包
│   └── notify.rs      # 通知 GET 请求与提示音
├── web/               # 界面与内嵌资源
│   ├── assets.rs      # 编译期内嵌资源读取（图标/HTML/图片/脚本）
│   ├── reader.rs      # 内容 WebView 封装、注入垫片与脚本
│   ├── shell.rs       # 工具栏条、状态栏条、按需弹窗页面 HTML/CSS/JS
│   └── userscript/    # 内置油猴兼容脚本运行时（元数据/匹配/注册表/存储/装配/网络/资源/远程缓存）
└── platform/          # 平台能力
    ├── cdp.rs         # CDP 调试连接与原生输入事件注入
    ├── clipboard.rs   # Windows 系统剪贴板写入
    ├── http_api.rs    # 本地 HTTP 触发 API 服务与动作路由
    └── tray.rs        # 系统托盘与右键菜单

config/default.yaml    # 全局配置模板（编译期内嵌兜底）
resources/             # 图标、HTML、收款码、注入脚本、示例用户脚本等静态资源
docs/cdp.md           # CDP 调试规范与接口能力说明
docs/api.md           # 本地 HTTP 触发 API 接口文档
docs/userscript-runtime.md  # 脚本运行时改造方案与里程碑
docs/userscript-dev.md      # 第三方用户脚本开发指南
```

## 架构说明

- **多个子 WebView 分区**：工具栏条、状态栏条各自为独立窄条子 WebView，只占自身矩形；中间区域由内容页 WebView 独占，直接接收点击与滚动；模态弹窗按需创建、关闭即销毁，平时不遮挡内容页。
- **IPC**：前端通过 `window.ipc.postMessage(JSON)` 上报，Rust 解析为消息枚举后经事件代理回主线程分发；后台定时器线程通过代理发送节拍事件。
- **注入脚本**：初始化脚本由桥接垫片 + 原 `resources/js/inject.js` 组成，垫片把 `updateState / sendAction / savedNotes` 与快捷键上报转发到 Rust IPC。自动滚动、选中监听、听读跟随等行为仅在阅读页（`/web/reader/**`）生效，首页等其他页面不自动滚动；章节接口拦截在所有页面被动挂载，进入阅读页即可抓取正文。
- **资源内嵌**：图标、SVG、HTML、收款码图片等全部在编译期打包进 exe，运行时不访问外部 `resources` 目录。

## 正文抓取（听读原型）

为后续 AI 听读铺垫：微信读书网页版正文绘制在 Canvas 上、文字不进 DOM。注入脚本包裹 2D 上下文的 `fillText / strokeText`，在文字上屏前截获明文，按基线行距合并段落、清洗零宽字符后经 IPC 回传 Rust 落盘（配置目录 `captured_chapter.txt`）。

- 已验证：对话与叙述段落可正确分段，段内折行合并，零宽字符清除；分段 Canvas 的局部坐标已换算为文档坐标，跨段内容不再交错乱序。
- 模型结论：阅读页为 window（documentElement）长滚动，非分页翻页；正文纯 Canvas 渲染，DOM 内容层只有样式占位、无可读文字。
- 已知限制（真机排查）：当前版本正文解密后未走被拦截的 2D `fillText/strokeText`，拦截只拿到字体测量字符表与视口邻近段落，无法抓全长章；正文由 `/web/book/chapter/e_*` 分片接口下发、需带签名参数，前端解密后存入闭包再绘到 Canvas。要完整取正文，需逆向章节接口请求与前端解密逻辑、在解密出口截获明文，Canvas 拦截路线本身不足以覆盖。

## 说明

- 「主题切换」沿用原版本状态：因官方 API 隐藏，暂不可用。
- 本仓库为原项目的 Rust 技术复刻，功能与交互以原项目为准。

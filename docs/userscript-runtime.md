# 内置油猴兼容脚本运行时改造方案

> 目标：在现有 Rust（tao + wry）桌面应用内部集成一套 Tampermonkey 兼容的**用户脚本运行时**（管理器 + 匹配引擎 + GM API 宿主实现），支持加载并注入第三方 `.user.js` 脚本。内置的自动阅读 / 听读 / 抓取能力保持不变，第三方脚本与之共存。

## 1. 定位与边界

- **不是**把应用功能迁到油猴脚本，而是应用自带一个油猴式脚本容器：用户把第三方脚本放进脚本目录，运行时按 `@match` 匹配页面、在指定时机注入执行，并向脚本提供 `GM_*` 接口。
- **宿主提供能力**：脚本扫描、元数据解析、URL 匹配、执行时机调度、脚本隔离、GM API 实现（持久化存储、跨域请求、样式/元素注入、菜单、剪贴板、资源读取）、错误隔离。
- **保留现状**：现有 `inject.js` 的自动阅读、TTS、正文抓取链路不动；内置脚本最先注入，第三方脚本在其后按规则装配。

## 2. 现状注入链路（集成基础）

当前内容 WebView 在装配时：

1. `WebViewBuilder::with_initialization_script(reader::initialization_script())` 注入桥接垫片（`bridge_shim`）+ 内置 `resources/js/inject.js`；
2. 页面脚本经 `window.ipc.postMessage(JSON)` 回传，Rust 解析为 `IpcMessage` 后投到事件循环统一分发；
3. 配置与运行时数据落在 `%LOCALAPPDATA%\WxReader`（`AppConfig::config_dir()`）；
4. 已有独立控制台脚本 `scripts/chapter-reader.js`，可作为第三方脚本样例与回归基准。

改造点：在第 1 步之后，由脚本运行时把「匹配当前页面」的第三方脚本按 `@run-at` 追加注入，并提供 GM 垫片。

## 3. 总体架构

新增 `web/userscript/` 模块，职责单一、分层清晰：

```
src/web/userscript/
├── manifest.rs    # 元数据头解析：@name/@namespace/@version/@match/@grant/@run-at ...
├── matcher.rs     # URL 匹配：@match 通配、@include glob、@exclude 排除
├── registry.rs    # 脚本注册表：目录扫描、启停状态、元数据、重载
├── store.rs       # 脚本专属键值存储：按 namespace/name 隔离，落盘数据目录
├── gm_api.rs      # 宿主侧 GM API 实现（存储/请求/样式/菜单/剪贴板/资源/信息）
├── runtime.rs     # 按页面 URL + 时机装配注入脚本，生成每脚本独立 GM 垫片
└── mod.rs
```

**注入装配顺序（单页面）**：

```
宿主 GM 垫片（GM_* 绑定）
  → 内置 inject.js（自动阅读 / 听读 / 抓取，保持最先执行）
  → 匹配到的第三方脚本（IIFE 独立作用域，按 @run-at 排时机）
```

## 4. 脚本来源与目录

| 项 | 设计 |
|---|---|
| 脚本目录 | `%LOCALAPPDATA%\WxReader\scripts\`（路径可在 `config.yaml` 覆盖） |
| 扫描规则 | 目录下 `*.user.js`；子目录递归扫描 |
| 内置样例 | 随包附带的示例脚本首次启动拷贝到脚本目录，便于上手与回归 |
| 启停状态 | 注册表持久化（脚本目录下 `registry.json`），记录每脚本启用/禁用、元数据快照 |
| 无元数据脚本 | 默认不执行；配置开关允许「裸 JS」按宽松规则注入（安全保守，默认关） |
| 远程脚本 | 第一版仅本地文件；`@require`/`@resource` 的远程下载默认关闭，需显式开关 |

## 5. 元数据解析（manifest）

解析 `// ==UserScript==` … `// ==/UserScript==` 头块，字段对齐油猴：

| 元数据 | 用途 |
|---|---|
| `@name` `@namespace` `@version` `@description` `@author` | 脚本标识与展示；`namespace/name` 作为存储隔离键 |
| `@match`（可多条） | 标准 URL 匹配模式 `scheme://host/path`，支持 `*` |
| `@include`（可多条） | glob 通配匹配 |
| `@exclude`（可多条） | 排除规则，优先级高于匹配 |
| `@grant`（可多条） | 声明需要的 GM 方法；未声明时给默认安全集 |
| `@run-at` | `document-start` / `document-end` / `document-idle` |
| `@icon` `@resource` | 图标与内嵌资源（data URL） |
| `@require` | 依赖脚本（第一版本地文件；远程受控） |
| `@noframes` | 仅主框架执行，不注入 iframe（第一版可先忽略 iframe） |

解析容错：缺字段用默认值；头块缺失或损坏时脚本标记为不可用并记录原因，不阻断其他脚本加载。

## 6. URL 匹配（matcher）

匹配优先级：`@exclude` 命中 → 不注入；否则 `@match` 或 `@include` 命中 → 注入。

- **@match**：拆分 scheme / host / path 三段，`*` 匹配任意段；支持 `*://*.example.com/*` 形态。
- **@include**：glob，`*` 任意字符、`?` 单字符；兼容油猴常见写法。
- **@exclude**：与上述同规则，命中即排除。
- 单测覆盖：首页 `/`、阅读页 `/web/reader/**`、子路径、域名通配、http/https、排除规则。

## 7. 执行时机（@run-at）

| 时机 | 注入点 | 对应现有逻辑 |
|---|---|---|
| `document-start` | 页面业务脚本之前，尽早安装 | 与现有 `installNetCapture()` 同级；用于拦截/包装原生 API |
| `document-end` | `DOMContentLoaded` 之后 | 页面 DOM 已就绪可操作 |
| `document-idle` | `load` 后空闲阶段 | 非关键增强逻辑 |

- 现有 `window.onload` 挂滚动/选中监听的逻辑保留，归属内置脚本。
- 第三方脚本按各自时机注入；同一时机内按注册表顺序执行。
- SPA 路由切换不刷新页面：运行时监听 URL 变化（`popstate` / `pushState` 包装 / MutationObserver），重新做匹配并触发对应时机脚本。

## 8. GM API 宿主实现对照

GM 方法由宿主 Rust 侧落地，页面侧垫片绑定到脚本作用域。第一版实现范围：

### 8.1 键值存储（落盘脚本目录，按 `namespace/name` 隔离）

| API | 实现 |
|---|---|
| `GM_setValue(key, value)` / `GM_getValue(key, default)` | 写/读脚本专属 JSON；对象自动序列化 |
| `GM_deleteValue(key)` / `GM_listValues()` | 删除键 / 列出全部键 |
| `GM_setValues(obj)` / `GM_getValues(keys)` / `GM_deleteValues(keys)` | 批量读写删 |
| Promise 版 `GM.getValue/setValue/...` | 异步形式封装 |

数据落点：脚本目录 `store/<namespace>/<name>.json`，与注册表分离。

### 8.2 网络请求（宿主绕过 CORS）

| API | 实现 |
|---|---|
| `GM_xmlhttpRequest(details)` | 宿主 `reqwest` 发起请求，支持 method/url/headers/data/cookie/anonymous/timeout/responseType/onload/onerror/onprogress；回调经 IPC 回页面执行 |
| `GM.xmlHttpRequest` / `GM.fetch` | 上述的 Promise / fetch 风格封装 |

限制：请求经宿主进程发出，可携带 Cookie；响应体大小与并发受宿主约束。

### 8.3 样式与元素

| API | 实现 |
|---|---|
| `GM_addStyle(css)` | 向页面注入 `<style>` 节点，返回句柄 |
| `GM_addElement(tag, attrs)` | 页面创建并挂载元素 |

### 8.4 菜单命令

| API | 实现 |
|---|---|
| `GM_registerMenuCommand(text, fn, options)` | 注册到应用脚本菜单 / 脚本面板；回调经 IPC 触发对应脚本函数 |
| `GM_unregisterMenuCommand(id)` | 注销命令 |

### 8.5 剪贴板 / 资源 / 信息

| API | 实现 |
|---|---|
| `GM_setClipboard(text, info)` | 写系统剪贴板，可指定文本类型 |
| `GM_getResourceURL(name)` / `GM_getResourceText(name)` | 读取 `@resource` 内嵌资源为 data URL / 文本 |
| `GM_info` | 只读对象：脚本名、版本、命名空间、描述、宿主与版本等 |

### 8.6 可选（第二期）

- `GM_notification`：对接状态栏提示或系统通知。
- `GM_download`：下载资源到用户选择目录。
- `GM_cookie`：有限 Cookie 读取（按需）。

## 9. 脚本隔离与安全

- **独立作用域**：每个脚本用 IIFE 包裹执行，顶层变量不互相泄漏；脚本访问页面对象经垫片代理（对应油猴 `window` / `unsafeWindow` 边界）。
- **存储隔离**：按 `namespace/name` 分桶，避免跨脚本键冲突。
- **API 白名单**：仅暴露已实现的 GM 方法；脚本不能直接访问宿主文件系统、进程或内部配置。
- **错误隔离**：单脚本执行 `try/catch` 包裹，异常记录到日志/状态栏，不影响内置功能与其他脚本。
- **远程内容**：`@require`/`@resource` 默认仅本地；远程下载需显式开关，避免加载不可信代码。
- **脚本来源信任**：脚本目录位于用户数据目录，普通用户可写；需在文档提示「仅注入可信脚本」。

## 10. 与现有功能的共存关系

- 内置 `inject.js` 最先注入，自动阅读 / TTS / 抓取链路不依赖第三方脚本。
- 第三方脚本可读写页面 DOM、调用页面接口、挂载自身监听；也可复用内置已暴露的页面方法（如 `doScroll`、`ttsToggle` 等）。
- IPC 消息枚举按需扩展：脚本菜单命令触发、GM 存储读写、xmlhttpRequest 回调、脚本重载与状态上报。
- 设置面板可新增「脚本」页签（第二期）：脚本列表、启用/禁用、元数据展示、重载按钮、错误提示。

## 11. 配置扩展（config.yaml）

新增 `userscript` 配置段：

```yaml
userscript:
  enabled: true                 # 脚本运行时总开关
  scripts_dir: ""               # 留空则用 <config_dir>/scripts
  allow_bare_js: false          # 允许无元数据的纯 JS 注入
  allow_remote_require: false   # 允许 @require/@resource 远程下载
  default_grant: []             # 未声明 @grant 时默认开放的 GM 方法集
  user_agent: "WxReader/0.1"    # 跨域请求 User-Agent；留空不主动设置
```

### 运行日志

应用启动即初始化文件日志，追加写入数据目录 `logs/wxreader.log`（`%LOCALAPPDATA%\WxReader\logs`），每行带本地时间戳与级别（`INFO` / `WARN` / `ERROR`）；脚本错误、XHR 成败与脚本加载数量均会记录。

## 12. 落地里程碑

1. **解析与注册**（已落地）：元数据解析、匹配器、目录扫描、注册表与启停持久化。
2. **基础 GM API**（已落地）：脚本键值存储落盘、`addStyle`/`addElement`、菜单命令注册与触发、`GM_info`、剪贴板请求转发；脚本 IIFE 独立作用域、按 `@run-at` 调度、执行错误捕获上报。
3. **跨域请求**（已落地）：`GM_xmlhttpRequest` 宿主实现（reqwest 阻塞请求、后台线程派发、结果经事件循环回垫片触发 onload/onerror）；`@resource` 本地/data URL 资源解析与读取。
4. **管理界面与样例**（已落地）：设置面板「脚本管理」按 **名称 / 启用 / URL** 表格列出脚本，支持单条启停、顶部总开关；「+ 添加」弹出编辑弹框（名称 / URL / 深色脚本框，预填 `GM.registerInterceptor` 拦截器样例），双击条目复用同一弹框回填并覆盖保存；头部「使用文档」在默认浏览器打开开发指南；「导入」本地 `.user.js`/`.js` 文件、「日志」打开运行日志目录；首次启动目录为空时自动落地随包示例脚本；注册的菜单命令在面板内点击触发。
5. **剪贴板与远程依赖**（已落地）：`GM_setClipboard` 经 Windows 原生 API 写入系统剪贴板；`@require` 本地路径直接加载，远程脚本在 `allow_remote_require` 开关放开后下载到脚本目录 `cache/` 并复用缓存，`@resource` 远程字节命中缓存后包成 data URL。
6. **下载 / 通知 / SPA 重载**（已落地）：`GM_download` 宿主下载到 `downloads/`（支持 `saveAs` 选目录与成功/失败回调）；`GM_notification` 状态栏展示并记日志，支持点击与超时回调；垫片包装 history API 监听路由切换，宿主按新地址重新装配匹配脚本，已执行脚本不重复跑；`@require` 跨脚本去重共享，远程缓存 7 天 TTL；启动时把旧 Roaming 配置迁移到 Local 目录并备份。
7. **页面请求拦截**（已落地）：垫片包装原生 `fetch`，脚本经 `GM_registerInterceptor` 注册 `match/onRequest/onResponse`，请求发出前可改 method/url/headers/body，响应回来后可改 status/headers/body；`forward='host'` 时复用 `gm_xhr` 链路交宿主 reqwest 代发，绕过 WebView 同源策略，响应回垫片再跑 onResponse；钩子支持异步 Promise，多拦截器链式执行；`XMLHttpRequest` 与 WebView 原生资源/导航拦截尚未纳入。

### 已实现 GM 方法（对应 §8）

| 分组 | 方法 | 状态 |
|---|---|---|
| 存储 | `GM_setValue` / `GM_getValue` / `GM_deleteValue` / `GM_listValues` | 已落地，按脚本分桶落盘 |
| 样式/元素 | `GM_addStyle` / `GM_addElement` | 已落地，页面 DOM 直出 |
| 菜单 | `GM_registerMenuCommand` / `GM_unregisterMenuCommand` | 已落地，回调经垫片触发 |
| 剪贴板 | `GM_setClipboard` | 已落地，Windows 原生 API 写系统剪贴板；非 Windows 预留 |
| 信息 | `GM_info` | 已落地，脚本元数据 + 宿主标识 |
| 网络 | `GM_xmlhttpRequest` | 已落地，支持 method/url/headers/data/timeout/responseType/onload/onerror |
| 下载 | `GM_download` | 已落地，下载到 `downloads/`，支持 `saveAs` 选目录与 onload/onerror 回调 |
| 通知 | `GM_notification` | 已落地，状态栏展示 + 日志，支持 onclick/ondone/timeout；系统级通知预留 |
| 资源 | `GM_getResourceURL` / `GM_getResourceText` | 已落地，本地文件、data URL 与远程缓存；未命中缓存的远程回退原 URL |
| 拦截器 | `GM_registerInterceptor` | 已落地，包装页面 `fetch`；onRequest/onResponse 改请求/响应；`forward='host'` 转发宿主代发绕过 CORS；XHR 与原生资源未拦截 |

## 13. 风险与待实测

- **注入时机竞争**：`document-start` 能否稳定早于页面业务脚本执行，需在 WebView2 实测；过晚则拦截类脚本失效。
- **GM API 完整度**：下载、通知已落地；跨域 Cookie（`GM_cookie`）仍未支持，垫片仅可读当前页同源 `document.cookie`。
- **远程脚本安全面**：远程 `@require` / `@resource` 落地本地缓存与 7 天 TTL；暂无来源校验与完整性校验，放开开关前需在文档提示可信脚本。
- **多脚本依赖**：`@require` 跨脚本去重共享，同一依赖只前置一次；循环依赖尚未检测处理。
- **fetch 拦截边界**：拦截器只包装页面 `fetch`，走 `XMLHttpRequest` 或 WebView 原生发起的资源/导航请求钩子收不到；请求体仅文本透传，`FormData`/读流的结构化改写待补；响应 body 读取一次后重建 Response，二进制接口不建议改 body。
- **宿主转发凭据**：`forward='host'` 复用宿主 reqwest 链路，独立客户端不携带 WebView 站点 Cookie，需鉴权要脚本在 headers 手动加 Cookie；宿主请求仍受目标服务器自身策略约束，不保证读取受限数据。
- **选择器漂移**：第三方脚本自身维护页面选择器；宿主侧不绑定阅读页内部类名。

## 14. 待确认决策点（含推荐默认）

| 决策点 | 推荐默认 | 备选 |
|---|---|---|
| 脚本目录 | `Local\WxReader\scripts\` | exe 同级 `scripts/`（便携模式） |
| 远程脚本安装/更新 | 第一版仅本地文件 | 后续支持 URL 安装与定时更新 |
| 脚本管理 UI | 已落地：表格列表 / 单条启停 / 总开关 / 添加 / 导入 / 日志 + 菜单命令触发 | 后续可补充脚本在线编辑、URL 远程安装与导出 |
| 无元数据脚本 | 默认禁止执行 | 配置开关放开 |
| 脚本执行失败处理 | 隔离错误、状态栏提示、继续运行 | 中止该脚本并记录详情 |

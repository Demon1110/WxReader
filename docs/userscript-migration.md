# WxReader 油猴脚本版改造方案

> 目标：在不丢失现有阅读/听读/抓取核心功能的前提下，把当前 Rust（tao + wry）桌面应用的注入能力，迁移为可在浏览器内运行的 Tampermonkey（篡改猴）脚本形态。桌面版继续维护，两套形态通过同一套可复用核心 + 宿主适配层共存。

## 1. 背景与现状

当前应用是单 exe 桌面程序：外层是 tao 原生窗口与多个子 WebView（工具栏条、状态栏条、内容页、模态弹窗），内层 `resources/js/inject.js` 注入到微信读书页面，经 IPC 回传 Rust 侧分发动作。

现有能力按层划分如下：

| 层 | 现有能力 |
|---|---|
| 宿主外壳 | 主窗口、工具栏/状态栏子 WebView、模态弹窗、系统托盘、窗口图标、置顶、全屏、窗口位置尺寸记忆 |
| 动作分发 | 16 个动作：帮助 / 关于 / 赞助 / 首页 / 刷新 / 收起工具栏 / 导出笔记 / 切换主题 / 自动阅读 / 听读 / 全屏 / 选项 / 加速 / 减速 / 定时 / 退出 |
| 阅读行为 | 自动阅读节拍滚动、选中暂停、滚动到底上报翻章、全书完判定、定时阅读（每天开始/结束时间） |
| 听读 TTS | SpeechSynthesis、普通话语音挑选、语速 0.5–2.0、段落拆分、朗读跟随滚动、播放/暂停/停止/重载、逐章连读自动翻章 |
| 正文抓取 | 拦截 fetch/XHR、分片缓存、置换还原、base64 解码、XHTML 抽段落，回传落盘 `captured_chapter.txt` |
| 配置持久化 | `config.yaml`（全局高级配置）+ `WxReader.json`（运行时偏好），存放 `%LOCALAPPDATA%\WxReader` |
| 对外接口 | 本地 tiny_http 服务：`/api/health`、`/api/actions`、`/api/action/:name`（GET/POST），CORS 放开 |
| 快捷键 | F1–F12、`=`、`-`、Alt+Q，JS `keydown` 上报后由 Rust 映射为动作 |

## 2. 宿主差异与总体形态

油猴脚本运行在 `weread.qq.com` 页面上下文，**没有 Rust 宿主、没有原生窗口、没有托盘、不能监听 TCP 端口**。因此形态调整为：

- **单文件（或模块化源码打包成单文件）`.user.js`**，`@match` 覆盖微信读书站点。
- **所有 UI 改为页面内注入**：浮动工具栏面板、设置弹层、状态条，用 `GM_addElement` / `GM_addStyle` 挂载到页面 DOM。
- **状态在脚本内存 + `GM_setValue` 持久化**，替代原 `config.yaml` / `WxReader.json` 落盘。
- **动作触发**：页面面板按钮、油猴菜单命令、页面快捷键；原本地 HTTP API 在脚本内不可用（见 §7）。
- **复用核心**：网络抓取、阅读引擎、TTS 三段逻辑与宿主无关，抽象成可双端复用的模块，只替换底层适配层（bridge）。

### 架构分层

```
┌─────────────────────────────────────────────────────────┐
│  宿主层（Bridge 适配接口）                                 │
│  ├─ 桌面版：window.ipc.postMessage → Rust 事件循环        │
│  └─ 油猴版：内部状态 + GM_setValue / GM_xmlhttpRequest     │
├─────────────────────────────────────────────────────────┤
│  可复用核心（与宿主无关）                                   │
│  ├─ net-capture  拦截/分片/解码/抽正文                     │
│  ├─ reader-engine 滚动/选中/到底/翻章判定                  │
│  ├─ tts          朗读/跟随/段落/连读                       │
│  ├─ actions      16 动作分发                              │
│  └─ shortcuts    快捷键映射                                │
├─────────────────────────────────────────────────────────┤
│  油猴表现层（仅脚本版）                                     │
│  toolbar / settings-panel / statusbar / 菜单命令           │
└─────────────────────────────────────────────────────────┘
```

## 3. 逐功能落地对照表

图例：**保留**＝1:1 实现；**降级**＝能力受限但有替代；**放弃**＝浏览器形态下不实现；**待定**＝需实测选型。

### 3.1 阅读核心（保留，纯页面 DOM + 定时器）

| 现有功能 | 油猴版实现 | 依赖 API | 备注 |
|---|---|---|---|
| 自动阅读节拍滚动 | `setInterval` 按 `reading_tick_ms` 调用 `doScroll` | 标准定时器 + 页面 DOM | 保留阅读页门控 `isReaderPage()`，首页不滚 |
| 选中暂停 | `MutationObserver` + `selectionchange` 观察选中态 | 页面 DOM | 逻辑与现有 `watchSelection` 一致 |
| 滚动到底检测 | `isScrollToEnd` + `document.onscroll` 上报 | 页面 DOM | 非阅读页回调直接返回 |
| 速度 / 步幅 / 区间 | 偏好存储，`clamp` 到配置区间 | `GM_setValue/getValue` | 区间默认值取自内置配置 |
| 定时阅读 | `setInterval` 检查当天时间，到点切换自动阅读 | 定时器 + 存储 | 对齐 `on_timing_tick` |
| 全书完判定 | 检测结束标识 → 停止节拍、停止 TTS、通知接口 | 页面 DOM + `GM_xmlhttpRequest` | 提示音用 `AudioContext` 或保留浏览器通知 |

### 3.2 听读 TTS（保留，浏览器原生能力）

| 现有功能 | 油猴版实现 | 备注 |
|---|---|---|
| 语音合成 / 语音挑选 | `speechSynthesis` + 普通话语音匹配 | 与现有 `ttsPickVoice` 一致 |
| 语速调节 0.5–2.0 | `ttsSetRate`，区间 clamp | 偏好持久化 |
| 段落拆分 | 正文按空行分段 | 复用现有抽取结果 |
| 朗读跟随滚动 | `ttsFollowScroll` 按进度比例滚动 | 保留阅读页门控 |
| 播放 / 暂停 / 停止 / 重载 | `ttsPlay / ttsPause / ttsStop / ttsReload` | 接口对齐现有实现 |
| 逐章连读 | 本章结束 → 翻章 → 新章正文就绪后续读 | 依赖翻章方案（§6）定型 |

### 3.3 正文抓取（保留，整套移植）

现有 `installNetCapture / storeShard / decodeShards / decodeChapterXhtml / xhtmlToText / extractChapterText / maybeEmitChapter` 整套与宿主无关，直接移植到 `net-capture.js`：

- 拦截 `window.fetch` 与 `XMLHttpRequest`，在页面业务脚本发起请求前安装。
- 分片到齐后解码抽段落，经 bridge 上报（桌面版落盘 `captured_chapter.txt`；油猴版写入存储并支持导出文本文件）。
- 拦截在所有页面被动挂载，进入阅读页即可抓取；首页无 chapter 分片，不产生副作用。

### 3.4 宿主外壳能力（降级 / 放弃）

| 现有功能 | 油猴版处置 | 说明 |
|---|---|---|
| 工具栏条 / 状态栏条子 WebView | 降级为页面内浮动面板 | 注入固定定位的工具条与状态条，样式 `GM_addStyle` |
| 模态弹窗（帮助/关于/赞助/设置） | 降级为页面内弹层 | `GM_addElement` 创建遮罩与卡片，关闭即移除 |
| 系统托盘 | 放弃 | 浏览器托管窗口，无托盘概念 |
| 置顶 / 全屏 | 降级 | 全屏用元素 `requestFullscreen()` 或浏览器 F11；置顶无对应能力 |
| 窗口位置尺寸记忆 | 放弃 | 浏览器管理窗口，删除 `win_rect` 一类宿主状态项 |
| 回首页 | 保留 | `location.href = home_url`；进入首页后门控不自动滚 |
| 刷新 | 保留 | `location.reload()` |
| 退出应用 | 降级 | 脚本无宿主可退出；改为停止节拍、停止 TTS、移除注入 UI，停用脚本走油猴菜单 |

### 3.5 配置与持久化（形态替换）

| 现有载体 | 油猴版替换 | 内容 |
|---|---|---|
| `config/default.yaml` | 脚本内置 `DEFAULT_CONFIG` 对象 | 节拍、区间、默认速度/步幅/语速、首页与阅读页前缀等 |
| `WxReader.json` 运行时偏好 | `GM_setValue` 键存储 | speed / step / tts_rate / scrollable / notice_url / timing_* 等 |
| 高级配置写回 | 设置面板覆盖内置默认并存入存储 | 缺失字段回退内置默认，对齐现有 `sync_defaults` 行为 |
| 落盘文件 | 存储 + 导出 | 笔记导出为 Markdown 文件；抓取正文导出为文本文件 |

存储键建议加统一前缀（如 `wxreader.`），避免与其他脚本冲突。

## 4. 代码拆分（源码目录，打包单文件）

新增 `userscript/` 目录，模块化开发，发布时打包为单个 `.user.js`：

```
userscript/
├── wxreader.user.js        # 入口：元数据头、生命周期、装配
├── config.js               # 内置默认配置 + 存储读写（GM 适配层）
├── state.js                # 运行时状态：scrollable/listening/pending_next/flipping...
├── bridge.js               # 宿主适配接口（桌面 IPC / 油猴 GM 两套实现）
├── net-capture.js          # 拦截 + 分片解码 + 正文抽取（移植 inject.js Net 段）
├── reader-engine.js        # 滚动/选中/到底/翻章判定
├── tts.js                  # SpeechSynthesis 听读全套
├── actions.js              # 16 动作分发（对齐 ActionKind）
├── shortcuts.js            # 快捷键映射（对齐 shortcut_action）
└── ui/
    ├── toolbar.js          # 浮动工具栏面板
    ├── settings-panel.js   # 阅读 / 推送 / 高级 三页签弹层
    └── statusbar.js        # 底部状态条
```

### 4.1 宿主适配层（关键，保证双端复用）

定义统一 Bridge 接口，桌面版与油猴版各提供一份实现：

| 桥接方法 | 桌面版实现 | 油猴版实现 |
|---|---|---|
| `notifyState(text)` | `window.ipc.postMessage({cmd:"state", text})` | 更新状态条文案 / 写入存储 |
| `sendReaderAction(action)` | `postMessage({cmd:"reader_action", action})` | 内部状态机处理翻章/读完 |
| `saveNote(filename, content)` | `postMessage({cmd:"note", ...})` | 生成 Blob 触发下载 |
| `sendChapterText(text)` | `postMessage({cmd:"chapter_text", text})` | 写入存储 + 可选导出 |
| `ttsFinished()` | `postMessage({cmd:"tts_finished"})` | 触发逐章连读流程 |

引擎、抓取、TTS 只调用 Bridge 接口，不直接感知宿主；这样同一套核心同时服务桌面版与脚本版。

### 4.2 打包方式

- 用 esbuild / rollup 将 `userscript/` 模块打包成单文件，顶部保留油猴元数据头（`@name / @match / @grant / @version` 等）。
- `@grant` 按实际使用声明，候选：
  `GM_setValue`、`GM_getValue`、`GM_deleteValue`、`GM_listValues`、`GM_xmlhttpRequest`、`GM_addStyle`、`GM_addElement`、`GM_registerMenuCommand`、`GM_setClipboard`、`GM_download`、`GM_info`。

## 5. UI 层重建

### 5.1 浮动工具栏

- 固定定位（顶部或右侧悬浮），按钮对齐现有 16 个动作。
- 桌面版「收起/展开工具栏」动作降级为面板折叠按钮。
- 主题切换动作在油猴版仍调用页面既有主题控件（`changeTheme`）。

### 5.2 设置弹层（三页签，对齐现有设计）

- **阅读设置**：速度、步幅、语速及各自区间、滚动节拍。
- **推送设置**：读完通知接口 `notice_url`、定时阅读开关与开始/结束时间。
- **高级设置**：默认速度/步幅/语速、节拍参数、首页与阅读页前缀、接口开关等（对应 `config.yaml` 高级项）。
- 提交后先校正并落存储，再刷新面板状态；与现有 `apply_settings` 流程对齐。

### 5.3 状态条

- 展示当前状态文案（自动阅读中 / 暂停 / 听读进度 / 已抓取字数等），对应桌面版状态栏。

## 6. 翻章方案（待定，第一优先级实测）

桌面版因页面不信任 JS 合成事件，翻章走 CDP 派发真实输入。油猴环境无法接 CDP，需在以下候选中实测选型：

| 候选 | 做法 | 风险 |
|---|---|---|
| 合成键盘事件 | 复用 `fireKeyEvent(39)` 派发向右键 | 页面可能判定 `isTrusted=false` 而不接受 |
| 点击下一章按钮 | 点击 `.readerFooter_button` 等页面控件 | 控件选择器随版本变化，需维护 |
| 目录点击 | 展开目录后点击下一章节条目 | 链路最长，依赖目录面板结构 |

落地要求：
- 翻章前置位 `flipping` 锁定，避免重复触发；翻章等待沿用 `chapter_wait_secs` 兜底解锁。
- 新章正文就绪后清除分片缓存（`resetNet`）并续读。
- 实测结论记录到本节，选定主方案 + 备选方案。

## 7. 对外触发 API 的取舍

| 现有能力 | 油猴版处置 |
|---|---|
| 本地 HTTP 服务（8780） | **放弃**：浏览器内脚本不能监听 TCP 端口，无法提供 `/api/action/:name`。 |
| 外部程序触发动作 | 本期不做；如确有需求，需另配一个独立本地桥接服务，脚本经 `GM_xmlhttpRequest` 调用（与桌面版思路同源）。 |
| 动作触发入口 | 页面面板按钮、油猴菜单命令（`GM_registerMenuCommand`）、页面快捷键。 |
| 读完通知 `notice_url` | **保留**：全书读完时 `GM_xmlhttpRequest` 发 GET 请求。 |

## 8. 注入生命周期与 SPA 路由

- `@match https://weread.qq.com/*`，脚本在文档开始即注入，先安装网络拦截。
- 微信读书为 SPA，路由切换不刷新页面；保留 `isReaderPage()` 实时判定，并监听 URL 变化（`popstate` / `pushState` 包装 / MutationObserver）刷新页面态。
- 自动行为门控规则与桌面版一致：**仅 `/web/reader/**` 生效，首页不自动滚动**。
- 卸载/停用脚本时清理定时器、TTS 队列与注入的 UI 节点。

## 9. 改造里程碑

1. **核心抽取**：把 net-capture / reader-engine / tts 从 `inject.js` 抽成可复用模块，加 Bridge 适配层；桌面版回归通过。
2. **脚本骨架**：油猴 config / state / ui / actions / shortcuts 实现，单文件跑通自动阅读 + 听读 + 正文抓取。
3. **翻章定型**：§6 候选实测，确定主/备方案；补齐通知、导出、定时。
4. **收尾发布**：元数据头、`@grant`、文档与发布说明。

## 10. 功能保留度总览

| 功能域 | 保留度 | 说明 |
|---|---|---|
| 自动阅读 / 选中暂停 / 到底检测 | 保留 | 页面 DOM + 定时器直出 |
| TTS 听读全套 | 保留 | 浏览器 `speechSynthesis` 原生支持 |
| 正文抓取与解码 | 保留 | 整套移植，输出改存储/导出 |
| 定时阅读 / 读完通知 | 保留 | 定时器 + `GM_xmlhttpRequest` |
| 工具栏 / 设置弹层 / 状态条 | 降级 | 页面内注入面板替代子 WebView |
| 翻章 | 待定 | 合成事件 / 点击 / 目录三选一，需实测 |
| 本地 HTTP API | 放弃 | 浏览器脚本不能监听端口 |
| 托盘 / 置顶 / 窗口记忆 | 放弃 | 浏览器托管，无对应能力 |
| 模态弹窗（帮助/关于/赞助） | 降级 | 页面内弹层实现 |

## 11. 待实测风险点

- **事件信任度**：合成键盘/鼠标事件是否被阅读页接受，直接决定翻章方案。
- **CSP 限制**：页面 CSP 可能拦截内联脚本/样式；`GM_addStyle` 注入样式一般可绕过，需在真实页面验证。
- **SPA 路由监听**：微信读书内部跳转是否触发可监听的 URL 变化事件，需确认并补兜底观察。
- **语音可用性**：不同浏览器/系统的 `speechSynthesis` 语音包差异，普通话语音挑选需做兜底。
- **选择器漂移**：笔记、目录、下一章等控件类名随前端版本变化，脚本内选择器集中维护。

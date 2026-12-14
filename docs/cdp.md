# CDP 调试规范与接口能力

本文整理 WxReader 中 CDP（Chrome DevTools Protocol）接入的实现规范、协议流程、
已接入的调试能力，以及应用层 WebView ↔ Rust 的 IPC 接口清单。对应源码：
`src/platform/cdp.rs`、`src/core/bridge.rs`、`src/web/reader.rs`、`resources/js/inject.js`。

## 1. 背景与定位

微信读书网页版的正文与交互运行在 Canvas / 受控 DOM 中。自动翻章当前由注入脚本内的
`nextChapter()` 完成：宿主（Rust）在页面滚动到底后调用该函数，由页面自身的键盘监听 /
底部「下一章」按钮逻辑完成跳转；末章判定在脚本内完成，并经 `reader_action=2` 上报收尾。

CDP（Chrome DevTools Protocol）通道用于打开 WebView2 远程调试端口，供开发调试与按需接入
浏览器输入管线；基于目录定位 + 真实鼠标点击的 CDP 翻章链路作为备用实现保留在 `cdp.rs`，
当前未被主流程调用。

> 适用平台：仅 Windows（WebView2）。非 Windows 下相关入口预留，不打开调试端口。

## 2. 组件一览

| 模块 | 职责 |
| --- | --- |
| `platform/cdp.rs` | 调试端口启用、目标发现、WebSocket 握手、帧编解码、CDP 命令收发、真实鼠标注入 |
| `core/settings.rs` | CDP 连接配置（host/端口/超时/等待时长），来自全局 YAML |
| `core/bridge.rs` | WebView ↔ Rust 的 IPC 消息枚举、动作枚举、快捷键映射 |
| `web/reader.rs` | 内容 WebView 封装，向页面注入垫片与 `inject.js`，暴露 JS 调用方法 |
| `resources/js/inject.js` | 页面内脚本：滚动、选区、笔记导出、章节文本抓取、全书 EPUB 目录/正文编排、TTS 听读与状态上报 |

## 3. 调试端口启用

### 3.1 启用方式

调试端口在**创建 WebView2 之前**打开，通过环境变量传入浏览器启动参数：

```
WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>
```

对应代码 `cdp::enable_debug_port()`；配置在启动早期由 `cdp::init(cfg)` 注入。
端口、地址与超时均由全局配置 `config/default.yaml` 的 `cdp` 段提供，缺失回退内置默认。

### 3.2 配置项

| YAML 键 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `cdp.host` | string | `127.0.0.1` | 调试端口监听地址 |
| `cdp.port` | u16 | `9223` | 远程调试端口 |
| `cdp.connect_timeout_secs` | u64 | `2` | TCP 连接调试端口超时（秒） |
| `cdp.read_timeout_secs` | u64 | `3` | 调试 WebSocket 读取超时（秒） |
| `cdp.catalog_open_wait_ms` | u64 | `1200` | 目录面板未展开时，点击开关后的等待时长（毫秒） |
| `cdp.click_interval_ms` | u64 | `120` | 鼠标按下与抬起之间的间隔（毫秒） |

### 3.3 调试端点

| 端点 | 方法 | 用途 |
| --- | --- | --- |
| `http://<host>:<port>/json/list` | GET | 返回当前所有调试目标列表（JSON 数组） |
| `webSocketDebuggerUrl` | WebSocket | 单个目标的调试通道，命令与事件均经此通道收发 |

在浏览器或任意 WebSocket 客户端访问 `/json/list` 即可手动核对目标与调试地址。
[http://127.0.0.1:9223/json/list](http://127.0.0.1:9223/json/list)

### 3.4 浏览器加速键禁用

内容页 WebView 通过 `with_browser_accelerator_keys(false)`（底层
`SetAreBrowserAcceleratorKeysEnabled(false)`）禁用浏览器专属加速键，包括 F12 开发者工具、
F5 / Ctrl+R 刷新、Ctrl+F 查找等，避免与应用自身快捷键冲突。

- `F12`：由 Rust 侧映射为选项设置弹窗，不再唤起原生 DevTools。
- `Shift+F12`：调用 `open_devtools()` 唤起 DevTools 调试面板。
- 刷新、主题、自动阅读等其余动作均由 Rust 事件循环分发，不依赖浏览器加速键。

## 4. 目标发现（Target Discovery）

### 4.1 目标结构

`/json/list` 每项反序列化为 `CdpTarget`：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `type` | string | 目标类型，阅读页为 `page` |
| `url` | string | 目标页面地址 |
| `webSocketDebuggerUrl` | string | 该目标的 WebSocket 调试地址 |

### 4.2 匹配规则

在全部目标中查找同时满足：

- `type == "page"`；
- `url` 包含 `/web/reader/`。

找到后取其 `webSocketDebuggerUrl` 建立 WebSocket 连接；未找到时返回错误
`no reader page among <n> targets`。

> 工具栏条、状态栏条为 `about:blank` 的子 WebView，不会被识别为阅读页目标。

## 5. WebSocket 握手规范

### 5.1 连接流程

1. 从 `ws://host:port/path` 解析出 `host:port` 与路径；端口缺省时回退配置 `cdp.port`。
2. `TcpStream::connect_timeout` 建立 TCP 连接，超时取 `connect_timeout_secs`。
3. 设置读超时 `read_timeout_secs`。
4. 发送 HTTP 升级请求完成握手。
5. 读取响应，报文包含 `101` 视为握手成功；否则返回 `ws handshake rejected`。

### 5.2 握手请求头

```http
GET <path> HTTP/1.1
Host: <host:port>
Upgrade: websocket
Connection: Upgrade
Sec-WebSocket-Key: <base64 握手 Key>
Sec-WebSocket-Version: 13
```

### 5.3 握手 Key 生成

现状实现：取当前 `SystemTime` 距 Unix 纪元的纳秒数，转小端 8 字节后做 Base64 编码，
作为 `Sec-WebSocket-Key`。

> 规范要求握手 Key 为 16 个随机字节；当前实现以时间戳派生，仅用于本地回环调试，
> 不承担密码学安全语义。如需严格对齐 RFC 6455，应改为 16 字节随机数。

## 6. 消息帧格式

### 6.1 客户端 → 服务端（掩码文本帧）

- 首字节 `0x81`：FIN=1， opcode=1（文本帧）。
- 载荷长度按三档编码：
  - `0–125`：单字节长度，掩码位置 `0x80 | len`；
  - `126–65535`：`0x80 | 126` + 2 字节大端长度；
  - 更大：`0x80 | 127` + 8 字节大端长度。
- 掩码固定为 `[0x12, 0x34, 0x56, 0x78]`；载荷逐字节异或 `mask[i % 4]` 后发送。

### 6.2 服务端 → 客户端（解封装）

- 读取 2 字节帧头，解析掩码位与长度；长度 126 / 127 时再读 2 / 8 字节长度。
- 若掩码位置位，读取 4 字节掩码并对载荷异或还原。
- 当前 CDP 服务端下发帧通常不掩码，代码同时兼容掩码位。

### 6.3 消息关联与事件过滤

- 每条命令分配自增 `id`（`NEXT_ID` 从 1 开始，原子递增）。
- 响应按 `id` 匹配；读取循环中**跳过夹在响应之间的事件消息**（如 `Page`、`Target`
  等域事件），直到取到期望 `id` 的响应。
- 命令体为 JSON：`{ "id": <i64>, "method": <string>, "params": <object> }`。

## 7. 已接入的 CDP 域与方法

当前仅实现页面求值与鼠标事件注入两类能力，未接入 Navigation、DOM、Runtime 脚本管理等其他域。

| CDP 方法 | 参数 | 用途 | 返回取值路径 |
| --- | --- | --- | --- |
| `Runtime.evaluate` | `expression: string`，`returnByValue: true` | 在阅读页执行脚本，返回结构化值 | `result.result.value` |
| `Input.dispatchMouseEvent` | `type`、`x`、`y`、`button`、`clickCount`、`buttons` | 派发真实鼠标事件（移动/按下/抬起） | 命令响应（无业务返回值） |

### 7.1 `Input.dispatchMouseEvent` 参数

| 字段 | 取值 | 说明 |
| --- | --- | --- |
| `type` | `mouseMoved` / `mousePressed` / `mouseReleased` | 鼠标事件类型 |
| `x`, `y` | f64 | 视口坐标（CSS 像素） |
| `button` | `left` | 鼠标按键 |
| `clickCount` | u8 | 点击计数：移动 0、按下 1、抬起 0 |
| `buttons` | u8 | 按键掩码：移动 0、按下 1、抬起 1 |

一次点击序列：`mouseMoved` → `mousePressed` → 等待 `click_interval_ms` → `mouseReleased`。

## 8. 业务能力：自动翻章

### 8.1 主流程（页面注入脚本）

1. **到底上报**：页面滚动到底时，注入脚本的 `watchScroll` / `doScroll` 经 `isScrollToEnd()`
   判定到底，调用 `sendAction(Action.ScrollToEnd)` 上报 Rust。
2. **宿主守卫**：Rust `on_scroll_to_end` 校验处于阅读页、页面已就绪、且不在翻章 / 连读等待中，
   随后进入 `next_chapter()`。
3. **调用页面翻章函数**：`next_chapter()` 经 WebView 执行 `nextChapter();`，把翻章交回页面自身逻辑。
4. **页面内判定**（`inject.js` 的 `nextChapter()`）：
   - 若底部「下一章」按钮 `.readerFooter_button` 存在，派发右方向键（keyCode 39）触发翻章；
   - 若按钮不存在，检测 `.readerFooter_ending` 判定全书完，上报 `Action.ReadingFinished` 收尾。
5. **解锁兜底**：翻章后应用层等待 `timing.chapter_wait_secs`，再解除翻章锁定；TTS 连读场景
   由 `pending_next` 保留锁定，待新章正文就绪后续读。

### 8.2 备用 CDP 目录点击链路（当前未启用）

`cdp.rs` 内保留了一套基于 CDP 的目录定位 + 真实鼠标点击翻章实现：枚举阅读页 WebSocket、
探测目录面板状态、定位下一条目录条目并派发 `Input.dispatchMouseEvent`。该链路当前未被主流程
调用，作为页面 JS 翻章不可用时的备用方案。其节奏参数 `cdp.catalog_open_wait_ms`、
`cdp.click_interval_ms` 仅服务于这条备用链路。

### 8.3 翻章时序约束

- 翻章后由应用层等待 `timing.chapter_wait_secs` 兜底解除翻章锁定，不等待页面加载完成。
- 翻章进行中（`flipping=true`）忽略重复的到底事件，避免并发连跳。

## 9. Rust 公开 API 一览

`platform::cdp` 对外暴露的函数：

| 函数 | 签名 | 说明 |
| --- | --- | --- |
| `init` | `fn init(cfg: CdpConfig)` | 注入全局 CDP 配置，须在创建 WebView2 前调用一次 |
| `enable_debug_port` | `fn enable_debug_port()` | 写入 WebView2 远程调试端口环境变量（仅 Windows） |
| `send_next_chapter_key` | `fn send_next_chapter_key() -> bool` | 备用 CDP 目录点击翻章；当前主流程未调用，失败或末章返回 `false` |

其余握手、帧编解码、命令收发、鼠标注入均为模块私有实现。

## 10. 应用层 IPC 接口（WebView ↔ Rust）

除 CDP 通道外，页面与 Rust 之间通过 `window.ipc.postMessage(JSON)` 双向通信，
消息枚举定义在 `core/bridge.rs`。

### 10.1 前端 → Rust（上报消息）

| `cmd` | 字段 | 用途 |
| --- | --- | --- |
| `action` | `action: ActionKind` | 工具栏/快捷键动作分发 |
| `shortcut` | `key: u32`，`shift: bool` | 上报 Windows 虚拟键码与 Shift 修饰键，由 Rust 映射为动作 |
| `state` | `text: string` | 阅读状态提示文本 |
| `note` | `filename: string`，`content: string` | 导出笔记内容，触发本地 Markdown 保存 |
| `reader_action` | `action: i32` | 阅读器内部动作：`1` 已到底翻章，`2` 全书读完 |
| `options` | `speed`、`step`、`tts_rate`、`notice_url` | 选项面板提交 |
| `timing` | `every_day`、`start`、`stop` | 定时阅读设置提交 |
| `test_api` | `url: string` | 测试读完通知接口连通性 |
| `close_dialog` | — | 关闭当前模态弹窗 |
| `chapter_text` | `text: string` | 回传抓取到的当前章正文 |
| `epub_book` | `json: string` | 全书导出载荷（书名/作者/封面/章节数组，JSON 字符串），宿主组包 EPUB 落盘 |
| `tts_finished` | — | 本章朗读结束，触发连读翻章 |

#### `ActionKind` 枚举

`Help`、`About`、`Sponsor`、`Home`、`Refresh`、`Pinned`、`Export`、`Theme`、
`Auto`、`Listen`、`Fullscreen`、`Options`、`SpeedDown`、`SpeedUp`、`Timing`、
`DevTools`、`Download`、`Quit`。

### 10.2 Rust → 前端（JS 调用）

`web/reader.rs` 封装的页面方法，底层均为 `Runtime.evaluate` 等价的脚本求值：

| 封装方法 | 页面脚本 | 说明 |
| --- | --- | --- |
| `do_scroll(speed)` | `doScroll(<speed>)` | 按当前速度滚动页面 |
| `listen()` | `ttsToggle()` | 切换语音听读播放/暂停 |
| `reload_tts()` | `ttsReload()` | 停止朗读并清空段落缓存 |
| `set_tts_rate(rate)` | `ttsSetRate(<rate>)` | 设置听读语速 |
| `export_notes()` | `exportNotes()` | 导出阅读笔记 |
| `change_theme()` | `changeTheme()` | 切换主题（当前版本暂不可用） |

### 10.3 桥接垫片

页面内通过垫片把原 Python 绑定方法转发到 Rust IPC：`updateState`、`sendAction`、
`savedNotes`、`sendChapterText`、`sendTtsFinished`；并监听 `keydown` 上报快捷键。
垫片与 `inject.js` 共同组成内容页初始化脚本。

## 11. 调试与排查

### 11.1 诊断日志

CDP 关键过程写入临时目录日志：

- 路径：`%TEMP%/wxreader_cdp.log`
- 记录内容：目录面板状态、定位坐标、点击坐标、连接/握手/求值错误等。

### 11.2 手动连接

1. 启动应用后访问 `http://127.0.0.1:<port>/json/list` 查看目标列表。
2. 取阅读页（`url` 含 `/web/reader/`）的 `webSocketDebuggerUrl`。
3. 用 WebSocket 客户端连接，按第 6 节帧格式发送 `Runtime.evaluate` / `Input.dispatchMouseEvent`。

### 11.3 常见问题

| 现象 | 可能原因 | 排查方向 |
| --- | --- | --- |
| `no reader page among N targets` | 阅读页尚未加载，或 URL 不含 `/web/reader/` | 确认已进入阅读页；检查目标列表 `url` |
| `target chapter rect is zero` | 目标条目未滚入视口或坐标读取失败 | 查看日志中定位坐标；确认目录条目结构未改版 |
| `ws handshake rejected` | 升级响应非 101 | 核对端口是否被占用、调试端口是否在 WebView2 创建前打开 |
| 连接/读取超时 | 网络或端口不可达 | 检查 `connect_timeout_secs` / `read_timeout_secs` 与端口监听状态 |
| 点击不跳转 | 事件未落在可点击条目上 | 核对坐标视口换算、目录展开等待时长是否足够 |

## 12. 限制与注意事项

- **平台**：调试端口与鼠标注入仅在 Windows / WebView2 生效；其他平台入口预留。
- **已接入域有限**：仅 `Runtime.evaluate` 与 `Input.dispatchMouseEvent`，未实现导航、DOM、
  网络拦截、控制台订阅等能力。
- **鼠标动作**：仅支持左键单击序列，未实现双击、右键、拖拽、悬停长按。
- **选择器耦合**：翻章依赖微信读书目录的 class（`readerCatalog_list`、
  `readerCatalog_list_item`、`level_2` 等），页面改版时需同步调整 `CATALOG_STATE_JS` /
  `LOCATE_NEXT_JS`。
- **事件确认**：命令发送后不等待浏览器侧事件 ack；翻章结果由应用层后续页面状态兜底判断。
- **端口配置**：调试端口走全局 YAML，修改后重启生效；不要将调试端口暴露到非回环地址。

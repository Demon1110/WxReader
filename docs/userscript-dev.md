# 第三方用户脚本开发指南

本应用内置一套 Tampermonkey 兼容的脚本运行时：把 `.user.js` 脚本放入脚本目录，运行时按页面匹配规则自动装配注入，脚本通过垫片提供的 `GM` 对象访问存储、样式、菜单、网络与资源能力。

## 1. 脚本放置与启用

- **脚本目录**：`<数据目录>/scripts/`，Windows 下为 `%LOCALAPPDATA%\WxReader\scripts\`。
- **文件命名**：以 `.user.js` 结尾（如 `demo-reading-helper.user.js`）；配置 `allow_bare_js` 放开后也接受 `.js`。
- **脚本管理面板**：打开「设置 → 脚本管理」，表格按 **名称 / 启用 / URL** 列出脚本，每行带独立启停开关。
  - **总开关**：面板顶部「启用脚本工具」胶囊开关，关闭后运行时不装配任何脚本（对应配置 `userscript.enabled`）。
  - **添加**：点「+ 添加」弹出编辑弹框，填写名称、匹配 URL，脚本框内已预填一个 `GM.registerInterceptor` 请求/响应拦截器样例，可直接修改；保存后生成带元数据头（`@name / @match / @run-at`）的 `.user.js` 落到脚本目录并默认启用。
  - **编辑**：双击表格条目复用同一弹框，回填名称、匹配 URL 与正文；保存覆盖原脚本文件并保留其启停状态。
  - **导入**：点「导入」选择本地 `.user.js` / `.js` 文件，复制进脚本目录后注册；重名自动追加序号。
  - **日志**：点「日志」在系统文件管理器打开运行日志所在目录。
- **状态持久化**：单条启停状态写入 `scripts/registry.json`，总开关写入配置文件，重启应用后保持。
- **裸脚本**：缺少 `UserScript` 元数据头的脚本默认不执行；可在配置 `userscript.allow_bare_js` 放开（安全保守，默认关）。

首次启动脚本目录为空时，随包示例 `resources/userscript/demo-reading-helper.user.js` 会自动拷贝到脚本目录。

## 2. 元数据头

脚本顶部用 `// ==UserScript==` 与 `// ==/UserScript==` 包裹指令块。运行时识别以下指令：

| 指令 | 说明 | 示例 |
|---|---|---|
| `@name` | 脚本展示名；缺失时退化为文件名 | `@name 阅读助手` |
| `@namespace` | 命名空间，与名称共同构成稳定标识 | `@namespace wxreader/demo` |
| `@version` | 版本号，写入 `GM_info.version` | `@version 0.1.0` |
| `@description` | 功能描述 | `@description 自动高亮段落` |
| `@match` | 标准 URL 匹配模式，可多条 | `@match https://weread.qq.com/web/reader/*` |
| `@include` | glob 匹配模式，可多条 | `@include *://weread.qq.com/*` |
| `@exclude` | 排除模式，优先级高于匹配 | `@exclude https://weread.qq.com/` |
| `@grant` | 声明授权的 GM 方法（当前垫片不据此过滤，仅作记录） | `@grant GM_setValue` |
| `@run-at` | 注入时机：`document-start` / `document-end` / `document-idle` | `@run-at document-end` |
| `@icon` | 图标地址（预留） | `@icon https://example.com/icon.png` |
| `@resource` | 内嵌资源：名称 + 地址（data URL / 本地路径 / 远程）；远程命中缓存后包成 data URL | `@resource tip data:text/plain,hello` |
| `@require` | 依赖脚本地址；本地路径按脚本目录读取，远程下载受 `userscript.allow_remote_require` 开关控制（默认关） | `@require https://example.com/lib.js` |
| `@noframes` | 仅主框架执行，不注入 iframe（记录用） | `@noframes` |

## 3. URL 匹配规则

- `@exclude` 命中即排除；否则 `@match` 或 `@include` 任一命中即匹配。
- 模式中 `*` 匹配任意字符序列，`?` 匹配单个字符，其余字符按大小写不敏感字面匹配。
- 未命中当前页面的脚本不会被装配。

## 4. 运行时机

`@run-at` 决定脚本在页面生命周期的哪个阶段执行：

| 取值 | 时机 |
|---|---|
| `document-start` | 尽早安装，适合拦截 / 包装原生 API |
| `document-end` | `DOMContentLoaded` 之后（默认） |
| `document-idle` | `load` 后空闲阶段 |

> 注入时机与页面业务脚本的先后顺序在 WebView2 下需实测；拦截类脚本优先使用 `document-start`。

## 5. GM API 清单

垫片以形参 `GM`、`GM_info`、`unsafeWindow` 注入脚本正文，脚本平铺代码直接引用即可，无需自行包裹 IIFE 传参。

### 5.1 存储

| 方法 | 签名 | 说明 |
|---|---|---|
| `GM.getValue` | `(key: string, defaultValue?: any) => any` | 读取脚本分桶内的值，缺失返回默认值 |
| `GM.setValue` | `(key: string, value: any) => void` | 写入键值并落盘 |
| `GM.deleteValue` | `(key: string) => void` | 删除键并落盘 |
| `GM.listValues` | `() => string[]` | 列出脚本全部键 |

```js
var count = Number(GM.getValue('visitCount', 0)) + 1;
GM.setValue('visitCount', count);
```

### 5.2 样式与元素

| 方法 | 签名 | 说明 |
|---|---|---|
| `GM.addStyle` | `(css: string) => HTMLStyleElement` | 向页面注入一段 `<style>` |
| `GM.addElement` | `(tag: string, attrs?: object) => HTMLElement` | 创建带属性的页面元素（不自动挂载） |

### 5.3 菜单命令

| 方法 | 签名 | 说明 |
|---|---|---|
| `GM.registerMenuCommand` | `(text: string, fn: Function) => string` | 注册菜单命令，返回命令 ID |
| `GM.unregisterMenuCommand` | `(id: string) => void` | 注销已注册命令 |

注册的命令出现在「设置 → 脚本管理」面板，点击即在页面垫片中执行对应回调。

```js
var id = GM.registerMenuCommand('提示次数', function () {
  unsafeWindow.alert('访问 ' + count + ' 次');
});
```

### 5.4 信息

`GM_info` 对象提供当前脚本元数据与宿主标识：

```js
{
  name: string,        // 脚本名
  namespace: string,   // 命名空间
  version: string,     // 版本号
  description: string,  // 描述
  scriptHandler: 'WxReader',
  scriptId: string    // 稳定标识
}
```

### 5.5 剪贴板

| 方法 | 签名 | 说明 |
|---|---|---|
| `GM.setClipboard` | `(text: string, info?: object) => void` | 写入系统剪贴板（Windows 原生 API；非 Windows 平台预留返回失败） |

### 5.6 跨域请求

| 方法 | 签名 | 说明 |
|---|---|---|
| `GM.GM_xmlhttpRequest` | `(details: object) => { abort: Function }` | 宿主代发跨域请求，返回带 `abort` 的句柄 |

`details` 字段：

| 字段 | 类型 | 说明 |
|---|---|---|
| `method` | string | HTTP 方法，默认 `GET` |
| `url` | string | 请求地址 |
| `headers` | object | 自定义请求头 |
| `data` | string \| null | 请求体 |
| `timeout` | number | 超时毫秒，0 不设超时 |
| `responseType` | string | 期望响应类型（`json` 等） |
| `anonymous` | boolean | 是否匿名（不携带站点 Cookie） |
| `onload` | `(resp: object) => void` | 成功回调 |
| `onerror` | `(err: object) => void` | 失败回调 |

响应对象含 `readyState / status / statusText / finalUrl / responseHeaders / response / responseText`。

```js
GM.GM_xmlhttpRequest({
  method: 'GET',
  url: 'https://example.com/api',
  onload: function (resp) { console.log(resp.responseText); },
  onerror: function (err) { console.error(err); }
});
```

请求 `User-Agent` 由配置 `userscript.user_agent` 统一提供。

### 5.7 资源

| 方法 | 签名 | 说明 |
|---|---|---|
| `GM.getResourceURL` | `(name: string) => string` | 返回资源可引用地址；本地 / data URL 与已下载远程资源为 data URL，未命中缓存的远程为原 URL |
| `GM.getResourceText` | `(name: string) => string` | 返回资源文本；文本类型远程资源解码为文本，二进制为空 |

```js
var tip = GM.getResourceText('tipText');
```

### 5.8 下载

| 方法 | 签名 | 说明 |
|---|---|---|
| `GM.download` | `(details: object) => { abort: Function }` | 宿主下载远程资源到本地；`saveAs` 弹目录选择器 |

`details` 字段：

| 字段 | 类型 | 说明 |
|---|---|---|
| `url` | string | 资源地址（必填） |
| `name` | string | 建议文件名；留空按 URL 末段推断，冲突自动加序号 |
| `headers` | object | 自定义请求头 |
| `saveAs` | boolean | 是否弹出目录选择器让用户选择保存位置 |
| `onload` | `(resp: object) => void` | 下载成功回调，含 `filename / size / status` |
| `onerror` | `(err: object) => void` | 失败回调 |

下载默认落到配置目录 `downloads/`；`User-Agent` 由配置 `userscript.user_agent` 提供。

### 5.9 通知

| 方法 | 签名 | 说明 |
|---|---|---|
| `GM.notification` | `(details: object) => NotificationHandle` | 在状态栏展示通知并记日志，支持点击与超时回调 |

`details` 字段：

| 字段 | 类型 | 说明 |
|---|---|---|
| `title` | string | 通知标题；缺省用脚本名 |
| `text` | string | 通知正文 |
| `image` | string | 通知图标地址（第一版不渲染） |
| `timeout` | number | 自动关闭毫秒数；0 不自动关闭 |
| `onclick` | `() => void` | 点击通知回调 |
| `ondone` | `() => void` | 通知关闭回调 |

返回句柄含 `id / onclick() / ondone()`；系统级原生通知暂未接入。

### 5.10 请求拦截器

`GM.registerInterceptor` 注册一个页面 `fetch` 请求/响应拦截器：请求到达服务器前先经过 `onRequest`（可改 query/headers/body），响应回到业务代码前经过 `onResponse`（可改 status/headers/body）。

```js
GM.registerInterceptor({
  match: /weread\.qq\.com\/web\/reader/,   // 正则 / 字符串 / 数组，缺省匹配全部
  onRequest: async function (context, request) {
    request.headers['X-Custom'] = '1';
    // request.url / request.method / request.body 均可改
    // request.forward = 'host';  // 置为 host 改由宿主代发，绕过 WebView 同源策略
    return request;
  },
  onResponse: async function (context, request, response) {
    response.status = 200;
    // response.headers / response.body 文本可改
    return response;
  }
});
```

`spec` 字段：

| 字段 | 类型 | 说明 |
|---|---|---|
| `match` | RegExp \| string \| Array | 匹配请求 URL；正则原样测试，字符串子串包含，数组任一命中；缺省匹配全部 |
| `onRequest` | `(context, request) => request \| Promise<request>` | 发出前回调，可改 `method/url/headers/body/forward` |
| `onResponse` | `(context, request, response) => response \| Promise<response>` | 响应回来后回调，可改 `status/headers/body` |

`context` 含 `url / method / script`；`request`/`response` 为普通对象。钩子可返回 Promise，垫片异步等待；多个拦截器按注册顺序链式执行。

**宿主转发**：在 `onRequest` 里把 `request.forward` 置为 `'host'`，该请求即改由宿主 `GM_xmlhttpRequest` 链路（reqwest 后台线程）代发，绕过 WebView 同源策略与 CORS 限制；响应回到垫片后仍走 `onResponse` 改写，再重建 Response 返回页面。缺省 `'browser'` 走页面原生 fetch。

- 宿主请求是独立 HTTP 客户端，**不携带** WebView 站点 Cookie；需要鉴权时由脚本在 `headers` 手动加 `Cookie`。
- 转发复用 `gm_xhr` IPC 链路；宿主代发失败会以 `TypeError` 拒绝该 fetch Promise。
- 目标服务器仍按自身鉴权/跨域策略响应，宿主转发不保证一定能读取受限数据。

**限制**：

- 第一版只拦截页面 `fetch`，`XMLHttpRequest` 尚未包装。
- 请求体以文本形式透传；`FormData`/`Blob`/读流的结构化改写暂不支持。
- 响应体改写需先读成文本再重建 Response；二进制接口（图片等）不建议改 body。
- 拦截器在脚本运行期注册后常驻，脚本禁用不动态注销。
- WebView 原生发起的资源/导航请求不在垫片层拦截范围内。

## 6. 执行隔离与错误处理

- 每个脚本以独立 IIFE 包装，顶层变量互不泄漏。
- 脚本执行异常被垫片捕获并上报（状态栏提示 + 日志记录），不影响内置功能与其他脚本。
- 脚本内 `console.log/info/warn/error` 输出到 WebView 页面控制台（经 CDP `9223` 目标或 DevTools Console 查看）；宿主 `wxreader.log` 只记录脚本编译失败与运行时异常，不回传正常日志。排查脚本是否生效时，先在页面控制台核对垫片全局（如 `window.__wxMenu`、`window.__wxBoot`、`fetch` 是否已包装）是否就位。
- 脚本不能直接访问宿主文件系统、进程或内部配置。

## 7. 当前限制与未支持项

- 远程 `@require` / `@resource` 下载受 `userscript.allow_remote_require` 开关控制（默认关）；内容缓存到脚本目录 `cache/`，有效期 7 天，过期重新下载，失败回退旧缓存。暂无来源校验与完整性校验。
- `GM_download`、`GM_notification` 已支持；SPA 路由切换后会按新地址自动重新装配匹配脚本，已执行脚本不重复跑。
- 请求拦截器已支持页面 `fetch` 的 `onRequest/onResponse` 改写，可标记 `forward='host'` 转发宿主代发绕过 CORS；宿主请求为独立客户端，不携带站点 Cookie。`XMLHttpRequest` 尚未包装，WebView 原生资源/导航不在拦截范围；请求体仅文本透传，`FormData`/流的结构化改写暂不支持。
- 多脚本 `@require` 跨脚本去重共享：同一依赖只前置一次；循环依赖尚未检测处理。
- 未支持跨域 Cookie 访问（`GM_cookie`）；垫片仅可经 `document.cookie` 读取当前页同源 Cookie。
- 非 Windows 平台剪贴板写入与系统提示音预留未实现。

## 8. 示例脚本解读

`resources/userscript/demo-reading-helper.user.js` 依次演示：读取并累加访问次数、注入徽标样式、读取内嵌资源文本、注册菜单命令，以及跨域请求的调用形式。可复制到脚本目录后在「脚本管理」面板重载验证。

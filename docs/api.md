# 本地 HTTP 触发 API 文档

本文说明 WxReader 提供的本地 HTTP 触发接口：外部脚本、工具或自动化流程可通过
HTTP 请求等价点击工具栏 / 快捷键动作，无需操作窗口界面。对应源码：
`src/platform/http_api.rs`、`src/app/mod.rs`、`src/core/bridge.rs`、`src/core/settings.rs`。

## 1. 定位与边界

- API 暴露的是**应用动作**（工具栏按钮、快捷键等价操作），由统一的 `dispatch` 执行，
  与前端 IPC、托盘菜单走同一套动作分发。
- 动作请求在后台 HTTP 线程收到后，通过事件循环投递到主线程执行；接口在投递成功后
  立即返回，不等待动作完成。
- 配置写入（速度、语速、定时等）仍由选项 / 定时弹窗表单完成；API 只负责触发弹窗与
  无参动作，不直接改写偏好。

## 2. 启动与配置

API 服务在应用启动时按全局配置 `config.yaml` 的 `api` 段拉起；`enabled = false`
时不监听端口。配置项缺失或损坏时回退内置默认值。

| YAML 键 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `api.enabled` | bool | `true` | 是否启动本地 API 服务 |
| `api.host` | string | `127.0.0.1` | 监听地址，建议保持回环地址，不对外暴露 |
| `api.port` | u16 | `8780` | 监听端口 |

配置示例：

```yaml
api:
  enabled: true
  host: 127.0.0.1
  port: 8780
```

## 3. 端点一览

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| `GET` | `/api/health` | 健康检查，确认服务在线 |
| `GET` | `/api/actions` | 列出全部可触发动作标识与中文说明 |
| `GET` | `/api/action/{name}` | 触发指定动作（GET 便于浏览器直接访问） |
| `POST` | `/api/action/{name}` | 触发指定动作（与 GET 等价，推荐用于写操作） |

所有响应均为 `application/json; charset=utf-8`，并附带
`Access-Control-Allow-Origin: *` 头，便于本地浏览器调试。

### 3.1 健康检查

请求：

```bash
curl http://127.0.0.1:8780/api/health
```

响应 `200`：

```json
{ "ok": true, "service": "wxreader" }
```

### 3.2 动作清单

请求：

```bash
curl http://127.0.0.1:8780/api/actions
```

响应 `200`：

```json
{
  "service": "wxreader",
  "actions": [
    { "name": "help", "description": "打开帮助弹窗" },
    { "name": "auto", "description": "自动阅读开关" }
  ]
}
```

### 3.3 触发动作

请求：

```bash
curl -X POST http://127.0.0.1:8780/api/action/auto
```

命中动作时响应 `200`：

```json
{ "ok": true, "action": "auto" }
```

未命中动作时响应 `404`：

```json
{ "ok": false, "error": "unknown action", "action": "nope" }
```

路径不存在时响应 `404`：

```json
{ "ok": false, "error": "not found" }
```

## 4. 动作清单

动作标识与 `ActionKind` 一一对应，名称为 `snake_case`。

| 标识 | 说明 | 等价入口 |
| --- | --- | --- |
| `help` | 打开帮助弹窗 | 工具栏 / F1 |
| `about` | 打开关于弹窗 | 工具栏 / F2 |
| `sponsor` | 打开赞助弹窗 | 工具栏 / F3 |
| `home` | 回到首页 | 工具栏 / F4 |
| `refresh` | 刷新当前页面 | 工具栏 / F5 |
| `pinned` | 收起 / 展开顶部工具栏 | 工具栏 / F6 |
| `export` | 导出当前笔记 | 工具栏 / F8 |
| `theme` | 切换阅读主题 | 工具栏 / F9 |
| `auto` | 自动阅读开关 | 工具栏 / F10 |
| `listen` | 语音听读播放 / 暂停 | 工具栏 |
| `fullscreen` | 切换全屏 | 工具栏 / F11 |
| `options` | 打开选项设置弹窗 | 工具栏 / F12 |
| `speed_down` | 降低滚动速度 | 快捷键 `-` |
| `speed_up` | 提高滚动速度 | 快捷键 `=` |
| `timing` | 打开定时设置弹窗 | 工具栏 |
| `quit` | 退出应用 | 托盘菜单 / Alt+Q |

### 4.1 触发语义说明

- `auto`、`listen`、`pinned`、`fullscreen` 为开关型动作，重复触发在两种状态间切换。
- `options`、`timing`、`help`、`about`、`sponsor` 仅打开对应弹窗，表单提交仍由弹窗内完成。
- `speed_down`、`speed_up` 按当前速度步幅调整，取值受全局配置 `reader.speed_range` 约束。
- `quit` 会保存窗口尺寸与最近地址后退出应用，调用前请确认无未保存内容。
- `export`、`theme`、`listen` 仅在处于阅读页且页面加载就绪时生效；其他状态下调用为空操作。

## 5. 安全说明

- 服务默认仅绑定 `127.0.0.1`，不对外网暴露；不要把 `api.host` 改为 `0.0.0.0`
  或局域网地址，除非明确知晓风险。
- 接口不做鉴权：任何能访问本机回环端口的进程都可触发动作（包括退出应用）。
  本机若运行不可信程序，建议在配置中关闭 `api.enabled`。
- 端口被占用或无监听权限时，服务启动失败会在标准错误输出日志，应用其余功能不受影响。

## 6. 源码落点

| 模块 | 职责 |
| --- | --- |
| `platform/http_api.rs` | HTTP 服务启动、路由分发、JSON 响应与动作解析 |
| `core/bridge.rs` | `ActionKind` 动作枚举、名称与说明元信息、名称反查 |
| `core/settings.rs` | `ApiConfig` 配置结构与默认值，来自全局 YAML |
| `app/mod.rs` | `TriggerAction` 事件接入，投递到统一 `dispatch` |

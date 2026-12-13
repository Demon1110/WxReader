// ==UserScript==
// @name 阅读助手示例
// @namespace wxreader/demo
// @version 0.1.0
// @description 演示内置脚本运行时支持的存储、样式、菜单、资源与跨域请求能力
// @match https://weread.qq.com/web/reader/*
// @run-at document-end
// @grant GM_setValue
// @grant GM_getValue
// @grant GM_addStyle
// @grant GM_registerMenuCommand
// @grant GM_xmlhttpRequest
// @grant GM_getResourceText
// @resource tipText data:text/plain;charset=utf-8,你好微信读书
// ==/UserScript==

'use strict';

// 1. 键值存储：按脚本分桶持久化，刷新后仍在。
var count = Number(GM.getValue('visitCount', 0)) + 1;
GM.setValue('visitCount', count);

// 2. 注入一段样式（页面内直出 <style>）。
GM.addStyle(
  '.wx-demo-badge { position: fixed; right: 16px; bottom: 16px; background: #1677ff;' +
  ' color: #fff; border-radius: 8px; padding: 8px 12px; font-size: 12px; z-index: 9999; }'
);

// 3. 读取 @resource 声明的内嵌资源文本。
var tip = GM.getResourceText('tipText');

// 4. 注册菜单命令：打开「设置 - 脚本管理」面板即可点击执行。
GM.registerMenuCommand('提示访问次数', function () {
  unsafeWindow.alert(tip + '，本脚本已访问 ' + count + ' 次');
});

// 5. 跨域请求示例（远程 @require/@resource 下载默认关闭，这里仅演示调用形式）。
// GM.GM_xmlhttpRequest({
//   method: 'GET',
//   url: 'https://example.com/api',
//   onload: function (resp) { console.log(resp.responseText); },
//   onerror: function (err) { console.error(err); }
// });

console.log('[' + GM_info.name + '] 已加载，访问次数', count);

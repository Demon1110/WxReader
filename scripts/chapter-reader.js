/*!
 * chapter-reader.js
 * 微信读书章节正文逆向抓取脚本（独立版，可在阅读页控制台直接运行）
 *
 * 逆向全流程：
 *   1. 网络拦截：包装 fetch / XMLHttpRequest，捕获章节分片接口响应；
 *   2. 分片识别：URL 形如 /web/book/chapter/e_0、e_1、e_3（或 t_0、t_1），正则提取分片键；
 *   3. 分片缓存：按分片键缓存响应体，翻章后需 reset 清空，避免跨章串文；
 *   4. 格式判断：e_0 去掉首部 32 字符校验位后首字符为 `{` 时为 TXT 格式（t_0/t_1），
 *      否则为标准 XHTML（e_0/e_1/e_3）；
 *   5. 解码还原：
 *      - 每片去掉首部 32 字符 MD5 校验位后按序拼接；
 *      - 整体去掉首字符；
 *      - 依据编码串尾部字节推导置换位置，逆序成对交换还原原序；
 *      - 容错 Base64（URL-safe 归一、补填充、过滤非法字符）按位重组为 UTF-8 字符串；
 *      - Base64 按 3 字节分组，跨分片边界不可逐片独立解码，必须先拼接；
 *   6. 正文抽取：DOMParser 按 XHTML 解析，取 h1~h4、p 文本，空白压平，段落以空行分隔；
 *   7. 去重输出：按分片组合长度生成指纹，同一章不重复回传；可手动取当前章或导出 txt。
 *
 * 运行：在 https://weread.qq.com/web/reader/... 页面控制台粘贴本文件即自动安装拦截；
 *       翻到目标章节后调用 WxReaderChapter.capture()，或直接读取 WxReaderChapter.last()。
 *
 * 暴露接口：
 *   WxReaderChapter.capture()   解码当前已缓存分片，返回纯文本（未就绪为空串）
 *   WxReaderChapter.last()      最近一次成功解码的纯文本
 *   WxReaderChapter.reset()     清空分片缓存与去重指纹
 *   WxReaderChapter.dump(name)  把最近文本下载为 .txt
 *   WxReaderChapter.shards()    当前缓存的分片键与长度（排查用）
 *   页面可全局挂载 onChapterText(text) 接收自动解码结果
 */
(function (global) {
    'use strict';

    // --------------------------- 运行状态 ---------------------------

    const Net = {
        installed: false,
        shards: {},
        emittedKey: '',
        lastText: ''
    };

    // --------------------------- 分片识别与缓存 ---------------------------

    /** 从章节接口 URL 提取分片标识：e_0/e_1/e_3/e_2 或 t_0/t_1。 */
    function shardKeyOf(url) {
        const m = String(url || '').match(/chapter\/(e_\d|t_\d)/);
        return m ? m[1] : null;
    }

    /** 缓存一片完整响应；到齐后尝试解码并回传。 */
    function storeShard(url, body) {
        const k = shardKeyOf(url);
        if (k && body != null) Net.shards[k] = String(body);
        maybeEmitChapter();
    }

    // --------------------------- 网络拦截安装 ---------------------------

    /** 包装 fetch 与 XHR，需在页面业务脚本发起请求之前安装。 */
    function installNetCapture() {
        if (Net.installed) return;
        Net.installed = true;

        const of = global.fetch;
        global.fetch = function () {
            let url = arguments[0];
            if (typeof url === 'object' && url) url = url.url;
            try {
                return of.apply(this, arguments).then(function (r) {
                    try { r.clone().text().then(function (t) { storeShard(url, t); }); } catch (e) {}
                    return r;
                });
            } catch (e) {
                return of.apply(this, arguments);
            }
        };

        const oo = XMLHttpRequest.prototype.open;
        const os = XMLHttpRequest.prototype.send;
        XMLHttpRequest.prototype.open = function (m, u) {
            this.__u = u;
            return oo.apply(this, arguments);
        };
        XMLHttpRequest.prototype.send = function () {
            const x = this;
            x.addEventListener('load', function () { storeShard(x.__u, x.responseText); });
            return os.apply(this, arguments);
        };
    }

    // --------------------------- 解码还原 ---------------------------

    /** 容错 base64 解码：URL-safe 字符归一、补填充、过滤非法字符后按位还原 UTF-8。 */
    function b64DecodeUtf8(data) {
        data = data.replace(/-/g, '+').replace(/_/g, '/');
        const pad = data.length % 4;
        if (pad > 0) data += '='.repeat(4 - pad);
        data = data.replace(/[^A-Za-z0-9+/=]/g, '');
        const idx = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
        let bits = '';
        for (let i = 0; i < data.length; i++) {
            const ch = data[i];
            if (ch === '=') continue;
            const v = idx.indexOf(ch);
            if (v < 0) continue;
            bits += v.toString(2).padStart(6, '0');
        }
        const bytes = [];
        for (let j = 0; j + 8 <= bits.length; j += 8) {
            bytes.push(parseInt(bits.slice(j, j + 8), 2));
        }
        return new TextDecoder('utf-8').decode(Uint8Array.from(bytes));
    }

    /** 依据编码串尾部字节推导需要交换的位置（与前端置换算法对应）。 */
    function swapPositions(encoded) {
        const length = encoded.length;
        if (length < 4) return [];
        if (length < 11) return [0, 2];

        const n = Math.min(4, Math.floor((length + 9) / 10));
        const tmpParts = [];
        for (let i = length; i >= length - n + 1; i--) {
            let byte = encoded.charCodeAt(i - 1);
            let bin = '';
            do {
                bin = (byte % 2) + bin;
                byte = Math.floor(byte / 2);
            } while (byte !== 0);
            tmpParts.push(String(parseInt(bin, 4) || 0));
        }
        const tmp = tmpParts.join('');

        const result = [];
        const m = length - n - 2;
        const step = String(m).length;
        let i = 1;
        while (result.length < 10 && i + step - 1 < tmp.length) {
            const a = parseInt(tmp.slice(i - 1, i - 1 + step), 10) || 0;
            result.push(a % m);
            const end2 = Math.min(i + step, tmp.length);
            if (i + 1 <= tmp.length) {
                const b = parseInt(tmp.slice(i, end2), 10) || 0;
                result.push(b % m);
            }
            i += step;
        }
        return result;
    }

    /** 按推导位置把被交换的字符还原回原序。 */
    function reverseSwaps(encoded, positions) {
        const chars = encoded.split('');
        for (let i = positions.length; i >= 1; i -= 2) {
            for (let k = 1; k >= 0; k--) {
                const left = positions[i - 1] + k + 1;
                const right = positions[i - 2] + k + 1;
                const l = left - 1, r = right - 1;
                const t = chars[l]; chars[l] = chars[r]; chars[r] = t;
            }
        }
        return chars.join('');
    }

    /** 去掉响应首部 32 字符 MD5 校验位。 */
    function bodyOf(resp) {
        if (!resp || resp.length <= 32) return '';
        return resp.slice(32);
    }

    /**
     * 多片编码体先拼接，再整体去首字符、置换还原、base64 解码。
     * base64 按 3 字节分组，跨分片边界不可独立解码。
     */
    function decodeShards(resps) {
        const body = resps.map(bodyOf).filter(Boolean).join('');
        if (!body) return '';
        const encoded = body.slice(1);
        const restored = reverseSwaps(encoded, swapPositions(encoded));
        return b64DecodeUtf8(restored);
    }

    /** e_0 以 `{` 开头表示 TXT 格式，走 t_0/t_1；否则走 e_0/e_1/e_3。 */
    function currentShardKeys() {
        const e0 = bodyOf(Net.shards['e_0'] || '');
        if (e0.charAt(0) === '{') return ['t_0', 't_1'];
        return ['e_0', 'e_1', 'e_3'];
    }

    /** 解码当前章 XHTML；分片未到齐时返回空串。 */
    function decodeChapterXhtml() {
        const keys = currentShardKeys();
        const resps = keys.map(function (k) { return Net.shards[k]; });
        if (resps.some(function (r) { return !r; })) return '';
        return decodeShards(resps);
    }

    // --------------------------- 正文抽取 ---------------------------

    /** 从 XHTML 抽取标题与正文段落，按段以空行分隔。 */
    function xhtmlToText(xhtml) {
        if (!xhtml) return '';
        let doc;
        try {
            doc = new DOMParser().parseFromString(xhtml, 'application/xhtml+xml');
        } catch (e) {
            return '';
        }
        const out = [];
        doc.querySelectorAll('h1, h2, h3, h4, p').forEach(function (el) {
            const t = (el.textContent || '').replace(/\s+/g, ' ').trim();
            if (t) out.push(t);
        });
        return out.join('\n\n');
    }

    /** 解码并抽取当前章纯文本。 */
    function extractChapterText() {
        return xhtmlToText(decodeChapterXhtml());
    }

    // --------------------------- 去重与出口 ---------------------------

    /** 当前分片组合的去重标识，避免同一章重复回传。 */
    function chapterEmittedKey() {
        return currentShardKeys().map(function (k) {
            return k + ':' + (Net.shards[k] ? Net.shards[k].length : 0);
        }).join('|');
    }

    /** 分片到齐后自动解码回传。 */
    function maybeEmitChapter() {
        const text = extractChapterText();
        if (!text) return;
        const key = chapterEmittedKey();
        if (key === Net.emittedKey) return;
        Net.emittedKey = key;
        Net.lastText = text;

        if (typeof global.onChapterText === 'function') {
            global.onChapterText(text);
        } else {
            const count = text.replace(/\s/g, '').length;
            console.log('[chapter-reader] 已抓取正文 ' + count + ' 字');
        }
    }

    /** 手动触发一次正文抓取：直接解码已缓存分片并返回纯文本。 */
    function captureChapterText() {
        const text = extractChapterText();
        if (!text) {
            console.warn('[chapter-reader] 章节正文尚未就绪');
            return '';
        }
        Net.lastText = text;
        Net.emittedKey = chapterEmittedKey();
        const count = text.replace(/\s/g, '').length;
        console.log('[chapter-reader] 已抓取正文 ' + count + ' 字');
        return text;
    }

    /** 清空分片缓存（翻章后调用，避免跨章串文）。 */
    function resetNet() {
        Net.shards = {};
        Net.emittedKey = '';
        Net.lastText = '';
    }

    /** 把最近一次正文导出为 .txt 下载。 */
    function dump(name) {
        const text = Net.lastText || captureChapterText();
        if (!text) return;
        const blob = new Blob([text], { type: 'text/plain;charset=utf-8' });
        const a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = (name || 'chapter') + '.txt';
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
        URL.revokeObjectURL(a.href);
    }

    // --------------------------- 安装与暴露 ---------------------------

    installNetCapture();

    global.WxReaderChapter = {
        capture: captureChapterText,
        last: function () { return Net.lastText; },
        reset: resetNet,
        dump: dump,
        shards: function () {
            const out = {};
            Object.keys(Net.shards).forEach(function (k) { out[k] = Net.shards[k].length; });
            return out;
        }
    };
})(window);

// --------------------------- 基础支持 ---------------------------

/**
 * 判断当前是否为阅读页（/web/reader/**）。
 * 自动滚动、选中监听、听读跟随等注入行为仅在阅读页生效，首页等其他页面不自动滚动。
 */
function isReaderPage() {
    return location.pathname.indexOf('/web/reader/') === 0;
}

/**
 * 在元素上模拟鼠标按下事件
 * @param {string|HTMLElement} selector
 */
function pressMouseKey(selector) {
    let element = (selector instanceof HTMLElement) ? selector : document.querySelector(selector);
    if (element) {
        let clickEvent = document.createEvent('MouseEvent');
        clickEvent.initMouseEvent(
            'click',
            false,
            false,
            window,
            0,
            0,
            0,
            0,
            0,
            false,
            false,
            false,
            false,
            0,
            null
        );
        element.dispatchEvent(clickEvent);
        return true;
    }
    return false;
}

/**
 * 模拟发送键盘事件
 * @param {number} key_code
 */
function fireKeyEvent(key_code) {
    const ke = new KeyboardEvent('keydown', {
        bubbles: true, cancelable: true, keyCode: key_code
    });
    document.body.dispatchEvent(ke);
}

// --------------------------- 切换主题 ---------------------------

/**
 * 点击切换主题
 */
function changeTheme() {
    const white = document.querySelector('.readerControls_item.white')
    const dark = document.querySelector('.readerControls_item.dark')
    white && pressMouseKey(white);
    dark && pressMouseKey(dark);
}

// --------------------------- 导出笔记 ---------------------------

/**
 * 获取格式化后的内容
 * @param {string} prefix
 * @param {string} para
 */
function formatContent(prefix, para) {
    let result = [];
    let contents = para.split('\n');
    for (let i = 0; i < contents.length; i++) {
        contents[i].replace(/\s*/g, '').length > 0 &&
        result.push(prefix + contents[i]);
    }
    return result.join('\n' + prefix + '\n');
}

/**
 * 获取格式化后的想法
 * @param {string} para
 * @param {string} thought
 */
function formatNoteThought(para, thought) {
    let t = formatContent('  > ', para);
    let l = '    >> 想法：\n    >>';
    let p = formatContent('    >> ', thought);
    return [t, l, p].join('\n') + '\n';
}

/**
 * 获取格式化后的段落
 * @param {string} para
 */
function formatNoteParagraph(para) {
    return formatContent('  > ', para) + '\n';
}

/**
 * 获取格式化后的章节标题
 * @param {string} title
 */
function formatNoteTitle(title) {
    return '## ' + title + '\n';
}

/**
 * 获取格式化后的书名标题
 * @param {string} header
 */
function formatNoteHeader(header) {
    return '# 《' + header + '》读书笔记\n';
}

/**
 * 导出笔记
 */
function exportNotes() {
    let notes_elements = document.querySelectorAll('.sectionListItem');
    if (notes_elements.length === 0) {
        return alert('你还没有做笔记哦！');
    }

    let book = document.querySelector('.readerCatalog_bookInfo_title_txt').innerText;
    let notes = [formatNoteHeader(book)];
    for (let i = 0; i < notes_elements.length; i++) {
        let ele = notes_elements[i];
        let titles = ele.getElementsByClassName('sectionListItem_title');
        let abstracts = ele.getElementsByClassName('abstract');
        let texts = ele.getElementsByClassName('text');
        titles.length > 0 && notes.push(formatNoteTitle(titles[0].innerText));
        if (abstracts.length > 0) {
            const note = formatNoteThought(abstracts[0].innerText, texts[0].innerText)
            notes.push(note);
        } else {
            notes.push(formatNoteParagraph(texts[0].innerText));
        }
    }
    savedNotes(`${book}.md`, notes.join('\n'));
}

// --------------------------- 缓存数据 ---------------------------

const Action = {
    ScrollToEnd: 1,
    ReadingFinished: 2
}

const Cache = {
    HasSelection: false
}

// --------------------------- 选中状态 ---------------------------

/**
 * 监听选中状态
 */
function watchSelection() {
    const MutationObserver = window['MutationObserver'] || window['WebKitMutationObserver'] || window['MozMutationObserver']

    const observer = new MutationObserver(function (mutations) {
        mutations.forEach(function (mutation) {
            if (mutation.type === 'attributes') {
                Cache.HasSelection = mutation.target.style.display ? false : true;
                updateState(`选中状态改变 ${Cache.HasSelection}`);
            }
        });
    });

    const listen = (e) => {
        e && observer.observe(e, {
            attributes: true,
            // attributeFilter: ['style'],
            childList: true
        });
    }

    /**
     * 选中监听
     */
    function watch() {
        document.addEventListener('selectionchange', function () {
            let selection = window.getSelection()
            Cache.HasSelection = selection && selection.toString() !== '';
        })
        const element_toolbar = document.querySelector('.reader_toolbar_container');
        listen(element_toolbar);
    }

    // reader_toolbar_container 在加载后并未创建，因此先要监听他的父节点
    const element_container = document.querySelector('.renderTargetContainer');
    const observer_container = new MutationObserver(function (mutations) {
        mutations.forEach(function (mutation) {
            for (const node of mutation.addedNodes) {
                if (node.className === 'reader_toolbar_container') {
                    watch();
                    break;
                }
            }
        })
    });
    observer_container.observe(element_container, {
        childList: true,
    });

    const element_catalog = document.querySelector('.readerCatalog');
    const element_note = document.querySelector('.readerNotePanel');
    listen(element_catalog);
    listen(element_note);
}

// --------------------------- 自动滚动 ---------------------------

/**
 * 是否已滚动到底部
 */
function isScrollToEnd() {
    // 变量scrollTop是滚动条滚动时，滚动条上端距离顶部的距离
    const scrollTop = document.documentElement.scrollTop || document.body.scrollTop;
    // 变量windowHeight是可视区的高度
    const windowHeight = document.documentElement.clientHeight || document.body.clientHeight;
    // 变量scrollHeight是滚动条的总高度（当前可滚动的页面的总高度）
    const scrollHeight = document.documentElement.scrollHeight || document.body.scrollHeight;
    // 滚动条到底部
    return scrollTop + windowHeight >= scrollHeight;
}

/**
 * 滚动监听
 */
function watchScroll() {
    document.onscroll = function () {
        if (!isReaderPage()) {
            return;
        }
        if (isScrollToEnd()) {
            sendAction(Action.ScrollToEnd);
        }
    };
}

/**
 * 切换下一章
 */
function nextChapter() {
    if (isPageLoading()) return;

    resetNet();
    let element = document.querySelector('.readerFooter_button');
    if (element) {
        // 下一章: 按下向右按键（按键码39）
        updateState('正在切换下一章')
        fireKeyEvent(39);
    } else {
        // 找不到下一章时，查看全文是否已结束
        let done = document.querySelector('.readerFooter_ending');
        if (done) {
            updateState('全书完.');
            sendAction(Action.ReadingFinished);
            alert('全书完.')
        }
    }
    Cache.HasSelection = false;
}

/**
 * 页面是否正在加载中
 * @return {boolean}
 */
function isPageLoading() {
    return document.querySelector('.readerChapterContentLoading') ? true : false;
}

/**
 * 执行滚动
 * 调用此方法的间隔必须大于 16.7 ms
 */
function doScroll(offset_y = 0) {
    if (!isReaderPage()) {
        return;
    }

    if (isPageLoading()) {
        updateState("页面加载中...");
        return;
    }

    if (Cache.HasSelection) {
        updateState("暂停");
        return;
    }

    if (isScrollToEnd()) {
        sendAction(Action.ScrollToEnd);
        return;
    }

    const top = (document.documentElement.scrollTop || document.body.scrollTop) + offset_y;
    scroll({left: 0, top: top, behavior: 'auto'});
    updateState(`自动阅读中...`);
}

// --------------------------- 正文抓取（章节接口拦截与解码） ---------------------------

const Net = {
    installed: false,
    shards: {},
    emittedKey: ''
};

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

/** 包装 fetch 与 XHR，需在页面业务脚本发起请求之前安装。 */
function installNetCapture() {
    if (Net.installed) return;
    Net.installed = true;

    const of = window.fetch;
    window.fetch = function () {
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

/** 从解码 XHTML 提取正文段落与图片地址（封面图等）。 */
function extractChapter(xhtml) {
    const result = { text: '', images: [] };
    if (!xhtml) return result;
    let doc;
    try {
        doc = new DOMParser().parseFromString(xhtml, 'application/xhtml+xml');
    } catch (e) {
        return result;
    }
    doc.querySelectorAll('img').forEach(function (img) {
        let src = img.getAttribute('src');
        if (src) {
            try { src = new URL(src, location.href).href; } catch (e) {}
            result.images.push(src);
        }
    });
    const out = [];
    doc.querySelectorAll('h1, h2, h3, h4, p').forEach(function (el) {
        const t = (el.textContent || '').replace(/\s+/g, ' ').trim();
        if (t) out.push(t);
    });
    result.text = out.join('\n\n');
    return result;
}

/** 解码并抽取当前章纯文本。 */
function extractChapterText() {
    return xhtmlToText(decodeChapterXhtml());
}

/** 当前分片组合的去重标识，避免同一章重复回传。 */
function chapterEmittedKey() {
    return currentShardKeys().map(function (k) {
        return k + ':' + (Net.shards[k] ? Net.shards[k].length : 0);
    }).join('|');
}

/** 分片到齐后自动解码回传 Rust。 */
function maybeEmitChapter() {
    const text = extractChapterText();
    if (!text) return;
    const key = chapterEmittedKey();
    if (key === Net.emittedKey) return;
    Net.emittedKey = key;
    if (typeof window.sendChapterText === 'function') {
        window.sendChapterText(text);
    }
    const count = text.replace(/\s/g, '').length;
    updateState(`已抓取正文 ${count} 字`);
}

/** 清空分片缓存（翻章后调用，避免跨章串文）。 */
function resetNet() {
    Net.shards = {};
    Net.emittedKey = '';
    ttsStop();
}

/** 手动触发一次正文抓取：直接解码已缓存分片并回传 Rust。 */
function captureChapterText() {
    const text = extractChapterText();
    if (!text) {
        updateState('章节正文尚未就绪');
        return;
    }
    if (typeof window.sendChapterText === 'function') {
        window.sendChapterText(text);
    }
    const count = text.replace(/\s/g, '').length;
    updateState(`已抓取正文 ${count} 字`);
}

// --------------------------- 书籍导出（全书 EPUB） ---------------------------

/** 纯 JS MD5，返回十六进制小写串，供内部 id 编码使用。 */
function md5Hex(input) {
    function toBytes(str) {
        const utf8 = unescape(encodeURIComponent(str));
        const bytes = [];
        for (let i = 0; i < utf8.length; i++) bytes.push(utf8.charCodeAt(i));
        return bytes;
    }
    function rotl(n, x) { return (x << n) | (x >>> (32 - n)); }
    const msg = toBytes(String(input));
    const bitLen = msg.length * 8;
    msg.push(0x80);
    while (msg.length % 64 !== 56) msg.push(0);
    // 追加 64 位长度（低 32 位 + 高 32 位），本处文本长度不超过 2^32，高字为 0
    const low = bitLen >>> 0;
    msg.push(low & 0xff, (low >>> 8) & 0xff, (low >>> 16) & 0xff, (low >>> 24) & 0xff);
    msg.push(0, 0, 0, 0);

    let a0 = 0x67452301, b0 = 0xefcdab89, c0 = 0x98badcfe, d0 = 0x10325476;
    const K = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391
    ];
    const S = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21
    ];

    function blockIndex(i, g) {
        if (g < 16) return g;
        if (g < 32) return (5 * g + 1) % 16;
        if (g < 48) return (3 * g + 5) % 16;
        return (7 * g) % 16;
    }

    for (let off = 0; off < msg.length; off += 64) {
        const M = [];
        for (let i = 0; i < 16; i++) {
            M[i] = (msg[off + i * 4]) | (msg[off + i * 4 + 1] << 8) |
                (msg[off + i * 4 + 2] << 16) | (msg[off + i * 4 + 3] << 24);
        }
        let A = a0, B = b0, C = c0, D = d0;
        for (let g = 0; g < 64; g++) {
            let F, gidx;
            if (g < 16) {
                F = (B & C) | (~B & D); gidx = g;
            } else if (g < 32) {
                F = (D & B) | (~D & C); gidx = (5 * g + 1) % 16;
            } else if (g < 48) {
                F = B ^ C ^ D; gidx = (3 * g + 5) % 16;
            } else {
                F = C ^ (B | ~D); gidx = (7 * g) % 16;
            }
            F = (F + A + K[g] + M[gidx]) | 0;
            A = D; D = C; C = B;
            B = (B + rotl(S[g], F)) | 0;
        }
        a0 = (a0 + A) | 0; b0 = (b0 + B) | 0; c0 = (c0 + C) | 0; d0 = (d0 + D) | 0;
    }
    function hex(n) {
        let out = '';
        for (let i = 0; i < 4; i++) {
            out += ((n >>> (i * 8)) & 0xff).toString(16).padStart(2, '0');
        }
        return out;
    }
    return hex(a0) + hex(b0) + hex(c0) + hex(d0);
}

/**
 * 数字 / 字符串 id → 内部哈希（b / c）。算法移植自 headless idcode.js，
 * 已用书架 bookId 与章节 chapterUid 样本校验一致。
 */
function encodeId(id) {
    const md5 = md5Hex(String(id));
    let strSub = md5.slice(0, 3);

    let parts;
    if (/^\d*$/.test(String(id))) {
        const slices = [];
        const raw = String(id);
        for (let a = 0; a < raw.length; a += 9) {
            const chunk = raw.slice(a, Math.min(a + 9, raw.length));
            slices.push(parseInt(chunk, 10).toString(16));
        }
        parts = ['3', slices];
    } else {
        let hex = '';
        for (let i = 0; i < String(id).length; i += 1) {
            hex += String(id).charCodeAt(i).toString(16);
        }
        parts = ['4', [hex]];
    }

    strSub += parts[0];
    strSub += '2' + md5.slice(md5.length - 2);

    const chunks = parts[1];
    for (let j = 0; j < chunks.length; j += 1) {
        let len = chunks[j].length.toString(16);
        if (len.length === 1) len = '0' + len;
        strSub += len + chunks[j];
        if (j < chunks.length - 1) strSub += 'g';
    }

    if (strSub.length < 20) strSub += md5.slice(0, 20 - strSub.length);
    strSub += md5Hex(strSub).slice(0, 3);
    return strSub;
}

/** 内部哈希 → 数字 id（尽力解码；非数字类型返回空串）。 */
function decodeId(encoded) {
    const s = String(encoded || '');
    const type = s[3];
    if (type !== '3') return { type: type, id: '' };
    let pos = 7;
    const end = s.length - 3;
    const slices = [];
    while (pos < end) {
        const len = parseInt(s.slice(pos, pos + 2), 16);
        const chunk = s.slice(pos + 2, pos + 2 + len);
        slices.push(parseInt(chunk, 16).toString(10));
        pos += 2 + len;
        if (s[pos] === 'g') pos += 1;
    }
    return { type: type, id: slices.join('') };
}

/** 前端内置哈希（非 md5/sha），返回十六进制小写串。 */
function getHash(str) {
    let h1 = 0x15051505;
    let h2 = h1;
    const len = str.length;
    for (let i = len - 1; i > 0; i -= 2) {
        h1 = 0x7fffffff & (h1 ^ (str.charCodeAt(i) << ((len - i) % 30)));
        h2 = 0x7fffffff & (h2 ^ (str.charCodeAt(i - 1) << (i % 30)));
    }
    return (h1 + h2).toString(16).toLowerCase();
}

/** 对象按键排序序列化为 `k=encodeURIComponent(v)&...`。 */
function formatSortedQuery(obj) {
    return Object.keys(obj).sort().map(function (k) {
        return k + '=' + encodeURIComponent(obj[k]);
    }).join('&');
}

/**
 * 解析阅读页 URL 中的书籍内部哈希。
 * URL 尾段 = 书籍内部哈希 + 章节内部哈希直接拼接；单片数字 id 的编码结果固定 24 位，
 * 这里只取前段用于反解数字 bookId。
 */
function readerBookHash() {
    const m = location.pathname.match(/\/web\/reader\/([a-z0-9]+)/);
    return m ? m[1].slice(0, 24) : '';
}

/** 读取前端 SSR 注入的书籍元信息（书名/作者/封面/格式）。 */
function initialBookInfo() {
    const st = window.__INITIAL_STATE__;
    return (st && st.reader && st.reader.bookInfo) || {};
}

/** 同源 POST JSON，返回解析结果；不抛异常，失败交由上层判断。 */
async function apiPost(path, payload) {
    const resp = await fetch(path, {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload)
    });
    const text = await resp.text();
    let json = null;
    try { json = JSON.parse(text); } catch (e) { json = null; }
    return { status: resp.status, json: json, text: text };
}

/** 拉取章节清单（publicchapterInfos → data[0].updated[]）。 */
async function fetchOutline(bookId) {
    const { json } = await apiPost('/web/book/publicchapterInfos', { bookIds: [bookId] });
    const arr = (json && json.data && json.data[0] && json.data[0].updated) || [];
    return arr.map(function (c) {
        return {
            chapterUid: String(c.chapterUid),
            chapterIdx: c.chapterIdx,
            title: c.title || ('第' + c.chapterIdx + '章'),
            level: c.level || 1,
            wordCount: c.wordCount || 0
        };
    });
}

/** 主动拉取并解码单章正文与图片；复用现有分片解码函数。 */
async function fetchChapterContent(book, chapter) {
    const bookId = String(book.bookId);
    const uid = String(chapter.chapterUid);
    const format = book.format === 'txt' ? 'txt' : 'epub';
    const b = encodeId(bookId);
    const c = encodeId(uid);
    const ct = Math.floor(Date.now() / 1000);
    const payload = {
        b: b,
        c: c,
        r: Math.floor(Math.random() * 1e8),
        st: 0,
        ct: ct,
        ps: encodeId(String(ct - 1)),
        pc: encodeId(String(ct)),
        sc: 0
    };
    payload.s = getHash(formatSortedQuery(payload));

    const shards = format === 'txt' ? ['t_0', 't_1'] : ['e_0', 'e_1', 'e_3'];
    const bodies = [];
    for (const sh of shards) {
        const { text } = await apiPost('/web/book/chapter/' + sh, payload);
        bodies.push(text || '');
    }
    const decoded = decodeShards(bodies);
    const extracted = extractChapter(decoded);
    // 解码体仍含标签时说明是未解析的 XHTML，不再把原始源码当作正文带回。
    const isMarkup = /<[a-z][^>]*>/i.test(decoded);
    const text = extracted.text || (isMarkup ? '' : decoded.trim());
    return { text: text, images: extracted.images };
}

/**
 * 编排全书导出：解析书籍 → 章节清单 → 逐章正文，
 * 组装为 JSON 经 `sendEpubBook` 回传 Rust 组包 EPUB。
 */
async function exportBookEpub() {
    if (!isReaderPage()) {
        updateState('当前在首页，暂无可下载的书籍');
        return;
    }
    const info = initialBookInfo();
    const hash = readerBookHash();
    const decoded = decodeId(hash);
    const bookId = decoded.id;
    if (!bookId) {
        updateState('未能识别当前书籍');
        return;
    }

    updateState('正在获取章节目录…');
    let chapters;
    try {
        chapters = await fetchOutline(bookId);
    } catch (e) {
        updateState('获取章节目录失败');
        return;
    }
    if (!chapters.length) {
        updateState('未获取到章节目录');
        return;
    }

    const book = {
        bookId: bookId,
        format: info.format || 'epub',
        title: info.title || '未命名书籍',
        author: info.author || ''
    };
    const out = [];
    let coverImage = '';
    for (let i = 0; i < chapters.length; i++) {
        const ch = chapters[i];
        updateState('正在抓取章节 ' + (i + 1) + '/' + chapters.length + '：' + ch.title);
        let res = { text: '', images: [] };
        try { res = await fetchChapterContent(book, ch); } catch (e) { res = { text: '', images: [] }; }
        out.push({ title: ch.title, text: res.text });
        if (!coverImage && res.images && res.images[0]) coverImage = res.images[0];
        // 让出事件循环，避免长时阻塞页面
        await new Promise(function (r) { setTimeout(r, 30); });
    }

    if (typeof window.sendEpubBook === 'function') {
        window.sendEpubBook(JSON.stringify({
            title: book.title,
            author: book.author,
            cover: coverImage || info.cover || '',
            chapters: out
        }));
    }
    updateState('全书导出完成');
}

// --------------------------- TTS 听读（内置 SpeechSynthesis） ---------------------------

const Tts = {
    lines: [],
    index: 0,
    playing: false,
    paused: false,
    rate: 1.0,
    voice: null
};

/** 当前 WebView 是否支持语音合成。 */
function ttsSupported() {
    return typeof window.speechSynthesis !== 'undefined' && typeof window.SpeechSynthesisUtterance !== 'undefined';
}

/** 优先挑选普通话语音。 */
function ttsPickVoice() {
    if (!ttsSupported()) return;
    const voices = window.speechSynthesis.getVoices() || [];
    Tts.voice = voices.find(function (v) { return /zh[-_]CN/i.test(v.lang); })
        || voices.find(function (v) { return /^zh/i.test(v.lang); })
        || null;
}

/** 设置听读语速（0.5–2.0）。 */
function ttsSetRate(rate) {
    const r = Number(rate);
    Tts.rate = Number.isFinite(r) ? Math.min(2.0, Math.max(0.5, r)) : 1.0;
}

/**
 * 按朗读进度比例跟随滚动阅读区。
 * 正文由 canvas 位图绘制、无对应 DOM 段落节点，故不做节点高亮，仅做视觉跟随。
 */
function ttsFollowScroll() {
    if (!isReaderPage()) {
        return;
    }
    if (Tts.lines.length <= 1) return;
    const ratio = Tts.index / Tts.lines.length;
    const max = document.documentElement.scrollHeight - document.documentElement.clientHeight;
    if (max > 0) {
        scrollTo(0, Math.round(ratio * max));
    }
}

/** 从当前章纯文本拆分出朗读段落。 */
function ttsLoadLines() {
    const text = extractChapterText();
    Tts.lines = text.split(/\n\s*\n/).map(function (s) { return s.trim(); }).filter(Boolean);
    Tts.index = 0;
}

/** 朗读当前段落，结束后衔接下一段。 */
function ttsSpeakCurrent() {
    if (Tts.index >= Tts.lines.length) { ttsFinish(); return; }
    ttsFollowScroll();
    const utter = new SpeechSynthesisUtterance(Tts.lines[Tts.index]);
    utter.lang = 'zh-CN';
    utter.rate = Tts.rate;
    if (Tts.voice) utter.voice = Tts.voice;
    utter.onend = function () {
        Tts.index++;
        if (Tts.index < Tts.lines.length) {
            if (Tts.playing && !Tts.paused) ttsSpeakCurrent();
        } else {
            ttsFinish();
        }
    };
    utter.onerror = function () { ttsFinish(); };
    window.speechSynthesis.speak(utter);
    updateState(`听读中 ${Tts.index + 1}/${Tts.lines.length} 段`);
}

/** 朗读收尾。 */
function ttsFinish() {
    Tts.playing = false;
    Tts.paused = false;
    updateState('听读结束');
    if (typeof window.sendTtsFinished === 'function') {
        window.sendTtsFinished();
    }
}

/** 开始或继续朗读。 */
function ttsPlay() {
    if (!ttsSupported()) { updateState('当前环境不支持语音朗读'); return; }
    if (Tts.lines.length === 0) ttsLoadLines();
    if (Tts.lines.length === 0) { updateState('暂无可听读正文'); return; }
    if (Tts.playing && Tts.paused) {
        Tts.paused = false;
        window.speechSynthesis.resume();
        updateState('继续听读');
        return;
    }
    Tts.playing = true;
    Tts.paused = false;
    ttsSpeakCurrent();
}

/** 暂停朗读。 */
function ttsPause() {
    if (!Tts.playing) return;
    Tts.paused = true;
    window.speechSynthesis.pause();
    updateState('听读暂停');
}

/** 停止朗读并清空队列。 */
function ttsStop() {
    Tts.playing = false;
    Tts.paused = false;
    Tts.index = 0;
    if (ttsSupported()) window.speechSynthesis.cancel();
}

/** 停止并清空段落缓存，供翻章后续读时重新加载新章正文。 */
function ttsReload() {
    ttsStop();
    Tts.lines = [];
}

/** 播放/暂停切换，供工具栏按钮调用。 */
function ttsToggle() {
    if (Tts.playing && !Tts.paused) ttsPause();
    else ttsPlay();
}

if (ttsSupported()) {
    ttsPickVoice();
    window.speechSynthesis.onvoiceschanged = ttsPickVoice;
}

// 必须在页面业务脚本发起请求之前安装拦截；onload 再挂滚动/选中监听（仅阅读页）。
installNetCapture();

window.onload = function () {
    if (!isReaderPage()) {
        return;
    }
    watchScroll();
    watchSelection();
}

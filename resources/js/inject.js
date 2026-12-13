// --------------------------- 基础支持 ---------------------------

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
        // 正文抓取遍历期间屏蔽翻章动作，避免被误判为读到章末。
        if (Capture.traversing) return;
        if (isScrollToEnd()) {
            sendAction(Action.ScrollToEnd);
        }
    };
}

/**
 * 切换下一章
 */
function nextChapter() {
    // 正文抓取遍历期间禁止翻章，避免清掉已捕获条目。
    if (Capture.traversing) return;
    if (isPageLoading()) return;

    resetCapturedText();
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

// --------------------------- 正文抓取（Canvas 绘制拦截原型） ---------------------------

const Capture = {
    installed: false,
    traversing: false,
    entries: [],
    seen: new Set()
};

/** 记录一次上屏文字及其文档坐标（由局部坐标换算）。 */
function captureTextEntry(text, ctx, x, y) {
    if (text == null) return;
    const t = String(text);
    if (t.trim() === '') return;

    let docX = x, docY = y;
    try {
        const canvas = ctx && ctx.canvas;
        if (canvas) {
            const rect = canvas.getBoundingClientRect();
            const st = document.documentElement.scrollTop || document.body.scrollTop;
            const sl = document.documentElement.scrollLeft || document.body.scrollLeft;
            docX = rect.left + sl + x;
            docY = rect.top + st + y;
        }
    } catch (e) { /* 换算失败时退回局部坐标 */ }

    const key = Math.round(docX * 10) + '|' + Math.round(docY * 10) + '|' + t;
    if (Capture.seen.has(key)) return;
    Capture.seen.add(key);
    Capture.entries.push({ t, x: docX, y: docY });
}

/** 包裹某类 2D 上下文的文字绘制方法，在文字上屏前截获明文。 */
function wrapContextProto(proto) {
    const origFillText = proto.fillText;
    const origStrokeText = proto.strokeText;
    proto.fillText = function (text, x, y) {
        captureTextEntry(text, this, x, y);
        return origFillText.apply(this, arguments);
    };
    proto.strokeText = function (text, x, y) {
        captureTextEntry(text, this, x, y);
        return origStrokeText.apply(this, arguments);
    };
}

/** 包裹普通与离屏 2D 上下文；需在页面业务脚本创建上下文之前安装。 */
function installCanvasCapture() {
    if (Capture.installed) return;
    Capture.installed = true;
    wrapContextProto(CanvasRenderingContext2D.prototype);
    if (typeof OffscreenCanvasRenderingContext2D !== 'undefined') {
        wrapContextProto(OffscreenCanvasRenderingContext2D.prototype);
    }
}

/** 清洗单段文本：去除零宽字符与多余空白。 */
function cleanCapturedText(s) {
    return String(s).split('').filter(function (ch) {
        var c = ch.charCodeAt(0);
        return c !== 0x200B && c !== 0x200C && c !== 0x200D && c !== 0xFEFF;
    }).join('')
    .replace(/[ \t]+/g, " ")
    .trim();
}

/** 把捕获条目按基线坐标聚合成行，返回每行的首行横坐标与文本。 */
function captureLines() {
    const sorted = Capture.entries.slice().sort((a, b) => a.y - b.y || a.x - b.x);
    const rows = [];
    let current = null;
    for (const entry of sorted) {
        if (!current || Math.abs(entry.y - current.y0) > 10) {
            current = { y0: entry.y, items: [entry] };
            rows.push(current);
        } else {
            current.items.push(entry);
        }
    }
    return rows.map(row => {
        row.items.sort((a, b) => a.x - b.x);
        return { y: row.y0, x: row.items[0].x, text: row.items.map(item => item.t).join('') };
    });
}

/** 取行距众数（段内行距），作为段间距判定基准。 */
function modeGap(gaps) {
    const freq = {};
    let best = 0, bestN = 0;
    for (const g of gaps) {
        freq[g] = (freq[g] || 0) + 1;
        if (freq[g] > bestN) { bestN = freq[g]; best = g; }
    }
    return best;
}

/**
 * 按段间距把视觉折行合并回段落。
 * Canvas 段首不做横坐标缩进，段落边界只能靠垂直行距：段间距明显大于段内行距。
 */
function mergeParagraphs(lines) {
    const clean = [];
    for (const line of lines) {
        const text = cleanCapturedText(line.text);
        if (text) clean.push({ y: line.y, text });
    }
    if (clean.length === 0) return '';

    const gaps = [];
    for (let i = 1; i < clean.length; i++) gaps.push(clean[i].y - clean[i - 1].y);
    const lineGap = gaps.length > 0 ? modeGap(gaps) : 0;
    // 阈值取段内行距的 1.35 倍；无基准时退化为固定 100px。
    const paraGap = lineGap > 0 ? lineGap * 1.35 : 100;

    const paragraphs = [clean[0].text];
    for (let i = 1; i < clean.length; i++) {
        const gap = clean[i].y - clean[i - 1].y;
        if (gap > paraGap) {
            paragraphs.push(clean[i].text);
        } else {
            paragraphs[paragraphs.length - 1] += clean[i].text;
        }
    }
    return paragraphs.join('\n\n');
}

/** 聚合当前已捕获条目为带段落分隔的纯文本。 */
function assembleCapturedText() {
    if (Capture.entries.length === 0) return '';
    return mergeParagraphs(captureLines());
}

/** 清空已捕获条目（翻章后调用，避免跨章串文）。 */
function resetCapturedText() {
    Capture.entries = [];
    Capture.seen = new Set();
}

/**
 * 逐步滚动遍历整章，边滚边累积上屏文字，到底后回调。
 * 正文按分段离屏 canvas 渲染，段内文字多在加载时一次性绘制、并可能
 * 异步补画；到底后需静默收敛一段时间，待条目数不再增长再回传，避免
 * 末尾内容被截断。
 */
function traverseChapter(onDone) {
    Capture.traversing = true;
    scroll({ left: 0, top: 0, behavior: 'auto' });
    let stable = 0;
    let prevH = 0;

    const finish = () => {
        Capture.traversing = false;
        onDone();
    };

    // 静默收敛：采样条目数，连续多次不再增长即视为补画完成；带步数上限兜底。
    const settle = () => {
        let settle = 0;
        let prevN = 0;
        let ticks = 0;
        const tick = () => {
            const n = Capture.entries.length;
            settle = (n === prevN) ? settle + 1 : 0;
            prevN = n;
            ticks++;
            if (settle >= 4 || ticks >= 20) {
                finish();
                return;
            }
            setTimeout(tick, 300);
        };
        setTimeout(tick, 300);
    };

    const step = () => {
        if (isPageLoading()) {
            setTimeout(step, 300);
            return;
        }
        const h = document.documentElement.scrollHeight || document.body.scrollHeight;
        if (isScrollToEnd()) {
            // 虚拟滚动会边滚边加载，高度增长期间不算到底；高度连续多次
            // 不再增长且仍在底部，才进入收敛等待。
            stable = h === prevH ? stable + 1 : 0;
            prevH = h;
            if (stable >= 3) {
                settle();
                return;
            }
        } else {
            stable = 0;
            prevH = h;
            const top = document.documentElement.scrollTop || document.body.scrollTop;
            const vh = document.documentElement.clientHeight || document.body.clientHeight;
            scroll({ left: 0, top: top + vh * 0.9, behavior: 'auto' });
        }
        setTimeout(step, 250);
    };
    setTimeout(step, 300);
}

/** 触发一次正文抓取：先遍历整章，聚合后回传 Rust。 */
function captureChapterText() {
    traverseChapter(() => {
        const text = assembleCapturedText();
        if (typeof window.sendChapterText === 'function') {
            window.sendChapterText(text);
        }
        const count = text.replace(/\s/g, '').length;
        updateState(`已抓取正文 ${count} 字`);
    });
}

// 必须在页面业务脚本绘制离屏段之前安装拦截；onload 再挂滚动/选中监听。
installCanvasCapture();

window.onload = function () {
    watchScroll();
    watchSelection();
}

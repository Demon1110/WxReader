//! EPUB 打包器：无第三方依赖，手写 ZIP（条目全部 stored，仅计算 CRC32）。
//!
//! EPUB 本质是一个 ZIP：首条目 `mimetype` 必须不压缩且位于最前；
//! 其余条目本实现统一使用 stored（method 0），避免引入 deflate 依赖。
//! 模板结构对齐 EPUB 2.0.1：container.xml / content.opf / toc.ncx / 章节 xhtml。

use crate::core::bridge::{EpubBookPayload, EpubChapter};

/// 已下载到宿主的封面图字节，由调用方负责远程下载。
#[derive(Debug, Clone, Default)]
pub struct CoverImage {
    /// 图片原始字节。
    pub data: Vec<u8>,
    /// 扩展名：`jpg` / `png` / `gif`。
    pub ext: String,
}

impl CoverImage {
    /// 按图片魔数推断扩展名；无法识别时回退 `jpg`。
    pub fn from_bytes(data: Vec<u8>) -> Self {
        let ext = match (data.first(), data.get(1)) {
            (Some(0x89), Some(0x50)) => "png",
            (Some(0x47), Some(0x49)) => "gif",
            _ => "jpg",
        };
        Self { data, ext: ext.to_string() }
    }

    fn media_type(&self) -> &'static str {
        match self.ext.as_str() {
            "png" => "image/png",
            "gif" => "image/gif",
            _ => "image/jpeg",
        }
    }
}


/// XML / XHTML 文本转义。
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// 序号补零到 4 位，便于目录排序。
fn pad(n: usize) -> String {
    format!("{n:04}")
}

/// 正文纯文本 → 章节 xhtml 段落：按空行分段，段内换行转 `<br/>`，空章占位。
fn chapter_paragraphs(text: &str) -> String {
    let paras: Vec<&str> = text
        .split("\n\n")
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    if paras.is_empty() {
        return "<p>（本章内容未获取）</p>".to_string();
    }
    paras
        .iter()
        .map(|p| {
            let body = esc(p).replace('\n', "<br/>");
            format!("<p>{body}</p>")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn container_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#
        .to_string()
}

fn content_opf(payload: &EpubBookPayload, cover: Option<&CoverImage>) -> String {
    let mut manifest = String::new();
    let mut spine = String::new();

    if let Some(cover) = cover {
        manifest.push_str(&format!(
            "    <item id=\"cover\" href=\"Images/cover.{ext}\" media-type=\"{media}\"/>\n",
            ext = cover.ext,
            media = cover.media_type()
        ));
        manifest.push_str("    <item id=\"cover-page\" href=\"Text/cover.xhtml\" media-type=\"application/xhtml+xml\"/>\n");
        spine.push_str("    <itemref idref=\"cover-page\"/>\n");
    }

    manifest.push_str("    <item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n");
    for (i, _) in payload.chapters.iter().enumerate() {
        let id = format!("ch{}", pad(i + 1));
        manifest.push_str(&format!(
            "    <item id=\"{id}\" href=\"Text/chapter{}.xhtml\" media-type=\"application/xhtml+xml\"/>\n",
            pad(i + 1)
        ));
        spine.push_str(&format!("    <itemref idref=\"{id}\"/>\n"));
    }

    let cover_meta = cover
        .map(|_| "    <meta name=\"cover\" content=\"cover\"/>\n")
        .unwrap_or_default();
    let uid = format!("wxreader-{}", simple_id(payload));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="bookid" xmlns:dc="http://purl.org/dc/elements/1.1/">
  <metadata>
    <dc:title>{title}</dc:title>
    <dc:creator>{author}</dc:creator>
    <dc:language>zh</dc:language>
    <dc:identifier id="bookid">{uid}</dc:identifier>
{cover_meta}  </metadata>
  <manifest>
{manifest}  </manifest>
  <spine toc="ncx">
{spine}  </spine>
</package>"#,
        title = esc(&payload.title),
        author = esc(if payload.author.is_empty() { "未知作者" } else { &payload.author }),
        uid = esc(&uid),
        cover_meta = cover_meta,
        manifest = manifest,
        spine = spine,
    )
}

/// 独立封面页 XHTML，引用内嵌封面图。
fn cover_xhtml(cover: &CoverImage) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" lang="zh-CN">
<head>
  <title>封面</title>
</head>
<body>
  <div style="text-align:center;margin:0;padding:0;">
    <img src="../Images/cover.{ext}" alt="封面" style="max-width:100%;"/>
  </div>
</body>
</html>"#,
        ext = cover.ext
    )
}

fn toc_ncx(payload: &EpubBookPayload) -> String {
    let points = payload
        .chapters
        .iter()
        .enumerate()
        .map(|(i, ch)| {
            format!(
                "    <navPoint id=\"nav-{}\" playOrder=\"{}\">\n      <navLabel><text>{}</text></navLabel>\n      <content src=\"Text/chapter{}.xhtml\"/>\n    </navPoint>",
                pad(i + 1),
                i + 1,
                esc(&ch.title),
                pad(i + 1)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let uid = format!("wxreader-{}", simple_id(payload));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx" version="2005-1">
  <head>
    <meta name="dtb:uid" content="{uid}"/>
  </head>
  <docTitle><text>{title}</text></docTitle>
  <navMap>
{points}
  </navMap>
</ncx>"#,
        uid = esc(&uid),
        title = esc(&payload.title),
        points = points,
    )
}

fn chapter_xhtml(ch: &EpubChapter) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" lang="zh-CN">
<head>
  <title>{title}</title>
</head>
<body>
  <h2>{title}</h2>
{paragraphs}
</body>
</html>"#,
        title = esc(&ch.title),
        paragraphs = chapter_paragraphs(&ch.text),
    )
}

/// 由书名/作者生成稳定标识，避免空 id。
fn simple_id(payload: &EpubBookPayload) -> String {
    let seed = format!("{}{}", payload.title, payload.author);
    let mut h: u32 = 0;
    for b in seed.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as u32);
    }
    format!("{h:08x}")
}

// --------------------------- 手写 ZIP（stored） ---------------------------

/// CRC32 查找表。
fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    for n in 0..256u32 {
        let mut c = n;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
        }
        table[n as usize] = c;
    }
    table
}

fn crc32(buf: &[u8]) -> u32 {
    let table = crc_table();
    let mut c = 0xffffffffu32;
    for &b in buf {
        c = table[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffffffff
}

fn u16(n: u16) -> [u8; 2] {
    n.to_le_bytes()
}

fn u32(n: u32) -> [u8; 4] {
    n.to_le_bytes()
}

/// 取当前本地时间的 DOS 日期 / 时间字段。
fn dos_datetime() -> (u16, u16) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // 本地时区偏移简化处理：直接用 UTC 日期，阅读器对条目时间不敏感。
    let secs = now % 86400;
    let days = now / 86400;
    // 1970-01-01 为基准，折算年月日（简化：以天数推算）。
    let (year, month, day) = days_to_ymd(days);
    let time = ((secs / 3600) << 11) | (((secs % 3600) / 60) << 5) | ((secs % 60) / 2);
    let date = (((year - 1980) << 9) | (month << 5) | day) as u16;
    (time as u16, date)
}

/// 天数（自 1970-01-01）→ 年月日（简化公历推算，不做时区修正）。
fn days_to_ymd(days: u64) -> (u32, u32, u32) {
    let mut year = 1970u32;
    let mut remaining = days;
    loop {
        let ydays = if is_leap(year) { 366 } else { 365 };
        if remaining < ydays as u64 {
            break;
        }
        remaining -= ydays as u64;
        year += 1;
    }
    let month_days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 1u32;
    let mut rem = remaining;
    for m in 0..12 {
        let mut mdays = month_days[m];
        if m == 1 && is_leap(year) {
            mdays = 29;
        }
        if rem < mdays as u64 {
            month = (m + 1) as u32;
            return (year, month, rem as u32 + 1);
        }
        rem -= mdays as u64;
    }
    (year, month, rem as u32 + 1)
}

fn is_leap(year: u32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// 单个 ZIP 条目：文件名 + 原始字节。
struct Entry {
    name: String,
    data: Vec<u8>,
}

/// 组装 ZIP 字节（全部 stored，method 0）。
fn zip(entries: &[Entry]) -> Vec<u8> {
    let (time, date) = dos_datetime();
    let mut local: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut offset: u32 = 0;

    for entry in entries {
        let name = entry.name.as_bytes();
        let crc = crc32(&entry.data);
        let size = entry.data.len() as u32;

        // 本地文件头
        local.extend_from_slice(&u32(0x04034b50));
        local.extend_from_slice(&u16(20));
        local.extend_from_slice(&u16(0x0800)); // UTF-8 文件名
        local.extend_from_slice(&u16(0)); // method stored
        local.extend_from_slice(&u16(time));
        local.extend_from_slice(&u16(date));
        local.extend_from_slice(&u32(crc));
        local.extend_from_slice(&u32(size)); // 压缩大小
        local.extend_from_slice(&u32(size)); // 原始大小
        local.extend_from_slice(&u16(name.len() as u16));
        local.extend_from_slice(&u16(0)); // 额外字段长度
        local.extend_from_slice(name);
        local.extend_from_slice(&entry.data);

        // 中央目录头
        central.extend_from_slice(&u32(0x02014b50));
        central.extend_from_slice(&u16(20));
        central.extend_from_slice(&u16(20));
        central.extend_from_slice(&u16(0x0800));
        central.extend_from_slice(&u16(0));
        central.extend_from_slice(&u16(time));
        central.extend_from_slice(&u16(date));
        central.extend_from_slice(&u32(crc));
        central.extend_from_slice(&u32(size));
        central.extend_from_slice(&u32(size));
        central.extend_from_slice(&u16(name.len() as u16));
        central.extend_from_slice(&u16(0));
        central.extend_from_slice(&u16(0));
        central.extend_from_slice(&u16(0));
        central.extend_from_slice(&u16(0));
        central.extend_from_slice(&u32(0)); // 内部属性
        central.extend_from_slice(&u32(offset)); // 本地头偏移
        central.extend_from_slice(name);

        // local 为累积缓冲区，其长度即下一条目本地头在归档中的起始偏移。
        offset = local.len() as u32;
    }

    let local_len = local.len() as u32;
    let central_len = central.len() as u32;
    let count = entries.len() as u16;

    let mut out = Vec::new();
    out.append(&mut local);
    out.append(&mut central);
    // EOCD
    out.extend_from_slice(&u32(0x06054b50));
    out.extend_from_slice(&u16(0));
    out.extend_from_slice(&u16(0));
    out.extend_from_slice(&u16(count));
    out.extend_from_slice(&u16(count));
    out.extend_from_slice(&u32(central_len));
    out.extend_from_slice(&u32(local_len));
    out.extend_from_slice(&u16(0));
    out
}

/// 把全书载荷组装为 EPUB 字节；`cover` 为可选内嵌封面。
pub fn build_epub(payload: &EpubBookPayload, cover: Option<&CoverImage>) -> Vec<u8> {
    let mut entries = vec![
        Entry {
            name: "mimetype".to_string(),
            data: b"application/epub+zip".to_vec(),
        },
        Entry {
            name: "META-INF/container.xml".to_string(),
            data: container_xml().into_bytes(),
        },
        Entry {
            name: "OEBPS/content.opf".to_string(),
            data: content_opf(payload, cover).into_bytes(),
        },
        Entry {
            name: "OEBPS/toc.ncx".to_string(),
            data: toc_ncx(payload).into_bytes(),
        },
    ];

    if let Some(cover) = cover {
        entries.push(Entry {
            name: format!("OEBPS/Images/cover.{}", cover.ext),
            data: cover.data.clone(),
        });
        entries.push(Entry {
            name: "OEBPS/Text/cover.xhtml".to_string(),
            data: cover_xhtml(cover).into_bytes(),
        });
    }

    for (i, ch) in payload.chapters.iter().enumerate() {
        entries.push(Entry {
            name: format!("OEBPS/Text/chapter{}.xhtml", pad(i + 1)),
            data: chapter_xhtml(ch).into_bytes(),
        });
    }

    zip(&entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_known_vector() {
        // 标准 CRC-32/ISO-HDLC 向量："123456789" → 0xCBF43926。
        assert_eq!(crc32(b"123456789"), 0xcbf43926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn mimetype_is_first_entry() {
        let payload = EpubBookPayload {
            title: "t".into(),
            author: "a".into(),
            cover: String::new(),
            chapters: vec![EpubChapter { title: "c".into(), text: "x".into() }],
        };
        let bytes = build_epub(&payload, None);
        let name = &bytes[30..38];
        assert_eq!(name, b"mimetype");
    }

    #[test]
    fn cover_entries_when_present() {
        let payload = EpubBookPayload {
            title: "t".into(),
            author: "a".into(),
            cover: String::new(),
            chapters: vec![EpubChapter { title: "c".into(), text: "x".into() }],
        };
        let cover = CoverImage::from_bytes(vec![0x89, 0x50, 0x4e, 0x47, 0x00]);
        let bytes = build_epub(&payload, Some(&cover));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("Images/cover.png"));
        assert!(text.contains("Text/cover.xhtml"));
        assert!(text.contains("id=\"cover\""));
        assert!(text.contains("name=\"cover\""));
    }
}

//! 集成测试：全书 EPUB 打包结构与内容完整性。

use wxreader::core::bridge::{EpubBookPayload, EpubChapter};
use wxreader::core::epub::build_epub;

fn sample_payload() -> EpubBookPayload {
    EpubBookPayload {
        title: "测试书".to_string(),
        author: "作者甲".to_string(),
        cover: String::new(),
        chapters: vec![
            EpubChapter {
                title: "第一章".to_string(),
                text: "第一段正文。\n\n第二段正文。".to_string(),
            },
            EpubChapter {
                title: "第二章".to_string(),
                text: "".to_string(),
            },
        ],
    }
}

#[test]
fn epub_zip_starts_with_mimetype() {
    let bytes = build_epub(&sample_payload(), None);

    // ZIP 本地文件头签名 0x04034b50（小端：50 4b 03 04）。
    assert_eq!(&bytes[0..4], &[0x50, 0x4b, 0x03, 0x04]);

    // mimetype 条目必须位于首条且内容固定。
    let mimetype = "application/epub+zip";
    let start = bytes.windows(mimetype.len()).position(|w| w == mimetype.as_bytes());
    assert!(start.is_some(), "应包含 mimetype 内容");
    assert!(start.unwrap() < 64, "mimetype 应位于首个条目");
}

#[test]
fn epub_contains_manifest_toc_and_chapters() {
    let bytes = build_epub(&sample_payload(), None);
    let text = String::from_utf8_lossy(&bytes);

    assert!(text.contains("META-INF/container.xml"));
    assert!(text.contains("OEBPS/content.opf"));
    assert!(text.contains("OEBPS/toc.ncx"));
    assert!(text.contains("Text/chapter0001.xhtml"));
    assert!(text.contains("Text/chapter0002.xhtml"));
    // 书名 / 作者 / 章节标题进入 OPF 与 NCX。
    assert!(text.contains("测试书"));
    assert!(text.contains("作者甲"));
    assert!(text.contains("第一章"));
    assert!(text.contains("第二章"));
}

#[test]
fn epub_empty_chapter_has_placeholder() {
    let bytes = build_epub(&sample_payload(), None);
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("本章内容未获取"));
    // 非空章节段落转为 <p>。
    assert!(text.contains("<p>第一段正文。</p>"));
}

#[test]
fn epub_eocd_present() {
    let bytes = build_epub(&sample_payload(), None);
    // EOCD 签名 0x06054b50（小端：50 4b 05 06）。
    assert!(bytes.windows(4).any(|w| w == [0x50, 0x4b, 0x05, 0x06]));
}

#[test]
fn epub_writable_as_zip_archive() {
    let bytes = build_epub(&sample_payload(), None);
    let dir = std::env::temp_dir().join("wxreader-epub-sample");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sample.epub");
    std::fs::write(&path, &bytes).unwrap();
    // 文件可被重新读取且 ZIP 头/EOCD 齐全（标准解析由 .NET/阅读器侧校验）。
    let reread = std::fs::read(&path).unwrap();
    assert_eq!(reread, bytes);
    assert!(reread.windows(4).any(|w| w == [0x50, 0x4b, 0x05, 0x06]));
    let _ = std::fs::remove_dir_all(&dir);
}

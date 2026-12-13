//! 集成测试：@resource 资源解析（data URL 与远程地址）。

use std::path::Path;

use wxreader::web::userscript::resource::resolve;

#[test]
fn resolves_data_url_text() {
    let r = resolve(
        Path::new("/scripts"),
        "tip",
        "data:text/plain;charset=utf-8,hello%20world",
    );
    assert_eq!(r.text, "hello world");
    assert_eq!(r.data_url, "data:text/plain;charset=utf-8,hello%20world");
}

#[test]
fn remote_resource_keeps_url_without_text() {
    let r = resolve(Path::new("/scripts"), "icon", "https://example.com/a.png");
    assert_eq!(r.data_url, "https://example.com/a.png");
    assert!(r.text.is_empty());
}

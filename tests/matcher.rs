//! 集成测试：URL 匹配器与 glob 模式匹配。

use wxreader::web::userscript::matcher::{glob_match, UrlMatcher};

#[test]
fn match_reader_prefix() {
    let m = UrlMatcher::new(vec!["https://weread.qq.com/web/reader/*".into()], vec![], vec![]);
    assert!(m.matches("https://weread.qq.com/web/reader/abc123"));
    assert!(!m.matches("https://weread.qq.com/"));
}

#[test]
fn include_wildcard_scheme() {
    let m = UrlMatcher::new(vec![], vec!["*://weread.qq.com/*".into()], vec![]);
    assert!(m.matches("https://weread.qq.com/shelf"));
    assert!(m.matches("http://weread.qq.com/web/reader/x"));
}

#[test]
fn exclude_takes_precedence() {
    let m = UrlMatcher::new(
        vec!["*://weread.qq.com/*".into()],
        vec![],
        vec!["https://weread.qq.com/".into()],
    );
    assert!(!m.matches("https://weread.qq.com/"));
    assert!(m.matches("https://weread.qq.com/web/reader/z"));
}

#[test]
fn question_mark_matches_single_char() {
    // `?` 匹配任意单字符：两字符命中，三字符不命中。
    assert!(glob_match("https://weread.qq.com/a?", "https://weread.qq.com/a1"));
    assert!(!glob_match("https://weread.qq.com/a?", "https://weread.qq.com/abc"));
}

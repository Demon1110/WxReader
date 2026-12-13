//! URL 匹配：依据脚本 `@match` / `@include` / `@exclude` 判断脚本是否作用于某页面。
//!
//! 匹配规则：`@exclude` 命中即排除；否则 `@match` 或 `@include` 任一命中即匹配。
//! 模式中的 `*` 匹配任意字符序列，`?` 匹配单个字符，其余字符按大小写不敏感字面匹配。

use crate::web::userscript::manifest::ScriptManifest;

/// 从脚本元数据派生的 URL 匹配器。
#[derive(Debug, Clone, Default)]
pub struct UrlMatcher {
    matches: Vec<String>,
    includes: Vec<String>,
    excludes: Vec<String>,
}

impl UrlMatcher {
    /// 由元数据构造匹配器。
    pub fn from_manifest(m: &ScriptManifest) -> Self {
        Self {
            matches: m.matches.clone(),
            includes: m.includes.clone(),
            excludes: m.excludes.clone(),
        }
    }

    /// 判断给定页面地址是否应注入该脚本。
    pub fn matches(&self, url: &str) -> bool {
        if self.excludes.iter().any(|p| glob_match(p, url)) {
            return false;
        }
        self.matches.iter().any(|p| glob_match(p, url))
            || self.includes.iter().any(|p| glob_match(p, url))
    }
}

/// 单条 glob 模式与整串文本的匹配（`*` 任意序列，`?` 单字符，大小写不敏感）。
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;

    for i in 1..=p.len() {
        dp[i][0] = p[i - 1] == '*' && dp[i - 1][0];
    }

    for i in 1..=p.len() {
        for j in 1..=t.len() {
            dp[i][j] = match p[i - 1] {
                '*' => dp[i - 1][j] || dp[i][j - 1],
                '?' => dp[i - 1][j - 1],
                c => dp[i - 1][j - 1] && t[j - 1].eq_ignore_ascii_case(&c),
            };
        }
    }

    dp[p.len()][t.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher(matches: &[&str], includes: &[&str], excludes: &[&str]) -> UrlMatcher {
        UrlMatcher {
            matches: matches.iter().map(|s| s.to_string()).collect(),
            includes: includes.iter().map(|s| s.to_string()).collect(),
            excludes: excludes.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn match_reader_prefix() {
        let m = matcher(&["https://weread.qq.com/web/reader/*"], &[], &[]);
        assert!(m.matches("https://weread.qq.com/web/reader/abc123"));
        assert!(!m.matches("https://weread.qq.com/"));
    }

    #[test]
    fn include_wildcard_scheme() {
        let m = matcher(&[], &["*://weread.qq.com/*"], &[]);
        assert!(m.matches("https://weread.qq.com/shelf"));
        assert!(m.matches("http://weread.qq.com/web/reader/x"));
    }

    #[test]
    fn exclude_takes_precedence() {
        let m = matcher(
            &["*://weread.qq.com/*"],
            &[],
            &["https://weread.qq.com/"],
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
}

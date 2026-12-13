//! 用户脚本元数据解析（Tampermonkey 兼容头块）。
//!
//! 解析 `// ==UserScript==` … `// ==/UserScript==` 之间的指令行，
//! 提取名称、命名空间、版本、匹配规则、授权 GM 方法、运行时机等信息。

use serde::{Deserialize, Serialize};

/// 脚本注入时机。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunAt {
    /// 页面业务脚本之前尽早安装（适合拦截/包装原生 API）。
    DocumentStart,
    /// `DOMContentLoaded` 之后。
    DocumentEnd,
    /// `load` 后空闲阶段。
    DocumentIdle,
}

impl Default for RunAt {
    fn default() -> Self {
        Self::DocumentEnd
    }
}

impl RunAt {
    /// 按元数据字符串归一，未知值回退默认。
    fn from_raw(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "document-start" => Self::DocumentStart,
            "document-end" => Self::DocumentEnd,
            "document-idle" => Self::DocumentIdle,
            _ => Self::DocumentEnd,
        }
    }
}

/// 解析后的脚本元数据。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptManifest {
    /// 脚本展示名。
    pub name: String,
    /// 命名空间，与名称共同构成稳定标识。
    pub namespace: String,
    /// 版本号。
    pub version: String,
    /// 功能描述。
    pub description: String,
    /// 作者。
    pub author: String,
    /// `@match` 标准 URL 匹配模式。
    pub matches: Vec<String>,
    /// `@include` glob 匹配模式。
    pub includes: Vec<String>,
    /// `@exclude` 排除模式（优先级高于匹配）。
    pub excludes: Vec<String>,
    /// 声明授权的 GM 方法。
    pub grants: Vec<String>,
    /// 注入时机。
    pub run_at: RunAt,
    /// `@icon` 资源地址。
    pub icons: Vec<String>,
    /// `@resource` 内嵌资源：(名称, 地址)。
    pub resources: Vec<(String, String)>,
    /// `@require` 依赖脚本地址。
    pub requires: Vec<String>,
    /// 仅主框架执行，不注入 iframe。
    pub no_frames: bool,
    /// 脚本原始正文（序列化时跳过，注入时由注册表持有）。
    #[serde(skip)]
    #[allow(dead_code)]
    pub source: String,
}

impl ScriptManifest {
    /// 解析脚本源码；缺少合法 UserScript 头块时返回 `None`（裸脚本）。
    pub fn parse(source: &str, file_name: &str) -> Option<Self> {
        let mut in_block = false;
        let mut found = false;

        let mut name = String::new();
        let mut namespace = String::new();
        let mut version = String::new();
        let mut description = String::new();
        let mut author = String::new();
        let mut matches = Vec::new();
        let mut includes = Vec::new();
        let mut excludes = Vec::new();
        let mut grants = Vec::new();
        let mut run_at = RunAt::default();
        let mut icons = Vec::new();
        let mut resources = Vec::new();
        let mut requires = Vec::new();
        let mut no_frames = false;

        for line in source.lines() {
            let trimmed = line.trim();
            if trimmed == "// ==UserScript==" {
                in_block = true;
                found = true;
                continue;
            }
            if trimmed == "// ==/UserScript==" {
                in_block = false;
                continue;
            }
            if !in_block {
                continue;
            }

            // 去掉行首注释符号后拆分指令与值。
            let body = trimmed
                .strip_prefix("//")
                .map(|s| s.trim())
                .unwrap_or(trimmed);
            let mut parts = body.splitn(2, |c: char| c.is_whitespace());
            let key = parts.next().unwrap_or("").trim();
            let value = parts.next().unwrap_or("").trim();
            if key.is_empty() {
                continue;
            }

            match key.to_ascii_lowercase().as_str() {
                "@name" => name = value.to_string(),
                "@namespace" => namespace = value.to_string(),
                "@version" => version = value.to_string(),
                "@description" => description = value.to_string(),
                "@author" => author = value.to_string(),
                "@match" => matches.push(value.to_string()),
                "@include" => includes.push(value.to_string()),
                "@exclude" => excludes.push(value.to_string()),
                "@grant" => grants.push(value.to_string()),
                "@run-at" => run_at = RunAt::from_raw(value),
                "@icon" => icons.push(value.to_string()),
                "@resource" => {
                    let mut rv = value.splitn(2, |c: char| c.is_whitespace());
                    if let Some(rname) = rv.next() {
                        let rurl = rv.next().unwrap_or("").trim().to_string();
                        resources.push((rname.trim().to_string(), rurl));
                    }
                }
                "@require" => requires.push(value.to_string()),
                "@noframes" => no_frames = true,
                _ => {}
            }
        }

        if !found {
            return None;
        }

        if name.is_empty() {
            name = file_name
                .strip_suffix(".user.js")
                .unwrap_or(file_name)
                .to_string();
        }

        Some(Self {
            name,
            namespace,
            version,
            description,
            author,
            matches,
            includes,
            excludes,
            grants,
            run_at,
            icons,
            resources,
            requires,
            no_frames,
            source: source.to_string(),
        })
    }

    /// 脚本稳定标识：`namespace/name`；命名空间为空时退化为文件名。
    pub fn id(&self, file_name: &str) -> String {
        if self.namespace.is_empty() {
            file_name.to_string()
        } else {
            format!("{}/{}", self.namespace, self.name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_header() {
        let src = concat!(
            "// ==UserScript==\n",
            "// @name 测试脚本\n",
            "// @namespace https://example.com/wx\n",
            "// @version 1.2.0\n",
            "// @description 示例\n",
            "// @match https://weread.qq.com/web/reader/*\n",
            "// @include *://weread.qq.com/*\n",
            "// @exclude https://weread.qq.com/\n",
            "// @grant GM_setValue\n",
            "// @run-at document-start\n",
            "// @noframes\n",
            "// ==/UserScript==\n",
            "console.log('hi');\n"
        );
        let m = ScriptManifest::parse(src, "demo.user.js").expect("应有头块");
        assert_eq!(m.name, "测试脚本");
        assert_eq!(m.namespace, "https://example.com/wx");
        assert_eq!(m.version, "1.2.0");
        assert_eq!(m.matches, vec!["https://weread.qq.com/web/reader/*"]);
        assert_eq!(m.includes, vec!["*://weread.qq.com/*"]);
        assert_eq!(m.excludes, vec!["https://weread.qq.com/"]);
        assert_eq!(m.grants, vec!["GM_setValue"]);
        assert_eq!(m.run_at, RunAt::DocumentStart);
        assert!(m.no_frames);
        assert!(m.source.contains("console.log"));
    }

    #[test]
    fn returns_none_without_header() {
        assert!(ScriptManifest::parse("console.log('bare');", "bare.user.js").is_none());
    }

    #[test]
    fn name_falls_back_to_file_stem() {
        let src = "// ==UserScript==\n// @namespace ns\n// ==/UserScript==\n";
        let m = ScriptManifest::parse(src, "my-script.user.js").expect("头块存在");
        assert_eq!(m.name, "my-script");
    }
}

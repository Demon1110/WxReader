//! 集成测试：用户脚本元数据解析（Tampermonkey 兼容头块）。

use wxreader::web::userscript::manifest::{RunAt, ScriptManifest};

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

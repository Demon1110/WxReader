//! 集成测试：GM_xmlhttpRequest 宿主请求错误分支。

use std::collections::HashMap;

use wxreader::core::bridge::GmXhrOutcome;
use wxreader::web::userscript::xhr::{perform, GmXhrRequest};

#[test]
fn invalid_url_returns_err() {
    let req = GmXhrRequest {
        id: "x1".to_string(),
        method: "GET".to_string(),
        url: "not-a-url".to_string(),
        headers: HashMap::new(),
        data: None,
        timeout: 1000,
        response_type: String::new(),
        anonymous: false,
        user_agent: String::new(),
    };

    match perform(&req) {
        GmXhrOutcome::Err { .. } => {}
        other => panic!("期望错误结果，得到 {:?}", other),
    }
}

//! 内置油猴兼容脚本运行时。
//!
//! 负责第三方用户脚本的目录扫描、元数据解析、URL 匹配与启停注册；
//! 脚本正文装配与 GM API 绑定在后续里程碑接入。

pub mod manifest;
pub mod matcher;
pub mod registry;
pub mod remote;
pub mod resource;
pub mod download;
pub mod runtime;
pub mod store;
pub mod xhr;

pub use registry::ScriptRegistry;
pub use store::ScriptStore;

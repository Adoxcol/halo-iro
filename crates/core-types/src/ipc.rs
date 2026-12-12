//! One versioned JSON-RPC request and response per pipe connection, newline delimited.
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub const PIPE: &str = r"\\.\pipe\halo-iro-ipc";
pub const VERSION: u16 = 1;
pub const MAX_FRAME: u64 = 1024 * 1024;
#[derive(Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    pub version: u16,
    pub id: u64,
    pub method: String,
    pub params: Value,
}
impl Request {
    pub fn new(id: u64, method: String, params: Value) -> Self {
        Self {
            jsonrpc: "2.0".into(),
            version: VERSION,
            id,
            method,
            params,
        }
    }
    pub fn valid(&self) -> bool {
        self.version == VERSION && self.jsonrpc == "2.0"
    }
}
#[derive(Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    pub id: u64,
    #[serde(flatten)]
    pub reply: Reply,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reply {
    Result(Value),
    Error { code: i32, message: String },
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn envelope() {
        let r = Request::new(7, "load_config".into(), Value::Null);
        assert!(r.valid());
        let v = serde_json::to_value(Response {
            jsonrpc: "2.0".into(),
            id: 7,
            reply: Reply::Error {
                code: -32601,
                message: "Unknown method".into(),
            },
        })
        .unwrap();
        assert_eq!(v["error"]["code"], -32601);
        assert!(v.get("result").is_none());
    }
}

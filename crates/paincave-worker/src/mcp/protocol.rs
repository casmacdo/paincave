//! Stateless Streamable HTTP MCP JSON-RPC 2.0 protocol handler (`2024-11-05`, `2025-03-26`, `2025-06-18`).

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::auth::verify_mcp_auth;
use crate::mcp::read_tools::{dispatch_read_tool, read_tool_specs};
use crate::mcp::write_tools::{dispatch_write_tool, write_tool_specs};
use crate::runtime::{AppRequest, AppResponse, HttpMethod, Runtime};

const SUPPORTED_PROTOCOL_VERSIONS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];
const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";
const MAX_MCP_BATCH_SIZE: usize = 10;

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: Option<String>,
    method: String,
    params: Option<Value>,
}

/// Dispatch `/mcp` (POST JSON-RPC single or batch, DELETE session ack, 405 on other methods).
pub async fn handle_mcp_request(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match verify_mcp_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };

    match req.method {
        HttpMethod::Delete => AppResponse::json(200, &json!({ "ok": true })),
        HttpMethod::Post => {
            let parsed: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(_) => {
                    return AppResponse::json(
                        400,
                        &rpc_error(Value::Null, -32700, "Parse error: invalid JSON"),
                    );
                }
            };

            if let Some(arr) = parsed.as_array() {
                if arr.is_empty() {
                    return AppResponse::json(
                        400,
                        &rpc_error(Value::Null, -32600, "Invalid empty JSON-RPC batch"),
                    );
                }
                if arr.len() > MAX_MCP_BATCH_SIZE {
                    return AppResponse::json(
                        400,
                        &rpc_error(
                            Value::Null,
                            -32600,
                            &format!("JSON-RPC batch exceeds maximum size ({MAX_MCP_BATCH_SIZE})"),
                        ),
                    );
                }
                let mut responses = Vec::new();
                for item in arr {
                    if let Some(res) = handle_single_rpc(rt, &auth.user_id, item).await {
                        responses.push(res);
                    }
                }
                if responses.is_empty() {
                    return AppResponse::empty(202);
                }
                AppResponse::json(200, &Value::Array(responses))
            } else if parsed.is_object() {
                match handle_single_rpc(rt, &auth.user_id, &parsed).await {
                    Some(res) => AppResponse::json(200, &res),
                    None => AppResponse::empty(202),
                }
            } else {
                AppResponse::json(
                    400,
                    &rpc_error(Value::Null, -32600, "Invalid JSON-RPC request"),
                )
            }
        }
        _ => AppResponse::error(405, "Method not allowed; use POST /mcp")
            .set_header("Allow", "POST, DELETE"),
    }
}

async fn handle_single_rpc(rt: &dyn Runtime, user_id: &str, raw: &Value) -> Option<Value> {
    let raw_obj = match raw.as_object() {
        Some(obj) => obj,
        None => return Some(rpc_error(Value::Null, -32600, "Invalid Request")),
    };
    let has_id = raw_obj.contains_key("id");
    let raw_id = raw_obj.get("id").cloned();

    let req: JsonRpcRequest = match serde_json::from_value(raw.clone()) {
        Ok(r) => r,
        Err(_) => {
            let err_id = raw_id
                .filter(|v| v.is_string() || v.is_number())
                .unwrap_or(Value::Null);
            return Some(rpc_error(err_id, -32600, "Invalid Request"));
        }
    };
    if req.jsonrpc.as_deref() != Some("2.0") {
        let err_id = raw_id
            .filter(|v| v.is_string() || v.is_number())
            .unwrap_or(Value::Null);
        return Some(rpc_error(
            err_id,
            -32600,
            "Invalid Request: jsonrpc must be '2.0'",
        ));
    }

    if !has_id {
        return None;
    }
    let id = match raw_id {
        Some(v) if v.is_string() || v.is_number() => v,
        _ => {
            return Some(rpc_error(
                Value::Null,
                -32600,
                "Invalid Request: id must be a string or number",
            ));
        }
    };
    if req.method.starts_with("notifications/") {
        return None;
    }

    match req.method.as_str() {
        "initialize" => {
            let requested = req
                .params
                .as_ref()
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|v| v.as_str())
                .unwrap_or(DEFAULT_PROTOCOL_VERSION);
            let negotiated = if SUPPORTED_PROTOCOL_VERSIONS.contains(&requested) {
                requested
            } else {
                DEFAULT_PROTOCOL_VERSION
            };
            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "paincave-mcp",
                        "version": "0.1.0"
                    }
                }
            }))
        }
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        })),
        "tools/list" => {
            let mut tools = Vec::new();
            for spec in read_tool_specs() {
                tools.push(json!({
                    "name": spec.name,
                    "description": spec.description,
                    "inputSchema": (spec.input_schema)(),
                }));
            }
            for spec in write_tool_specs() {
                tools.push(json!({
                    "name": spec.name,
                    "description": spec.description,
                    "inputSchema": (spec.input_schema)(),
                }));
            }
            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tools }
            }))
        }
        "tools/call" => {
            let Some(params) = req.params.as_ref().and_then(|v| v.as_object()) else {
                return Some(rpc_error(id, -32602, "tools/call requires params object"));
            };
            let Some(tool_name) = params.get("name").and_then(|v| v.as_str()) else {
                return Some(rpc_error(id, -32602, "tools/call requires params.name"));
            };
            let args: Map<String, Value> = match params.get("arguments") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(map)) => map.clone(),
                Some(_) => {
                    return Some(rpc_error(
                        id,
                        -32602,
                        "tools/call params.arguments must be an object",
                    ));
                }
            };

            let outcome = if let Some(res) = dispatch_read_tool(rt, user_id, tool_name, &args).await
            {
                res
            } else if let Some(res) = dispatch_write_tool(rt, user_id, tool_name, &args).await {
                res
            } else {
                return Some(rpc_error(
                    id,
                    -32602,
                    &format!("Unknown MCP tool: {tool_name}"),
                ));
            };

            let tool_result = match outcome {
                Ok(structured) => {
                    let pretty = serde_json::to_string_pretty(&structured)
                        .unwrap_or_else(|_| structured.to_string());
                    json!({
                        "isError": false,
                        "content": [{ "type": "text", "text": pretty }],
                        "structuredContent": structured,
                    })
                }
                Err(err) => {
                    err.log(rt, tool_name);
                    json!({
                        "isError": true,
                        "content": [{ "type": "text", "text": err.client_message() }],
                    })
                }
            };

            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": tool_result
            }))
        }
        other => Some(rpc_error(id, -32601, &format!("Method not found: {other}"))),
    }
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

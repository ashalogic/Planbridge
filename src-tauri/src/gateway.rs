use crate::{auth, Core};
use axum::{body::Body, extract::{DefaultBodyLimit, State}, http::{HeaderMap, StatusCode}, response::{IntoResponse, Response}, routing::{get, post}, Json, Router};
use bytes::Bytes;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::sync::Arc;
use subtle::ConstantTimeEq;

const BASE: &str = "https://api.openai.com/v1";
type ApiResult<T> = Result<T, ApiError>;
#[derive(Debug)]
pub struct ApiError(StatusCode, String);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response { (self.0, Json(json!({"error":{"message":self.1,"type":"planbridge_error"}}))).into_response() }
}
fn bad(msg: impl Into<String>) -> ApiError { ApiError(StatusCode::BAD_REQUEST, msg.into()) }
fn provider(status: reqwest::StatusCode) -> ApiError {
    let code = StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    ApiError(code, format!("OpenAI rejected the request ({}). Check plan permission, model access and supported parameters.", code.as_u16()))
}
async fn authorize(core: &Core, headers: &HeaderMap) -> ApiResult<String> {
    let supplied = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    {
        let saved = core.saved.lock().await;
        if supplied.as_bytes().ct_eq(saved.local_key.as_bytes()).unwrap_u8() != 1 {
            return Err(ApiError(StatusCode::UNAUTHORIZED, "Invalid local gateway key.".into()));
        }
    }
    core.access_token().await.map_err(|e| ApiError(StatusCode::UNAUTHORIZED, e))
}
pub fn router(core: Arc<Core>) -> Router {
    Router::new().route("/health", get(|| async { Json(json!({"status":"ok"})) }))
        .route("/v1/models", get(models)).route("/v1/responses", post(responses))
        .route("/v1/chat/completions", post(chat)).layer(DefaultBodyLimit::max(16 * 1024 * 1024)).with_state(core)
}
async fn models(State(core): State<Arc<Core>>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let token = authorize(&core, &headers).await?;
    let response = core.client.get(format!("{BASE}/models")).bearer_auth(token).send().await.map_err(|_| ApiError(StatusCode::BAD_GATEWAY,"OpenAI model catalog unavailable.".into()))?;
    if !response.status().is_success() { return Err(provider(response.status())); }
    let body: Value = response.json().await.map_err(|_| ApiError(StatusCode::BAD_GATEWAY,"Invalid OpenAI model catalog.".into()))?;
    let data: Vec<Value> = body["models"].as_array().ok_or_else(|| ApiError(StatusCode::BAD_GATEWAY,"Unexpected OpenAI model catalog format.".into()))?.iter()
        .filter(|m| m["visibility"] == "list").filter_map(|m| m["slug"].as_str().map(|slug| json!({"id":slug,"object":"model","created":0,"owned_by":"openai","display_name":m["display_name"]}))).collect();
    Ok(Json(json!({"object":"list","data":data})))
}
const UNSUPPORTED: &[&str] = &["background","conversation","max_output_tokens","max_tool_calls","metadata","moderation","multi_agent","prompt","prompt_cache_retention","safety_identifier","temperature","top_logprobs","top_p","truncation","user","previous_response_id"];
fn response_request(mut body: Value) -> ApiResult<(Value,bool)> {
    let obj = body.as_object_mut().ok_or_else(|| bad("Expected a JSON object."))?;
    if !obj.get("model").and_then(Value::as_str).is_some_and(|s| !s.is_empty()) { return Err(bad("A model is required.")); }
    let streaming = obj.get("stream").and_then(Value::as_bool).unwrap_or(false);
    if obj.get("store").and_then(Value::as_bool) == Some(true) { return Err(bad("ChatGPT plan usage requires store=false.")); }
    for key in UNSUPPORTED {
        if obj.get(*key).is_some_and(|v| !v.is_null()) { return Err(bad(format!("Unsupported ChatGPT plan parameter: {key}"))); }
        obj.remove(*key);
    }
    if let Some(input) = obj.get_mut("input") {
        if let Some(text) = input.as_str() { *input = json!([{"role":"user","content":text}]); }
        if !input.is_array() { return Err(bad("input must be a string or message array.")); }
        for item in input.as_array_mut().unwrap() {
            if item["role"] == "system" { item["role"] = json!("developer"); }
        }
    } else { return Err(bad("input is required.")); }
    if let Some(tools) = obj.get_mut("tools") {
        let list = tools.as_array().ok_or_else(|| bad("tools must be an array."))?;
        let mut supported = Vec::new();
        let mut functions = Vec::new();
        for tool in list {
            match tool["type"].as_str() {
                Some("function" | "custom") => functions.push(tool.clone()),
                Some("namespace") | Some("web_search") => supported.push(tool.clone()),
                _ => return Err(bad("Unsupported hosted tool for ChatGPT plan usage.")),
            }
        }
        if !functions.is_empty() { supported.push(json!({"type":"namespace","name":"functions","description":"Client-provided functions","tools":functions})); }
        *tools = Value::Array(supported);
    }
    obj.insert("store".into(), json!(false));
    obj.insert("stream".into(), json!(true));
    Ok((body, streaming))
}
async fn upstream(core: &Core, token: &str, body: Value) -> ApiResult<reqwest::Response> {
    let response = core.client.post(format!("{BASE}/responses")).bearer_auth(token).json(&body).send().await.map_err(|_| ApiError(StatusCode::BAD_GATEWAY,"OpenAI inference unavailable.".into()))?;
    if !response.status().is_success() { return Err(provider(response.status())); }
    Ok(response)
}
async fn responses(State(core): State<Arc<Core>>, headers: HeaderMap, Json(body): Json<Value>) -> ApiResult<Response> {
    let token = authorize(&core, &headers).await?;
    let (body, stream) = response_request(body)?;
    let response = upstream(&core, &token, body).await?;
    if stream {
        return Ok(([(axum::http::header::CONTENT_TYPE, "text/event-stream"),(axum::http::header::CACHE_CONTROL,"no-cache")],Body::from_stream(response.bytes_stream())).into_response());
    }
    Ok(Json(collect_response(response).await?).into_response())
}
struct Events { pending: Vec<u8> }
impl Events {
    fn new() -> Self { Self { pending: Vec::new() } }
    fn feed(&mut self, data: &[u8]) -> ApiResult<Vec<Value>> {
        self.pending.extend_from_slice(data);
        if self.pending.len() > 32*1024*1024 { return Err(ApiError(StatusCode::BAD_GATEWAY,"Upstream stream exceeded buffer limit.".into())); }
        let mut events = vec![];
        loop {
            let lf = self.pending.windows(2).position(|w| w == b"\n\n").map(|i|(i,2));
            let crlf = self.pending.windows(4).position(|w| w == b"\r\n\r\n").map(|i|(i,4));
            let boundary = match (lf, crlf) { (Some(a),Some(b)) => Some(if a.0 < b.0 {a} else {b}), (a,b) => a.or(b) };
            let Some((end, separator)) = boundary else { break; };
            let frame = self.pending.drain(..end+separator).collect::<Vec<_>>();
            let text = std::str::from_utf8(&frame[..end]).map_err(|_| ApiError(StatusCode::BAD_GATEWAY,"Invalid upstream event encoding.".into()))?;
            let payload = text.lines().filter_map(|line| line.strip_prefix("data:").map(|l| l.trim_start())).collect::<Vec<_>>().join("\n");
            if payload.is_empty() || payload == "[DONE]" { continue; }
            let event: Value = serde_json::from_str(&payload).map_err(|_| ApiError(StatusCode::BAD_GATEWAY,"Invalid upstream event.".into()))?;
            events.push(event);
        }
        Ok(events)
    }
}
async fn collect_response(response: reqwest::Response) -> ApiResult<Value> {
    let mut stream = response.bytes_stream(); let mut decoder = Events::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ApiError(StatusCode::BAD_GATEWAY,"Upstream stream interrupted.".into()))?;
        for event in decoder.feed(&chunk)? {
            match event["type"].as_str() {
                Some("response.completed") => return Ok(event["response"].clone()),
                Some("response.failed" | "response.incomplete" | "error") => return Err(ApiError(StatusCode::BAD_GATEWAY,"OpenAI did not complete the response.".into())),
                _ => {}
            }
        }
    }
    Err(ApiError(StatusCode::BAD_GATEWAY,"Upstream stream ended without completion.".into()))
}
fn chat_request(body: Value) -> ApiResult<(Value, bool)> {
    let obj = body.as_object().ok_or_else(|| bad("Expected a JSON object."))?;
    // Unknown options are rejected rather than silently changing requested behavior.
    for (key,value) in obj {
        if !matches!(key.as_str(),"model"|"messages"|"stream"|"stream_options"|"tools"|"tool_choice"|"parallel_tool_calls"|"reasoning_effort"|"n")
            && !value.is_null() { return Err(bad(format!("Unsupported chat parameter: {key}"))); }
    }
    if obj.get("n").and_then(Value::as_u64).unwrap_or(1) != 1 { return Err(bad("Only one completion is supported.")); }
    let mut input = Vec::new();
    for message in obj.get("messages").and_then(Value::as_array).ok_or_else(|| bad("messages array required."))? {
        let role = message["role"].as_str().ok_or_else(|| bad("Message role required."))?;
        if role == "tool" {
            let call_id = message["tool_call_id"].as_str().ok_or_else(|| bad("Tool result requires tool_call_id."))?;
            let content = message["content"].as_str().ok_or_else(|| bad("Text tool output required."))?;
            input.push(json!({"type":"function_call_output","call_id":call_id,"output":content})); continue;
        }
        if !matches!(role,"system"|"developer"|"user"|"assistant") { return Err(bad("Unsupported chat role.")); }
        let mapped_role = if role == "system" {"developer"} else {role};
        let content = &message["content"];
        if let Some(text) = content.as_str() { if !text.is_empty() { input.push(json!({"role":mapped_role,"content":text})); } }
        else if let Some(parts) = content.as_array() {
            let mut out = vec![];
            for part in parts {
                match part["type"].as_str() {
                    Some("text") => out.push(json!({"type":if role == "assistant" {"output_text"} else {"input_text"},"text":part["text"]})),
                    Some("image_url") if role != "assistant" => out.push(json!({"type":"input_image","image_url":part["image_url"]["url"],"detail":part["image_url"]["detail"].as_str().unwrap_or("auto")})),
                    _ => return Err(bad("Unsupported chat content part.")),
                }
            }
            input.push(json!({"role":mapped_role,"content":out}));
        } else if !content.is_null() { return Err(bad("Unsupported chat content.")); }
        if let Some(calls) = message["tool_calls"].as_array() {
            for call in calls {
                if call["type"] != "function" { return Err(bad("Only function tool calls are supported.")); }
                input.push(json!({"type":"function_call","call_id":call["id"],"name":call["function"]["name"],"namespace":"functions","arguments":call["function"]["arguments"]}));
            }
        }
    }
    let mut result = json!({"model":body["model"],"input":input,"stream":body["stream"].as_bool().unwrap_or(false)});
    if let Some(tools) = body["tools"].as_array() {
        let mut mapped = vec![];
        for tool in tools {
            if tool["type"] != "function" { return Err(bad("Only Chat Completions function tools are supported.")); }
            let mut f = tool["function"].clone();
            let fobj = f.as_object_mut().ok_or_else(|| bad("Invalid function schema."))?;
            fobj.insert("type".into(),json!("function")); mapped.push(f);
        }
        result["tools"] = json!(mapped);
    }
    if let Some(choice) = body["tool_choice"].as_str() { result["tool_choice"] = json!(choice); }
    else if !body["tool_choice"].is_null() { return Err(bad("Named tool choice is not yet supported.")); }
    if let Some(value) = body["parallel_tool_calls"].as_bool() { result["parallel_tool_calls"]=json!(value); }
    if let Some(value) = body["reasoning_effort"].as_str() { result["reasoning"]=json!({"effort":value}); }
    response_request(result)
}
fn chat_message(response: &Value) -> Value {
    let mut text = String::new(); let mut calls = vec![];
    if let Some(output) = response["output"].as_array() {
        for item in output {
            if item["type"] == "function_call" {
                calls.push(json!({"id":item["call_id"],"type":"function","function":{"name":item["name"],"arguments":item["arguments"]}}));
            } else if item["type"] == "message" {
                if let Some(parts)=item["content"].as_array() {
                    for part in parts { if part["type"] == "output_text" { if let Some(s)=part["text"].as_str(){ text.push_str(s); } } }
                }
            }
        }
    }
    let mut message = json!({"role":"assistant","content":if text.is_empty()&&!calls.is_empty(){Value::Null}else{json!(text)}});
    if !calls.is_empty() { message["tool_calls"] = json!(calls); }
    message
}
fn chat_usage(response: &Value) -> Value {
    json!({"prompt_tokens":response["usage"]["input_tokens"],"completion_tokens":response["usage"]["output_tokens"],"total_tokens":response["usage"]["total_tokens"]})
}
fn sse(v: Value) -> Bytes { Bytes::from(format!("data: {}\n\n",v)) }
async fn chat(State(core): State<Arc<Core>>, headers: HeaderMap, Json(body): Json<Value>) -> ApiResult<Response> {
    let token = authorize(&core,&headers).await?;
    let usage = body["stream_options"]["include_usage"].as_bool().unwrap_or(false);
    let (body, streaming) = chat_request(body)?;
    let model = body["model"].as_str().unwrap_or_default().to_owned();
    let response = upstream(&core,&token,body).await?;
    let id = format!("chatcmpl-{}",uuid::Uuid::new_v4()); let created=auth::now();
    if !streaming {
        let response=collect_response(response).await?;
        let message=chat_message(&response);
        let reason=if message["tool_calls"].is_array(){"tool_calls"}else{"stop"};
        return Ok(Json(json!({"id":id,"object":"chat.completion","created":created,"model":model,"choices":[{"index":0,"message":message,"finish_reason":reason}],"usage":chat_usage(&response)})).into_response());
    }
    let events = async_stream::stream! {
        let make = |delta: Value, finish: Value| json!({"id":id,"object":"chat.completion.chunk","created":created,"model":model,"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
        yield Ok::<Bytes, std::io::Error>(sse(make(json!({"role":"assistant","content":""}),Value::Null)));
        let mut stream=response.bytes_stream(); let mut decoder=Events::new(); let mut completed=false;
        'outer: while let Some(chunk)=stream.next().await {
            let Ok(chunk)=chunk else {break;};
            let Ok(parsed)=decoder.feed(&chunk) else {break;};
            for event in parsed {
                match event["type"].as_str() {
                    Some("response.output_text.delta") => yield Ok(sse(make(json!({"content":event["delta"]}),Value::Null))),
                    Some("response.completed") => {
                        let response=&event["response"]; let message=chat_message(response);
                        let mut reason="stop";
                        if let Some(calls)=message["tool_calls"].as_array() {
                            reason="tool_calls";
                            let calls=calls.iter().enumerate().map(|(i,c)|{let mut call=c.clone(); call["index"]=json!(i); call}).collect::<Vec<_>>();
                            yield Ok(sse(make(json!({"tool_calls":calls}),Value::Null)));
                        }
                        yield Ok(sse(make(json!({}),json!(reason))));
                        if usage { yield Ok(sse(json!({"id":id,"object":"chat.completion.chunk","created":created,"model":model,"choices":[],"usage":chat_usage(response)}))); }
                        completed=true; break 'outer;
                    },
                    Some("response.failed"|"response.incomplete"|"error") => break 'outer,
                    _=>{}
                }
            }
        }
        if !completed {yield Ok(sse(json!({"error":{"message":"OpenAI stream did not complete.","type":"planbridge_error"}})));}
        yield Ok(Bytes::from_static(b"data: [DONE]\n\n"));
    };
    Ok(([(axum::http::header::CONTENT_TYPE,"text/event-stream"),(axum::http::header::CACHE_CONTROL,"no-cache")],Body::from_stream(events)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn sse_handles_fragmentation() {
        let mut d=Events::new();
        assert!(d.feed(b"data: {\"type\":\"response.com").unwrap().is_empty());
        assert_eq!(d.feed(b"pleted\"}\r\n\r\n").unwrap()[0]["type"],"response.completed");
    }
    #[test] fn ensures_preview_contract() {
        let (body,stream)=response_request(json!({"model":"example","input":"hello","stream":false})).unwrap();
        assert!(!stream); assert_eq!(body["stream"],true); assert_eq!(body["store"],false); assert!(body["input"].is_array());
        assert!(response_request(json!({"model":"example","input":[],"temperature":0.5})).is_err());
    }
    #[test] fn converts_chat_prompt() {
        let (body,stream)=chat_request(json!({"model":"example","messages":[{"role":"system","content":"instructions"},{"role":"user","content":"hello"}]})).unwrap();
        assert!(!stream); assert_eq!(body["input"][0]["role"],"developer"); assert_eq!(body["input"][1]["content"],"hello");
    }
}

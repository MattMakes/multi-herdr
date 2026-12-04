use std::collections::{HashMap, HashSet};
use std::time::Instant;

use serde_json::{json, Value};

use super::cdp::Event;

#[derive(Debug, Default)]
pub struct PageTracker {
    pub session: String,
    pub target_id: String,
    pub main_frame: String,
    pub loading: bool,
    pub activity: u64,
    pub navigation_status: Option<u16>,
    pub navigation_kind: String,
    pub console: Vec<Value>,
    pub exceptions: Vec<Value>,
    pub downloads: Vec<Value>,
    pub drag_data: Option<Value>,
    pub ended: bool,
    pub crashed: bool,
    pub soft_since: Option<Instant>,
    pub uncommitted_stop: bool,
    committed: bool,
    current_loader: String,
    statuses: HashMap<String, u16>,
    cache_refusals: HashMap<String, Vec<String>>,
    child_frames: HashSet<String>,
}

impl PageTracker {
    pub fn new(session: &str, target_id: &str) -> PageTracker {
        PageTracker {
            session: session.to_string(),
            target_id: target_id.to_string(),
            navigation_kind: "load".into(),
            ..PageTracker::default()
        }
    }

    pub fn expect_navigation(&mut self) {
        self.loading = true;
        self.soft_since = Some(Instant::now());
    }

    pub fn finish_loading(&mut self) {
        self.loading = false;
        self.soft_since = None;
    }

    pub fn seed_child_frames(&mut self, tree: &Value) {
        let children = tree["childFrames"].as_array().into_iter().flatten();
        for child in children {
            self.add_child_frame(child.pointer("/frame/id").and_then(Value::as_str));
            self.seed_child_frames(child);
        }
    }

    fn add_child_frame(&mut self, id: Option<&str>) {
        if let Some(id) = id {
            self.child_frames.insert(id.to_string());
        }
    }

    fn download_started(&mut self, params: &Value) {
        let Some(frame) = params["frameId"].as_str() else {
            return;
        };
        if frame != self.main_frame && !self.child_frames.contains(frame) {
            return;
        }
        let Some(guid) = params["guid"].as_str() else {
            return;
        };
        self.downloads.push(json!({
            "url": params["url"].as_str().unwrap_or_default(),
            "suggested_filename": params["suggestedFilename"].as_str().unwrap_or_default(),
            "state": "in_progress",
            "path": null,
            "guid": guid,
        }));
        self.finish_loading();
        self.activity += 1;
    }

    fn download_progress(&mut self, params: &Value) {
        let Some(guid) = params["guid"].as_str() else {
            return;
        };
        if let Some(download) = self
            .downloads
            .iter_mut()
            .find(|download| download["guid"] == guid)
        {
            let state = match params["state"].as_str() {
                Some("completed") => "completed",
                Some("canceled") => "canceled",
                _ => "in_progress",
            };
            download["state"] = json!(state);
            if let Some(path) = params["filePath"].as_str() {
                download["path"] = json!(path);
            }
        }
    }

    pub fn handle(&mut self, event: &Event) {
        let params = &event.params;
        let ours = event.session.as_deref() == Some(self.session.as_str());
        let text = |pointer: &str| params.pointer(pointer).and_then(Value::as_str);
        match event.method.as_str() {
            "Browser.downloadWillBegin" => self.download_started(params),
            "Browser.downloadProgress" => self.download_progress(params),
            "Target.detachedFromTarget" => {
                if text("/sessionId") == Some(self.session.as_str()) {
                    self.ended = true;
                }
            }
            "Target.targetDestroyed" => {
                if text("/targetId") == Some(self.target_id.as_str()) {
                    self.ended = true;
                }
            }
            "Target.targetCrashed" => {
                if text("/targetId") == Some(self.target_id.as_str()) {
                    self.crashed = true;
                }
            }
            method if ours => self.handle_page_event(method, params),
            _ => {}
        }
    }

    fn handle_page_event(&mut self, method: &str, params: &Value) {
        let text = |pointer: &str| params.pointer(pointer).and_then(Value::as_str);
        match method {
            "Inspector.targetCrashed" => self.crashed = true,
            "Inspector.detached" => self.ended = true,
            "Page.frameAttached" => self.add_child_frame(text("/frameId")),
            "Page.frameDetached" if text("/reason") != Some("swap") => {
                if let Some(id) = text("/frameId") {
                    self.child_frames.remove(id);
                }
            }
            "Page.frameStartedLoading" => {
                if text("/frameId") == Some(self.main_frame.as_str()) {
                    self.loading = true;
                    self.soft_since = None;
                    self.committed = false;
                    self.activity += 1;
                }
            }
            "Page.frameRequestedNavigation" => {
                if text("/frameId") == Some(self.main_frame.as_str())
                    && text("/disposition") == Some("currentTab")
                    && !self.loading
                {
                    self.expect_navigation();
                    self.activity += 1;
                }
            }
            "Page.frameStoppedLoading" => {
                if text("/frameId") == Some(self.main_frame.as_str()) {
                    if self.loading && !self.committed {
                        self.uncommitted_stop = true;
                    }
                    self.committed = true;
                    self.finish_loading();
                    self.activity += 1;
                }
            }
            "Page.backForwardCacheNotUsed" => self.record_cache_refusal(params),
            "Page.frameNavigated" => self.frame_navigated(params),
            "Page.navigatedWithinDocument" => {
                if text("/frameId") == Some(self.main_frame.as_str()) {
                    self.navigation_kind = "same_document".into();
                    self.finish_loading();
                    self.activity += 1;
                }
            }
            "Network.responseReceived" => self.record_navigation_status(params),
            "Network.webSocketFrameReceived" | "Network.eventSourceMessageReceived" => {
                self.activity += 1;
            }
            "Runtime.consoleAPICalled" => {
                let level = match text("/type") {
                    Some("error") | Some("assert") => "error",
                    Some("warning") => "warning",
                    _ => return,
                };
                let message = params
                    .get("args")
                    .and_then(Value::as_array)
                    .map(|args| {
                        args.iter()
                            .map(describe_remote_object)
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                let frame = params.pointer("/stackTrace/callFrames/0");
                self.console.push(json!({
                    "level": level,
                    "text": message,
                    "url": frame.and_then(|frame| frame.get("url")).and_then(Value::as_str).unwrap_or_default(),
                    "line": frame.and_then(|frame| frame.get("lineNumber")).and_then(Value::as_u64).map_or(0, |line| line + 1),
                }));
                self.activity += 1;
            }
            "Runtime.exceptionThrown" => {
                self.exceptions
                    .push(describe_exception(&params["exceptionDetails"]));
                self.activity += 1;
            }
            "Input.dragIntercepted" => {
                self.drag_data = params.get("data").cloned();
            }
            _ => {}
        }
    }

    fn frame_navigated(&mut self, params: &Value) {
        let frame = &params["frame"];
        let id = frame["id"].as_str();
        if frame.get("parentId").is_some() {
            self.add_child_frame(id);
            return;
        }
        if let Some(id) = id {
            self.main_frame = id.to_string();
        }
        self.committed = true;
        let loader = frame["loaderId"].as_str().unwrap_or_default();
        let mime = frame["mimeType"].as_str().unwrap_or("text/html");
        let restored = params["type"].as_str() == Some("BackForwardCacheRestore");
        if restored {
            self.finish_loading();
        }
        self.navigation_kind = if restored {
            "bfcache".into()
        } else if mime == "text/html" || mime == "application/xhtml+xml" {
            "load".into()
        } else {
            "non_document".into()
        };
        self.current_loader = loader.to_string();
        self.navigation_status = self.statuses.get(loader).copied();
        self.console.clear();
        self.exceptions.clear();
        self.activity += 1;
    }

    fn record_navigation_status(&mut self, params: &Value) {
        let text = |pointer: &str| params.pointer(pointer).and_then(Value::as_str);
        if text("/type") != Some("Document") || text("/frameId") != Some(self.main_frame.as_str()) {
            return;
        }
        let url = text("/response/url")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        let Some(status) = params
            .pointer("/response/status")
            .and_then(Value::as_f64)
            .map(|status| status as u16)
        else {
            return;
        };
        let loader = text("/loaderId").unwrap_or_default().to_string();
        if loader == self.current_loader {
            self.navigation_status = Some(status);
        }
        self.statuses.insert(loader, status);
    }

    fn record_cache_refusal(&mut self, params: &Value) {
        let Some(loader) = params["loaderId"].as_str() else {
            return;
        };
        let reasons = params["notRestoredExplanations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|explanation| explanation["reason"].as_str())
            .map(str::to_string)
            .collect();
        self.cache_refusals.insert(loader.to_string(), reasons);
    }

    pub fn not_restored(&self) -> Vec<String> {
        self.cache_refusals
            .get(&self.current_loader)
            .cloned()
            .unwrap_or_default()
    }

    pub fn downloads_json(&self) -> Value {
        Value::Array(
            self.downloads
                .iter()
                .map(|download| {
                    let mut download = download.clone();
                    if let Some(object) = download.as_object_mut() {
                        object.remove("guid");
                    }
                    download
                })
                .collect(),
        )
    }
}

fn describe_remote_object(object: &Value) -> String {
    if let Some(value) = object.get("value") {
        return match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
    }
    if let Some(value) = object.get("unserializableValue").and_then(Value::as_str) {
        return value.to_string();
    }
    if let Some(description) = object.get("description").and_then(Value::as_str) {
        return description.to_string();
    }
    object
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("undefined")
        .to_string()
}

pub fn describe_exception(details: &Value) -> Value {
    let text = details
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let kind = if text.contains("(in promise)") {
        "rejection"
    } else {
        "exception"
    };
    let exception = details.get("exception");
    let description = exception
        .and_then(|exception| exception.get("description"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| exception.map(describe_remote_object))
        .unwrap_or_else(|| text.to_string());
    let mut lines = description.lines();
    let message = lines.next().unwrap_or_default().to_string();
    let mut stack: Vec<String> = lines.map(str::to_string).collect();
    if stack.is_empty() {
        if let Some(frames) = details
            .pointer("/stackTrace/callFrames")
            .and_then(Value::as_array)
        {
            stack = frames
                .iter()
                .map(|frame| {
                    format!(
                        "    at {} ({}:{}:{})",
                        frame
                            .get("functionName")
                            .and_then(Value::as_str)
                            .filter(|name| !name.is_empty())
                            .unwrap_or("<anonymous>"),
                        frame.get("url").and_then(Value::as_str).unwrap_or_default(),
                        frame.get("lineNumber").and_then(Value::as_u64).unwrap_or(0) + 1,
                        frame
                            .get("columnNumber")
                            .and_then(Value::as_u64)
                            .unwrap_or(0)
                            + 1,
                    )
                })
                .collect();
        }
    }
    let first_frame = details.pointer("/stackTrace/callFrames/0");
    let url = details
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .or_else(|| {
            first_frame
                .and_then(|frame| frame.get("url"))
                .and_then(Value::as_str)
        })
        .unwrap_or_default();
    json!({
        "kind": kind,
        "message": message,
        "url": url,
        "line": details.get("lineNumber").and_then(Value::as_u64).unwrap_or(0) + 1,
        "column": details.get("columnNumber").and_then(Value::as_u64).unwrap_or(0) + 1,
        "stack": stack.join("\n"),
    })
}

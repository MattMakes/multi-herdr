pub mod sampling;
pub mod typescript;

pub(crate) mod host;
mod loader;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::driver::{Action, CustomAction, DriverKind, RemoteExtractor};
use crate::rng::SplitMix64;
use crate::trace::{SpecificationRecord, Violation};

use host::{Host, Refusal};
use loader::Loader;

pub const CORE: &str = "ui-prop-tester";

const NUMBERS_PER_REPLY: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Specification {
    pub path: PathBuf,
    pub source: String,
}

impl Specification {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let source = std::fs::read_to_string(&absolute).map_err(|error| {
            format!(
                "cannot read the specification {}: {error}",
                absolute.display()
            )
        })?;
        Ok(Self {
            path: absolute,
            source,
        })
    }

    pub fn from_record(record: &SpecificationRecord) -> Self {
        let path = PathBuf::from(&record.path);
        match std::fs::read_to_string(&path) {
            Ok(source) => Self { path, source },
            Err(_) => Self {
                path,
                source: record.source.clone(),
            },
        }
    }

    pub fn record(&self) -> SpecificationRecord {
        SpecificationRecord {
            path: self.path.display().to_string(),
            source: self.source.clone(),
        }
    }
}

pub fn driver_module(kind: DriverKind) -> &'static str {
    match kind {
        DriverKind::Browser => "ui-prop-tester/browser",
        DriverKind::Terminal => "ui-prop-tester/terminal",
    }
}

pub fn defaults_module(kind: DriverKind) -> &'static str {
    match kind {
        DriverKind::Browser => "ui-prop-tester/browser/defaults",
        DriverKind::Terminal => "ui-prop-tester/terminal/defaults",
    }
}

pub struct SpecRuntime {
    host: Host,
    tool: ToolSide,
    cells: Option<String>,
    pub properties: Vec<String>,
    pub categories: Vec<String>,
    pub extractors: Vec<RemoteExtractor>,
    pub extractor_names: Vec<String>,
    pub custom_actions: Vec<CustomAction>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Installed {
    properties: Vec<String>,
    categories: Vec<String>,
    extractors: Vec<InstalledExtractor>,
    custom_actions: Vec<InstalledCustomAction>,
}

#[derive(serde::Deserialize)]
struct InstalledExtractor {
    id: u32,
    name: String,
    source: String,
}

#[derive(serde::Deserialize)]
struct InstalledCustomAction {
    name: String,
    source: String,
}

impl SpecRuntime {
    pub fn load(
        kind: DriverKind,
        specification: Option<&Specification>,
        seed: u64,
    ) -> Result<Self, String> {
        Self::load_within(host::CALL_LIMIT, kind, specification, seed)
    }

    fn load_within(
        limit: Duration,
        kind: DriverKind,
        specification: Option<&Specification>,
        seed: u64,
    ) -> Result<Self, String> {
        let mut tool = ToolSide {
            loader: Loader::new(specification),
            rng: SplitMix64::new(seed),
        };
        let mut host = Host::lease(limit)?;
        let entry = tool
            .loader
            .entry_name()
            .unwrap_or_else(|| defaults_module(kind).to_string());
        let request = json!({
            "op": "load",
            "core": CORE,
            "driver": driver_module(kind),
            "entry": entry,
        });
        let installed = host.request(request, &mut |name, args| tool.reply(name, args))?;
        let installed: Installed = serde_json::from_str(installed.as_str().unwrap_or_default())
            .map_err(|error| format!("the specification did not install: {error}"))?;
        let mut runtime = Self {
            host,
            tool,
            cells: None,
            properties: Vec::new(),
            categories: Vec::new(),
            extractors: Vec::new(),
            extractor_names: Vec::new(),
            custom_actions: Vec::new(),
        };
        runtime.properties = installed.properties;
        runtime.categories = installed.categories;
        runtime.extractor_names = installed
            .extractors
            .iter()
            .map(|extractor| extractor.name.clone())
            .collect();
        runtime.extractors = installed
            .extractors
            .into_iter()
            .map(|extractor| RemoteExtractor {
                id: extractor.id,
                source: extractor.source,
            })
            .collect();
        runtime.custom_actions = installed
            .custom_actions
            .into_iter()
            .map(|action| CustomAction {
                name: action.name,
                source: action.source,
            })
            .collect();
        Ok(runtime)
    }

    pub fn extract_local(&mut self, state: &Value) -> Result<(), String> {
        self.fill_cells("extractLocal", state.to_string())
    }

    pub fn set_cell_values(&mut self, values: &[Value]) -> Result<(), String> {
        self.fill_cells("setCellValues", Value::Array(values.to_vec()).to_string())
    }

    pub fn exported_cells(&mut self) -> Result<Value, String> {
        match &self.cells {
            Some(text) => parse_json(text),
            None => parse_json(&self.call_text("exportedCells", json!([]))?),
        }
    }

    pub fn step(&mut self, index: u64, timestamp_ms: u64) -> Result<Vec<Violation>, String> {
        let text = self.call_text("step", json!([index, timestamp_ms]))?;
        parse_violations(&text)
    }

    pub fn end_walk(&mut self) -> Result<(), String> {
        self.call("endWalk", json!([])).map(|_| ())
    }

    pub fn awaits_deadline(&mut self, timestamp_ms: u64) -> Result<bool, String> {
        self.call("awaitsDeadline", json!([timestamp_ms]))
            .map(|value| value == Value::Bool(true))
    }

    pub fn finish(&mut self, index: u64, timestamp_ms: u64) -> Result<Vec<Violation>, String> {
        let text = self.call_text("finish", json!([index, timestamp_ms]))?;
        parse_violations(&text)
    }

    pub fn sample(&mut self, enabled: &[String]) -> Result<Option<Action>, String> {
        let names = json!(enabled).to_string();
        match self.call("sample", json!([names]))? {
            Value::String(text) => parse_json(&text).map(Some),
            _ => Ok(None),
        }
    }

    pub fn offered(&mut self) -> Result<Vec<Action>, String> {
        let text = self.call_text("offered", json!([]))?;
        match parse_json(&text)? {
            Value::Array(actions) => Ok(actions),
            _ => Err("the generators did not list their actions".into()),
        }
    }

    fn fill_cells(&mut self, method: &str, values: String) -> Result<(), String> {
        self.cells = None;
        self.cells = Some(self.call_text(method, json!([values]))?);
        Ok(())
    }

    fn call_text(&mut self, method: &str, args: Value) -> Result<String, String> {
        match self.call(method, args)? {
            Value::String(text) => Ok(text),
            other => Err(format!("{method} gave {other}, not a text")),
        }
    }

    fn call(&mut self, method: &str, args: Value) -> Result<Value, String> {
        let request = json!({ "op": "call", "method": method, "args": args });
        let tool = &mut self.tool;
        self.host
            .request(request, &mut |name, args| tool.reply(name, args))
    }
}

struct ToolSide {
    loader: Loader,
    rng: SplitMix64,
}

impl ToolSide {
    fn reply(&mut self, name: &str, args: &[Value]) -> Result<Value, Refusal> {
        let text = |index: usize| args.get(index).and_then(Value::as_str).unwrap_or_default();
        let number = |index: usize| args.get(index).and_then(Value::as_f64).unwrap_or(0.0);
        match name {
            "resolve" => self.loader.resolve(text(0), text(1)).map(Value::from),
            "source" => self.loader.source(text(0)).map(Value::from),
            "checkRegex" => sampling::parse_regex(text(0))
                .map(|_| Value::Null)
                .map_err(Refusal::syntax_error),
            "numbers" => Ok(json!(self.upcoming_numbers(number(0)))),
            "regex" => sampling::sample_regex(text(1), self.rng_after(number(0)))
                .map(Value::from)
                .map_err(Refusal::syntax_error),
            "text" => {
                let (min, max) = (number(1) as u32, number(2) as u32);
                Ok(json!(sampling::sample_text(
                    min,
                    max,
                    self.rng_after(number(0))
                )))
            }
            "email" => Ok(json!(sampling::sample_email(self.rng_after(number(0))))),
            _ => Err(Refusal::type_error(format!("the tool has no call {name}"))),
        }
    }

    fn upcoming_numbers(&mut self, used: f64) -> Vec<String> {
        let mut ahead = self.rng_after(used).clone();
        (0..NUMBERS_PER_REPLY)
            .map(|_| ahead.next_u64().to_string())
            .collect()
    }

    fn rng_after(&mut self, used: f64) -> &mut SplitMix64 {
        for _ in 0..used as u64 {
            self.rng.next_u64();
        }
        &mut self.rng
    }
}

fn parse_json(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|error| format!("bad JSON from the specification: {error}"))
}

fn parse_violations(text: &str) -> Result<Vec<Violation>, String> {
    serde_json::from_str(text)
        .map_err(|error| format!("bad violation report from the specification: {error}"))
}

#[cfg(test)]
mod tests;

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const CALL_LIMIT: Duration = Duration::from_secs(30);

const NODE_MIN_MAJOR: u32 = 18;
const ANSWER_GRACE: Duration = Duration::from_secs(10);
const RUNS_PER_PROCESS: u32 = 100;
const START_LIMIT: Duration = Duration::from_secs(60);

static IDLE: Mutex<Vec<Process>> = Mutex::new(Vec::new());

pub struct Host {
    process: Option<Process>,
    limit: Duration,
}

#[derive(Debug, Serialize)]
pub struct Refusal {
    kind: &'static str,
    message: String,
}

impl Refusal {
    pub fn type_error(message: String) -> Self {
        Self {
            kind: "TypeError",
            message,
        }
    }

    pub fn syntax_error(message: String) -> Self {
        Self {
            kind: "SyntaxError",
            message,
        }
    }
}

pub type Reply<'a> = &'a mut dyn FnMut(&str, &[Value]) -> Result<Value, Refusal>;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Message {
    Hello(String),
    Ask { name: String, args: Vec<Value> },
    Done(Value),
    Failed(String),
    Hung(Option<String>),
}

impl Host {
    pub fn lease(limit: Duration) -> Result<Self, String> {
        let idle = IDLE.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let mut process = match idle {
            Some(process) => process,
            None => Process::start(Path::new("node"), std::process::id())?,
        };
        process.runs += 1;
        Ok(Self {
            process: Some(process),
            limit,
        })
    }

    pub fn request(&mut self, mut request: Value, reply: Reply<'_>) -> Result<Value, String> {
        let mut process = self
            .process
            .take()
            .ok_or("the JavaScript engine stopped after an earlier error")?;
        request["limit"] = json!(self.limit.as_millis() as u64);
        process.send(&request)?;
        loop {
            match process.receive(self.limit + ANSWER_GRACE)? {
                Message::Ask { name, args } => process.send(&match reply(&name, &args) {
                    Ok(value) => json!({ "value": value }),
                    Err(refusal) => json!(refusal),
                })?,
                Message::Done(value) => {
                    self.process = Some(process);
                    return Ok(value);
                }
                Message::Failed(message) => {
                    self.process = Some(process);
                    return Err(message);
                }
                Message::Hung(activity) => return Err(self.hung(activity.as_deref())),
                Message::Hello(_) => return Err("Node.js answered out of order".into()),
            }
        }
    }

    fn hung(&self, activity: Option<&str>) -> String {
        format!(
            "{} did not finish within {:?}",
            activity.unwrap_or("the specification"),
            self.limit
        )
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let reusable = |process: &Process| process.runs < RUNS_PER_PROCESS;
        if let Some(process) = self.process.take().filter(reusable) {
            IDLE.lock().unwrap_or_else(|e| e.into_inner()).push(process);
        }
    }
}

struct Process {
    child: Child,
    requests: ChildStdin,
    messages: Receiver<String>,
    runs: u32,
}

impl Process {
    fn start(program: &Path, tool: u32) -> Result<Self, String> {
        let mut child = node_command(program, tool)
            .spawn()
            .map_err(|error| cannot_start(program, &error))?;
        let requests = child.stdin.take().ok_or("Node.js has no input")?;
        let messages = read_lines(child.stdout.take().ok_or("Node.js has no output")?);
        let mut process = Self {
            child,
            requests,
            messages,
            runs: 0,
        };
        match process.receive(START_LIMIT) {
            Ok(Message::Hello(version)) => check_version(&version).map(|()| process),
            Ok(_) => Err("Node.js answered out of order".into()),
            Err(error) => Err(format!(
                "{} did not start: {error}. {}",
                program.display(),
                need()
            )),
        }
    }

    fn send(&mut self, message: &Value) -> Result<(), String> {
        let mut line = message.to_string();
        line.push('\n');
        self.requests
            .write_all(line.as_bytes())
            .map_err(|error| format!("the JavaScript engine stopped: {error}"))
    }

    fn receive(&mut self, limit: Duration) -> Result<Message, String> {
        let line = self
            .messages
            .recv_timeout(limit)
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => {
                    format!("the specification did not finish within {limit:?}")
                }
                RecvTimeoutError::Disconnected => "the JavaScript engine stopped".to_string(),
            })?;
        serde_json::from_str(&line)
            .map_err(|error| format!("bad answer from the JavaScript engine: {error}"))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn node_command(program: &Path, tool: u32) -> Command {
    let mut command = Command::new(program);
    command
        .args(["--no-warnings", "--experimental-vm-modules"])
        .arg("--disallow-code-generation-from-strings")
        .args(["--input-type=module", "-e", include_str!("host.mjs")])
        .arg(tool.to_string())
        .env_remove("NODE_OPTIONS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    shield_from_interrupts(&mut command);
    command
}

#[cfg(unix)]
fn shield_from_interrupts(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(windows)]
fn shield_from_interrupts(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    command.creation_flags(CREATE_NEW_PROCESS_GROUP);
}

fn read_lines(output: ChildStdout) -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    receiver
}

fn check_version(version: &str) -> Result<(), String> {
    let major = version.split('.').next().and_then(|text| text.parse().ok());
    if major.is_some_and(|major: u32| major >= NODE_MIN_MAJOR) {
        return Ok(());
    }
    Err(format!("Node.js {version} is too old. {}", need()))
}

fn cannot_start(program: &Path, error: &std::io::Error) -> String {
    if error.kind() == ErrorKind::NotFound {
        return format!("{} is not on PATH. {}", program.display(), need());
    }
    format!("cannot start {}: {error}. {}", program.display(), need())
}

fn need() -> String {
    format!(
        "ui-prop-tester runs a specification in Node.js {NODE_MIN_MAJOR} or newer. \
         Install it from https://nodejs.org or with your package manager"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start_error(program: &str) -> String {
        Process::start(Path::new(program), std::process::id())
            .err()
            .unwrap()
    }

    #[test]
    fn a_missing_node_names_the_minimum_version() {
        let error = start_error("no-such-node");
        assert!(error.contains("no-such-node is not on PATH"), "{error}");
        assert!(error.contains("Node.js 18 or newer"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn a_node_that_cannot_run_the_host_names_the_minimum_version() {
        let error = start_error("false");
        assert!(error.contains("false did not start"), "{error}");
        assert!(error.contains("Node.js 18 or newer"), "{error}");
    }

    #[test]
    fn an_old_node_names_its_version_and_the_minimum_version() {
        let error = check_version("16.20.2").unwrap_err();
        assert!(error.contains("Node.js 16.20.2 is too old"), "{error}");
        assert!(error.contains("Node.js 18 or newer"), "{error}");
        assert_eq!(check_version("18.0.0"), Ok(()));
    }

    #[test]
    fn the_host_ends_when_the_tool_is_gone() {
        let mut gone = Command::new("node").arg("--version").spawn().unwrap();
        gone.wait().unwrap();
        let mut process = Process::start(Path::new("node"), gone.id()).unwrap();
        let error = process.receive(START_LIMIT).unwrap_err();
        assert_eq!(error, "the JavaScript engine stopped");
    }
}

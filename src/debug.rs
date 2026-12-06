use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugState {
    Starting,
    Running,
    Paused,
    Exited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugStep {
    Over,
    Into,
    Out,
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub level: usize,
    pub function: String,
    pub file: Option<PathBuf>,
    pub line: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Breakpoint {
    pub number: usize,
    pub file: PathBuf,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    pub name: String,
    pub value: String,
}

pub struct GdbSession {
    stdin: ChildStdin,
    child: Child,
    rx: Receiver<String>,
    err_rx: Receiver<String>,
    pub state: DebugState,
    pub frames: Vec<Frame>,
    pub breakpoints: Vec<Breakpoint>,
    pub variables: Vec<Variable>,
    pub evaluated: Option<String>,
    pub output: Vec<String>,
    pub status: String,
}

impl GdbSession {
    pub fn start(
        gdb: PathBuf,
        target: PathBuf,
        cwd: PathBuf,
        path_env: Option<String>,
    ) -> std::io::Result<Self> {
        let mut cmd = Command::new(&gdb);
        cmd.args(["--interpreter=mi2", "-q", "--nx"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .current_dir(&cwd);
        if let Some(path) = &path_env {
            cmd.env("PATH", path);
        }

        let mut child = cmd.spawn()?;
        let stdout = child.stdout.take().expect("gdb stdout");
        let stderr = child.stderr.take().expect("gdb stderr");
        let stdin = child.stdin.take().expect("gdb stdin");
        let (tx, rx) = mpsc::channel();
        let (err_tx, err_rx) = mpsc::channel();
        thread::spawn(move || read_lines(stdout, tx));
        thread::spawn(move || read_lines(stderr, err_tx));

        let session = Self {
            stdin,
            child,
            rx,
            err_rx,
            state: DebugState::Starting,
            frames: Vec::new(),
            breakpoints: Vec::new(),
            variables: Vec::new(),
            evaluated: None,
            output: Vec::new(),
            status: String::new(),
        };
        session.send("-gdb-set mi-async on");
        session.send("-gdb-set pagination off");
        session.send("-gdb-set confirm off");
        session.send("-gdb-set new-console on");
        session.send(&format!(
            "-file-exec-and-symbols \"{}\"",
            escape_arg(&plain_path(&target))
        ));
        Ok(session)
    }

    fn send(&self, command: &str) {
        let mut stdin = &self.stdin;
        let _ = writeln!(stdin, "{command}");
        let _ = stdin.flush();
    }

    pub fn poll(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(line) => self.handle_line(&line),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.state = DebugState::Exited;
                    break;
                }
            }
        }
        loop {
            match self.err_rx.try_recv() {
                Ok(line) => {
                    let line = line.trim_end();
                    if !line.is_empty() {
                        self.output.push(line.to_owned());
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    fn handle_line(&mut self, line: &str) {
        let line = line.trim_end();
        if let Some(payload) = quoted_payload(line) {
            let text = unescape(payload);
            if !text.is_empty() {
                self.output.push(text);
            }
            return;
        }
        if let Some(record) = line.strip_prefix("^done") {
            let record = record.trim_start_matches(',');
            // Only evaluate responses start with `value=`; a string value
            // may itself contain `variables=[`, so test this one first.
            if let Some(value) = record.strip_prefix("value=") {
                self.evaluated = Some(mi_string(value));
            } else if record.contains("variables=[") {
                self.variables = parse_variables(record);
            } else if record.contains("stack=[") {
                self.frames = parse_stack(record);
            } else if record.contains("bkpt={") {
                if let Some(bp) = parse_breakpoint(record) {
                    self.breakpoints.push(bp);
                }
            }
            return;
        }
        if let Some(record) = line.strip_prefix("*stopped") {
            let record = record.trim_start_matches(',');
            let reason = field(record, "reason").map(mi_string).unwrap_or_default();
            self.status = reason.clone();
            if reason.starts_with("exited") || record.contains("thread-group-exited") {
                self.state = DebugState::Exited;
            } else {
                self.state = DebugState::Paused;
                if let Some(frame) = first_frame(record) {
                    self.frames = vec![frame];
                }
                self.variables.clear();
                self.evaluated = None;
                self.send("-stack-list-frames");
                self.send("-stack-list-variables --all-values");
            }
            return;
        }
        if line.starts_with("^running") || line.starts_with("*running") {
            self.state = DebugState::Running;
            return;
        }
        if let Some(record) = line.strip_prefix("^error") {
            let record = record.trim_start_matches(',');
            if let Some(msg) = field(record, "msg") {
                if self.state == DebugState::Paused {
                    self.evaluated = Some(format!("Ошибка: {}", mi_string(msg)));
                }
                self.output.push(mi_string(msg));
            }
            return;
        }
        if line.starts_with("=thread-group-exited") {
            self.state = DebugState::Exited;
        }
    }

    pub fn run(&mut self) {
        self.state = DebugState::Starting;
        self.send("-exec-run");
    }

    pub fn continue_(&mut self) {
        self.send("-exec-continue");
    }

    pub fn step(&mut self, step: DebugStep) {
        let command = match step {
            DebugStep::Over => "-exec-next",
            DebugStep::Into => "-exec-step",
            DebugStep::Out => "-exec-finish",
        };
        self.send(command);
    }

    pub fn pause(&mut self) {
        self.send("-exec-interrupt");
    }

    pub fn stop(&mut self) {
        self.send("-gdb-exit");
        let deadline = Instant::now() + Duration::from_millis(300);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(10))
                }
                _ => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    break;
                }
            }
        }
        self.state = DebugState::Exited;
    }

    pub fn insert_breakpoint(&mut self, file: &Path, line: usize) {
        self.send(&format!(
            "-break-insert \"{}:{}\"",
            escape_arg(&plain_path(file)),
            line
        ));
    }

    pub fn delete_breakpoint(&mut self, number: usize) {
        self.send(&format!("-break-delete {number}"));
    }

    pub fn evaluate(&mut self, expression: &str) {
        let expression = expression.trim();
        // Drop the previous answer first: until the new one arrives, a stale
        // value must not be re-mirrored into the watch display.
        self.evaluated = None;
        if expression.is_empty() {
            return;
        }
        self.send(&format!(
            "-data-evaluate-expression \"{}\"",
            escape_arg(expression)
        ));
    }

    pub fn is_running(&self) -> bool {
        matches!(self.state, DebugState::Starting | DebugState::Running)
    }
}

impl Drop for GdbSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_lines(reader: impl std::io::Read, tx: mpsc::Sender<String>) {
    let reader = BufReader::new(reader);
    for line in reader.lines() {
        let Ok(line) = line else { return };
        if tx.send(line).is_err() {
            return;
        }
    }
}

fn quoted_payload(line: &str) -> Option<&str> {
    let mut chars = line.chars();
    let prefix = chars.next()?;
    if !matches!(prefix, '~' | '@' | '&') {
        return None;
    }
    let rest = chars.as_str();
    rest.strip_prefix('"')?.strip_suffix('"')
}

fn split_top(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut start = 0usize;
    for (index, ch) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    for part in split_top(text) {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix(key).and_then(|rest| rest.strip_prefix('=')) {
            return Some(rest);
        }
    }
    None
}

fn bracket_content(text: &str, open: char, close: char) -> Option<&str> {
    let start = text.find(open)?;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, ch) in text[start..].char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start + 1..start + offset]);
                }
            }
            _ => {}
        }
    }
    None
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some(next) = chars.next() else {
            out.push('\\');
            break;
        };
        match next {
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            octal @ '0'..='7' => {
                let mut value = octal.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    match chars.clone().next() {
                        Some(digit @ '0'..='7') => {
                            value = value * 8 + digit.to_digit(8).unwrap_or(0);
                            chars.next();
                        }
                        _ => break,
                    }
                }
                if let Some(ch) = char::from_u32(value) {
                    out.push(ch);
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn mi_string(value: &str) -> String {
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value);
    unescape(value)
}

fn parse_frame(object: &str) -> Option<Frame> {
    let object = object.trim();
    let object = object.strip_prefix("frame=").unwrap_or(object).trim();
    let object = object
        .strip_prefix('{')
        .and_then(|object| object.strip_suffix('}'))
        .unwrap_or(object);
    let level = field(object, "level")
        .map(mi_string)
        .and_then(|value| value.parse().ok())?;
    let function = field(object, "func").map(mi_string).unwrap_or_default();
    let file = field(object, "fullname")
        .or_else(|| field(object, "file"))
        .map(mi_string)
        .filter(|file| !file.is_empty())
        .map(PathBuf::from);
    let line = field(object, "line")
        .map(mi_string)
        .and_then(|value| value.parse().ok());
    Some(Frame {
        level,
        function,
        file,
        line,
    })
}

fn parse_stack(text: &str) -> Vec<Frame> {
    let Some(start) = text.find("stack=") else {
        return Vec::new();
    };
    let Some(content) = bracket_content(&text[start..], '[', ']') else {
        return Vec::new();
    };
    split_top(content)
        .into_iter()
        .filter_map(|item| parse_frame(item))
        .collect()
}

fn parse_breakpoint(object: &str) -> Option<Breakpoint> {
    let object = object.trim();
    let object = object.strip_prefix("bkpt=").unwrap_or(object).trim();
    let object = object
        .strip_prefix('{')
        .and_then(|object| object.strip_suffix('}'))
        .unwrap_or(object);
    let number = field(object, "number")
        .map(mi_string)
        .and_then(|value| value.parse().ok())?;
    let file = field(object, "fullname")
        .or_else(|| field(object, "file"))
        .map(mi_string)
        .filter(|file| !file.is_empty())
        .map(PathBuf::from)?;
    let line = field(object, "line")
        .map(mi_string)
        .and_then(|value| value.parse().ok())?;
    Some(Breakpoint { number, file, line })
}

fn first_frame(text: &str) -> Option<Frame> {
    let start = text.find("frame=")?;
    let content = bracket_content(&text[start..], '{', '}')?;
    parse_frame(content)
}

fn parse_variables(text: &str) -> Vec<Variable> {
    let Some(start) = text.find("variables=[") else {
        return Vec::new();
    };
    let Some(content) = bracket_content(&text[start..], '[', ']') else {
        return Vec::new();
    };
    split_top(content)
        .into_iter()
        .filter_map(|item| {
            let item = item.trim();
            let item = item
                .strip_prefix('{')
                .and_then(|item| item.strip_suffix('}'))
                .unwrap_or(item);
            let name = field(item, "name")
                .map(mi_string)
                .filter(|name| !name.is_empty())?;
            let value = field(item, "value").map(mi_string).unwrap_or_default();
            Some(Variable { name, value })
        })
        .collect()
}

fn plain_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

fn escape_arg(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn find_gdb(kit_bin: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(bin) = kit_bin {
        candidates.push(bin.join("gdb.exe"));
    }
    for tools in qt_tool_roots() {
        if let Ok(entries) = fs::read_dir(&tools) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().starts_with("mingw") {
                    candidates.push(entry.path().join("bin").join("gdb.exe"));
                }
            }
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        if let Ok(entries) = fs::read_dir(&home) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("gcc-") {
                    candidates.push(entry.path().join("bin").join("gdb.exe"));
                }
            }
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';') {
            if dir.trim().is_empty() {
                continue;
            }
            candidates.push(PathBuf::from(dir).join("gdb.exe"));
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn qt_tool_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for base in [r"D:\Qt", r"C:\Qt"] {
        let path = PathBuf::from(base).join("Tools");
        if path.is_dir() {
            roots.push(path);
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        let path = home.join("Qt").join("Tools");
        if path.is_dir() {
            roots.push(path);
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frame_object() {
        let frame = parse_frame(
            r#"level="0",func="main",file="main.cpp",fullname="D:\\p\\main.cpp",line="6""#,
        )
        .unwrap();
        assert_eq!(frame.level, 0);
        assert_eq!(frame.function, "main");
        assert_eq!(frame.file, Some(PathBuf::from(r"D:\p\main.cpp")));
        assert_eq!(frame.line, Some(6));
    }

    #[test]
    fn parses_stack_list() {
        let frames = parse_stack(
            r#"stack=[frame={level="0",func="main",file="main.cpp",line="6"},frame={level="1",func="run",file="util.cpp",line="12"}]"#,
        );
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1].function, "run");
        assert_eq!(frames[1].line, Some(12));
    }

    #[test]
    fn parses_breakpoint_response() {
        let bp = parse_breakpoint(
            r#"bkpt={number="2",type="breakpoint",enabled="y",file="main.cpp",fullname="D:\\p\\main.cpp",line="9"}"#,
        )
        .unwrap();
        assert_eq!(bp.number, 2);
        assert_eq!(bp.file, PathBuf::from(r"D:\p\main.cpp"));
        assert_eq!(bp.line, 9);
    }

    #[test]
    fn unescapes_mi_strings() {
        assert_eq!(unescape(r#"a\"b\\c\nd\te"#), "a\"b\\c\nd\te");
        assert_eq!(unescape(r#"\033[0m"#), "\u{1b}[0m");
    }

    #[test]
    fn parses_variables_list() {
        let rec = r#"^done,variables=[{name="argc",value="1"},{name="argv",value="0x1"},{name="s",value="{a,b}"}]"#;
        let vars = parse_variables(rec);
        assert_eq!(vars.len(), 3);
        assert_eq!(vars[0], Variable { name: "argc".into(), value: "1".into() });
        assert_eq!(vars[2].value, "{a,b}");
        assert!(parse_variables("^done,variables=[]").is_empty());
        assert!(parse_variables("^done,other=[1]").is_empty());
    }

    #[test]
    fn parses_evaluate_value() {
        let line = r#"^done,value="42""#;
        let value = line.strip_prefix("^done,value=").unwrap();
        assert_eq!(mi_string(value), "42");
        assert_eq!(mi_string(r#""a\"b\n""#), "a\"b\n");
    }

    #[test]
    fn routes_value_before_variables_marker() {
        // handle_line needs a session; a dummy process satisfies the fields.
        let mut child = Command::new("cmd")
            .args(["/c", "exit"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn dummy process");
        let mut session = GdbSession {
            stdin: child.stdin.take().expect("stdin"),
            child,
            rx: mpsc::channel().1,
            err_rx: mpsc::channel().1,
            state: DebugState::Paused,
            frames: Vec::new(),
            breakpoints: Vec::new(),
            variables: vec![Variable {
                name: "argc".to_owned(),
                value: "1".to_owned(),
            }],
            evaluated: None,
            output: Vec::new(),
            status: String::new(),
        };
        // A value string that merely mentions "variables=[" must not wipe
        // the real variables list.
        session.handle_line(r#"^done,value="foo variables=[1,2] bar""#);
        assert_eq!(session.variables.len(), 1);
        assert_eq!(session.evaluated.as_deref(), Some("foo variables=[1,2] bar"));
        session.handle_line(r#"^done,variables=[{name="x",value="1"}]"#);
        assert_eq!(session.variables.len(), 1);
        assert_eq!(session.variables[0].name, "x");
    }

    #[test]
    fn splits_only_top_level_commas() {
        let parts = split_top(r#"frame={level="0",func="main"},thread-id="1""#);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], r#"frame={level="0",func="main"}"#);
    }
}

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Hint,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub severity: Severity,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
}

/// One row of the workspace-symbol quick open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub detail: String,
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
}

enum RequestKind {
    Definition,
    Hover,
    Completion,
    Symbol,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub detail: String,
    pub insert_text: String,
}

struct OpenDoc {
    version: i64,
    text: String,
}

pub struct LspClient {
    stdin: Arc<Mutex<ChildStdin>>,
    child: Child,
    rx: Receiver<Value>,
    root: PathBuf,
    next_id: i64,
    initialize_id: Option<i64>,
    pub initialized: bool,
    pub alive: bool,
    pub status: String,
    diagnostics: HashMap<String, (PathBuf, Vec<Diagnostic>)>,
    open: HashMap<String, OpenDoc>,
    pending: HashMap<i64, RequestKind>,
    definitions: Vec<Location>,
    hover: Option<String>,
    completions: Vec<CompletionItem>,
    symbols: Vec<Symbol>,
}

impl LspClient {
    pub fn start(
        root: PathBuf,
        clangd: PathBuf,
        compile_dir: Option<PathBuf>,
        driver: Option<PathBuf>,
    ) -> std::io::Result<Self> {
        let mut cmd = Command::new(&clangd);
        cmd.args([
            "--background-index=0",
            "--clang-tidy=0",
            "--header-insertion=never",
            "--pch-storage=memory",
            "--log=error",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        if let Some(dir) = &compile_dir {
            cmd.arg("--compile-commands-dir").arg(dir);
        }
        if let Some(driver) = &driver {
            let slash = driver.to_string_lossy().replace('\\', "/");
            cmd.arg(format!("--query-driver={slash}*"));
        }
        cmd.current_dir(&root);

        let mut child = cmd.spawn()?;
        let stdout = child.stdout.take().expect("clangd stdout");
        let stdin = child.stdin.take().expect("clangd stdin");
        let stdin = Arc::new(Mutex::new(stdin));
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || read_messages(stdout, tx));

        let mut client = Self {
            stdin,
            child,
            rx,
            root,
            next_id: 1,
            initialize_id: None,
            initialized: false,
            alive: true,
            status: String::new(),
            diagnostics: HashMap::new(),
            open: HashMap::new(),
            pending: HashMap::new(),
            definitions: Vec::new(),
            hover: None,
            completions: Vec::new(),
            symbols: Vec::new(),
        };
        let id = client.request_id();
        client.initialize_id = Some(id);
        client.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "rootUri": file_uri(&client.root),
                "capabilities": {
                    "textDocument": {
                        "synchronization": { "didSave": false },
                        "publishDiagnostics": { "relatedInformation": false }
                    }
                },
                "workspaceFolders": [{
                    "uri": file_uri(&client.root),
                    "name": client
                        .root
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default()
                }]
            }
        }));
        Ok(client)
    }

    fn request_id(&mut self) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn send(&self, value: Value) {
        let body = value.to_string();
        if let Ok(mut stdin) = self.stdin.lock() {
            let _ = write!(stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body);
            let _ = stdin.flush();
        }
    }

    fn request(&mut self, kind: RequestKind, method: &str, params: Value) -> bool {
        if !self.initialized {
            return false;
        }
        let id = self.request_id();
        self.pending.insert(id, kind);
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        true
    }

    pub fn request_definition(&mut self, path: &Path, line: usize, column: usize) -> bool {
        self.request(
            RequestKind::Definition,
            "textDocument/definition",
            json!({
                "textDocument": { "uri": file_uri(path) },
                "position": {
                    "line": line.saturating_sub(1),
                    "character": column.saturating_sub(1)
                }
            }),
        )
    }

    pub fn take_definitions(&mut self) -> Vec<Location> {
        std::mem::take(&mut self.definitions)
    }

    pub fn request_hover(&mut self, path: &Path, line: usize, column: usize) -> bool {
        self.request(
            RequestKind::Hover,
            "textDocument/hover",
            json!({
                "textDocument": { "uri": file_uri(path) },
                "position": {
                    "line": line.saturating_sub(1),
                    "character": column.saturating_sub(1)
                }
            }),
        )
    }

    pub fn take_hover(&mut self) -> Option<String> {
        self.hover.take()
    }

    pub fn request_completion(&mut self, path: &Path, line: usize, column: usize) -> bool {
        self.request(
            RequestKind::Completion,
            "textDocument/completion",
            json!({
                "textDocument": { "uri": file_uri(path) },
                "position": {
                    "line": line.saturating_sub(1),
                    "character": column.saturating_sub(1)
                }
            }),
        )
    }

    pub fn take_completions(&mut self) -> Vec<CompletionItem> {
        std::mem::take(&mut self.completions)
    }

    /// Search workspace symbols; only fires once clangd is initialized
    /// (`request` refuses otherwise).
    pub fn request_workspace_symbol(&mut self, query: &str) -> bool {
        self.request(RequestKind::Symbol, "workspace/symbol", json!({ "query": query }))
    }

    pub fn take_symbols(&mut self) -> Vec<Symbol> {
        std::mem::take(&mut self.symbols)
    }

    pub fn poll(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(value) => self.handle(value),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.alive = false;
                    if self.status.is_empty() {
                        self.status = "clangd остановлен".to_owned();
                    }
                    break;
                }
            }
        }
    }

    fn handle(&mut self, value: Value) {
        if let Some(method) = value.get("method").and_then(Value::as_str) {
            let id = value.get("id").cloned();
            let params = value.get("params").cloned().unwrap_or(Value::Null);
            match method {
                "textDocument/publishDiagnostics" => self.publish_diagnostics(&params),
                "window/showMessage" => {
                    if let Some(message) = params.get("message").and_then(Value::as_str) {
                        self.status = message.to_owned();
                    }
                }
                _ => {}
            }
            if let Some(id) = id {
                self.send(json!({ "jsonrpc": "2.0", "id": id, "result": Value::Null }));
            }
            return;
        }

        let Some(id) = value.get("id").and_then(Value::as_i64) else {
            return;
        };
        if let Some(kind) = self.pending.remove(&id) {
            match kind {
                RequestKind::Definition => self.definitions = parse_definition(&value["result"]),
                RequestKind::Hover => self.hover = parse_hover(&value["result"]),
                RequestKind::Completion => self.completions = parse_completion(&value["result"]),
                RequestKind::Symbol => self.symbols = parse_workspace_symbols(&value["result"]),
            }
            return;
        }
        if Some(id) != self.initialize_id {
            return;
        }
        self.initialize_id = None;
        if value.get("error").is_some() {
            self.status = value["error"]["message"]
                .as_str()
                .unwrap_or("clangd: ошибка инициализации")
                .to_owned();
            self.alive = false;
            return;
        }
        self.initialized = true;
        self.send(json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
    }

    fn publish_diagnostics(&mut self, params: &Value) {
        let Some((path, list)) = parse_publish_diagnostics(params) else {
            return;
        };
        let key = path_key(&path);
        if list.is_empty() {
            self.diagnostics.remove(&key);
        } else {
            self.diagnostics.insert(key, (path, list));
        }
    }

    /// Send the current buffer to clangd, opening or updating as needed.
    pub fn sync_document(&mut self, path: &Path, text: &str) {
        if !self.initialized || !self.alive {
            return;
        }
        let key = path_key(path);
        match self.open.get_mut(&key) {
            Some(doc) if doc.text != text => {
                doc.version += 1;
                doc.text = text.to_owned();
                let version = doc.version;
                self.send(json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didChange",
                    "params": {
                        "textDocument": { "uri": file_uri(path), "version": version },
                        "contentChanges": [{ "text": text }]
                    }
                }));
            }
            Some(_) => {}
            None => {
                self.open.insert(
                    key,
                    OpenDoc {
                        version: 1,
                        text: text.to_owned(),
                    },
                );
                self.send(json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didOpen",
                    "params": {
                        "textDocument": {
                            "uri": file_uri(path),
                            "languageId": language_id(path),
                            "version": 1,
                            "text": text
                        }
                    }
                }));
            }
        }
    }

    pub fn close_document(&mut self, path: &Path) {
        let key = path_key(path);
        if self.open.remove(&key).is_some() && self.initialized {
            self.send(json!({
                "jsonrpc": "2.0",
                "method": "textDocument/didClose",
                "params": { "textDocument": { "uri": file_uri(path) } }
            }));
        }
        self.diagnostics.remove(&key);
    }

    pub fn diagnostics(&self, path: &Path) -> Vec<Diagnostic> {
        self.diagnostics
            .get(&path_key(path))
            .map(|(_, list)| list.clone())
            .unwrap_or_default()
    }

    pub fn all_diagnostics(&self) -> Vec<(PathBuf, Diagnostic)> {
        let mut out = Vec::new();
        for (path, list) in self.diagnostics.values() {
            for diagnostic in list {
                out.push((path.clone(), diagnostic.clone()));
            }
        }
        out
    }

    pub fn diagnostics_count(&self) -> usize {
        self.diagnostics.values().map(|(_, list)| list.len()).sum()
    }
}

impl Drop for LspClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_messages(mut stdout: impl Read, tx: mpsc::Sender<Value>) {
    let mut reader = BufReader::new(&mut stdout);
    loop {
        let mut length = 0usize;
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => return,
                Ok(_) => {}
                Err(_) => return,
            }
            let trimmed = line.trim_end();
            if trimmed.is_empty() {
                break;
            }
            if let Some(value) = trimmed.strip_prefix("Content-Length:") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
        if length == 0 {
            continue;
        }
        let mut body = vec![0u8; length];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        if let Ok(value) = serde_json::from_slice::<Value>(&body) {
            if tx.send(value).is_err() {
                return;
            }
        }
    }
}

fn parse_publish_diagnostics(params: &Value) -> Option<(PathBuf, Vec<Diagnostic>)> {
    let uri = params.get("uri").and_then(Value::as_str)?;
    let path = uri_to_path(uri)?;
    let mut list = Vec::new();
    if let Some(items) = params.get("diagnostics").and_then(Value::as_array) {
        for item in items {
            let Some(range) = item.get("range") else {
                continue;
            };
            let start = &range["start"];
            let end = &range["end"];
            let severity = match item.get("severity").and_then(Value::as_u64) {
                Some(1) => Severity::Error,
                Some(2) => Severity::Warning,
                Some(3) => Severity::Info,
                _ => Severity::Hint,
            };
            list.push(Diagnostic {
                line: start["line"].as_u64().unwrap_or(0) as usize + 1,
                column: start["character"].as_u64().unwrap_or(0) as usize + 1,
                end_line: end["line"].as_u64().unwrap_or(0) as usize + 1,
                end_column: end["character"].as_u64().unwrap_or(0) as usize + 1,
                severity,
                message: item
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            });
        }
    }
    Some((path, list))
}

fn parse_definition(result: &Value) -> Vec<Location> {
    let items: Vec<&Value> = match result {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![result],
        _ => Vec::new(),
    };
    let mut list = Vec::new();
    for item in items {
        let uri = item
            .get("targetUri")
            .or_else(|| item.get("uri"))
            .and_then(Value::as_str);
        let range = item
            .get("targetRange")
            .or_else(|| item.get("range"))
            .unwrap_or(&Value::Null);
        let start = &range["start"];
        let Some(path) = uri.and_then(uri_to_path) else {
            continue;
        };
        let Some(line) = start.get("line").and_then(Value::as_u64) else {
            continue;
        };
        let column = start.get("character").and_then(Value::as_u64).unwrap_or(0);
        list.push(Location {
            path,
            line: line as usize + 1,
            column: column as usize + 1,
        });
    }
    list
}

/// Flatten an LSP hover result into plain tooltip text. `contents` may be a
/// string, a `{value}` object (MarkupContent / MarkedString), or an array of
/// those; code fences, bold markers and backticks are stripped, blank lines
/// dropped.
fn parse_hover(result: &Value) -> Option<String> {
    let contents = &result["contents"];
    let parts: Vec<String> = match contents {
        Value::String(text) => vec![clean_hover(text)],
        Value::Array(items) => items
            .iter()
            .filter_map(|item| match item {
                Value::String(text) => Some(clean_hover(text)),
                Value::Object(_) => item.get("value").and_then(Value::as_str).map(clean_hover),
                _ => None,
            })
            .collect(),
        Value::Object(_) => vec![clean_hover(
            contents.get("value").and_then(Value::as_str).unwrap_or_default(),
        )],
        _ => Vec::new(),
    };
    let text = parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (!text.is_empty()).then_some(text)
}

fn clean_hover(text: &str) -> String {
    text.lines()
        .filter(|line| {
            let trimmed = line.trim();
            !(trimmed.is_empty() || trimmed.starts_with("```"))
        })
        .map(|line| line.replace("**", "").replace('`', "").trim().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Parse a `textDocument/completion` result: either a `CompletionList`
/// (`{"items": [...]}`) or a bare array of items. Insert text prefers
/// `textEdit.newText`, then `insertText`, then `label`; capped at 200 items.
fn parse_completion(result: &Value) -> Vec<CompletionItem> {
    let items = match result.get("items").and_then(Value::as_array) {
        Some(items) => items,
        None => match result {
            Value::Array(items) => items,
            _ => return Vec::new(),
        },
    };
    items
        .iter()
        .filter_map(|item| {
            let label = item.get("label").and_then(Value::as_str)?;
            (!label.is_empty()).then(|| CompletionItem {
                label: label.to_owned(),
                detail: item
                    .get("detail")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                insert_text: item["textEdit"]["newText"]
                    .as_str()
                    .or_else(|| item.get("insertText").and_then(Value::as_str))
                    .unwrap_or(label)
                    .to_owned(),
            })
        })
        .take(200)
        .collect()
}

/// Russian display name for the common LSP symbol kinds.
fn symbol_kind_name(kind: u64) -> &'static str {
    match kind {
        1 => "файл",
        2 | 4 => "модуль",
        3 => "пространство имён",
        5 => "класс",
        6 => "метод",
        7 => "свойство",
        8 => "поле",
        9 => "конструктор",
        10 => "перечисление",
        11 => "интерфейс",
        12 => "функция",
        13 => "переменная",
        14 => "константа",
        22 => "элемент перечисления",
        23 => "структура",
        26 => "параметр типа",
        _ => "символ",
    }
}

/// Parse a `workspace/symbol` result. `SymbolInformation` items carry a full
/// `location` (`uri` + `range`); newer `WorkspaceSymbol` items may carry only
/// `{"uri": ...}`. Line/column are 1-based, defaulting to 1 when there is no
/// range; capped at 100 items.
pub fn parse_workspace_symbols(result: &Value) -> Vec<Symbol> {
    let Value::Array(items) = result else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let name = item.get("name").and_then(Value::as_str)?.to_owned();
            let container = item
                .get("containerName")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let detail = if container.is_empty() {
                symbol_kind_name(item.get("kind").and_then(Value::as_u64).unwrap_or(0)).to_owned()
            } else {
                container.to_owned()
            };
            let location = &item["location"];
            let uri = location
                .get("uri")
                .and_then(Value::as_str)
                .or_else(|| item.get("uri").and_then(Value::as_str))?;
            let path = uri_to_path(uri)?;
            let start = &location["range"]["start"];
            Some(Symbol {
                name,
                detail,
                path,
                line: start.get("line").and_then(Value::as_u64).unwrap_or(0) as usize + 1,
                column: start.get("character").and_then(Value::as_u64).unwrap_or(0) as usize + 1,
            })
        })
        .take(100)
        .collect()
}

fn language_id(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "c" => "c",
        "cpp" | "cc" | "cxx" | "h" | "hpp" | "hh" | "hxx" => "cpp",
        _ => "cpp",
    }
}

pub fn path_key(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase()
}

pub fn file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let raw = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let mut text = raw.replace('\\', "/");
    if !text.starts_with('/') {
        text.insert(0, '/');
    }
    let mut out = String::from("file://");
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~' | '/' | ':') {
            out.push(ch);
        } else {
            let mut buffer = [0u8; 4];
            for byte in ch.encode_utf8(&mut buffer).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let mut decoded = String::with_capacity(rest.len());
    let bytes = rest.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&rest[index + 1..index + 3], 16) {
                decoded.push(value as char);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index] as char);
        index += 1;
    }
    let text = if decoded.starts_with('/')
        && decoded.as_bytes().get(2) == Some(&b':')
        && decoded.as_bytes()[1].is_ascii_alphabetic()
    {
        &decoded[1..]
    } else {
        &decoded[..]
    };
    Some(PathBuf::from(text.replace('/', "\\")))
}

pub fn find_clangd() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for tools in qt_tool_roots() {
        if let Ok(entries) = fs::read_dir(&tools) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("Qt Creator") {
                    candidates.push(
                        entry
                            .path()
                            .join("bin")
                            .join("clang")
                            .join("bin")
                            .join("clangd.exe"),
                    );
                } else if name.starts_with("llvm-mingw") {
                    candidates.push(entry.path().join("bin").join("clangd.exe"));
                }
            }
        }
    }
    candidates.push(PathBuf::from(r"C:\Program Files\LLVM\bin\clangd.exe"));
    candidates.push(PathBuf::from(r"C:\Program Files (x86)\LLVM\bin\clangd.exe"));
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';') {
            if dir.trim().is_empty() {
                continue;
            }
            candidates.push(PathBuf::from(dir).join("clangd.exe"));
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

/// Pick a g++ whose C++ headers are actually installed; some Qt MinGW
/// installs ship the compiler without libstdc++ headers.
pub fn find_driver(make_bin: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(bin) = make_bin {
        candidates.push(bin.join("g++.exe"));
    }
    for tools in qt_tool_roots() {
        if let Ok(entries) = fs::read_dir(&tools) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("mingw") {
                    candidates.push(entry.path().join("bin").join("g++.exe"));
                }
            }
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        if let Ok(entries) = fs::read_dir(&home) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("gcc-") || name.starts_with("mingw") {
                    candidates.push(entry.path().join("bin").join("g++.exe"));
                }
            }
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';') {
            if dir.trim().is_empty() {
                continue;
            }
            candidates.push(PathBuf::from(dir).join("g++.exe"));
        }
    }
    candidates
        .into_iter()
        .find(|path| path.is_file() && has_cxx_headers(path))
}

fn has_cxx_headers(gxx: &Path) -> bool {
    let Some(root) = gxx.parent().and_then(Path::parent) else {
        return false;
    };
    root.join("include").join("c++").is_dir()
        || root
            .join("x86_64-w64-mingw32")
            .join("include")
            .join("c++")
            .is_dir()
}

/// Write a compile_commands.json that knows the Qt include paths, so clangd
/// reports real errors instead of missing QWidget headers. Returns the folder
/// to pass to `--compile-commands-dir`.
pub fn prepare_compile_commands(
    root: &Path,
    build_dir: &Path,
    qt_bin: Option<&Path>,
    driver: Option<&Path>,
) -> Option<PathBuf> {
    let mut sources = Vec::new();
    collect_sources(root, build_dir, &mut sources, 0);
    if sources.is_empty() {
        return None;
    }

    let compiler = driver
        .map(plain_path)
        .unwrap_or_else(|| "g++".to_owned());
    let mut args: Vec<String> = vec![
        compiler,
        "-std=c++17".to_owned(),
        "-fms-extensions".to_owned(),
        format!("-I{}", plain_path(root)),
    ];
    if let Some(qt_bin) = qt_bin {
        if let Some(qt) = qt_bin.parent() {
            let include = qt.join("include");
            if include.is_dir() {
                args.push(format!("-I{}", plain_path(&include)));
            }
            let modules = [
                "QtCore",
                "QtGui",
                "QtWidgets",
                "QtNetwork",
                "QtQml",
                "QtQuick",
                "QtSql",
                "QtXml",
                "QtPrintSupport",
                "QtSvg",
                "QtConcurrent",
                "QtTest",
                "QtMultimedia",
                "QtCharts",
            ];
            for module in modules {
                let dir = include.join(module);
                if dir.is_dir() {
                    args.push(format!("-I{}", plain_path(&dir)));
                    let name = module.strip_prefix("Qt").unwrap_or(module).to_ascii_uppercase();
                    args.push(format!("-DQT_{name}_LIB"));
                }
            }
            let spec = qt.join("mkspecs").join("win32-g++");
            if spec.is_dir() {
                args.push(format!("-I{}", plain_path(&spec)));
            }
        }
    }

    let entries: Vec<Value> = sources
        .iter()
        .map(|source| {
            let mut command = args.clone();
            command.push(plain_path(source));
            json!({
                "directory": plain_path(root),
                "file": plain_path(source),
                "arguments": command
            })
        })
        .collect();

    let dir = build_dir.join("frame");
    if fs::create_dir_all(&dir).is_err() {
        return None;
    }
    let path = dir.join("compile_commands.json");
    let text = serde_json::to_string_pretty(&entries).ok()?;
    fs::write(path, text).ok()?;
    Some(dir)
}

fn plain_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\")
        .unwrap_or(&text)
        .to_string()
}

fn collect_sources(
    dir: &Path,
    build_dir: &Path,
    out: &mut Vec<PathBuf>,
    depth: usize,
) {
    if depth > 12 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        if path == build_dir || name == "target" || name == "build" {
            continue;
        }
        if path.is_dir() {
            collect_sources(&path, build_dir, out, depth + 1);
        } else if matches!(
            path.extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "cpp" | "cc" | "cxx" | "c"
        ) {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_roundtrip() {
        let path = PathBuf::from(r"D:\Projects\GNSS Software\main.cpp");
        let uri = file_uri(&path);
        assert!(uri.starts_with("file:///D:/"));
        assert!(!uri.contains(' '));
        assert_eq!(uri_to_path(&uri).unwrap(), path);
    }

    #[test]
    fn parses_diagnostics() {
        let (path, list) = parse_publish_diagnostics(&json!({
            "uri": "file:///D:/p/main.cpp",
            "diagnostics": [{
                "range": {
                    "start": { "line": 2, "character": 4 },
                    "end": { "line": 2, "character": 9 }
                },
                "severity": 1,
                "message": "expected ;"
            }]
        }))
        .unwrap();
        assert_eq!(path, Path::new(r"D:\p\main.cpp"));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].line, 3);
        assert_eq!(list[0].column, 5);
        assert_eq!(list[0].severity, Severity::Error);
    }

    #[test]
    fn parses_definition_array_and_location_link() {
        let array = json!([
            {
                "uri": "file:///D:/p/util.h",
                "range": { "start": { "line": 9, "character": 4 }, "end": { "line": 9, "character": 8 } }
            }
        ]);
        let list = parse_definition(&array);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, PathBuf::from(r"D:\p\util.h"));
        assert_eq!((list[0].line, list[0].column), (10, 5));

        let link = json!({
            "targetUri": "file:///D:/p/impl.cpp",
            "targetRange": { "start": { "line": 0, "character": 2 }, "end": { "line": 0, "character": 5 } }
        });
        let list = parse_definition(&link);
        assert_eq!(list[0].path, PathBuf::from(r"D:\p\impl.cpp"));
        assert_eq!((list[0].line, list[0].column), (1, 3));

        let single = json!({
            "uri": "file:///D:/p/main.cpp",
            "range": { "start": { "line": 4, "character": 0 }, "end": { "line": 4, "character": 1 } }
        });
        let list = parse_definition(&single);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].path, PathBuf::from(r"D:\p\main.cpp"));
        assert_eq!((list[0].line, list[0].column), (5, 1));

        assert!(parse_definition(&Value::Null).is_empty());
    }

    #[test]
    fn parses_completion_list_and_text_edit() {
        let list = json!({
            "isIncomplete": false,
            "items": [
                { "label": "QGuiApplication", "detail": "class", "textEdit": { "newText": "QGuiApplication" } },
                { "label": "QGuiApplicationPrivate", "kind": 7 }
            ]
        });
        let items = parse_completion(&list);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].label, "QGuiApplication");
        assert_eq!(items[0].detail, "class");
        assert_eq!(items[0].insert_text, "QGuiApplication");
        assert_eq!(items[1].insert_text, "QGuiApplicationPrivate");

        let array = json!([{ "label": "foo", "insertText": "foo()" }]);
        let items = parse_completion(&array);
        assert_eq!(items[0].insert_text, "foo()");
        assert!(parse_completion(&Value::Null).is_empty());

        let both = json!([{
            "label": "x",
            "insertText": "wrong",
            "textEdit": { "newText": "right" }
        }]);
        assert_eq!(parse_completion(&both)[0].insert_text, "right");

        let empty_label = json!([{ "label": "", "insertText": "y" }, { "label": "ok" }]);
        assert_eq!(parse_completion(&empty_label).len(), 1);

        let many: Vec<Value> = (0..205).map(|i| json!({ "label": format!("n{i}") })).collect();
        assert_eq!(parse_completion(&Value::Array(many)).len(), 200);
    }

    #[test]
    fn parses_workspace_symbols() {
        let value = json!([
            { "name": "main", "kind": 12, "location": { "uri": "file:///D:/p/main.cpp", "range": { "start": { "line": 4, "character": 0 }, "end": { "line": 4, "character": 4 } } } }
        ]);
        let syms = parse_workspace_symbols(&value);
        assert_eq!(syms.len(), 1);
        assert_eq!(syms[0].name, "main");
        assert_eq!(syms[0].detail, "функция");
        assert_eq!(syms[0].path, PathBuf::from(r"D:\p\main.cpp"));
        assert_eq!((syms[0].line, syms[0].column), (5, 1));
    }

    #[test]
    fn parses_workspace_symbol_without_range() {
        let value = json!([
            { "name": "App", "kind": 5, "containerName": "core", "location": { "uri": "file:///D:/p/core/App.h" } }
        ]);
        let syms = parse_workspace_symbols(&value);
        assert_eq!(syms.len(), 1);
        assert_eq!(syms[0].detail, "core");
        assert_eq!(syms[0].path, PathBuf::from(r"D:\p\core\App.h"));
        assert_eq!((syms[0].line, syms[0].column), (1, 1));
        assert!(parse_workspace_symbols(&Value::Null).is_empty());

        let many: Vec<Value> = (0..150)
            .map(|i| json!({ "name": format!("s{i}"), "location": { "uri": "file:///D:/p/a.cpp" } }))
            .collect();
        assert_eq!(parse_workspace_symbols(&Value::Array(many)).len(), 100);
    }

    #[test]
    fn parses_hover_markdown_and_array() {
        let markdown = json!({ "contents": { "kind": "markdown", "value": "**int** `x`" } });
        assert_eq!(parse_hover(&markdown).as_deref(), Some("int x"));

        let array = json!({ "contents": ["first", { "kind": "plaintext", "value": "second" }] });
        assert_eq!(parse_hover(&array).as_deref(), Some("first\nsecond"));
        assert_eq!(parse_hover(&Value::Null), None);
    }
}

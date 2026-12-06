# Project Search, Quick Open and Build Errors Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add project-wide search (`Ctrl+Shift+F`), quick open of files (`Ctrl+P`) and clangd symbols (`Ctrl+Shift+O`), and clickable build errors.

**Architecture:** A new `src/search.rs` runs project search on a worker thread and provides a pure line matcher. Quick open uses a fuzzy matcher in `src/quickopen.rs`; symbols come from clangd via `workspace/symbol`. Build errors are parsed from make output into a `BuildProblem` list and shown in a new console tab that opens `file:line`.

**Tech Stack:** Rust 2021, `eframe`/`egui` 0.38, existing clangd/build clients. No new crates.

**Spec:** `docs/ROADMAP.md` (Этап 5: поиск/замена, навигация, ошибки сборки).

## Global Constraints

- Windows-only; no new dependencies in `Cargo.toml`.
- Follow existing style (`theme::*`, `mono`, `FIELD`, `LINE`, `SELECT`, `ERROR`, `AMBER`). Russian labels.
- Rust toolchain is not on PATH: prefix commands with `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"`.
- `cargo build` warning-free; `cargo test` passes after every task.
- One commit per task; prefixes `feat(search):`, `feat(nav):`, `feat(build):`, `docs:`.
- Implementers never spawn subagents and never edit files outside their task.
- Project search is case-sensitive literal, max 500 hits, skips `build`, `.git`, `target`, `.qtcreator`, `node_modules`.
- Quick open file only lists project files (not folders); symbol list max 100.
- Build errors are parsed from MinGW/GCC make output; a click opens the file at the line.

## Review Focus

- Empty project search query: no job, panel shows nothing, no division by zero.
- Search job on a project with no matches / unreadable files: finishes, no panic.
- Quick open with an empty/misspelled query: no panic, list empty.
- Symbol request before clangd is initialized: no popup, no request.
- Build output with relative `..\..\src` paths and `error:`/`warning:` lines: parsed and clickable; paths that do not exist are still shown but opening fails gracefully.
- Switching projects while search is running: old job stops, old hits do not leak.

---

### Task 1: Project-wide search

**Files:**
- Create: `src/search.rs`
- Modify: `src/main.rs`
- Modify: `src/app.rs`
- Test: unit tests in `src/search.rs`

**Interfaces:**
- Consumes: `Project`, `FrameApp::open_file`, `goto_line`.
- Produces:
  - `pub struct SearchHit { pub path: PathBuf, pub line: usize, pub column: usize, pub preview: String }`
  - `pub fn search_text(path: &Path, text: &str, query: &str, limit: usize) -> Vec<SearchHit>`
  - `pub struct SearchJob` with `pub fn start(root: PathBuf, query: String) -> Self`, `pub fn results(&self) -> Vec<SearchHit>`, `pub fn is_running(&self) -> bool`, `pub fn stop(&self)`
  - App fields: `pub search_open: bool`, `pub search_query: String`, `pub search_results: Vec<SearchHit>`, `pub search_job: Option<SearchJob>`; methods `open_project_search`, `start_project_search`, `drain_project_search`, `stop_project_search`

- [ ] **Step 1: Failing tests in `src/search.rs`**

```rust
#[test]
fn finds_literal_lines() {
    let hits = search_text(Path::new("a.cpp"), "one two\none", "one", 50);
    assert_eq!(hits.len(), 2);
    assert_eq!((hits[0].line, hits[0].column), (1, 1));
    assert_eq!((hits[1].line, hits[1].column), (2, 1));
    assert!(search_text(Path::new("a"), "abc", "", 50).is_empty());
    assert_eq!(search_text(Path::new("a"), "a", "a", 1).len(), 1);
}
```

- [ ] **Step 2: RED**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test finds_literal_lines`
Expected: compile error.

- [ ] **Step 3: Implement `src/search.rs`**

- `search_text`: literal, case-sensitive; line starts precomputed; each hit gets 1-based line/column and a preview (trimmed line, max 160 chars).
- `SearchJob`: worker thread walks `root` recursively (depth ≤ 12), skips the directories above, only text extensions (`cpp,h,hpp,c,cc,cxx,qml,js,ts,ui,pro,pri,cmake,txt,md,json`), files ≤ 1 MiB; search stops at 500 hits or `stop` flag; results in `Arc<Mutex<Vec<SearchHit>>>`, `running` AtomicBool.
- `stop`: set flag; join happens on drop/next poll (no blocking UI).
- Tests as above.

- [ ] **Step 4: App wiring**

- Add `pub search_open`, `search_query`, `search_results`, `search_job: Option<SearchJob>`; init.
- `open_project_search`: screen must be Project; open panel, focus input.
- `start_project_search`: trim query; if empty or no project return; stop old job; `search_results.clear()`; `SearchJob::start(project.root.clone(), query)`.
- `drain_project_search`: if job exists, copy results; if not running, message `"Поиск: N совпадений."` and clear job.
- Ctrl+Shift+F toggles `search_open`; Esc closes; Enter in the query starts.
- Right panel `"Поиск по проекту"` (width 380) in `FrameApp::ui`:
  - input (focus on open), hint `"Найти в проекте"`, Enter runs; count/status.
  - results list: each row `relpath:line  preview`, full width, hover `SELECT`, click → `open_file` + `goto_line/goto_column`.
- On `open_project`: `stop_project_search`, clear results.

- [ ] **Step 5: Gates + commit**

Run `cargo test`, `cargo build`; commit `feat(search): project-wide search`.

---

### Task 2: Quick open file and symbol

**Files:**
- Create: `src/quickopen.rs`
- Modify: `src/main.rs`, `src/app.rs`, `src/lsp.rs`
- Test: unit tests in `src/quickopen.rs` and `src/lsp.rs`

**Interfaces:**
- Produces:
  - `pub fn fuzzy_score(needle: &str, haystack: &str) -> Option<i32>`
  - `pub struct QuickItem { pub label: String, pub path: PathBuf, pub line: usize, pub column: usize, pub detail: String }`
  - `pub enum QuickMode { Files, Symbols }`
  - LSP: `pub struct Symbol { pub name: String, pub detail: String, pub path: PathBuf, pub line: usize, pub column: usize }`, `request_workspace_symbol(&mut self, query: &str) -> bool`, `take_symbols() -> Vec<Symbol>`, `parse_workspace_symbols`
  - App: `pub quick_open: Option<QuickOpenState>` with fields `mode`, `query`, `index`, `items`; methods `open_quick(QuickMode)`, `refresh_quick`, `accept_quick`, `close_quick`

- [ ] **Step 1: Failing tests**

```rust
#[test]
fn fuzzy_matches_subsequence() {
    assert!(fuzzy_score("mcp", "src/main.cpp").is_some());
    assert!(fuzzy_score("zzz", "src/main.cpp").is_none());
    assert!(fuzzy_score("", "anything").is_some());
}
```

LSP parser test:
```rust
#[test]
fn parses_workspace_symbols() {
    let value = json!([
        { "name": "main", "kind": 12, "location": { "uri": "file:///D:/p/main.cpp", "range": { "start": { "line": 4, "character": 0 }, "end": { "line": 4, "character": 4 } } } }
    ]);
    let syms = parse_workspace_symbols(&value);
    assert_eq!(syms[0].name, "main");
    assert_eq!((syms[0].line, syms[0].column), (5, 1));
}
```

- [ ] **Step 2: RED**, then implement.

- [ ] **Step 3: Quick open UI**

- Ctrl+P → Files, Ctrl+Shift+O → Symbols; Esc closes; Up/Down/Enter.
- Files: flatten project tree files (not folders); filter by fuzzy_score; sort score desc then path; top 20.
- Symbols: send `workspace/symbol` with the query (only if clangd initialized); on response, map to `QuickItem` with `name` + detail.
- Popup: `egui::Area` centered top (`Align2::CENTER_TOP`, `[0, 90]`), popup frame, input + up to 12 rows; click/Enter open.
- `open_quick`: close find/completion; set focus; files build immediately, symbols send request on each query change.
- `accept_quick`: `open_file`, `goto_line/column`.

- [ ] **Step 4: Gates + commit**

`cargo test`, `cargo build`; commit `feat(nav): quick open files and symbols`.

---

### Task 3: Clickable build errors

**Files:**
- Modify: `src/app.rs`, `src/ui.rs`
- Test: unit tests in `src/app.rs`

**Interfaces:**
- `pub struct BuildProblem { pub path: PathBuf, pub line: usize, pub column: usize, pub error: bool, pub message: String }`
- `pub fn parse_build_line(line: &str, root: &Path, build_dir: &Path) -> Option<BuildProblem>`
- App: `pub build_problems: Vec<BuildProblem>`; parsed in `drain_build` when the build finishes.
- Console tab: add `ConsoleTab::Errors`; label `Ошибки N`; rows clickable.

- [ ] **Step 1: Failing parser tests**

```rust
#[test]
fn parses_gcc_build_errors() {
    let root = Path::new(r"D:\p");
    let b = Path::new(r"D:\p\build");
    let e = parse_build_line(r"..\..\src\main.cpp:10:5: error: expected ';'", root, b).unwrap();
    assert_eq!(e.line, 10);
    assert_eq!(e.column, 5);
    assert!(e.error);
    assert!(e.path.ends_with("main.cpp"));
    assert!(parse_build_line("make: *** [all] Error 1", root, b).is_none());
}
```

- [ ] **Step 2: RED**, then implement.

- [ ] **Step 3: Parse + UI**

- Parse `path:line:col: error|warning: message` and `path:line: error|warning:`; resolve relative against root then build_dir; skip non-file lines.
- In `drain_build` after build finishes: `self.build_problems = self.console.iter().filter_map(|l| parse_build_line(l, &root, &build_dir)).collect();`; dedupe by `(path,line,column,message)`.
- `ui::console`: tabs `Сборка`, `Проблемы`, `Ошибки N`; `ConsoleTab::Errors` renders rows like `path:line:col  message`, red/amber, click opens file/goto.
- On project switch clear `build_problems`.

- [ ] **Step 4: Gates + commit**

`cargo test`, `cargo build`; commit `feat(build): clickable build errors`.

---

### Task 4: Docs and verification

**Files:**
- Modify: `README.md`, `docs/ROADMAP.md`

- [ ] **Step 1: Docs**

Add Ctrl+Shift+F project search, Ctrl+P files, Ctrl+Shift+O symbols, build-error tab; known limits: literal search, max 500 hits, fuzzy file names only, symbols need clangd, errors parsed from GCC make output.

- [ ] **Step 2: Verification**

On `D:\Projects\GNSS_Software`:
- Ctrl+Shift+F search `Logger::init`, click a result;
- Ctrl+P `main.cpp`, Enter;
- Ctrl+Shift+O `main`, Enter (clangd must be initialized);
- trigger a build error (or use a temp project) and click the `Ошибки` row.
Capture `%TEMP%\opencode\frame\project-search.png` and `build-errors.png` if possible.

- [ ] **Step 3: Commit** `docs: project search, quick open and build errors`.

---

## Self-Review

- Spec coverage: project search, quick file/symbol, build errors, docs/verification.
- Types: `SearchHit`, `SearchJob`, `QuickItem`, `QuickMode`, `Symbol`, `BuildProblem` consistent across tasks.
- Review Focus has tests/manual checks: empty query, unreadable files, empty fuzzy, clangd uninitialized, relative paths, project switch.
- No new crates; existing style; four commits.

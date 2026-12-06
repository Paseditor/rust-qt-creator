# GDB Debugger Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Run a qmake-built Qt executable under gdb from Frame, with start/stop, continue/pause, step over/into/out, gutter breakpoints, stack frames, and jump-to-frame.

**Architecture:** A new `src/debug.rs` owns the gdb MI2 subprocess and parses its records into a small event/state model. `FrameApp` owns one optional session, mirrors its frames/breakpoints, feeds output into the console, and exposes commands. The UI adds a header "Отладка" button and a right-side panel; the editor gains clickable gutter breakpoints.

**Tech Stack:** Rust 2021, `eframe`/`egui` 0.38, std `process`/`mpsc`, GDB MI2. No new crates.

**Spec:** `docs/ROADMAP.md` (Этап 4, часть 2 — gdb).

## Global Constraints

- Windows-only; no new dependencies in `Cargo.toml`.
- Follow the existing UI style (`theme::*`, `golos_medium`, `mono`, `FIELD`, `LINE`, `AMBER`, `ERROR`). All new labels are Russian.
- Rust toolchain is not on PATH: prefix commands with `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"`.
- `cargo build` must be warning-free and `cargo test` must pass after every task.
- One commit per task; message prefix `feat(debug):`.
- Implementers never spawn subagents and never edit files outside their task.
- GDB is found from the selected kit (`make_bin/gdb.exe`), then Qt Tools `mingw*/bin/gdb.exe`, then `%USERPROFILE%\gcc-*\bin\gdb.exe`, then PATH. If none is found, show a console message and do not start.
- The debug target is the existing `Project::run_target` / `project::detect_run_target` exe. Do not build it; the normal "Собрать" flow is unchanged.
- A stopped inferior is the only state in which step/frames are valid. Commands in other states are ignored.
- Do not leave gdb running after project close, app drop, or "Стоп".

## Review Focus

- Missing gdb, missing exe, or failed spawn: visible message, no panic, no half-started panel.
- Inferior exits or crashes while running: state becomes `Exited`, "Продолжить" disabled, no zombie gdb.
- Start → stop → start again: one gdb process at a time.
- Breakpoint at a line that does not exist / file not in project: gdb error becomes a console line, app does not panic.
- Stack frame without `file` (Qt/system frames): row is visible but clicking it does nothing.

---

### Task 1: GDB MI module

**Files:**
- Create: `src/debug.rs`
- Modify: `src/main.rs` (add `mod debug;`)
- Test: unit tests inside `src/debug.rs`

**Interfaces:**
- Consumes: nothing from earlier tasks.
- Produces:
  - `pub enum DebugState { Starting, Running, Paused, Exited }`
  - `pub enum DebugStep { Over, Into, Out }`
  - `pub struct Frame { pub level: usize, pub function: String, pub file: Option<PathBuf>, pub line: Option<usize> }`
  - `pub struct Breakpoint { pub number: usize, pub file: PathBuf, pub line: usize }`
  - `pub struct GdbSession { pub state: DebugState, pub frames: Vec<Frame>, pub breakpoints: Vec<Breakpoint>, pub output: Vec<String>, pub status: String }`
  - `pub fn find_gdb(kit_bin: Option<&Path>) -> Option<PathBuf>`
  - `impl GdbSession`:
    - `pub fn start(gdb: PathBuf, target: PathBuf, cwd: PathBuf, path_env: Option<String>) -> std::io::Result<Self>`
    - `pub fn poll(&mut self)`
    - `pub fn run(&mut self)`
    - `pub fn continue_(&mut self)`
    - `pub fn step(&mut self, step: DebugStep)`
    - `pub fn pause(&mut self)`
    - `pub fn stop(&mut self)`
    - `pub fn insert_breakpoint(&mut self, file: &Path, line: usize)`
    - `pub fn delete_breakpoint(&mut self, number: usize)`
    - `pub fn is_running(&self) -> bool`
- MI parsing helpers are private but unit-tested.

- [ ] **Step 1: Write failing parser tests**

Add at the bottom of `src/debug.rs`:

```rust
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
    fn splits_only_top_level_commas() {
        let parts = split_top(r#"frame={level="0",func="main"},thread-id="1""#);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], r#"frame={level="0",func="main"}"#);
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test debug::tests`
Expected: compile error, missing module/functions.

- [ ] **Step 3: Implement the module**

Create `src/debug.rs` with:

- `find_gdb`: candidate order from Global Constraints; `is_file()` check.
- `GdbSession::start`: spawn
  `gdb --interpreter=mi2 -q --nx` with piped stdin/stdout, stderr piped to a second reader thread that forwards lines as output. Set `.current_dir(cwd)`, and `.env("PATH", path_env)` when provided. Send `-gdb-set mi-async on`, `-gdb-set pagination off`, `-gdb-set confirm off`, `-gdb-set new-console on`, then `-file-exec-and-symbols "<target>"` (quote and backslash-escape the path).
- Reader thread: `BufReader::lines()` → `mpsc::Sender<String>`.
- `send(&self, command: &str)`: write `command\n`, flush.
- `run`: send `-exec-run`; `continue_`: `-exec-continue`; `step`: `-exec-next` / `-exec-step` / `-exec-finish`; `pause`: `-exec-interrupt`; `stop`: `-gdb-exit`, kill child, state `Exited`.
- `insert_breakpoint`: `-break-insert "<file>:<line>"`; `delete_breakpoint`: `-break-delete <n>`.
- `poll`: drain channel; for each line:
  - `~"..."`, `@"..."`, `&"..."` → unescape and push to `output` (skip empty lines).
  - `^done,stack=[...]` → `frames = parse_stack(record)`.
  - `^done,bkpt={...}` → push parsed breakpoint.
  - `*stopped,...` → if record contains `reason="exited` or `=thread-group-exited` was seen, state `Exited`; else `Paused`, parse `status` from `reason`, parse the first `frame={...}` into `frames`, and send `-stack-list-frames`.
  - `^running` or `*running` → state `Running`.
  - `^error,msg="..."` → push `msg` to output.
  - `=thread-group-exited` → state `Exited`.
- Parser helpers:
  - `split_top(text: &str) -> Vec<&str>`: split on commas at brace/bracket depth 0 and outside `"` strings.
  - `field<'a>(text: &'a str, key: &str) -> Option<&'a str>`: use `split_top`, find part starting with `key=`, return the remainder.
  - `unescape(text: &str) -> String`: handle `\\`, `\"`, `\n`, `\t`, `\r`, and three-digit octal escapes.
  - `parse_frame(object)`, `parse_stack(text)` (find `stack=[` then split items via `split_top` after trimming brackets), `parse_breakpoint(object)`.
  - Frame file preference: `fullname`, then `file`; skip empty. Path from the string as-is.
- `is_running`: `matches!(state, DebugState::Starting | DebugState::Running)`.
- `Drop for GdbSession`: kill and wait the child.

- [ ] **Step 4: Run tests to verify they pass**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test debug::tests`
Expected: 5 tests pass.

- [ ] **Step 5: Build**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo build`
Expected: no warnings, no errors.

- [ ] **Step 6: Commit**

```sh
git add src/debug.rs src/main.rs
git commit -m "feat(debug): gdb MI2 session and parser"
```

---

### Task 2: Debug session in the app and the debug panel

**Files:**
- Modify: `src/app.rs`
- Modify: `src/ui.rs`
- Modify: `src/workspace.rs`
- Test: unit test in `src/app.rs`

**Interfaces:**
- Consumes from Task 1: `GdbSession`, `DebugState`, `DebugStep`, `Frame`, `find_gdb`.
- Produces:
  - `FrameApp` fields: `pub debug: Option<debug::GdbSession>`, `pub debug_visible: bool`, `pub debug_frames: Vec<debug::Frame>`, `pub breakpoints: Vec<(PathBuf, usize)>`.
  - Methods:
    - `pub fn start_debug(&mut self)`
    - `pub fn stop_debug(&mut self)`
    - `pub fn debug_active(&self) -> bool`
    - `pub fn debug_continue(&mut self)`
    - `pub fn debug_pause(&mut self)`
    - `pub fn debug_step(&mut self, step: debug::DebugStep)`
    - `pub fn debug_state(&self) -> Option<debug::DebugState>`
    - `pub fn debug_frames(&self) -> &[debug::Frame]`
    - `pub fn toggle_breakpoint(&mut self, line: usize)`
    - `pub fn breakpoints_for(&self, path: &Path) -> Vec<usize>`
    - `pub fn debug_goto_frame(&mut self, frame: &debug::Frame)`
  - `workspace::debug_panel(app: &mut FrameApp, ui: &mut egui::Ui)`

- [ ] **Step 1: Write failing breakpoint test**

In `src/app.rs` tests:

```rust
#[test]
fn toggles_breakpoints_for_active_file() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("frame-bp-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("main.cpp");
    fs::write(&path, "int main() { return 0; }\n").unwrap();

    let mut app = FrameApp::new();
    app.open_file(path.clone());
    assert!(app.breakpoints_for(&path).is_empty());
    app.toggle_breakpoint(3);
    assert_eq!(app.breakpoints_for(&path), vec![3]);
    app.toggle_breakpoint(3);
    assert!(app.breakpoints_for(&path).is_empty());

    let _ = fs::remove_dir_all(dir);
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test toggles_breakpoints_for_active_file`
Expected: compile error, missing method/field.

- [ ] **Step 3: Add app state and commands**

- New fields in `FrameApp` initialized in `new`: `debug: None`, `debug_visible: false`, `debug_frames: Vec::new()`, `breakpoints: Vec::new()`.
- `open_project`: `self.stop_debug();` next to `stop_lsp()`.
- `Drop`: `self.stop_debug();`.
- `start_debug`:
  - if already active → `debug_continue()`.
  - `stop_preview(); stop_run();`
  - resolve target like `start_run` (run_target or detect_run_target); message `"Не найден exe. Соберите проект."` if absent.
  - find kit, `path_env = env_with(&kit.qt_bin, &kit.make_bin)`, `debug::find_gdb(Some(kit.make_bin.as_path()))`; message `"gdb не найден."` if absent.
  - `debug_visible = true`, clear `debug_frames`, `console.clear()`, `console_visible = true`.
  - `GdbSession::start(gdb, target.clone(), target.parent(), Some(path_env))`; on error message.
  - insert every saved breakpoint (`self.breakpoints.clone()`), then `run()`.
- `stop_debug`: if session exists, call `stop()`, clear `debug`, `debug_frames`, message `"Отладка остановлена."`.
- `debug_continue`: session `continue_()`.
- `debug_pause`: session `pause()`.
- `debug_step`: session `step(step)`.
- `debug_state`: `self.debug.as_ref().map(|s| s.state)`.
- `debug_active`: session is Some and state is Starting/Running/Paused.
- `toggle_breakpoint(line)`:
  - active document must be C++/Header; else return.
  - if `(path, line)` exists remove it; if session exists find matching breakpoint (same file by case-insensitive path key) and call `delete_breakpoint(number)`.
  - else push and, if session exists, `insert_breakpoint(&path, line)`.
- `breakpoints_for(path)`: lines for matching path key (reuse `lsp::path_key`).
- `debug_goto_frame`: `frame.file` → `open_file`; then `goto_line = frame.line`.
- `drain_debug(ctx)` called from `ui` after `poll_lsp`:
  - `session.poll()`
  - copy `state`, `status`, `frames`, output lines not seen. Simplest: remember `debug_output_seen: usize` field; append new `output` lines to `console` prefixed `"gdb: "`.
  - if `state` is `Exited`: message `"Программа завершена."`, keep session for frames? Set `debug_frames`, then drop session? Keep frames but allow restart; if session is Exited, `debug_active` false; keep `debug` to show frames, `start_debug` should replace it.
  - request repaint every 250 ms while session exists and not Exited.
- `debug_frames` returns `&self.debug_frames` (mirrored).

- [ ] **Step 4: Add the header button and panel**

- `ui::actions`: shrink layout by adding a debug button `82x32` at `build.left() - 8.0 - 82.0`; move `search` left by `90.0`. Reuse the build button's `FIELD` fill + `LINE` stroke + `TEXT` label. Label: `"Отладка"` normally, `"Стоп"` when `app.debug_active()`; add a small `ERROR` dot at `left+12` when active.
  - Click: `if app.debug_active() || app.debug_state() == Some(DebugState::Paused) { app.stop_debug(); } else { app.start_debug(); }`
- In `app.rs` `Screen::Project` panel order, after the left sidebar and before `CentralPanel`:
  - if `self.debug_visible && self.mode == Mode::Cpp`, show `egui::Panel::right("debug-panel").default_size(280).min_size(220).max_size(420).resizable(true)` with `RAIL` fill and `workspace::debug_panel(self, ui)`.
- `workspace::debug_panel`:
  - allocate full width; paint header `"Отладка"` at top-left and `×` at top-right (click closes `debug_visible`).
  - status line: `Не запущено` / `Запуск…` / `Выполняется` / `Пауза` / `Завершено`, color `QUIET`/`GREEN`/`AMBER`/`ERROR`.
  - reason/status line if non-empty.
  - buttons row 1: `Продолжить` (enabled paused), `Пауза` (enabled running), `Стоп`.
  - buttons row 2: `Шаг`, `Внутрь`, `Выйти` (enabled paused).
  - stack heading `"Стек"`; for each frame, a full-width 20px clickable row `#N function  file:line` (basename only). Hover highlight `SELECT`; click `app.debug_goto_frame(frame)`.
  - if no frames, label `"Нет кадров"` in `QUIET`.
  - all rows painted with `mono(11.0)`; do not use a `ScrollArea` for the stack in this task (keep it simple; add later if needed).
- `start_debug` should set `debug_visible = true`; `stop_debug` should not close the panel (keep last frames) but the header button returns to "Отладка".

- [ ] **Step 5: Run tests and build**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test; cargo build`
Expected: all tests pass, no warnings.

- [ ] **Step 6: Commit**

```sh
git add src/app.rs src/ui.rs src/workspace.rs
git commit -m "feat(debug): debug session, toolbar button and stack panel"
```

---

### Task 3: Gutter breakpoints

**Files:**
- Modify: `src/editor.rs`
- Modify: `src/workspace.rs`
- Test: unit test in `src/editor.rs`

**Interfaces:**
- Consumes from Task 2: `FrameApp::breakpoints_for`, `FrameApp::toggle_breakpoint`.
- Produces:
  - `pub struct EditorOutput { pub changed: bool, pub gutter_line: Option<usize> }`
  - `code_editor(..., breakpoints: &[usize], goto_line: Option<usize>) -> EditorOutput`
  - `pub fn line_at(top: f32, y: f32) -> usize` (0 or clamped line number for tests)

- [ ] **Step 1: Write failing line test**

In `src/editor.rs` tests:

```rust
#[test]
fn gutter_line_from_pointer() {
    assert_eq!(line_at(100.0, 100.0), 1);
    assert_eq!(line_at(100.0, 121.0), 1);
    assert_eq!(line_at(100.0, 122.0), 2);
    assert_eq!(line_at(100.0, 99.0), 0);
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test gutter_line_from_pointer`
Expected: compile error, missing function/type.

- [ ] **Step 3: Implement gutter drawing and clicks**

- Add `EditorOutput` and `line_at`:
  `line_at(top, y)`: if `y < top` return 0; else `((y - top) / LINE_HEIGHT).floor() as usize + 1`.
- Change `code_editor` return type to `EditorOutput`; at the start of the scroll closure create:
  ```rust
  let gutter = Rect::from_min_size(
      Pos2::new(rect.left(), rect.top()),
      egui::vec2(GUTTER, height),
  );
  let gutter_response = ui.interact(
      gutter,
      ui.make_persistent_id("editor-gutter"),
      egui::Sense::click(),
  );
  ```
  `gutter_line` = on click, `line_at(rect.top(), pointer.y)`.
- Draw a filled circle radius 4 at `x = rect.left() + 16.0`, `y = rect.top() + (line-1)*LINE_HEIGHT + LINE_HEIGHT/2`, color `ERROR`, for each `line` in `breakpoints` within `1..=line_count`.
- Return `EditorOutput { changed: out.response.changed(), gutter_line }` from the closure and from `code_editor`.
- Update `workspace::cpp_body`:
  - `let breakpoints = app.breakpoints_for(&doc.path);`
  - pass `&breakpoints`; capture output; if `gutter_line` is `Some` and the doc is C++/Header → `app.toggle_breakpoint(line)`.
  - set dirty from `output.changed`.
- Update QML and XML call sites to pass `&[]` and ignore `.changed` via the new struct.
- Keep the existing `goto_line` behavior.

- [ ] **Step 4: Run tests and build**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test; cargo build`
Expected: 30+ tests pass, no warnings.

- [ ] **Step 5: Commit**

```sh
git add src/editor.rs src/workspace.rs
git commit -m "feat(debug): clickable gutter breakpoints"
```

---

### Task 4: Docs and real-project verification

**Files:**
- Modify: `README.md`
- Modify: `docs/ROADMAP.md`

- [ ] **Step 1: Update docs**

README:
- add stage 4.2 to "Что уже работает": gdb, breakpoints, stack, panel;
- add controls: "Отладка" button, gutter click, "Продолжить/Пауза/Шаг/Внутрь/Выйти/Стоп", stack click;
- add `src/debug.rs` to the structure list.

ROADMAP:
- move gdb from "Следующий шаг" to "Готово" with checkboxes;
- remaining stage 4: clangd completion/hover/goto;
- note the known limitation that the debug panel does not show variables/watch yet.

- [ ] **Step 2: Verify on GNSS**

Run:
```sh
$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build
powershell -ExecutionPolicy Bypass -File .\scripts\shot.ps1 -Out "$env:TEMP\opencode\frame\gdb.png" -ProjectPath "D:\Projects\GNSS_Software" -WaitMs 4000
```
Then manually: click "Отладка", click the gutter at line 30 of `src/Core/main.cpp`, wait for pause, check stack rows; click a row. Capture one screenshot of the paused state to `%TEMP%\opencode\frame\gdb-paused.png`.

Expected: no panic, panel shows frames, `gdb:` output in the console, "Стоп" stops the session.

- [ ] **Step 3: Commit**

```sh
git add README.md docs/ROADMAP.md
git commit -m "docs: gdb debugger usage and stage status"
```

---

## Self-Review

- Spec coverage: start/stop, breakpoints, steps, stack, jump-to-frame, real-project verification — all covered.
- Type consistency: `DebugState`, `DebugStep`, `Frame`, `GdbSession` names/signatures are identical in Tasks 1–3.
- Review Focus has a task/test: Task 1 parser tests, Task 2 breakpoint test, Task 3 gutter test, Task 4 manual failure checks.
- No new dependencies; UI copy is Russian; commits are per task.

# Clangd Definition and Hover Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add clangd-powered go-to-definition (`F12`) and hover tooltips to the C++ editor.

**Architecture:** `src/lsp.rs` gains request/response routing for `textDocument/definition` and `textDocument/hover`, using the existing JSON-RPC channel. The editor reports the caret position and the pointer cell; `FrameApp` sends requests, consumes results, opens the target file at the definition, and paints a non-interactive hover tooltip.

**Tech Stack:** Rust 2021, `eframe`/`egui` 0.38, existing clangd LSP client. No new crates.

**Spec:** `docs/ROADMAP.md` (Этап 4: clangd — переходы и hover).

## Global Constraints

- Windows-only; no new dependencies in `Cargo.toml`.
- Follow the existing UI style (`theme::*`, `mono`, `FIELD`, `LINE`, `AMBER`, `TEXT`). All new labels are Russian.
- Rust toolchain is not on PATH: prefix commands with `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"`.
- `cargo build` must be warning-free and `cargo test` must pass after every task.
- One commit per task; message prefix `feat(lsp):`.
- Implementers never spawn subagents and never edit files outside their task.
- LSP requests are only sent when `LspClient::initialized`; otherwise the action is a no-op (no panic, no stale request).
- Definition results: open only the first location; if the file cannot be opened, do nothing.
- Hover requests are debounced (~350 ms) and only one request is in flight per editor cell.
- Completion (`Ctrl+Space`) is NOT part of this plan; it gets its own plan after this one.

## Review Focus

- clangd not ready / not installed: F12 and hover do nothing, no panic.
- Definition response is `null`, an empty array, a single object, or a LocationLink: all parse without panic.
- Hover response is Markdown, plain text, an array, or `null`: all render or clear safely.
- Hover does not spam clangd while the pointer sits still, and disappears when the pointer leaves the editor.
- Definition target is in another file: the editor opens it and sets the caret line/column; missing file is ignored.

---

### Task 1: LSP definition request and F12 jump

**Files:**
- Modify: `src/lsp.rs`
- Modify: `src/model.rs`
- Modify: `src/editor.rs`
- Modify: `src/app.rs`
- Modify: `src/workspace.rs`
- Test: unit tests in `src/lsp.rs` and `src/editor.rs`

**Interfaces:**
- Consumes: existing `LspClient::{send, request_id, initialized, handle}`, `Document`, `EditorOutput`.
- Produces:
  - `pub struct Location { pub path: PathBuf, pub line: usize, pub column: usize }`
  - `LspClient::request_definition(&mut self, path: &Path, line: usize, column: usize) -> bool`
  - `LspClient::take_definitions(&mut self) -> Vec<Location>`
  - `EditorOutput { pub changed: bool, pub gutter_line: Option<usize>, pub caret: (usize, usize) }`
  - `Document { pub caret_column: usize, pub goto_column: Option<usize> }`
  - `FrameApp::request_definition(&mut self) -> bool`
  - `code_editor(..., goto: Option<(usize, usize)>) -> EditorOutput` (replaces `goto_line: Option<usize>`)

- [ ] **Step 1: Add failing parser tests in `src/lsp.rs`**

```rust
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

    assert!(parse_definition(&Value::Null).is_empty());
}
```

- [ ] **Step 2: Run it to see RED**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test parses_definition_array_and_location_link`
Expected: compile error, missing `parse_definition` / `Location`.

- [ ] **Step 3: Implement LSP definition routing**

- Add `Location` (derive `Clone, Debug, PartialEq, Eq`).
- Add private `enum RequestKind { Definition }` and fields:
  `pending: HashMap<i64, RequestKind>`, `definitions: Vec<Location>`.
- Add `fn request(&mut self, kind: RequestKind, method: &str, params: Value) -> bool`:
  - return `false` if `!self.initialized`;
  - `let id = self.request_id(); self.pending.insert(id, kind);` send
    `{"jsonrpc":"2.0","id":id,"method":method,"params":params}`;return `true`.
- `pub fn request_definition(&mut self, path, line, column) -> bool`:
  params `{"textDocument":{"uri":file_uri(path)},"position":{"line":line.saturating_sub(1),"character":column.saturating_sub(1)}}`.
- In `handle`, after the method-notification branch and before the initialize branch:
  ```rust
  let Some(id) = value.get("id").and_then(Value::as_i64) else { return; };
  if let Some(kind) = self.pending.remove(&id) {
      match kind {
          RequestKind::Definition => self.definitions = parse_definition(&value["result"]),
      }
      return;
  }
  ```
  Keep the initialize handling after this (the initialize id is not in `pending`).
- `pub fn take_definitions(&mut self) -> Vec<Location>` uses `std::mem::take`.
- `fn parse_definition(result: &Value) -> Vec<Location>`:
  - array → each item; object → one; null → empty.
  - item: `targetUri`/`targetRange` first, else `uri`/`range`; start line/character.
  - `uri_to_path`; line/column +1; skip malformed.
- Tests as above plus a `parse_definition(&json!({...uri/range...}))` single-object case if useful.

- [ ] **Step 4: Run parser tests GREEN**

Run: `cargo test definition`
Expected: pass.

- [ ] **Step 5: Add caret column and goto column**

- `Document`: add `pub caret_column: usize` (init 1) and `pub goto_column: Option<usize>` (init None).
- `editor.rs`:
  - Add a pure helper and test:
    ```rust
    pub fn line_column(text: &str, index: usize) -> (usize, usize) {
        let mut line = 1;
        let mut column = 1;
        for ch in text.chars().take(index) {
            if ch == '\n' { line += 1; column = 1; } else { column += 1; }
        }
        (line, column)
    }
    ```
  - Test `line_column("ab\ncd", 4) == (2, 2)` and `line_column("ab\ncd", 0) == (1, 1)`.
  - Change `code_editor` signature: `goto: Option<(usize, usize)>` in place of `goto_line`.
  - When `out.cursor_range` is `Some` and `goto.is_none()`, compute `(line, column)` from the char index and set `*caret_line = line`; capture both in a local `caret` defaulting to `(*caret_line, 1)`.
  - When `goto = Some((line, column))`, compute the char index of the line start plus `column.saturating_sub(1)` chars (clamped to line length), set the `TextEditState` cursor, `request_focus`, set `*caret_line = line`, and set local `caret = (line, column)`.
  - Return `EditorOutput { changed, gutter_line, caret }`.
- Update every `code_editor` call site in `workspace.rs`:
  - `goto = doc.goto_line.map(|line| (line, doc.goto_column.unwrap_or(1)))`
  - after the call: `doc.caret_line = output.caret.0; doc.caret_column = output.caret.1; doc.goto_line = None; doc.goto_column = None;`
  - keep `output.changed` and `output.gutter_line` handling.

- [ ] **Step 6: Wire F12 in `FrameApp`**

- `pub fn request_definition(&mut self) -> bool`:
  - active doc must be `FileKind::Cpp | FileKind::Header`;
  - `self.lsp.as_mut().map(|lsp| lsp.request_definition(&doc.path, doc.caret_line, doc.caret_column)).unwrap_or(false)`.
- In `FrameApp::ui`, alongside F8/F9:
  ```rust
  if ui.input(|i| i.key_pressed(egui::Key::F12)) {
      self.request_definition();
  }
  ```
- In `poll_lsp`, after `lsp.poll()`:
  - collect `let definitions = lsp.take_definitions();`
  - after releasing the `lsp` borrow, if `definitions.first()` exists: `self.open_file(loc.path.clone());` then set `goto_line = Some(loc.line)`, `goto_column = Some(loc.column)` on the active doc.
  - Do not open anything if the list is empty.
- Add a unit test for `line_column` only; the full LSP round-trip is verified manually in Task 3.

- [ ] **Step 7: Run full gates**

Run: `cargo test; cargo build`
Expected: all tests pass, no warnings.

- [ ] **Step 8: Commit**

```sh
git add src/lsp.rs src/model.rs src/editor.rs src/app.rs src/workspace.rs
git commit -m "feat(lsp): definition requests and F12 jump"
```

---

### Task 2: Hover tooltip

**Files:**
- Modify: `src/lsp.rs`
- Modify: `src/editor.rs`
- Modify: `src/app.rs`
- Modify: `src/ui.rs` (tooltip painting, if placed there)
- Test: unit tests in `src/lsp.rs`

**Interfaces:**
- Consumes from Task 1: `RequestKind`, `request`, `EditorOutput`, `caret`.
- Produces:
  - `LspClient::request_hover(&mut self, path: &Path, line: usize, column: usize) -> bool`
  - `LspClient::take_hover(&mut self) -> Option<String>`
  - `EditorOutput { ..., pub pointer: Option<(usize, usize, egui::Pos2)> }`
  - `FrameApp::update_hover(&mut self, path: &Path, pointer: Option<(usize, usize, egui::Pos2)>)`
  - `FrameApp::hover_text: Option<(String, egui::Pos2)>`

- [ ] **Step 1: Add failing hover parser tests**

```rust
#[test]
fn parses_hover_markdown_and_array() {
    let markdown = json!({ "contents": { "kind": "markdown", "value": "**int** `x`" } });
    assert_eq!(parse_hover(&markdown).as_deref(), Some("int x"));

    let array = json!({ "contents": ["first", { "kind": "plaintext", "value": "second" }] });
    assert_eq!(parse_hover(&array).as_deref(), Some("first\nsecond"));
    assert_eq!(parse_hover(&Value::Null), None);
}
```

- [ ] **Step 2: Run it to see RED**

Run: `cargo test parses_hover_markdown_and_array`
Expected: compile error.

- [ ] **Step 3: Implement hover request/response**

- `RequestKind` add `Hover`; field `hover: Option<String>`.
- `request_hover` mirrors `request_definition` with `textDocument/hover`.
- `take_hover` uses `self.hover.take()`.
- `handle` response match adds `RequestKind::Hover => self.hover = parse_hover(&value["result"])`.
- `parse_hover(result)`:
  - `contents` may be string, object `{value}`, or array of those;
  - join non-empty parts with `\n`;
  - strip triple-backtick fences and surrounding backticks; collapse whitespace lines; return `None` if empty.
- Tests as above.

- [ ] **Step 4: Editor pointer cell**

- Add `pub pointer: Option<(usize, usize, egui::Pos2)>` to `EditorOutput`.
- In the editor scroll closure, after `edit_rect` is known:
  - if `ui.input(|i| i.pointer.hover_pos())` is inside `edit_rect` and no button is down:
    - `line = line_at(rect.top(), p.y).min(line_count)`;
    - approximate char width from `painter.layout_no_wrap("M", mono(13.0), TEXT).size().x`;
    - `column = (((p.x - edit_rect.left()) / char_width).floor() as usize + 1).clamp(1, line_len + 1)`;
    - store `(line, column, p)`.
  - else `None`.
- Return it in `EditorOutput`.
- No unit test for pointer geometry; keep `line_at` tests.

- [ ] **Step 5: App debounce and tooltip**

- Add fields to `FrameApp`:
  - `pub hover_text: Option<(String, egui::Pos2)>`
  - `hover_cell: Option<(String, usize, usize, egui::Pos2, Instant)>`
  - `hover_sent: Option<(String, usize, usize)>`
- `pub fn update_hover(&mut self, path: &Path, pointer: Option<(usize, usize, egui::Pos2)>)`:
  - `None` → clear `hover_cell`, `hover_text`, `hover_sent`; return.
  - `Some((line, col, pos))` → key `(lsp::path_key(path), line, col)`:
    - if `hover_cell` differs → replace with `(key, line, col, pos, Instant::now())`, clear `hover_text`.
    - if elapsed >= 350 ms and `hover_sent != Some(key)`:
      - call `lsp.request_hover(path, line, col)`;
      - set `hover_sent = Some(key)`.
- In `poll_lsp`, after definitions: `if let Some(text) = lsp.take_hover() { self.hover_text = self.hover_cell.as_ref().map(|c| (text, c.3)); }`.
- In `workspace::cpp_body`, call `app.update_hover(&doc.path, output.pointer);` after the editor call. QML/XML pass `None` (no hover).
- Paint the tooltip in `FrameApp::ui` after the panels, before modals:
  ```rust
  if let Some((text, pos)) = &self.hover_text {
      let mut area = egui::Area::new(egui::Id::new("lsp-hover"))
          .order(egui::Order::Tooltip)
          .fixed_pos(*pos + egui::vec2(14.0, 18.0))
          .interactable(false);
      area.show(ui.ctx(), |ui| {
          egui::Frame::popup(ui.style()).show(ui, |ui| {
              ui.set_max_width(460.0);
              ui.label(egui::RichText::new(text).font(mono(11.0)).color(TEXT));
          });
      });
  }
  ```
- Clear hover state in `open_project`/`stop_lsp` (optional if pointer clears).

- [ ] **Step 6: Run full gates**

Run: `cargo test; cargo build`
Expected: all pass, no warnings.

- [ ] **Step 7: Commit**

```sh
git add src/lsp.rs src/editor.rs src/app.rs src/ui.rs
git commit -m "feat(lsp): hover tooltips from clangd"
```

---

### Task 3: Docs and real-project verification

**Files:**
- Modify: `README.md`
- Modify: `docs/ROADMAP.md`

- [ ] **Step 1: Update docs**

README:
- add F12 go-to-definition and hover tooltip under C++ controls;
- add `src/lsp.rs` already listed; mention request routing;
- known limitations: only first definition, hover shows text without Markdown formatting, no Ctrl+click yet.

ROADMAP:
- move "hover / go-to-definition" from "not connected" to a new completed bullet under stage 4;
- keep completion as the next item.

- [ ] **Step 2: Verify on GNSS**

Run from the worktree:
```sh
$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build
powershell -ExecutionPolicy Bypass -File .\scripts\shot.ps1 -Out "$env:TEMP\opencode\frame\lsp-nav.png" -ProjectPath "D:\Projects\GNSS_Software" -WaitMs 6000
```
Then with the app open on `src/Core/main.cpp`:
- put the caret on a local symbol (e.g. `Logger::init`, line 37) and press `F12`;
- expected: a file from the project (or a Qt header) opens and the caret jumps to the definition;
- hover another symbol and wait ~0.5 s; expected: a tooltip with its declaration appears; move away and it disappears.

Capture one screenshot with the tooltip visible to `%TEMP%\opencode\frame\lsp-hover.png`.

- [ ] **Step 3: Commit**

```sh
git add README.md docs/ROADMAP.md
git commit -m "docs: clangd definition and hover"
```

---

## Self-Review

- Spec coverage: definition (Task 1), hover (Task 2), docs/verification (Task 3); completion explicitly deferred.
- Types: `Location`, `EditorOutput.caret/pointer`, `request_definition/request_hover/take_*` are consistent across tasks.
- Review Focus has tests: Task 1 parser tests cover definition shapes; Task 2 parser tests cover hover shapes; manual verification covers missing clangd/target and another-file jump.
- No new crates; existing UI style; per-task commits.

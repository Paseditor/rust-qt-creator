# Clangd Completion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `Ctrl+Space` clangd completion to the C++ editor: request `textDocument/completion`, show a popup, accept with Enter/Tab or click, and replace the current word prefix.

**Architecture:** `src/lsp.rs` gains a third `RequestKind::Completion` and a parser for `CompletionList`/array responses. `EditorOutput` reports the caret char index and screen position. `FrameApp` owns popup state and keyboard handling; the popup is an `egui::Area` painted above the panels. No filtering/auto-trigger in this plan.

**Tech Stack:** Rust 2021, `eframe`/`egui` 0.38, existing clangd LSP client. No new crates.

**Spec:** `docs/ROADMAP.md` (Этап 4.3, автодополнение).

## Global Constraints

- Windows-only; no new dependencies in `Cargo.toml`.
- Follow the existing UI style (`theme::*`, `mono`, `FIELD`, `LINE`, `AMBER`, `SELECT`, `TEXT`). Russian UI labels.
- Rust toolchain is not on PATH: prefix commands with `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"`.
- `cargo build` warning-free; `cargo test` passes after every task.
- One commit per task; message prefix `feat(lsp):`.
- Implementers never spawn subagents and never edit files outside their task.
- Requests only when clangd is initialized. No completion for QML/XML/Widgets.
- Completion triggers only on `Ctrl+Space`; typing after the popup opens closes it (no live filtering in this plan).
- Accept inserts at the caret and replaces the current `[A-Za-z0-9_]` prefix; no snippet/`$0` expansion.
- Popup keyboard: Up/Down, Enter/Tab, Esc; mouse click accepts.

## Review Focus

- clangd not initialized or returns `null`: Ctrl+Space does nothing, no empty popup, no panic.
- Completion list is `{items:[...]}`, a bare array, or contains `textEdit.newText`: all parse.
- Caret at start of word / after `(` / after `.`: prefix replacement does not duplicate or delete the wrong text.
- Popup open while pressing Enter/Tab: the key is consumed, no newline/tab is inserted into the document.
- Ctrl+Space in QML/XML/Widgets: no request, no popup.

---

### Task 1: LSP completion request and parser

**Files:**
- Modify: `src/lsp.rs`
- Test: unit tests in `src/lsp.rs`

**Interfaces:**
- Consumes: `RequestKind`, `request`, `take_*`, `file_uri`.
- Produces:
  - `pub struct CompletionItem { pub label: String, pub detail: String, pub insert_text: String }` (`Clone, Debug, PartialEq, Eq`)
  - `LspClient::request_completion(&mut self, path: &Path, line: usize, column: usize) -> bool`
  - `LspClient::take_completions(&mut self) -> Vec<CompletionItem>`
  - private `parse_completion(result: &Value) -> Vec<CompletionItem>`

- [ ] **Step 1: Add failing tests**

```rust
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
}
```

- [ ] **Step 2: Run RED**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test parses_completion_list_and_text_edit`
Expected: compile error.

- [ ] **Step 3: Implement**

- Add `RequestKind::Completion`; field `completions: Vec<CompletionItem>`.
- `request_completion` mirrors definition with method `textDocument/completion` and params
  `{"textDocument":{"uri":...},"position":{"line":line-1,"character":column-1}}`.
- `take_completions` → `std::mem::take`.
- `handle` response match: `RequestKind::Completion => self.completions = parse_completion(&value["result"])`.
- `parse_completion`:
  - list = `result["items"]` if array, else `result` if array, else return empty.
  - Each item: `label` (skip empty), `detail` default empty, `insert_text` = `textEdit.newText` → `insertText` → `label`.
  - Limit to 200 items.
- Tests as above.

- [ ] **Step 4: Run GREEN + build**

Run: `cargo test completion; cargo build`
Expected: pass, no warnings.

- [ ] **Step 5: Commit**

```sh
git add src/lsp.rs
git commit -m "feat(lsp): completion requests and parser"
```

---

### Task 2: Ctrl+Space popup and insertion

**Files:**
- Modify: `src/editor.rs`
- Modify: `src/app.rs`
- Test: unit tests in `src/app.rs`

**Interfaces:**
- Consumes: `LspClient::request_completion`, `take_completions`, `CompletionItem`; `editor::line_column`.
- Produces:
  - `EditorOutput { ..., pub caret_index: Option<usize>, pub caret_screen: Option<egui::Pos2> }`
  - `FrameApp` fields: `pub completion_items: Vec<lsp::CompletionItem>`, `pub completion_open: bool`, `pub completion_index: usize`, `pub completion_pos: Option<egui::Pos2>`, `completion_anchor: Option<usize>`
  - `FrameApp::request_completion(&mut self) -> bool`
  - `FrameApp::accept_completion(&mut self)`
  - `pub fn completion_prefix_range(text: &str, caret: usize) -> (usize, usize)` (char indices)

- [ ] **Step 1: Add failing prefix test in `src/app.rs`**

```rust
#[test]
fn completion_prefix_stops_at_punctuation() {
    assert_eq!(completion_prefix_range("QGui", 4), (0, 4));
    assert_eq!(completion_prefix_range("foo(QGui", 8), (4, 8));
    assert_eq!(completion_prefix_range("a.bar", 5), (2, 5));
    assert_eq!(completion_prefix_range("abc", 0), (0, 0));
}
```

- [ ] **Step 2: Run RED**

Run: `cargo test completion_prefix_stops_at_punctuation`
Expected: compile error.

- [ ] **Step 3: Implement prefix helper**

```rust
pub fn completion_prefix_range(text: &str, caret: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let end = caret.min(chars.len());
    let mut start = end;
    while start > 0 {
        let ch = chars[start - 1];
        if ch.is_alphanumeric() || ch == '_' {
            start -= 1;
        } else {
            break;
        }
    }
    (start, end)
}
```

- [ ] **Step 4: Editor caret extras**

- `EditorOutput` add `pub caret_index: Option<usize>` and `pub caret_screen: Option<egui::Pos2>`.
- In the editor, capture the char index from `out.cursor_range` when present; when `goto` is applied, compute the char index for the clamped column.
- Compute the screen position from the final caret line/column and the monospace char width:
  `x = edit_rect.left() + (column-1) as f32 * char_width`,
  `y = rect.top() + (line-1) as f32 * LINE_HEIGHT + LINE_HEIGHT`.
- Return both in `EditorOutput`; extend all constructors/call sites.

- [ ] **Step 5: App popup state and keys**

- Add fields (init: empty, false, 0, None, None):
  `completion_items`, `completion_open`, `completion_index`, `completion_pos`, `completion_anchor`.
- In `workspace::cpp_body` after the editor call, pass `output.caret_index`/`caret_screen` into app:
  `app.set_editor_caret(output.caret_index, output.caret_screen);` (add method or fields). On `output.changed`, close completion.
- `request_completion`:
  - active doc Cpp/Header, lsp initialized;
  - `completion_pos = last_caret_screen`; `completion_anchor = last_caret_index`;
  - `completion_open = false`; `lsp.request_completion(&path, doc.caret_line, doc.caret_column)`.
- `poll_lsp`: `let items = lsp.take_completions(); if !items.is_empty() { self.completion_items = items; self.completion_open = true; self.completion_index = 0; }`.
- In `FrameApp::ui` before panels:
  - Ctrl+Space → `self.request_completion()` (do not consume Space from the editor? It inserts a space if TextEdit sees it. Use `ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Space))` to both detect and consume).
  - If `completion_open`: Esc closes; ArrowDown/Up move `completion_index` (clamped, wrap optional); Enter/Tab → `accept_completion()`; consume these keys.
- `accept_completion`:
  - selected item clone; active doc;
  - `let caret = self.completion_anchor.unwrap_or(doc.caret_index)`; `let (start,end) = completion_prefix_range(&doc.text, caret)`;
  - convert char indices to byte indices (`char_indices().nth`), replace the range with `item.insert_text` (fallback label);
  - compute new caret char index `start + inserted.chars().count()`; `let (line,col)=editor::line_column(&doc.text, new_index)`; set `goto_line=Some(line)`, `goto_column=Some(col)`;
  - close popup, clear items.
- Do not insert if the active doc changed since the request (`completion_anchor` is from the active doc; guard `doc.kind` C++/Header).

- [ ] **Step 6: Paint popup**

In `FrameApp::ui` after panels, before hover:
```rust
if self.completion_open && !self.completion_items.is_empty() {
    if let Some(pos) = self.completion_pos {
        egui::Area::new(egui::Id::new("lsp-completion"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos + egui::vec2(0.0, 20.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(320.0);
                    for (index, item) in self.completion_items.iter().enumerate().take(12) {
                        let selected = index == self.completion_index;
                        let text = if item.detail.is_empty() {
                            item.label.clone()
                        } else {
                            format!("{}  {}", item.label, item.detail)
                        };
                        let response = ui.selectable_label(selected, egui::RichText::new(text).font(mono(11.0)));
                        if response.clicked() {
                            self.completion_index = index;
                            self.accept_completion();
                        }
                    }
                });
            });
    }
}
```
- `completion_index` must remain within `items.len()`; clamp when rendering and on arrows.

- [ ] **Step 7: Run full gates**

Run: `cargo test; cargo build`
Expected: all pass, no warnings.

- [ ] **Step 8: Commit**

```sh
git add src/editor.rs src/app.rs
git commit -m "feat(lsp): Ctrl+Space completion popup"
```

---

### Task 3: Docs and real-project verification

**Files:**
- Modify: `README.md`
- Modify: `docs/ROADMAP.md`

- [ ] **Step 1: Update docs**

README:
- add `Ctrl+Space` completion to C++ controls;
- known limitations: completion only on Ctrl+Space, no live filtering, no snippets, first 200 items.

ROADMAP:
- mark stage 4.3 complete (diagnostics + hover + definition + completion);
- next step: search/replace and project search.

- [ ] **Step 2: Verify on a temp project**

Create `%TEMP%\opencode\completiontest` with:
```cpp
#include <QGuiApplication>

int main(int argc, char **argv) {
    QGuiApp
    return 0;
}
```
and a `.pro` (`QT += core gui widgets`, `SOURCES += main.cpp`).
Run Frame with that project, put the caret after `QGuiApp`, press `Ctrl+Space`, accept `QGuiApplication` with Enter. Expected: the line becomes `QGuiApplication` (no duplicated prefix), popup closes. Capture a screenshot with the popup open to `%TEMP%\opencode\frame\completion.png`.

- [ ] **Step 3: Commit**

```sh
git add README.md docs/ROADMAP.md
git commit -m "docs: clangd completion"
```

---

## Self-Review

- Spec coverage: completion request/parse (Task 1), Ctrl+Space popup + insertion (Task 2), docs/manual verification (Task 3).
- Types: `CompletionItem`, `EditorOutput.caret_index/caret_screen`, `completion_prefix_range`, `request_completion/take_completions` are consistent.
- Review Focus has tests: Task 1 parser tests; Task 2 prefix test; manual checks for empty popup, key consumption, QML/XML no-op.
- No new crates; existing UI style; per-task commits.

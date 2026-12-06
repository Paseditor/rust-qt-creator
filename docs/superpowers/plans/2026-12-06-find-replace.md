# In-File Find and Replace Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `Ctrl+F` in-file find/replace with match navigation, replace current, replace all, match highlighting, and a match counter.

**Architecture:** Pure search helpers plus a `FindMatch` model live in `src/app.rs`; a floating find bar is painted from `FrameApp::ui`; the editor receives byte ranges and draws translucent match highlights. No project-wide search in this plan.

**Tech Stack:** Rust 2021, `eframe`/`egui` 0.38, existing editor. No new crates.

**Spec:** `docs/ROADMAP.md` (Этап 5, поиск/замена).

## Global Constraints

- Windows-only; no new dependencies in `Cargo.toml`.
- Follow existing UI style (`theme::*`, `mono`, `FIELD`, `LINE`, `AMBER`, `TEXT`). Russian labels.
- Rust toolchain is not on PATH: prefix commands with `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"`.
- `cargo build` warning-free; `cargo test` passes after every task.
- One commit per task; message prefix `feat(search):`.
- Implementers never spawn subagents and never edit files outside their task.
- Case-sensitive matching; empty query matches nothing.
- Replace-all uses literal text, not regex.
- Find bar is C++/QML/XML code editors only; no Widgets designer find.
- `Esc` closes the find bar; `Enter` finds next, `Shift+Enter` previous.

## Review Focus

- Empty query: no matches, no division by zero, counter shows `0/0`.
- Query longer than the file / no matches: next/previous do nothing, no panic.
- Replace current at the last match: index clamps and the next state is valid.
- Replace all with an empty query or empty replacement: no accidental deletion.
- Typing in the find field must not trigger editor shortcuts (F8/F9/F12/Ctrl+Space handling must not fire while the find bar has focus).
- Multi-line files: match line/column jumps land on the right line.

---

### Task 1: Search helpers, find bar and highlights

**Files:**
- Modify: `src/app.rs`
- Modify: `src/editor.rs`
- Modify: `src/workspace.rs`
- Test: unit tests in `src/app.rs`

**Interfaces:**
- Consumes: `Document`, `editor::line_column`, `FrameApp::ui`.
- Produces:
  - `pub struct FindMatch { pub start: usize, pub end: usize, pub line: usize, pub column: usize }` (byte offsets; 1-based line/column)
  - `pub fn find_matches(text: &str, query: &str) -> Vec<FindMatch>`
  - `pub fn replace_all(text: &str, query: &str, replacement: &str) -> String`
  - `FrameApp` fields: `pub find_open: bool`, `pub find_query: String`, `pub find_replace: String`, `pub find_matches: Vec<FindMatch>`, `pub find_index: usize`, `find_focus: bool`
  - `FrameApp::open_find(&mut self)`, `close_find(&mut self)`, `find_next(&mut self, direction: i8)`, `replace_current(&mut self)`, `replace_all_matches(&mut self)`
  - `code_editor(..., find_matches: &[(usize, usize)]) -> EditorOutput` (byte ranges)

- [ ] **Step 1: Add failing helper tests in `src/app.rs`**

```rust
#[test]
fn find_matches_reports_lines_and_columns() {
    let matches = find_matches("one two\none", "one");
    assert_eq!(matches.len(), 2);
    assert_eq!((matches[0].line, matches[0].column), (1, 1));
    assert_eq!((matches[1].line, matches[1].column), (2, 1));
    assert_eq!(matches[1].start, 8);
    assert!(find_matches("abc", "").is_empty());
    assert!(find_matches("abc", "zzz").is_empty());
}

#[test]
fn replace_all_is_literal() {
    assert_eq!(replace_all("a.b a.b", "a.b", "x"), "x x");
    assert_eq!(replace_all("abc", "", "x"), "abc");
    assert_eq!(replace_all("abc", "b", ""), "ac");
}
```

- [ ] **Step 2: Run RED**

Run: `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"; cargo test find_matches_reports_lines_and_columns`
Expected: compile error.

- [ ] **Step 3: Implement helpers**

- `find_matches`: if query empty → empty; iterate `text.match_indices(query)`, compute line/column from the byte offset (count `\n` before it; column in chars from the last `\n`), push `FindMatch { start, end: start + query.len(), line, column }`.
- `replace_all`: if query empty return `text.to_owned()`; `text.replace(query, replacement)`.
- `replace_current`: use `self.find_matches[self.find_index]`, replace `doc.text[start..end]` with `find_replace`, set dirty, recompute matches, keep index near the replaced spot (clamp).
- `find_next(direction)`: if matches empty return; index = wrap (next: `(i+1)%len`, prev: `(i+len-1)%len`); set active doc `goto_line = Some(match.line)`, `goto_column = Some(match.column)`.
- `open_find`: `find_open = true`, `find_focus = true`, recompute matches for the active doc, index 0; do not jump yet.
- `close_find`: `find_open = false`, clear query/replacement/matches/index.
- Recompute matches when the query changes (in the find bar) and when the document changes (`find_matches` in `cpp_body` if `find_open`).

- [ ] **Step 4: Run helper tests GREEN**

Run: `cargo test find_matches; cargo test replace_all`
Expected: pass.

- [ ] **Step 5: Editor highlight parameter**

- Add `find_matches: &[(usize, usize)]` (byte ranges) to `code_editor` after `goto`.
- Update all call sites:
  - C++: `&find_ranges` (collected from `app.find_matches` before the mutable doc borrow).
  - QML/XML: `&[]`.
- Draw highlights after `draw_diagnostics`:
  - For each range, compute line/column from byte offsets using a helper (same line/column logic); draw a filled rect on the line from the start char to the end char (or line end) with `Color32::from_rgba_unmultiplied(233, 183, 123, 45)`.
  - Use the existing monospace char width; skip ranges outside `1..=line_count`.
- Keep the caret/goto behavior unchanged.

- [ ] **Step 6: Find bar UI and shortcuts**

- In `FrameApp::ui`, before panels:
  - `Ctrl+F` → `open_find()` (consume the key).
  - If `find_open` and `Esc` → `close_find()` (consume; check before completion Esc or coordinate).
- Paint the find bar after the central panel, in an `egui::Area` anchored top-right:
  ```rust
  egui::Area::new(egui::Id::unique("find-bar"))
      .anchor(egui::Align2::RIGHT_TOP, [-18.0, 120.0])
      .order(egui::Order::Foreground)
      .show(ui.ctx(), |ui| {
          egui::Frame::popup(ui.style()).show(ui, |ui| {
              ui.set_min_width(360.0);
              // query TextEdit, counter, prev/next buttons,
              // replace TextEdit, Replace, Replace All, close ×
          });
      });
  ```
- Query field:
  - `TextEdit::singleline(&mut self.find_query).hint_text("Найти")`, id stable.
  - On `find_focus` → `response.request_focus(); find_focus = false;`.
  - On change → recompute matches, index 0, `find_next(1)`? Jump to first match immediately if non-empty.
  - On `Enter` (and not Shift) → `find_next(1)`; Shift+Enter → `find_next(-1)`.
- Counter: `"{current+1}/{len}"` or `0/0`.
- Buttons: `↑`/`↓` call find_next, `Заменить` calls replace_current, `Все` calls replace_all_matches, `×` closes.
- `replace_all_matches`: `doc.text = replace_all(...)`, dirty, recompute, index 0, jump to first.
- Ensure find-bar keys do not trigger F8/F9/F12/Ctrl+Space: those handlers must skip when `self.find_open` and the find field has focus. The simplest is to gate the global shortcuts with `!self.find_open` (except Ctrl+F/Esc).
- The find bar must not steal editor focus every frame; only on open.

- [ ] **Step 7: Run full gates**

Run: `cargo test; cargo build`
Expected: all pass, no warnings.

- [ ] **Step 8: Commit**

```sh
git add src/app.rs src/editor.rs src/workspace.rs
git commit -m "feat(search): in-file find and replace"
```

---

### Task 2: Docs and real-project verification

**Files:**
- Modify: `README.md`
- Modify: `docs/ROADMAP.md`

- [ ] **Step 1: Update docs**

README:
- add `Ctrl+F`, `Enter`/`Shift+Enter`, replace/replace all, match counter;
- known limitation: case-sensitive, literal only, no regex, no project-wide search yet.

ROADMAP:
- mark in-file find/replace done; project search and quick open remain.

- [ ] **Step 2: Verify**

On `D:\Projects\GNSS_Software` or a temp copy:
- `Ctrl+F`, search `QGui`, press Enter twice — caret visits matches;
- replace `QGui` with `QGuiX` in a temp file, check both Replace and Replace All;
- screenshot the find bar to `%TEMP%\opencode\frame\find-bar.png`.

- [ ] **Step 3: Commit**

```sh
git add README.md docs/ROADMAP.md
git commit -m "docs: in-file find and replace"
```

---

## Self-Review

- Spec coverage: find, next/prev, replace, replace all, counter, highlights, shortcuts, docs/verification.
- Types: `FindMatch`, `find_matches`, `replace_all`, `find_open/find_query/find_replace/find_matches/find_index`, `code_editor` new parameter are consistent.
- Review Focus has tests for empty/no-match/replace-all; manual checks for last match, focus shortcuts, multi-line.
- No new crates; existing style; two commits.

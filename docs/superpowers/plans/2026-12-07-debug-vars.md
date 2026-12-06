# Debugger Variables and Watch Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show locals/arguments in the debug panel when gdb stops, and evaluate one watch expression.

**Architecture:** `src/debug.rs` requests `-stack-list-variables --all-values` after a stop and `-data-evaluate-expression` on demand, parsing both MI responses. `FrameApp` mirrors variables/evaluated text and the debug panel renders a variables list plus a watch input.

**Tech Stack:** Rust 2021, `eframe`/`egui` 0.38, existing GDB MI session. No new crates.

**Spec:** `docs/ROADMAP.md` (debugger: variables/watch).

## Global Constraints

- Windows-only; no new dependencies in `Cargo.toml`.
- Existing UI style (`theme::*`, `mono`, `FIELD`, `LINE`, `SELECT`, `ERROR`), Russian labels.
- Rust toolchain not on PATH: prefix commands with `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"`.
- `cargo build` warning-free; `cargo test` passes after every task.
- One commit per task; prefixes `feat(debug):`, `docs:`.
- Variables/watch only meaningful in `Paused`; requests in other states are no-ops.
- GDB errors become panel text, never panics.
- One watch expression in this slice; no persistent watch list yet.

## Review Focus

- `*stopped` with no variables / a `^error` response: empty list, no stale values from the previous stop.
- Variables with `name` and `value` fields, including values containing `{`, quotes, commas.
- Evaluate empty/invalid expression: error shown in the panel, previous result cleared.
- Step/continue: variables refresh on every stop; watch result clears.
- Stop/project switch: variables/watch cleared.

---

### Task 1: GDB variables and evaluate

**Files:**
- Modify: `src/debug.rs`
- Test: unit tests in `src/debug.rs`

**Interfaces:**
- `pub struct Variable { pub name: String, pub value: String }` (`Clone, Debug, PartialEq`)
- `GdbSession` fields: `pub variables: Vec<Variable>`, `pub evaluated: Option<String>`
- On non-exited `*stopped`: clear `variables`, clear `evaluated`, send `-stack-list-variables --all-values`.
- `pub fn evaluate(&mut self, expression: &str)`:
  - trim; empty → set `evaluated = None`, return;
  - `-data-evaluate-expression "<escaped>"`.
- `handle` responses:
  - record containing `variables=[` → `self.variables = parse_variables(&record)`.
  - record starting `^done,value=` → `self.evaluated = Some(unescape(value))`.
  - `^error` while paused → if the command was evaluate, set `evaluated = Some("<error>".to_owned())`? Better: store `pub last_error: Option<String>`; `evaluate` clears it. Simpler: set `evaluated = Some(format!("Ошибка: {msg}"))`. The UI shows it.
- `parse_variables(record)`:
  - find `variables=[`; strip brackets; split top-level `{...}` items; parse `name` and `value`; skip missing name.
- Tests:
  ```rust
  let rec = r#"^done,variables=[{name="argc",value="1"},{name="argv",value="0x1"},{name="s",value="{a,b}"}]"#;
  let vars = parse_variables(rec);
  assert_eq!(vars.len(), 3);
  assert_eq!(vars[2].value, "{a,b}");
  assert!(parse_variables("^done,variables=[]").is_empty());
  ```
  Evaluate parse test: `^done,value="42"` → `42`, quotes/escapes.

- [ ] RED, implement, GREEN, `cargo test`/`cargo build`, commit `feat(debug): variables and expression evaluation`.

---

### Task 2: App state and debug panel

**Files:**
- Modify: `src/app.rs`, `src/workspace.rs`
- Test: unit test in `src/app.rs` (mirror/clear behavior is hard; test pure helper if extracted)

**Interfaces:**
- App fields: `pub debug_variables: Vec<debug::Variable>`, `pub watch_expr: String`, `pub watch_result: Option<String>`.
- `pub fn debug_evaluate(&mut self)`:
  - session must be `Paused`; trim `watch_expr`; if empty return;
  - `session.evaluate(&watch_expr)`; clear `watch_result`.
- `drain_debug`:
  - copy `session.variables.clone()` to `debug_variables` each poll;
  - if `session.evaluated` changed, copy to `watch_result` (or just `if let Some(v)=... { watch_result=Some(v) }`);
  - on `Exited`/stop clear variables/result.
- `stop_debug`/`open_project`/`open_debug?`: clear variables, watch_expr, watch_result.
- Debug panel (`workspace`) after the stack:
  - heading `"Переменные"`; if empty `"Нет переменных"`; otherwise a scrollable list of `name = value` (mono 11, `SUB`/`TEXT`), max height ~160.
  - heading `"Выражение"`; singleline `watch_expr` hint `"Выражение"`; button `"Вычислить"` enabled when paused; result line below in `QUIET`/`TEXT`.
  - All labels Russian; re-use existing `debug_button` style.

- [ ] Gates + commit `feat(debug): show variables and watch expression`.

---

### Task 3: Docs and verification

**Files:** `README.md`, `docs/ROADMAP.md`

- [ ] Docs: variables list, watch expression, limitations (one expression, no nested expansion, no persistent watches).
- [ ] Verify on GNSS: breakpoint in `main.cpp`, continue to a line with locals (`argc`, `argv`, `app`); variables list shows them; evaluate `argc` → `1` or the value; invalid expression shows an error. If GUI automation is unreliable, verify the MI commands manually and state the GUI pass as pending.
- [ ] Commit `docs: debugger variables and watch`.

---

## Self-Review

- Spec coverage: variables parse/request, evaluate, app mirror, panel UI, docs/verification.
- Types consistent: `Variable`, `variables`, `evaluated`, `debug_variables`, `watch_expr`, `watch_result`.
- Review Focus: empty/error, braces/quotes, step/continue refresh, stop cleanup.
- No new crates; three commits.

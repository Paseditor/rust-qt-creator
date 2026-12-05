# Frame Stage 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Turn the Frame shell into a usable IDE for the real `GNSS_Software` qmake project: disk tree, editable/saved files, qmake build, run/stop, console, settings.

**Architecture:** Add `settings`, `project`, and `build` modules; replace the embedded demo project with a disk-backed `Project` and `Document` tabs; wire the existing header buttons to background build/run jobs.

**Tech Stack:** Rust 1.100, eframe/egui 0.38, rfd 0.18, serde/serde_json, qmake + mingw32-make external processes.

**Spec:** `docs/superpowers/specs/2026-12-06-frame-stage1-design.md`

## Global Constraints

- Keep the existing Figma palette and chrome; new console/settings/modals use the same tokens.
- No Qt runtime inside Frame; qmake/make/run are external processes.
- Everything persists to `%APPDATA%\Frame\settings.json`.
- Existing `docs`/assets stay untouched.

## Review Focus

- Opening a file with invalid UTF-8 or a huge size must not panic; show a message.
- Closing a dirty tab must not lose edits silently.
- Build/run must set `PATH` correctly or Qt DLLs will not load.
- A missing Makefile must trigger qmake before make.
- Project scan must skip `build`, `.git`, `.qtcreator`, `target`, `dist` and cap depth.

---

### Task 1: Settings, kit detection, dependencies

**Files:** `Cargo.toml`, `src/settings.rs`, `src/main.rs`

**Interfaces:**
- `Settings { kit: Option<Kit>, recents: Vec<RecentProject> }` with `load()`, `save()`.
- `Kit { name, qmake, make, qt_bin, make_bin }`.
- `detect_kits() -> Vec<Kit>`.
- `Settings::config_path() -> PathBuf`.

- [ ] Add `rfd`, `serde`, `serde_json` to `Cargo.toml`.
- [ ] Implement load/save with serde and `%APPDATA%\Frame\settings.json`.
- [ ] Implement `detect_kits()` scanning `D:\Qt`, `C:\Qt`, `%USERPROFILE%\Qt` for `*/bin/qmake.exe`, and `Tools/mingw*/bin/mingw32-make.exe`.
- [ ] Unit test settings JSON round-trip.
- [ ] `cargo test`.

### Task 2: Disk-backed project scan

**Files:** `src/model.rs`, `src/project.rs`

**Interfaces:**
- `Project::open(root: PathBuf) -> io::Result<Project>`.
- `FileNode { name, path, kind, expanded, children }`.
- `Project::rows() -> Vec<(usize, &FileNode)>`, `Project::toggle(path)`.
- `file_kind(path) -> FileKind`.
- `detect_build_dir`, `detect_run_target`, `detect_pro_file`.

- [ ] Replace the embedded demo `Project` with the disk model.
- [ ] Recursive scan with skip list + depth cap + text-file filter.
- [ ] Find `.pro`, build dir (`build/*/Makefile`), run target (`debug/*.exe`).
- [ ] Unit test scan on a temp fixture.
- [ ] `cargo test`.

### Task 3: Documents, save, dirty state

**Files:** `src/model.rs`, `src/app.rs`, `src/editor.rs`

**Interfaces:**
- `Document { path, title, kind, text, saved, dirty, caret_line }`.
- `FrameApp::open_file(path)`, `save_active() -> io::Result<()>`.
- `code_editor(...) -> bool` (changed).

- [ ] Load files as UTF-8; reject binary/too-large with a console message.
- [ ] Mark dirty on edit; `Ctrl+S` saves; tab shows a dot.
- [ ] Close-dirty modal with Save / Don't save / Cancel.
- [ ] `cargo build`.

### Task 4: Real UI

**Files:** `src/ui.rs`, `src/workspace.rs`, `src/app.rs`

- [ ] Start screen: recents from settings + «Открыть проект…» button (Ctrl+O).
- [ ] Sidebar: disk tree with expand/collapse and extension badges.
- [ ] Tabs/breadcrumb: drive from `documents` and project-relative paths.
- [ ] Status bar: build state, kit name, «Комплект», «Консоль» toggle.
- [ ] `cargo build`.

### Task 5: Build job and console

**Files:** `src/build.rs`, `src/app.rs`, `src/ui.rs`

**Interfaces:**
- `BuildJob::start(program, args, cwd, env_path) -> BuildJob`.
- `BuildJob::lines() -> Vec<String>`, `is_running()`.
- `build_plan(project, kit) -> (qmake?, make)`.

- [ ] Background thread streams stdout/stderr lines into an `Arc<Mutex<Vec<String>>>`.
- [ ] qmake when Makefile is missing, then `mingw32-make -jN`.
- [ ] Console bottom panel with mono text, clear button, auto-scroll.
- [ ] Status: «Сборка…» / «Сборка» / «Ошибка».
- [ ] `cargo build`.

### Task 6: Run / stop

**Files:** `src/app.rs`, `src/ui.rs`

- [ ] «Запустить» spawns the run target with kit `PATH`, keeps `Child`.
- [ ] «Стоп» kills the child; status reports it.
- [ ] Missing target → console message.
- [ ] `cargo build`.

### Task 7: Settings modal

**Files:** `src/ui.rs`, `src/app.rs`, `src/settings.rs`

- [ ] Modal with qmake/make/qt bin/make bin/build dir/run target fields.
- [ ] «Определить автоматически» fills from `detect_kits()`.
- [ ] Save persists settings and updates the current project.
- [ ] `cargo build`.

### Task 8: Verify on GNSS_Software

- [ ] `cargo test` and `cargo build`.
- [ ] Open `D:\Projects\GNSS_Software`, check tree.
- [ ] Edit/save `src/Core/main.cpp`.
- [ ] Build; expect «Сборка».
- [ ] Run `debug/CiR_gnss.exe`; expect running, then stop.
- [ ] Screenshots; commit.

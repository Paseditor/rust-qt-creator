# CMake Support Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Open, configure, build and run Qt CMake projects alongside qmake; clangd uses CMake's `compile_commands.json` when present.

**Architecture:** `Project` detects `CMakeLists.txt`, reads the project name, and finds the built exe recursively. `start_build` configures with `cmake -S/-B` (MinGW Makefiles, Qt prefix, `CMAKE_EXPORT_COMPILE_COMMANDS=ON`) and builds with `cmake --build`. clangd prefers the CMake compile database.

**Tech Stack:** Rust 2021, `eframe`/`egui` 0.38, external `cmake.exe`/Qt/MinGW. No new crates.

**Spec:** `docs/ROADMAP.md` (CMake support).

## Global Constraints

- Windows-only; no new dependencies in `Cargo.toml`.
- Existing UI style and Russian labels.
- Rust toolchain not on PATH: prefix commands with `$env:Path="$env:USERPROFILE\.cargo\bin;$env:Path"`.
- `cargo build` warning-free; `cargo test` passes after every task.
- One commit per task; prefixes `feat(cmake):`, `docs:`.
- qmake behavior must not regress; CMake is selected only when `project.cmake.is_some()` and no `.pro`.
- No destructive commands; build dir only.
- CMake build only for MinGW kits; if `cmake.exe` is missing, show a console message and stop.

## Review Focus

- Project with both `.pro` and `CMakeLists.txt`: qmake wins (existing behavior).
- Project with only `CMakeLists.txt`: name from `project(...)`, build dir detected/created, configure then build.
- Missing `cmake.exe` / missing Qt CMake config: clear message, no panic.
- Run target in `build/`, `build/Debug/`, or a nested CMake subdir: found.
- Existing `compile_commands.json` in the build dir: clangd uses it instead of regenerating.

---

### Task 1: Project detection and run target

**Files:**
- Modify: `src/project.rs`
- Test: unit tests in `src/project.rs`

**Interfaces:**
- `Project` gains `pub cmake: Option<PathBuf>`.
- `pub fn find_cmake(root: &Path) -> Option<PathBuf>`
- `pub fn target_from_cmake(cmake: &Path) -> Option<String>`
- `detect_run_target` searches recursively (depth ≤ 3) under `build_dir`, skipping `CMakeFiles`, preferring `<target>.exe`, then any `.exe` sorted by modified time.

- [ ] **Step 1: Failing tests**

```rust
#[test]
fn parses_cmake_project_name() {
    let dir = std::env::temp_dir().join(format!("frame-cmake-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("CMakeLists.txt");
    std::fs::write(&file, "cmake_minimum_required(VERSION 3.16)\nproject(MyApp LANGUAGES CXX)\n").unwrap();
    assert_eq!(target_from_cmake(&file).as_deref(), Some("MyApp"));
    assert_eq!(find_cmake(&dir), Some(file));
    let _ = std::fs::remove_dir_all(dir);
}
```

- [ ] **Step 2: RED**, then implement `find_cmake` (`root/CMakeLists.txt` is a file), `target_from_cmake` (case-insensitive `project(`, first token, strip quotes/parens), add `cmake` to `Project`, use it in `target_name`.
- [ ] **Step 3: Recursive `detect_run_target`**
  - Walk `build_dir` depth ≤ 3, skip dir names `CMakeFiles`, `.git`, `CMakeFiles`; collect `.exe`.
  - Prefer file name `<target>.exe`; else newest modified.
  - Keep existing qmake behavior as a fast path.
  - Add a temp-dir test: create `build/CMakeFiles/x.exe`, `build/Debug/App.exe`, assert detection prefers `App.exe` for target `App`.
- [ ] **Step 4: Gates + commit** `feat(cmake): detect cmake projects and run targets`.

---

### Task 2: CMake configure/build and clangd database

**Files:**
- Modify: `src/app.rs`, `src/lsp.rs`
- Test: unit test for `find_cmake_exe` / command flag helper in `src/app.rs` or `src/project.rs`

**Interfaces:**
- `pub fn find_cmake_exe() -> Option<PathBuf>` (PATH + `C:\Program Files\CMake\bin\cmake.exe`).
- `start_build` branches:
  1. `project.pro.is_some()` → existing qmake path (unchanged).
  2. `project.cmake.is_some()`:
     - if no `build_dir/CMakeCache.txt`, configure:
       `cmake -S <root> -B <build_dir> -G "MinGW Makefiles" -DCMAKE_BUILD_TYPE=Debug -DCMAKE_PREFIX_PATH=<qt root> -DCMAKE_C_COMPILER=<gcc> -DCMAKE_CXX_COMPILER=<g++> -DCMAKE_EXPORT_COMPILE_COMMANDS=ON`
       (gcc/g++ from `kit.make_bin`; Qt root = `kit.qt_bin.parent()`).
     - build: `cmake --build <build_dir> --parallel <jobs>`.
     - both with `PATH=env_with(...)`.
  3. else Makefile fallback (unchanged).
  - If cmake missing: message `"cmake не найден."`, return.
- `start_lsp`: if `build_dir/compile_commands.json` exists, pass `Some(build_dir)` as the compile dir; otherwise `prepare_compile_commands(...)`.
- Tests: temp dir with a `CMakeLists.txt`, `find_cmake_exe()` returns Some on this machine? Environment-dependent; skip. Instead test a pure `cmake_configure_args(root, build_dir, qt_root, gcc, gxx) -> Vec<String>` containing `-DCMAKE_EXPORT_COMPILE_COMMANDS=ON` and the generator.
- [ ] Gates + commit `feat(cmake): configure and build cmake projects`.

---

### Task 3: Docs and verification

**Files:** `README.md`, `docs/ROADMAP.md`

- [ ] Docs: CMake support, build flow, `CMAKE_EXPORT_COMPILE_COMMANDS`, limitations (MinGW Makefiles only, no presets/toolchains).
- [ ] Verify: create `%TEMP%\opencode\cmaketest` with a Qt5 `CMakeLists.txt` + `main.cpp`, open in Frame, press «Собрать», expect configure+build+exe; run manually. Capture console output. If the machine's MinGW toolchain cannot build, report that instead of claiming success.
- [ ] Commit `docs: cmake support`.

---

## Self-Review

- Spec coverage: detection, target name, build dir/exe, configure/build, clangd DB, docs/verification.
- Types consistent: `Project.cmake`, `find_cmake`, `target_from_cmake`, `find_cmake_exe`.
- Review Focus: dual-project, only CMake, missing cmake, nested exe, existing compile DB.
- No new crates; qmake unchanged; three commits.

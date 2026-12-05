# Frame Shell Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the Figma "Frame" shell — a lightweight Rust/egui IDE with a start screen that opens into a shared C++/QML/Widgets editor frame.

**Architecture:** Single eframe app. `FrameApp` owns screen/mode/project state; `theme` installs fonts and exact Figma colors; `ui` draws the shared chrome; `editor` draws the highlighted code view; `workspace` renders the three mode bodies.

**Tech Stack:** Rust 1.100, eframe/egui 0.38, egui_extras 0.38 (SVG), bundled IBM Plex Mono + Golos Text.

**Spec:** `docs/superpowers/specs/2026-12-06-frame-shell-design.md`

## Global Constraints

- Colors, radii, and spacing come from the spec token table; no new hues.
- UI copy stays Russian exactly as in the Figma mockups.
- No Qt runtime, no network at runtime.
- All icons are the downloaded SVGs in `assets/icons`; do not redraw them.
- Window inner size 1320×824, min 900×600.

## Review Focus

- Opening the project must show only the project name in the header, never "Frame".
- Switching C++/QML/Widgets must keep the same chrome and only replace the mode body.
- Syntax highlighting must not crash on empty lines, unknown extensions, or UTF-8.
- The start screen must remain usable if the recent-projects list is empty.
- Closing the last tab must not panic; the editor area shows an empty state.

---

### Task 1: Scaffold the app and theme

**Files:**
- Create: `Cargo.toml`
- Create: `src/main.rs`
- Create: `src/theme.rs`
- Create: `assets/fonts/*.ttf`, `assets/icons/*.svg` (already downloaded)

**Interfaces:**
- Produces: `theme::install(ctx: &egui::Context)` installs fonts and style.
- Produces: `theme` color constants `BG, TOP, RAIL, LINE, PANEL, FIELD, SELECT, TEXT, SUB, QUIET, DIM, AMBER, WHITE, BLACK, VIOLET, TEAL, GREEN`.
- Produces: `theme::mono(size: f32) -> FontId`, `theme::ui_font(size: f32) -> FontId`, `theme::mono_medium(size)`, `theme::mono_semibold(size)`, `theme::golos_medium(size)`.

- [ ] **Step 1: Create `Cargo.toml`**

```toml
[package]
name = "frame"
version = "0.1.0"
edition = "2021"

[dependencies]
eframe = "0.38"
egui_extras = { version = "0.38", features = ["image", "svg"] }
```

- [ ] **Step 2: Create `src/main.rs` with eframe bootstrap and empty App**

Native window 1320×824, call `theme::install(&cc.egui_ctx)`.

- [ ] **Step 3: Create `src/theme.rs`**

Install `FontDefinitions`:
- Proportional → `GolosText-Regular.ttf`
- Monospace → `IBMPlexMono-Regular.ttf`
- `FontFamily::Name("mono-medium")` → `IBMPlexMono-Medium.ttf`
- `FontFamily::Name("mono-semibold")` → `IBMPlexMono-SemiBold.ttf`
- `FontFamily::Name("golos-medium")` → `GolosText-Medium.ttf`

Set `Visuals` fills to the token colors, `window_corner_radius = 10`, widget radii 6.

- [ ] **Step 4: Build**

Run: `cargo build`
Expected: compiles; a blank window can launch.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml src assets docs
git commit -m "feat: scaffold Frame app and theme"
```

### Task 2: Model and demo project

**Files:**
- Create: `src/model.rs`
- Modify: `src/app.rs` (state)

**Interfaces:**
- Produces: `enum Mode { Cpp, Qml, Widgets }` with `label()`, `language()`.
- Produces: `struct FileNode { name: String, kind: FileKind, children: Vec<FileNode> }`.
- Produces: `struct Project { name, path, files, contents }` with `fn demo() -> Project`, `fn content(&self, path: &str) -> &str`.
- Produces: `struct Tab { path: String, title: String, kind: FileKind }`.
- Produces: `fn open_tab(&mut self, path: &str)` on `FrameApp`.

- [ ] **Step 1: Write failing tests in `src/model.rs`**

```rust
#[test]
fn demo_has_main_cpp() {
    let p = Project::demo();
    assert!(p.content("src/main.cpp").contains("QQmlApplicationEngine"));
}
```

- [ ] **Step 2: Run `cargo test` and confirm failure**

- [ ] **Step 3: Implement `model.rs` with demo tree and file contents**

Include `main.cpp` exactly as the mock, `Main.qml` from the mock, and short
plausible contents for the other files.

- [ ] **Step 4: Run `cargo test`**

- [ ] **Step 5: Commit**

```bash
git commit -am "feat: add project model and demo data"
```

### Task 3: Start screen

**Files:**
- Create: `src/app.rs` (start branch)
- Modify: `src/theme.rs` (start-screen helpers if needed)

**Interfaces:**
- Produces: `FrameApp::start_screen(&mut self, ui: &mut egui::Ui)`.
- Consumes: `theme` tokens, `theme::mono_semibold`.

- [ ] **Step 1: Draw header 52px with "Frame"**

- [ ] **Step 2: Draw centered 480px list with heading and project card**

Card = panel fill, line border, 6px radius, 60px height; name mono-medium 14,
path mono 12 quiet, "Открыть" golos-medium 12 amber.

- [ ] **Step 3: Wire click → `open_project()`**

Sets `screen = Screen::Project`, `mode = Mode::Cpp`, demo project, opens
`src/main.cpp`.

- [ ] **Step 4: Build and run**

Run: `cargo build`
Expected: compiles.

- [ ] **Step 5: Commit**

```bash
git commit -am "feat: add start screen"
```

### Task 4: Shared project shell

**Files:**
- Create: `src/ui.rs`
- Modify: `src/app.rs`

**Interfaces:**
- Produces: `ui::header(app, ui)`, `ui::status_bar(app, ui)`, `ui::sidebar(app, ui)`,
  `ui::tabs(app, ui)`, `ui::breadcrumb(app, ui)`.
- Consumes: `theme`, `model`.

- [ ] **Step 1: Header with project name, mode switch, actions**

- [ ] **Step 2: Sidebar with file tree, selected row, config footer**

- [ ] **Step 3: Tabs + breadcrumb + status bar**

- [ ] **Step 4: Build**

- [ ] **Step 5: Commit**

```bash
git commit -am "feat: add shared IDE shell"
```

### Task 5: Code editor and highlighter

**Files:**
- Create: `src/editor.rs`
- Modify: `src/workspace.rs` (C++ body)

**Interfaces:**
- Produces: `enum Lang { Cpp, Qml, Other }`.
- Produces: `fn highlight(text: &str, lang: Lang, base: Color32) -> LayoutJob`.
- Produces: `fn code_editor(ui, text: &mut String, lang: Lang, caret_line: usize)`.

- [ ] **Step 1: Test the tokenizer**

```rust
#[test]
fn cpp_preprocessor_and_string() {
    let job = highlight("#include \"x.h\"", Lang::Cpp, theme::TEXT);
    assert!(job.sections.len() >= 2);
}
```

- [ ] **Step 2: Implement line-number gutter, active-line highlight, editable TextEdit with layouter**

- [ ] **Step 3: `cargo test` + `cargo build`**

- [ ] **Step 4: Commit**

```bash
git commit -am "feat: add highlighted code editor"
```

### Task 6: QML and Widgets mode bodies

**Files:**
- Modify: `src/workspace.rs`

**Interfaces:**
- Produces: `fn qml_body(ui, app)`, `fn widgets_body(ui, app)`.

- [ ] **Step 1: QML split: code editor left, preview card right (GNSS Console data)**
- [ ] **Step 2: Widgets: form canvas with the "Подключение приёмника" dialog and right Objects/Properties panel**
- [ ] **Step 3: Build**

- [ ] **Step 4: Commit**

```bash
git commit -am "feat: add QML preview and Widgets designer"
```

### Task 7: Visual verification

- [ ] **Step 1: Run the app and screenshot the start screen**
- [ ] **Step 2: Open the project, screenshot C++/QML/Widgets**
- [ ] **Step 3: Compare against Figma frames; fix spacing/colors**
- [ ] **Step 4: `cargo test` and commit**

```bash
git commit -am "chore: verify Frame shell against mockups"
```

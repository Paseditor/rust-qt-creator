use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::build::{BuildJob, PreviewJob};
use crate::debug::{self, DebugState, DebugStep};
use crate::designer::{self, Hit, LayoutKind, UiDesigner, WidgetKind};
use crate::editor;
use crate::git::{self, GitEntry};
use crate::lsp::{self, Diagnostic, LspClient};
use crate::model::{Document, FileKind, Mode};
use crate::project::{self, FileNode, Project};
use crate::quickopen::{self, QuickItem, QuickMode, QuickOpenState};
use crate::search::{SearchHit, SearchJob};
use crate::settings::{self, Kit, ProjectSettings, Settings};
use crate::win32;
use crate::{ui, workspace};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Start,
    Project,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BuildState {
    Idle,
    Building,
    Success,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConsoleTab {
    Build,
    Problems,
    Errors,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DesignerView {
    Designer,
    Xml,
}

#[derive(Clone)]
pub enum DesignerGesture {
    Move {
        path: Vec<usize>,
        start: egui::Pos2,
        geometry: (i32, i32, i32, i32),
        scale: f32,
    },
    Resize {
        path: Vec<usize>,
        handle: usize,
        start: egui::Pos2,
        geometry: (i32, i32, i32, i32),
        scale: f32,
    },
}

impl BuildState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle | Self::Success => "Сборка",
            Self::Building => "Сборка…",
            Self::Failed => "Ошибка",
        }
    }
}

/// One diagnostic parsed from GCC/MinGW build output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildProblem {
    pub path: PathBuf,
    pub line: usize,
    pub column: usize,
    pub error: bool,
    pub message: String,
}

#[derive(Clone, Default)]
pub struct SettingsForm {
    pub qmake: String,
    pub make: String,
    pub qt_bin: String,
    pub make_bin: String,
    pub build_dir: String,
    pub run_target: String,
}

impl SettingsForm {
    pub fn from_kit(kit: Option<&Kit>, project: Option<&Project>) -> Self {
        let mut form = Self::default();
        if let Some(kit) = kit {
            form.qmake = kit.qmake.display().to_string();
            form.make = kit.make.display().to_string();
            form.qt_bin = kit.qt_bin.display().to_string();
            form.make_bin = kit.make_bin.display().to_string();
        }
        if let Some(project) = project {
            form.build_dir = project.relative(&project.build_dir);
            form.run_target = project
                .run_target
                .as_ref()
                .map(|p| project.relative(p))
                .unwrap_or_default();
        }
        form
    }
}

pub struct FrameApp {
    pub screen: Screen,
    pub mode: Mode,
    pub project: Option<Project>,
    pub documents: Vec<Document>,
    pub active_doc: usize,
    pub settings: Settings,
    pub kits: Vec<Kit>,
    pub settings_form: SettingsForm,
    pub settings_open: bool,
    pub close_request: Option<usize>,
    pub console: Vec<String>,
    pub console_visible: bool,
    pub console_tab: ConsoleTab,
    pub build_problems: Vec<BuildProblem>,
    pub build_state: BuildState,
    pub build_job: Option<BuildJob>,
    pub run_child: Option<Child>,
    pub preview: Option<PreviewJob>,
    pub preview_visible: bool,
    pub preview_expanded: bool,
    pub preview_rect: Option<egui::Rect>,
    preview_embed: Option<PreviewEmbed>,
    preview_target: Option<String>,
    pending_embed: Option<PendingEmbed>,
    pub designer: Option<UiDesigner>,
    pub designer_view: DesignerView,
    pub designer_error: Option<String>,
    pub designer_hits: Vec<Hit>,
    pub designer_drag: Option<WidgetKind>,
    pub designer_zoom: f32,
    pub designer_pan: egui::Vec2,
    pub designer_snap: bool,
    pub designer_preview: bool,
    pub designer_gesture: Option<DesignerGesture>,
    pub designer_gesture_geom: Option<(i32, i32, i32, i32)>,
    pub lsp: Option<LspClient>,
    pub find_open: bool,
    pub find_query: String,
    pub find_replace: String,
    pub find_matches: Vec<FindMatch>,
    pub find_index: usize,
    find_focus: bool,
    pub search_open: bool,
    pub search_query: String,
    pub search_results: Vec<SearchHit>,
    pub search_status: Option<String>,
    pub search_job: Option<SearchJob>,
    search_focus: bool,
    pub quick_open: Option<QuickOpenState>,
    quick_focus: bool,
    quick_sent: String,
    pub completion_items: Vec<lsp::CompletionItem>,
    pub completion_open: bool,
    pub completion_index: usize,
    pub completion_pos: Option<egui::Pos2>,
    completion_anchor: Option<usize>,
    completion_path: Option<PathBuf>,
    completion_pending: bool,
    last_caret_index: Option<usize>,
    last_caret_screen: Option<egui::Pos2>,
    pub debug: Option<debug::GdbSession>,
    pub debug_visible: bool,
    pub debug_frames: Vec<debug::Frame>,
    pub breakpoints: Vec<(PathBuf, usize)>,
    debug_output_seen: usize,
    pub debug_variables: Vec<debug::Variable>,
    pub watch_expr: String,
    pub watch_result: Option<String>,
    pub start_error: Option<String>,
    pub hover_text: Option<(String, egui::Pos2)>,
    hover_cell: Option<(String, usize, usize, egui::Pos2, Instant)>,
    hover_sent: Option<(String, usize, usize)>,
    pub git_open: bool,
    pub git_repo: Option<PathBuf>,
    pub git_branch: Option<String>,
    pub git_entries: Vec<GitEntry>,
    pub git_selected: Option<usize>,
    pub git_diff: String,
    pub git_message: String,
    pub git_error: Option<String>,
}

struct PreviewEmbed {
    container: isize,
    app: isize,
}

struct PendingEmbed {
    target: String,
    deadline: Instant,
}

impl FrameApp {
    pub fn new() -> Self {
        let mut settings = Settings::load();
        let kits = settings::detect_kits();
        if settings.kit.is_none() {
            settings.kit = settings::default_kit(&kits);
        }
        if settings.recents.is_empty() {
            let demo = PathBuf::from(r"D:\Projects\GNSS_Software");
            if demo.is_dir() {
                settings.push_recent("GNSS_Software", &demo);
                let _ = settings.save();
            }
        }

        let mut app = Self {
            screen: Screen::Start,
            mode: Mode::Cpp,
            project: None,
            documents: Vec::new(),
            active_doc: 0,
            settings,
            kits,
            settings_form: SettingsForm::default(),
            settings_open: false,
            close_request: None,
            console: Vec::new(),
            console_visible: false,
            console_tab: ConsoleTab::Build,
            build_problems: Vec::new(),
            build_state: BuildState::Idle,
            build_job: None,
            run_child: None,
            preview: None,
            preview_visible: true,
            preview_expanded: false,
            preview_rect: None,
            preview_embed: None,
            preview_target: None,
            pending_embed: None,
            designer: None,
            designer_view: DesignerView::Designer,
            designer_error: None,
            designer_hits: Vec::new(),
            designer_drag: None,
            designer_zoom: 0.0,
            designer_pan: egui::Vec2::ZERO,
            designer_snap: true,
            designer_preview: false,
            designer_gesture: None,
            designer_gesture_geom: None,
            lsp: None,
            find_open: false,
            find_query: String::new(),
            find_replace: String::new(),
            find_matches: Vec::new(),
            find_index: 0,
            find_focus: false,
            search_open: false,
            search_query: String::new(),
            search_results: Vec::new(),
            search_status: None,
            search_job: None,
            search_focus: false,
            quick_open: None,
            quick_focus: false,
            quick_sent: String::new(),
            completion_items: Vec::new(),
            completion_open: false,
            completion_index: 0,
            completion_pos: None,
            completion_anchor: None,
            completion_path: None,
            completion_pending: false,
            last_caret_index: None,
            last_caret_screen: None,
            debug: None,
            debug_visible: false,
            debug_frames: Vec::new(),
            breakpoints: Vec::new(),
            debug_output_seen: 0,
            debug_variables: Vec::new(),
            watch_expr: String::new(),
            watch_result: None,
            start_error: None,
            hover_text: None,
            hover_cell: None,
            hover_sent: None,
            git_open: false,
            git_repo: None,
            git_branch: None,
            git_entries: Vec::new(),
            git_selected: None,
            git_diff: String::new(),
            git_message: String::new(),
            git_error: None,
        };

        if let Ok(value) = std::env::var("FRAME_OPEN_PROJECT") {
            let path = if value == "1" {
                app.settings.recents.first().map(|r| r.path.clone())
            } else {
                Some(PathBuf::from(value))
            };
            if let Some(path) = path {
                app.open_project(path);
            }
        }
        if let Ok(value) = std::env::var("FRAME_MODE") {
            match value.as_str() {
                "qml" => app.set_mode(Mode::Qml),
                "widgets" => app.set_mode(Mode::Widgets),
                _ => {}
            }
        }
        app
    }

    pub fn open_project(&mut self, root: PathBuf) {
        self.stop_run();
        self.stop_preview();
        self.stop_debug();
        self.stop_lsp();
        self.build_job = None;
        self.close_find();
        self.close_quick();
        self.stop_project_search();
        match Project::open(root.clone()) {
            Ok(mut project) => {
                let saved = self.settings.project_settings(&project.root);
                if let Some(build_dir) = saved.build_dir {
                    project.build_dir = build_dir;
                }
                if let Some(run_target) = saved.run_target {
                    project.run_target = Some(run_target);
                }

                self.settings.push_recent(&project.name, &project.root);
                self.settings_form =
                    SettingsForm::from_kit(self.settings.kit.as_ref(), Some(&project));
                let _ = self.settings.save();

                self.project = Some(project);
                self.breakpoints.clear();
                self.debug_frames.clear();
                self.debug_output_seen = 0;
                self.documents.clear();
                self.active_doc = 0;
                self.mode = Mode::Cpp;
                self.screen = Screen::Project;
                self.console.clear();
                self.console_visible = false;
                self.build_problems.clear();
                self.build_state = BuildState::Idle;
                self.start_error = None;
                self.git_repo = self.project.as_ref().and_then(|p| git::repo_root(&p.root));
                self.git_branch = None;
                self.git_entries.clear();
                self.git_selected = None;
                self.git_diff.clear();
                self.git_message.clear();
                self.git_error = None;
                self.refresh_git();
                self.open_initial_file();
                self.start_lsp();
            }
            Err(err) => {
                self.start_error = Some(format!(
                    "Не удалось открыть проект {}: {err}",
                    root.display()
                ));
            }
        }
    }

    fn open_initial_file(&mut self) {
        let Some(project) = &self.project else {
            return;
        };
        let preferred = [
            "src/Core/main.cpp",
            "src/main.cpp",
            "main.cpp",
            "Forms/main.qml",
            "qml/Main.qml",
            "main.qml",
        ];
        for rel in preferred {
            let path = project.root.join(rel);
            if path.is_file() {
                self.open_file(path);
                return;
            }
        }
        if let Some(path) = first_file(project, Mode::Cpp) {
            self.open_file(path);
        }
    }

    pub fn open_file(&mut self, path: PathBuf) {
        self.close_completion();
        if let Some(project) = &mut self.project {
            project.expand_to(&path);
        }
        if let Some(index) = self.documents.iter().position(|d| d.path == path) {
            self.active_doc = index;
            self.mode = self.documents[index].kind.mode();
            return;
        }
        let too_large = fs::metadata(&path)
            .map(|m| m.len() > 4 * 1024 * 1024)
            .unwrap_or(false);
        if too_large {
            self.message(format!(
                "Файл слишком большой для редактора: {}",
                path.display()
            ));
            return;
        }
        match fs::read_to_string(&path) {
            Ok(text) => {
                let doc = Document::new(path, text);
                self.mode = doc.kind.mode();
                self.documents.push(doc);
                self.active_doc = self.documents.len() - 1;
                self.start_error = None;
            }
            Err(err) => self.message(format!(
                "Не удалось открыть {}: {err}",
                path.display()
            )),
        }
    }

    pub fn save_active(&mut self) {
        let index = self.active_doc;
        if let Err(err) = self.save_doc(index) {
            let path = self
                .documents
                .get(index)
                .map(|d| d.path.display().to_string())
                .unwrap_or_default();
            self.message(format!("Не удалось сохранить {path}: {err}"));
        }
    }

    fn save_doc(&mut self, index: usize) -> io::Result<()> {
        let Some(doc) = self.documents.get_mut(index) else {
            return Ok(());
        };
        fs::write(&doc.path, &doc.text)?;
        doc.mark_saved();
        Ok(())
    }

    pub fn close_doc(&mut self, index: usize) {
        if index >= self.documents.len() {
            return;
        }
        if self.documents[index].dirty {
            self.close_request = Some(index);
        } else {
            self.remove_doc(index);
        }
    }

    pub fn remove_doc(&mut self, index: usize) {
        if index >= self.documents.len() {
            return;
        }
        self.close_completion();
        self.close_find();
        let path = self.documents[index].path.clone();
        if let Some(lsp) = &mut self.lsp {
            lsp.close_document(&path);
        }
        self.documents.remove(index);
        if self.active_doc > index {
            self.active_doc -= 1;
        }
        if self.active_doc >= self.documents.len() {
            self.active_doc = self.documents.len().saturating_sub(1);
        }
    }

    pub fn confirm_close(&mut self, save: bool) {
        let Some(index) = self.close_request else {
            return;
        };
        if save {
            if let Err(err) = self.save_doc(index) {
                self.message(format!("Не удалось сохранить файл: {err}"));
                return;
            }
        }
        self.remove_doc(index);
        self.close_request = None;
    }

    pub fn cancel_close(&mut self) {
        self.close_request = None;
    }

    pub fn toggle_folder(&mut self, path: &Path) {
        if let Some(project) = &mut self.project {
            project.toggle(path);
        }
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.close_completion();
        self.close_find();
        self.mode = mode;
        if let Some(index) = self
            .documents
            .iter()
            .position(|doc| doc.kind.mode() == mode)
        {
            self.active_doc = index;
            return;
        }
        if let Some(path) = self
            .project
            .as_ref()
            .and_then(|project| preferred_file(project, mode))
        {
            self.open_file(path);
        }
    }

    pub fn ensure_designer(&mut self) {
        let Some(doc) = self.documents.get(self.active_doc) else {
            self.designer = None;
            self.designer_error = None;
            return;
        };
        if doc.kind != FileKind::Ui {
            self.designer = None;
            self.designer_error = None;
            return;
        }
        let path = doc.path.clone();
        let source = doc.text.clone();
        if self
            .designer
            .as_ref()
            .map(|designer| designer.path == path && designer.source == source)
            .unwrap_or(false)
        {
            return;
        }
        let selected = self
            .designer
            .as_ref()
            .and_then(|designer| designer.selected.clone());
        match UiDesigner::parse(path, source) {
            Ok(mut parsed) => {
                parsed.selected = selected;
                self.designer = Some(parsed);
                self.designer_error = None;
            }
            Err(err) => {
                self.designer = None;
                self.designer_error = Some(err);
                self.designer_view = DesignerView::Xml;
            }
        }
    }

    pub fn designer_select(&mut self, path: Vec<usize>) {
        if let Some(designer) = &mut self.designer {
            designer.selected = Some(path);
        }
    }

    pub fn designer_set_geometry(
        &mut self,
        path: Vec<usize>,
        geometry: (i32, i32, i32, i32),
    ) {
        let value = format!(
            "{},{},{},{}",
            geometry.0, geometry.1, geometry.2, geometry.3
        );
        self.with_designer_edit(|designer| {
            designer::set_property(&mut designer.root, &path, "geometry", &value)
        });
    }

    pub fn designer_set_layout(&mut self, kind: Option<LayoutKind>) {
        let selected = self.designer.as_ref().and_then(|d| d.selected.clone());
        let Some(path) = selected else {
            return;
        };
        self.with_designer_edit(|designer| {
            designer::set_layout(&mut designer.root, &path, kind)
        });
    }

    pub fn designer_add_tab_page(&mut self) {
        let selected = self.designer.as_ref().and_then(|d| d.selected.clone());
        let Some(path) = selected else {
            return;
        };
        self.with_designer_edit(|designer| {
            let new_path = designer::add_tab_page(&mut designer.root, &path);
            if let Some(path) = new_path {
                designer.selected = Some(path);
                true
            } else {
                false
            }
        });
    }

    pub fn designer_move_widget(&mut self, direction: i8) {
        let selected = self.designer.as_ref().and_then(|d| d.selected.clone());
        let Some(path) = selected else {
            return;
        };
        self.with_designer_edit(|designer| {
            let new_path = designer::move_widget(&mut designer.root, &path, direction);
            if let Some(path) = new_path {
                designer.selected = Some(path);
                true
            } else {
                false
            }
        });
    }

    pub fn designer_toggle_view(&mut self) {
        self.designer_gesture = None;
        self.designer_gesture_geom = None;
        self.designer_view = match self.designer_view {
            DesignerView::Designer => DesignerView::Xml,
            DesignerView::Xml => DesignerView::Designer,
        };
        if self.designer_view == DesignerView::Designer {
            self.ensure_designer();
        }
    }

    fn with_designer_edit<F>(&mut self, edit: F)
    where
        F: FnOnce(&mut UiDesigner) -> bool,
    {
        let changed = {
            let Some(designer) = &mut self.designer else {
                return;
            };
            let snapshot = designer.serialize();
            let changed = edit(designer);
            if changed {
                designer.undo.push(snapshot);
                if designer.undo.len() > 100 {
                    designer.undo.remove(0);
                }
                designer.redo.clear();
            }
            changed
        };
        if changed {
            self.refresh_designer();
        }
    }

    pub fn designer_set_property(&mut self, name: &str, value: &str) {
        let selected = self.designer.as_ref().and_then(|d| d.selected.clone());
        let Some(path) = selected else {
            return;
        };
        self.with_designer_edit(|designer| {
            designer::set_property(&mut designer.root, &path, name, value)
        });
    }

    pub fn designer_rename(&mut self, name: &str) {
        if name.trim().is_empty() {
            return;
        }
        let selected = self.designer.as_ref().and_then(|d| d.selected.clone());
        let Some(path) = selected else {
            return;
        };
        self.with_designer_edit(|designer| {
            designer::rename_widget(&mut designer.root, &path, name)
        });
    }

    pub fn designer_delete(&mut self) {
        let selected = self.designer.as_ref().and_then(|d| d.selected.clone());
        let Some(path) = selected else {
            return;
        };
        self.with_designer_edit(|designer| {
            let changed = designer::delete_widget(&mut designer.root, &path);
            if changed {
                designer.selected = None;
            }
            changed
        });
    }

    pub fn designer_duplicate(&mut self) {
        let selected = self.designer.as_ref().and_then(|d| d.selected.clone());
        let Some(path) = selected else {
            return;
        };
        self.with_designer_edit(|designer| {
            let new_path = designer::duplicate_widget(&mut designer.root, &path);
            if let Some(new_path) = new_path {
                designer.selected = Some(new_path);
                true
            } else {
                false
            }
        });
    }

    pub fn designer_add(&mut self, kind: WidgetKind) {
        let (parent, layout) = {
            let Some(designer) = &self.designer else {
                return;
            };
            match designer.selected() {
                Some(node) if node.is_layout => {
                    (node.path.clone(), Some(node.path.clone()))
                }
                Some(node) => {
                    if let Some(layout) = &node.layout_path {
                        (node.path.clone(), Some(layout.clone()))
                    } else if matches!(
                        node.class.as_str(),
                        "QWidget"
                            | "QGroupBox"
                            | "QFrame"
                            | "QDialog"
                            | "QWizardPage"
                    ) {
                        (node.path.clone(), None)
                    } else {
                        (designer.form.path.clone(), designer.form.layout_path.clone())
                    }
                }
                None => (designer.form.path.clone(), designer.form.layout_path.clone()),
            }
        };
        self.with_designer_edit(|designer| {
            let new_path = designer::add_widget(
                &mut designer.root,
                &parent,
                layout.as_deref(),
                kind,
                None,
            );
            if let Some(path) = new_path {
                designer.selected = Some(path);
                true
            } else {
                false
            }
        });
    }

    pub fn designer_drop(&mut self, kind: WidgetKind, pos: egui::Pos2) {
        self.designer_drag = None;
        let hit = self
            .designer_hits
            .iter()
            .rev()
            .find(|hit| hit.rect.contains(pos))
            .map(|hit| hit.path.clone());
        if let Some(path) = hit {
            self.designer_select(path);
        }
        self.designer_add(kind);
    }

    pub fn designer_undo(&mut self) {
        let Some(mut designer) = self.designer.take() else {
            return;
        };
        let Some(previous) = designer.undo.pop() else {
            self.designer = Some(designer);
            return;
        };
        let current = designer.serialize();
        designer.redo.push(current);
        match UiDesigner::parse(designer.path.clone(), previous) {
            Ok(mut parsed) => {
                parsed.selected = designer.selected.clone();
                parsed.undo = std::mem::take(&mut designer.undo);
                parsed.redo = std::mem::take(&mut designer.redo);
                self.apply_designer_snapshot(parsed);
            }
            Err(err) => {
                self.designer = Some(designer);
                self.designer_error = Some(err);
            }
        }
    }

    pub fn designer_redo(&mut self) {
        let Some(mut designer) = self.designer.take() else {
            return;
        };
        let Some(next) = designer.redo.pop() else {
            self.designer = Some(designer);
            return;
        };
        let current = designer.serialize();
        designer.undo.push(current);
        match UiDesigner::parse(designer.path.clone(), next) {
            Ok(mut parsed) => {
                parsed.selected = designer.selected.clone();
                parsed.undo = std::mem::take(&mut designer.undo);
                parsed.redo = std::mem::take(&mut designer.redo);
                self.apply_designer_snapshot(parsed);
            }
            Err(err) => {
                self.designer = Some(designer);
                self.designer_error = Some(err);
            }
        }
    }

    fn apply_designer_snapshot(&mut self, parsed: UiDesigner) {
        let xml = parsed.source.clone();
        self.designer = Some(parsed);
        self.designer_error = None;
        self.designer_view = DesignerView::Designer;
        if let Some(doc) = self.documents.get_mut(self.active_doc) {
            doc.text = xml;
            doc.dirty = true;
        }
    }

    fn refresh_designer(&mut self) {
        let Some(mut designer) = self.designer.take() else {
            return;
        };
        let path = designer.path.clone();
        let xml = designer.serialize();
        let selected = designer.selected.clone();
        let undo = std::mem::take(&mut designer.undo);
        let redo = std::mem::take(&mut designer.redo);
        match UiDesigner::parse(path, xml.clone()) {
            Ok(mut parsed) => {
                parsed.selected = selected;
                parsed.undo = undo;
                parsed.redo = redo;
                self.designer = Some(parsed);
                self.designer_error = None;
            }
            Err(err) => {
                self.designer = Some(designer);
                self.designer_error = Some(err);
                self.designer_view = DesignerView::Xml;
                return;
            }
        }
        if let Some(doc) = self.documents.get_mut(self.active_doc) {
            doc.text = xml.clone();
            doc.dirty = true;
        }
        if let Some(designer) = &mut self.designer {
            designer.source = xml;
        }
    }

    pub fn pick_project(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Открыть проект")
            .pick_folder()
        {
            self.open_project(dir);
        }
    }

    pub fn message(&mut self, text: String) {
        if self.screen == Screen::Project {
            self.console.push(text);
            self.console_visible = true;
        } else {
            self.start_error = Some(text);
        }
    }

    pub fn clear_console(&mut self) {
        self.console.clear();
    }

    pub fn start_build(&mut self) {
        if self.build_job.is_some() {
            self.message("Сборка уже идёт.".to_owned());
            return;
        }
        self.stop_preview();
        self.stop_run();
        let Some(project) = &self.project else {
            return;
        };
        let Some(kit) = &self.settings.kit else {
            self.message("Не выбран комплект Qt. Откройте «Комплект».".to_owned());
            return;
        };
        if !project.build_dir.exists() {
            if let Err(err) = fs::create_dir_all(&project.build_dir) {
                self.message(format!("Не удалось создать папку сборки: {err}"));
                return;
            }
        }
        let makefile = project.build_dir.join("Makefile");
        if project.pro.is_none() && project.cmake.is_none() && !makefile.is_file() {
            self.message("В проекте нет .pro или Makefile.".to_owned());
            return;
        }

        let path_env = env_with(&kit.qt_bin, &kit.make_bin);
        let jobs = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let mut commands = Vec::new();
        if project.pro.is_none() && project.cmake.is_some() {
            let Some(cmake) = find_cmake_exe() else {
                self.message("cmake не найден.".to_owned());
                return;
            };
            if !project.build_dir.join("CMakeCache.txt").is_file() {
                let qt_root = kit
                    .qt_bin
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| kit.qt_bin.clone());
                let mut configure = Command::new(&cmake);
                configure
                    .args(cmake_configure_args(
                        &project.root,
                        &project.build_dir,
                        &qt_root,
                        &kit.make_bin.join("gcc.exe"),
                        &kit.make_bin.join("g++.exe"),
                    ))
                    .env("PATH", &path_env);
                commands.push(configure);
            }
            let mut build = Command::new(&cmake);
            build
                .current_dir(&project.build_dir)
                .arg("--build")
                .arg(&project.build_dir)
                .arg("--parallel")
                .arg(jobs.to_string())
                .env("PATH", &path_env);
            commands.push(build);
        } else {
            if !makefile.is_file() {
                if let Some(pro) = &project.pro {
                    let mut qmake = Command::new(&kit.qmake);
                    qmake
                        .current_dir(&project.build_dir)
                        .arg("-o")
                        .arg("Makefile")
                        .arg(pro)
                        .args(["-spec", "win32-g++", "CONFIG+=debug", "CONFIG+=qml_debug"])
                        .env("PATH", &path_env);
                    commands.push(qmake);
                }
            }
            let mut make = Command::new(&kit.make);
            make.current_dir(&project.build_dir)
                .arg(format!("-j{jobs}"))
                .env("PATH", &path_env);
            commands.push(make);
        }

        self.console.clear();
        self.console_visible = true;
        self.console_tab = ConsoleTab::Build;
        self.build_problems.clear();
        self.build_state = BuildState::Building;
        self.build_job = Some(BuildJob::start(commands));
    }

    pub fn start_run(&mut self) {
        if self.run_child.is_some() {
            self.message("Программа уже запущена.".to_owned());
            return;
        }
        self.stop_preview();
        let Some(project) = &self.project else {
            return;
        };
        let target = project
            .run_target
            .clone()
            .or_else(|| project::detect_run_target(&project.build_dir, &project.target_name()));
        let Some(target) = target else {
            self.message("Не найден exe. Соберите проект.".to_owned());
            return;
        };
        let Some(kit) = &self.settings.kit else {
            self.message("Не выбран комплект Qt.".to_owned());
            return;
        };
        let path_env = env_with(&kit.qt_bin, &kit.make_bin);
        let dir = target.parent().map(Path::to_path_buf).unwrap_or_default();
        let display = project.relative(&target);
        match Command::new(&target)
            .current_dir(dir)
            .env("PATH", path_env)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => {
                self.run_child = Some(child);
                self.console.push(format!("Запуск: {display}"));
                self.console_visible = true;
            }
            Err(err) => self.message(format!("Не удалось запустить {display}: {err}")),
        }
    }

    pub fn stop_run(&mut self) {
        if let Some(mut child) = self.run_child.take() {
            let _ = child.kill();
            let _ = child.wait();
            self.message("Процесс остановлен.".to_owned());
        }
    }

    pub fn start_debug(&mut self) {
        if self.debug_active() {
            self.debug_continue();
            return;
        }
        if self
            .debug
            .as_ref()
            .map(|session| session.state == DebugState::Exited)
            .unwrap_or(false)
        {
            self.debug = None;
        }
        self.debug_frames.clear();
        self.debug_output_seen = 0;
        self.stop_preview();
        self.stop_run();
        let Some(project) = &self.project else {
            return;
        };
        let target = project
            .run_target
            .clone()
            .or_else(|| project::detect_run_target(&project.build_dir, &project.target_name()));
        let Some(target) = target else {
            self.message("Не найден exe. Соберите проект.".to_owned());
            return;
        };
        let Some(kit) = &self.settings.kit else {
            self.message("Не выбран комплект Qt.".to_owned());
            return;
        };
        let path_env = env_with(&kit.qt_bin, &kit.make_bin);
        let Some(gdb) = debug::find_gdb(Some(kit.make_bin.as_path())) else {
            self.message("gdb не найден.".to_owned());
            return;
        };

        let dir = target.parent().map(Path::to_path_buf).unwrap_or_default();
        match debug::GdbSession::start(gdb, target, dir, Some(path_env)) {
            Ok(mut session) => {
                self.debug_visible = true;
                self.console.clear();
                self.console_visible = true;
                for (path, line) in self.breakpoints.clone() {
                    session.insert_breakpoint(&path, line);
                }
                session.run();
                self.debug = Some(session);
            }
            Err(err) => self.message(format!("gdb: {err}")),
        }
    }

    pub fn stop_debug(&mut self) {
        if let Some(mut session) = self.debug.take() {
            session.stop();
            self.message("Отладка остановлена.".to_owned());
        }
        self.debug_frames.clear();
        self.debug_variables.clear();
        self.watch_expr.clear();
        self.watch_result = None;
    }

    pub fn debug_active(&self) -> bool {
        self.debug
            .as_ref()
            .map(|session| session.is_running() || session.state == DebugState::Paused)
            .unwrap_or(false)
    }

    pub fn debug_continue(&mut self) {
        if let Some(session) = &mut self.debug {
            session.continue_();
        }
    }

    pub fn debug_pause(&mut self) {
        if let Some(session) = &mut self.debug {
            session.pause();
        }
    }

    pub fn debug_step(&mut self, step: DebugStep) {
        if let Some(session) = &mut self.debug {
            session.step(step);
        }
    }

    pub fn debug_state(&self) -> Option<DebugState> {
        self.debug.as_ref().map(|session| session.state)
    }

    pub fn debug_frames(&self) -> &[debug::Frame] {
        &self.debug_frames
    }

    /// Evaluates the watch expression against the paused session; the
    /// answer (or `Ошибка: …`) arrives via `poll` and is mirrored into
    /// `watch_result` by `drain_debug`.
    pub fn debug_evaluate(&mut self) {
        let expression = self.watch_expr.trim().to_owned();
        if expression.is_empty() {
            self.watch_result = None;
            return;
        }
        let Some(session) = &mut self.debug else {
            return;
        };
        if session.state != DebugState::Paused {
            return;
        }
        session.evaluate(&expression);
        self.watch_result = None;
    }

    pub fn toggle_breakpoint(&mut self, line: usize) {
        let Some(doc) = self.documents.get(self.active_doc) else {
            return;
        };
        if !matches!(doc.kind, FileKind::Cpp | FileKind::Header) {
            return;
        }
        let path = doc.path.clone();
        let key = lsp::path_key(&path);
        if self.breakpoints_for(&path).contains(&line) {
            self.breakpoints.retain(|(saved, saved_line)| {
                !(*saved_line == line && lsp::path_key(saved) == key)
            });
            if let Some(session) = &mut self.debug {
                if let Some(bp) = session
                    .breakpoints
                    .iter()
                    .find(|bp| bp.line == line && lsp::path_key(&bp.file) == key)
                {
                    let number = bp.number;
                    session.delete_breakpoint(number);
                }
            }
        } else {
            self.breakpoints.push((path.clone(), line));
            if let Some(session) = &mut self.debug {
                session.insert_breakpoint(&path, line);
            }
        }
    }

    pub fn breakpoints_for(&self, path: &Path) -> Vec<usize> {
        let key = lsp::path_key(path);
        self.breakpoints
            .iter()
            .filter(|(saved, _)| lsp::path_key(saved) == key)
            .map(|(_, line)| *line)
            .collect()
    }

    pub fn debug_goto_frame(&mut self, frame: &debug::Frame) {
        let Some(file) = &frame.file else {
            return;
        };
        self.open_file(file.clone());
        let Some(line) = frame.line else {
            return;
        };
        let key = lsp::path_key(file);
        if let Some(doc) = self.documents.get_mut(self.active_doc) {
            if lsp::path_key(&doc.path) == key {
                doc.goto_line = Some(line);
            }
        }
    }

    fn drain_debug(&mut self, ctx: &egui::Context) {
        let Some(session) = &mut self.debug else {
            return;
        };
        let previous = session.state;
        session.poll();
        let state = session.state;
        let lines = session.output[self.debug_output_seen..].to_vec();
        self.debug_output_seen = session.output.len();
        let frames = session.frames.clone();

        for line in lines {
            self.console.push(format!("gdb: {line}"));
        }
        self.debug_frames = frames;
        // Variables and watch answers are only meaningful while paused.
        if state == DebugState::Paused {
            self.debug_variables = session.variables.clone();
            if let Some(value) = &session.evaluated {
                self.watch_result = Some(value.clone());
            }
        } else {
            self.debug_variables.clear();
            self.watch_result = None;
        }
        if previous != DebugState::Exited && state == DebugState::Exited {
            self.message("Программа завершена.".to_owned());
        }
        if state != DebugState::Exited {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    pub fn is_running(&self) -> bool {
        self.run_child.is_some()
    }

    fn start_lsp(&mut self) {
        if self.lsp.is_some() {
            return;
        }
        let Some(project) = &self.project else {
            return;
        };
        let Some(clangd) = lsp::find_clangd() else {
            return;
        };
        let root = project.root.clone();
        let build_dir = project.build_dir.clone();
        let kit = self.settings.kit.as_ref();
        let qt_bin = kit.map(|kit| kit.qt_bin.clone());
        let driver = lsp::find_driver(kit.map(|kit| kit.make_bin.as_path()));
        let compile_dir = if build_dir.join("compile_commands.json").is_file() {
            Some(build_dir.clone())
        } else {
            lsp::prepare_compile_commands(
                &root,
                &build_dir,
                qt_bin.as_deref(),
                driver.as_deref(),
            )
        };
        match LspClient::start(root, clangd, compile_dir, driver) {
            Ok(client) => self.lsp = Some(client),
            Err(err) => self.message(format!("clangd: {err}")),
        }
    }

    fn stop_lsp(&mut self) {
        self.lsp = None;
        self.close_completion();
        self.hover_cell = None;
        self.hover_text = None;
        self.hover_sent = None;
    }

    fn poll_lsp(&mut self, ctx: &egui::Context) {
        let Some(lsp) = &mut self.lsp else {
            return;
        };
        lsp.poll();
        let definitions = lsp.take_definitions();
        if lsp.initialized {
            for doc in &self.documents {
                if matches!(doc.kind, FileKind::Cpp | FileKind::Header) {
                    lsp.sync_document(&doc.path, &doc.text);
                }
            }
        }
        if lsp.alive {
            ctx.request_repaint_after(Duration::from_millis(400));
        }
        if let Some(text) = lsp.take_hover() {
            self.hover_text = self.hover_cell.as_ref().map(|cell| (text, cell.3));
        }
        let items = lsp.take_completions();
        if !items.is_empty() && self.completion_pending {
            self.completion_items = items;
            self.completion_open = true;
            self.completion_index = 0;
            self.completion_pending = false;
        }
        let symbols = lsp.take_symbols();
        if !symbols.is_empty() {
            if let Some(quick) = self.quick_open.as_mut() {
                // A late response for a cleared query must not repopulate
                // items under an empty input.
                if quick.mode == QuickMode::Symbols && !quick.query.trim().is_empty() {
                    quick.items = symbols
                        .into_iter()
                        .map(|symbol| QuickItem {
                            label: symbol.name,
                            path: symbol.path,
                            line: symbol.line,
                            column: symbol.column,
                            detail: symbol.detail,
                        })
                        .collect();
                    quick.index = quick.index.min(quick.items.len().saturating_sub(1));
                }
            }
        }
        if let Some(loc) = definitions.first() {
            self.open_file(loc.path.clone());
            let key = lsp::path_key(&loc.path);
            if let Some(doc) = self.documents.get_mut(self.active_doc) {
                if lsp::path_key(&doc.path) == key {
                    doc.goto_line = Some(loc.line);
                    doc.goto_column = Some(loc.column);
                }
            }
        }
    }

    pub fn diagnostics_for(&self, path: &Path) -> Vec<Diagnostic> {
        self.lsp
            .as_ref()
            .map(|lsp| lsp.diagnostics(path))
            .unwrap_or_default()
    }

    pub fn problems(&self) -> Vec<(PathBuf, Diagnostic)> {
        self.lsp
            .as_ref()
            .map(LspClient::all_diagnostics)
            .unwrap_or_default()
    }

    pub fn lsp_state(&self) -> &'static str {
        match &self.lsp {
            None => "",
            Some(lsp) if lsp.initialized => "clangd",
            Some(lsp) if lsp.alive => "clangd…",
            Some(_) => "clangd ×",
        }
    }

    pub fn lsp_count(&self) -> usize {
        self.lsp
            .as_ref()
            .map(LspClient::diagnostics_count)
            .unwrap_or(0)
    }

    pub fn sorted_problems(&self) -> Vec<(PathBuf, Diagnostic)> {
        let mut problems = self.problems();
        problems.sort_by(|a, b| {
            lsp::path_key(&a.0)
                .cmp(&lsp::path_key(&b.0))
                .then(a.1.line.cmp(&b.1.line))
                .then(a.1.column.cmp(&b.1.column))
        });
        problems
    }

    pub fn next_problem(&mut self, direction: i8) {
        let problems = self.sorted_problems();
        if problems.is_empty() {
            return;
        }
        let current = self
            .documents
            .get(self.active_doc)
            .map(|doc| (lsp::path_key(&doc.path), doc.caret_line));
        let index = if direction >= 0 {
            problems
                .iter()
                .position(|(path, diagnostic)| match &current {
                    Some((key, line)) => {
                        let path = lsp::path_key(path);
                        path > *key || (path == *key && diagnostic.line > *line)
                    }
                    None => true,
                })
                .unwrap_or(0)
        } else {
            problems
                .iter()
                .enumerate()
                .filter(|(_, (path, diagnostic))| match &current {
                    Some((key, line)) => {
                        let path = lsp::path_key(path);
                        path < *key || (path == *key && diagnostic.line < *line)
                    }
                    None => true,
                })
                .map(|(index, _)| index)
                .next_back()
                .unwrap_or(problems.len() - 1)
        };
        let (path, diagnostic) = problems[index].clone();
        self.open_file(path);
        if let Some(doc) = self.documents.get_mut(self.active_doc) {
            doc.goto_line = Some(diagnostic.line);
        }
    }

    pub fn request_definition(&mut self) -> bool {
        let Some(doc) = self.documents.get(self.active_doc) else {
            return false;
        };
        if !matches!(doc.kind, FileKind::Cpp | FileKind::Header) {
            return false;
        }
        self.lsp
            .as_mut()
            .map(|lsp| lsp.request_definition(&doc.path, doc.caret_line, doc.caret_column))
            .unwrap_or(false)
    }

    pub fn set_editor_caret(&mut self, index: Option<usize>, screen: Option<egui::Pos2>) {
        // The caret moved or the editor lost focus: the anchor is stale.
        if self.completion_open && (index.is_none() || self.completion_anchor != index) {
            self.close_completion();
        }
        self.last_caret_index = index;
        self.last_caret_screen = screen;
    }

    pub fn close_completion(&mut self) {
        self.completion_open = false;
        self.completion_items.clear();
        self.completion_index = 0;
        self.completion_anchor = None;
        self.completion_path = None;
        self.completion_pending = false;
        self.completion_pos = None;
    }

    /// Find lives in the code editors only — not on Start, not on the
    /// Widgets designer canvas (XML view of a `.ui` file is fine).
    fn can_find(&self) -> bool {
        if self.screen != Screen::Project {
            return false;
        }
        match self.documents.get(self.active_doc).map(|doc| doc.kind) {
            Some(FileKind::Cpp | FileKind::Header | FileKind::Qml | FileKind::Js) => true,
            Some(FileKind::Ui) => self.designer_view == DesignerView::Xml,
            _ => false,
        }
    }

    pub fn open_find(&mut self) {
        if !self.can_find() {
            return;
        }
        self.close_completion();
        self.find_open = true;
        self.find_focus = true;
        self.refresh_matches();
        self.find_index = 0;
    }

    pub fn close_find(&mut self) {
        self.find_open = false;
        self.find_query.clear();
        self.find_replace.clear();
        self.find_matches.clear();
        self.find_index = 0;
    }

    pub fn open_project_search(&mut self) {
        if self.screen != Screen::Project {
            return;
        }
        self.search_open = true;
        self.search_focus = true;
    }

    pub fn start_project_search(&mut self) {
        let query = self.search_query.trim().to_owned();
        if query.is_empty() {
            return;
        }
        let Some(root) = self.project.as_ref().map(|project| project.root.clone()) else {
            return;
        };
        self.stop_project_search();
        self.search_status = Some("Поиск…".to_owned());
        self.search_job = Some(SearchJob::start(root, query));
    }

    pub fn drain_project_search(&mut self, ctx: &egui::Context) {
        let (results, running) = match &self.search_job {
            Some(job) => (job.results(), job.is_running()),
            None => return,
        };
        self.search_results = results;
        if running {
            ctx.request_repaint_after(Duration::from_millis(150));
        } else {
            self.search_job = None;
            let n = self.search_results.len();
            self.search_status = Some(match n {
                1 => "1 совпадение".to_owned(),
                _ => format!("{n} совпадений"),
            });
        }
    }

    pub fn stop_project_search(&mut self) {
        // Dropping the job signals the worker and joins it, so results and
        // threads never leak across searches or projects.
        self.search_job = None;
        self.search_results.clear();
        self.search_status = None;
    }

    pub fn open_quick(&mut self, mode: QuickMode) {
        if self.screen != Screen::Project {
            return;
        }
        self.close_completion();
        self.close_find();
        self.quick_open = Some(QuickOpenState {
            mode,
            query: String::new(),
            index: 0,
            items: Vec::new(),
        });
        self.quick_focus = true;
        self.quick_sent.clear();
        self.refresh_quick();
    }

    /// Files: fuzzy-filter the project tree. Symbols: (re)send the clangd
    /// request; the response is mapped to items in `poll_lsp`.
    pub fn refresh_quick(&mut self) {
        let Some(quick) = &mut self.quick_open else {
            return;
        };
        match quick.mode {
            QuickMode::Files => {
                let query = quick.query.clone();
                let Some(project) = self.project.as_ref() else {
                    return;
                };
                let paths = quickopen::collect_files(&project.tree);
                let items = quickopen::filter_files(&paths, &project.root, &query);
                quick.items = items;
                quick.index = quick.index.min(quick.items.len().saturating_sub(1));
            }
            QuickMode::Symbols => {
                let query = quick.query.trim().to_owned();
                if query.is_empty() {
                    // Clearing the query must also clear the dedupe marker,
                    // or retyping the same query never fires again.
                    self.quick_sent.clear();
                    quick.items.clear();
                    quick.index = 0;
                    return;
                }
                if query != self.quick_sent {
                    // New query: drop the old rows first, so a misspelled
                    // query shows an empty list instead of the previous
                    // query's symbols.
                    quick.items.clear();
                    quick.index = 0;
                    let requested = self
                        .lsp
                        .as_mut()
                        .map(|lsp| lsp.request_workspace_symbol(&query))
                        .unwrap_or(false);
                    if requested {
                        self.quick_sent = query;
                    }
                }
            }
        }
    }

    pub fn accept_quick(&mut self) {
        let Some(quick) = self.quick_open.as_ref() else {
            return;
        };
        let Some(item) = quick.items.get(quick.index).cloned() else {
            return;
        };
        // Files jump only when there is a real position; a symbol always
        // lands on its declared location.
        let skip_goto = quick.mode == QuickMode::Files && (item.line, item.column) == (1, 1);
        let goto = (item.line, item.column);
        self.close_quick();
        self.open_file(item.path.clone());
        if skip_goto {
            return;
        }
        let key = lsp::path_key(&item.path);
        if let Some(doc) = self.documents.get_mut(self.active_doc) {
            if lsp::path_key(&doc.path) == key {
                doc.goto_line = Some(goto.0);
                doc.goto_column = Some(goto.1);
            }
        }
    }

    pub fn close_quick(&mut self) {
        self.quick_open = None;
        self.quick_sent.clear();
    }

    /// Re-reads branch and status; keeps the selected file selected and
    /// reloads its diff, or drops a stale selection.
    pub fn refresh_git(&mut self) {
        let Some(repo) = self.git_repo.clone() else {
            self.git_branch = None;
            self.git_entries.clear();
            self.git_selected = None;
            self.git_diff.clear();
            // "Not a repository" is a normal state; a missing git binary
            // is an error the user can act on.
            if !git::available() {
                self.git_error = Some("git не найден".to_owned());
            }
            return;
        };
        self.git_branch = git::branch(&repo);
        match git::status(&repo) {
            Ok(entries) => {
                self.git_entries = entries;
                // A fully successful refresh supersedes any earlier failure.
                self.git_error = None;
            }
            Err(err) => {
                // A failed status must not masquerade as "no changes".
                self.git_entries.clear();
                self.git_error = Some(err);
            }
        }
        match self.git_selected {
            Some(index) if index < self.git_entries.len() => self.git_diff_selected(),
            _ => {
                self.git_selected = None;
                self.git_diff.clear();
            }
        }
    }

    pub fn open_git_panel(&mut self) {
        self.git_open = true;
        self.refresh_git();
    }

    pub fn git_stage_selected(&mut self) {
        let Some(index) = self.git_selected else {
            return;
        };
        let Some(path) = self.git_entries.get(index).map(|entry| entry.path.clone()) else {
            return;
        };
        let Some(repo) = self.git_repo.clone() else {
            return;
        };
        match git::stage(&repo, &path) {
            Ok(()) => {
                self.git_error = None;
                self.refresh_git();
            }
            Err(err) => self.git_error = Some(err),
        }
    }

    pub fn git_unstage_selected(&mut self) {
        let Some(index) = self.git_selected else {
            return;
        };
        let Some(path) = self.git_entries.get(index).map(|entry| entry.path.clone()) else {
            return;
        };
        let Some(repo) = self.git_repo.clone() else {
            return;
        };
        // Untracked files are not in the index: unstaging is a no-op, not
        // an error.
        if self
            .git_entries
            .get(index)
            .map(|entry| entry.code == "??")
            .unwrap_or(true)
        {
            return;
        }
        match git::unstage(&repo, &path) {
            Ok(()) => {
                self.git_error = None;
                self.refresh_git();
            }
            Err(err) => self.git_error = Some(err),
        }
    }

    /// Diff of the selected entry against HEAD; untracked files have no
    /// HEAD version, so they show a placeholder instead of an empty diff.
    pub fn git_diff_selected(&mut self) {
        self.git_diff.clear();
        // A new selection supersedes any earlier failure.
        self.git_error = None;
        let Some(index) = self.git_selected else {
            return;
        };
        let Some(entry) = self.git_entries.get(index) else {
            return;
        };
        if entry.code == "??" {
            self.git_diff = "Новый файл".to_owned();
            return;
        }
        let Some(repo) = self.git_repo.clone() else {
            return;
        };
        let path = entry.path.clone();
        match git::diff(&repo, &path) {
            Ok(text) => {
                self.git_error = None;
                self.git_diff = text;
            }
            Err(err) => self.git_error = Some(err),
        }
    }

    pub fn git_commit(&mut self) {
        let message = self.git_message.trim().to_owned();
        if message.is_empty() {
            return;
        }
        let Some(repo) = self.git_repo.clone() else {
            return;
        };
        match git::commit(&repo, &message) {
            Ok(_) => {
                self.git_message.clear();
                self.git_error = None;
                self.refresh_git();
            }
            Err(err) => self.git_error = Some(err),
        }
    }

    fn search_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Поиск по проекту")
                    .font(crate::theme::golos_medium(13.0))
                    .color(crate::theme::SUB),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("×").clicked() {
                    self.search_open = false;
                    self.stop_project_search();
                }
            });
        });

        let query_id = egui::Id::unique("search-query");
        if self.search_focus {
            ui.memory_mut(|memory| memory.request_focus(query_id));
            self.search_focus = false;
        }
        let query = ui.add(
            egui::TextEdit::singleline(&mut self.search_query)
                .hint_text("Найти в проекте")
                .id(query_id)
                .desired_width(ui.available_width())
                .font(crate::theme::mono(12.0)),
        );
        if query.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.start_project_search();
            // egui gives up focus on Enter; re-grab so repeated Enter keeps
            // re-running the search.
            self.search_focus = true;
        }

        let status = self.search_status.clone().unwrap_or_default();
        if !status.is_empty() {
            ui.label(
                egui::RichText::new(status)
                    .font(crate::theme::mono(11.0))
                    .color(crate::theme::QUIET),
            );
        }

        let mut picked: Option<usize> = None;
        let root = self.project.as_ref().map(|project| project.root.clone());
        egui::ScrollArea::vertical().show(ui, |ui| {
            let width = ui.available_width();
            for (index, hit) in self.search_results.iter().enumerate() {
                let rel = match &root {
                    Some(root) => hit
                        .path
                        .strip_prefix(root)
                        .unwrap_or(&hit.path)
                        .display()
                        .to_string(),
                    None => hit.path.display().to_string(),
                };
                let label = format!("{}:{}  {}", rel, hit.line, hit.preview);
                let response = ui.add_sized(
                    [width, 18.0],
                    egui::Button::new(
                        egui::RichText::new(label)
                            .font(crate::theme::mono(11.0))
                            .color(crate::theme::TEXT),
                    ),
                );
                if response.clicked() {
                    picked = Some(index);
                }
            }
        });
        if let Some(index) = picked {
            let hit = self.search_results[index].clone();
            self.open_file(hit.path.clone());
            if let Some(doc) = self.documents.get_mut(self.active_doc) {
                if doc.path == hit.path {
                    doc.goto_line = Some(hit.line);
                    doc.goto_column = Some(hit.column);
                }
            }
        }
    }

    /// Recompute matches for the active document and keep the index valid.
    pub fn refresh_matches(&mut self) {
        let matches = match self.documents.get(self.active_doc) {
            Some(doc) => find_matches(&doc.text, &self.find_query),
            None => Vec::new(),
        };
        self.find_matches = matches;
        self.find_index = self.find_index.min(self.find_matches.len().saturating_sub(1));
    }

    fn jump_to_current(&mut self) {
        let Some(m) = self.find_matches.get(self.find_index).copied() else {
            return;
        };
        if let Some(doc) = self.documents.get_mut(self.active_doc) {
            doc.goto_line = Some(m.line);
            doc.goto_column = Some(m.column);
        }
    }

    pub fn find_next(&mut self, direction: i8) {
        self.refresh_matches();
        if self.find_matches.is_empty() {
            return;
        }
        let len = self.find_matches.len();
        self.find_index = if direction < 0 {
            (self.find_index + len - 1) % len
        } else {
            (self.find_index + 1) % len
        };
        self.jump_to_current();
    }

    pub fn replace_current(&mut self) {
        self.refresh_matches();
        let Some(m) = self.find_matches.get(self.find_index).copied() else {
            return;
        };
        if let Some(doc) = self.documents.get_mut(self.active_doc) {
            if doc.text.is_char_boundary(m.start)
                && doc.text.is_char_boundary(m.end)
                && m.end <= doc.text.len()
                && &doc.text[m.start..m.end] != self.find_replace.as_str()
            {
                doc.text.replace_range(m.start..m.end, &self.find_replace);
                doc.dirty = true;
            }
        }
        self.refresh_matches();
    }

    pub fn replace_all_matches(&mut self) {
        if self.find_query.is_empty() {
            return;
        }
        if let Some(doc) = self.documents.get_mut(self.active_doc) {
            let new_text = replace_all(&doc.text, &self.find_query, &self.find_replace);
            if new_text != doc.text {
                doc.text = new_text;
                doc.dirty = true;
            }
        }
        self.refresh_matches();
        self.find_index = 0;
        self.jump_to_current();
    }

    pub fn request_completion(&mut self) -> bool {
        let Some(doc) = self.documents.get(self.active_doc) else {
            return false;
        };
        if !matches!(doc.kind, FileKind::Cpp | FileKind::Header) {
            return false;
        }
        self.completion_pos = self.last_caret_screen;
        self.completion_anchor = self.last_caret_index;
        self.completion_path = Some(doc.path.clone());
        self.completion_open = false;
        self.completion_pending = true;
        let requested = self
            .lsp
            .as_mut()
            .map(|lsp| lsp.request_completion(&doc.path, doc.caret_line, doc.caret_column))
            .unwrap_or(false);
        if !requested {
            self.close_completion();
        }
        requested
    }

    pub fn accept_completion(&mut self) {
        let Some(item) = self.completion_items.get(self.completion_index).cloned() else {
            self.close_completion();
            return;
        };
        let caret = self.completion_anchor.or(self.last_caret_index);
        let Some(path) = self.completion_path.clone() else {
            self.close_completion();
            return;
        };
        self.close_completion();
        let Some(doc) = self.documents.get_mut(self.active_doc) else {
            return;
        };
        if !matches!(doc.kind, FileKind::Cpp | FileKind::Header) {
            return;
        }
        // Defense in depth: the request was anchored to one document; never
        // insert into whichever doc happens to be active now.
        if lsp::path_key(&doc.path) != lsp::path_key(&path) {
            return;
        }
        // Never insert at a guessed position: without a captured caret the
        // document may have changed since the request.
        let Some(caret) = caret else {
            return;
        };
        let (start, end) = completion_prefix_range(&doc.text, caret);
        let insert = if item.insert_text.is_empty() {
            item.label.clone()
        } else {
            item.insert_text.clone()
        };
        let byte_start = doc
            .text
            .char_indices()
            .nth(start)
            .map(|(i, _)| i)
            .unwrap_or(doc.text.len());
        let byte_end = doc
            .text
            .char_indices()
            .nth(end)
            .map(|(i, _)| i)
            .unwrap_or(doc.text.len());
        doc.text.replace_range(byte_start..byte_end, &insert);
        doc.dirty = true;
        let new_index = start + insert.chars().count();
        let (line, column) = editor::line_column(&doc.text, new_index);
        doc.goto_line = Some(line);
        doc.goto_column = Some(column);
    }

    /// Debounced hover: remember the cell under the pointer and only ask
    /// clangd after it has rested ~350 ms. `None` clears everything.
    pub fn update_hover(&mut self, path: &Path, pointer: Option<(usize, usize, egui::Pos2)>) {
        let Some((line, column, pos)) = pointer else {
            self.hover_cell = None;
            self.hover_text = None;
            self.hover_sent = None;
            return;
        };
        let key = lsp::path_key(path);
        if self
            .hover_cell
            .as_ref()
            .map(|cell| (&cell.0, cell.1, cell.2))
            != Some((&key, line, column))
        {
            self.hover_cell = Some((key, line, column, pos, Instant::now()));
            self.hover_text = None;
            // Re-arm: a stale in-flight request for the old cell must not
            // block a new request when returning to a cell or after a
            // null response.
            self.hover_sent = None;
        }
        let due = self
            .hover_cell
            .as_ref()
            .filter(|cell| cell.4.elapsed() >= Duration::from_millis(350))
            .map(|cell| (cell.0.clone(), cell.1, cell.2));
        if let Some(cell) = due {
            if self.hover_sent.as_ref() != Some(&cell) {
                let requested = self
                    .lsp
                    .as_mut()
                    .map(|lsp| lsp.request_hover(path, cell.1, cell.2))
                    .unwrap_or(false);
                if requested {
                    self.hover_sent = Some(cell);
                }
            }
        }
    }

    pub fn is_preview_running(&self) -> bool {
        self.preview
            .as_ref()
            .map(|preview| preview.is_running())
            .unwrap_or(false)
    }

    pub fn has_preview_embed(&self) -> bool {
        self.preview_embed.is_some()
    }

    pub fn stop_preview(&mut self) {
        let had_embed = self.preview_embed.is_some();
        self.cleanup_embed();
        if !had_embed {
            if let Some(target) = self.preview_target.take() {
                win32::kill_image(&target);
            }
        } else {
            self.preview_target = None;
        }
        self.preview_expanded = false;
        if let Some(preview) = self.preview.take() {
            preview.stop();
            if self.screen == Screen::Project {
                self.console.push("Предпросмотр остановлен.".to_owned());
                self.console_visible = true;
            }
        }
    }

    fn cleanup_embed(&mut self) {
        if let Some(embed) = self.preview_embed.take() {
            if let Some(pid) = win32::window_pid(embed.app) {
                win32::kill_pid(pid);
            }
            if win32::is_window(embed.app) {
                win32::detach(embed.app);
            }
            if win32::is_window(embed.container) {
                win32::destroy(embed.container);
            }
        }
        self.pending_embed = None;
    }

    pub fn start_preview_project(&mut self) {
        self.stop_run();
        self.stop_preview();
        let Some(project) = &self.project else {
            return;
        };
        let Some(kit) = &self.settings.kit else {
            self.message("Не выбран комплект Qt.".to_owned());
            return;
        };
        let target = project
            .run_target
            .clone()
            .or_else(|| project::detect_run_target(&project.build_dir, &project.target_name()));
        let Some(target) = target else {
            self.message("Сначала соберите проект: exe не найден.".to_owned());
            return;
        };
        let preview_exe = kit.qt_bin.join("qmlpreview.exe");
        if !preview_exe.is_file() {
            self.message(format!("Не найден qmlpreview: {}", preview_exe.display()));
            return;
        }
        let target_name = target
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let path_env = env_with(&kit.qt_bin, &kit.make_bin);
        let dir = target.parent().map(Path::to_path_buf).unwrap_or_default();
        let display = project.relative(&target);
        let mut cmd = Command::new(&preview_exe);
        cmd.arg(&target)
            .current_dir(dir)
            .env("PATH", path_env);
        match PreviewJob::start(cmd) {
            Ok(job) => {
                self.preview = Some(job);
                self.preview_expanded = true;
                self.preview_rect = None;
                self.preview_target = Some(target_name.clone());
                self.pending_embed = Some(PendingEmbed {
                    target: target_name,
                    deadline: Instant::now() + Duration::from_secs(12),
                });
                self.console.clear();
                self.console
                    .push(format!("Предпросмотр проекта: {display}"));
                self.console_visible = false;
                self.mode = Mode::Qml;
            }
            Err(err) => self.message(format!("Не удалось запустить предпросмотр: {err}")),
        }
    }

    pub fn start_preview_file(&mut self) {
        self.stop_run();
        self.stop_preview();
        let Some(project) = &self.project else {
            return;
        };
        let Some(kit) = &self.settings.kit else {
            self.message("Не выбран комплект Qt.".to_owned());
            return;
        };
        let Some(doc) = self.documents.get(self.active_doc) else {
            self.message("Нет активного файла для предпросмотра.".to_owned());
            return;
        };
        if doc.kind != FileKind::Qml && doc.kind != FileKind::Js {
            self.message("Активный файл не QML/JS. Откройте QML-файл.".to_owned());
            return;
        }
        let qml_exe = kit.qt_bin.join("qml.exe");
        if !qml_exe.is_file() {
            self.message(format!("Не найден qml: {}", qml_exe.display()));
            return;
        }
        let path = doc.path.clone();
        let display = project.relative(&path);
        let forms = project.root.join("Forms");
        let path_env = env_with(&kit.qt_bin, &kit.make_bin);
        let mut cmd = Command::new(&qml_exe);
        cmd.arg("-I").arg(&project.root);
        if forms.is_dir() {
            cmd.arg("-I").arg(&forms);
        }
        cmd.arg(&path)
            .current_dir(&project.root)
            .env("PATH", path_env);
        match PreviewJob::start(cmd) {
            Ok(job) => {
                self.preview = Some(job);
                self.preview_expanded = true;
                self.preview_rect = None;
                self.preview_target = Some("qml.exe".to_owned());
                self.pending_embed = Some(PendingEmbed {
                    target: "qml.exe".to_owned(),
                    deadline: Instant::now() + Duration::from_secs(12),
                });
                self.console.clear();
                self.console.push(format!("Предпросмотр файла: {display}"));
                self.console_visible = false;
            }
            Err(err) => self.message(format!("Не удалось запустить qml: {err}")),
        }
    }

    fn drain_preview(&mut self, ctx: &egui::Context) {
        let Some(preview) = &self.preview else {
            return;
        };
        let lines = preview.lines();
        let running = preview.is_running();
        if !lines.is_empty() {
            self.console = lines;
        }
        if running {
            ctx.request_repaint_after(Duration::from_millis(200));
        } else {
            self.cleanup_embed();
            if let Some(target) = self.preview_target.take() {
                win32::kill_image(&target);
            }
            self.preview_expanded = false;
            self.preview = None;
        }
    }

    fn sync_preview_embed(&mut self, frame: &eframe::Frame, ctx: &egui::Context) {
        let Some(frame_hwnd) = win32::frame_hwnd(frame) else {
            return;
        };
        if !self.is_preview_running() {
            self.cleanup_embed();
            return;
        }

        if let Some(embed) = &self.preview_embed {
            if !win32::is_window(embed.app) || !win32::is_window(embed.container) {
                self.cleanup_embed();
                return;
            }
            let visible = self.preview_expanded && self.mode == Mode::Qml;
            if visible {
                if let Some(rect) = self.preview_rect {
                    let ppp = ctx.pixels_per_point();
                    let x = (rect.left() * ppp).round() as i32;
                    let y = (rect.top() * ppp).round() as i32;
                    let w = (rect.width() * ppp).round() as i32;
                    let h = (rect.height() * ppp).round() as i32;
                    win32::set_rect(embed.container, x, y, w, h, true);
                }
            } else {
                win32::show(embed.container, false);
            }
            return;
        }

        let (target, deadline) = match &self.pending_embed {
            Some(pending) => (pending.target.clone(), pending.deadline),
            None => return,
        };
        if Instant::now() > deadline {
            self.console.push(
                "Не удалось встроить окно предпросмотра; оно открыто отдельно.".to_owned(),
            );
            self.console_visible = true;
            self.preview_expanded = false;
            self.pending_embed = None;
            return;
        }
        let Some(rect) = self.preview_rect else {
            return;
        };
        if let Some(app) = win32::find_window(&target) {
            let ppp = ctx.pixels_per_point();
            let x = (rect.left() * ppp).round() as i32;
            let y = (rect.top() * ppp).round() as i32;
            let w = (rect.width() * ppp).round().max(1.0) as i32;
            let h = (rect.height() * ppp).round().max(1.0) as i32;
            if let Some(container) = win32::create_container(frame_hwnd, x, y, w, h) {
                win32::embed(app, container, w, h);
                self.preview_embed = Some(PreviewEmbed { container, app });
                self.pending_embed = None;
                self.console
                    .push("Окно предпросмотра встроено в панель.".to_owned());
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    pub fn open_settings(&mut self) {
        self.settings_form =
            SettingsForm::from_kit(self.settings.kit.as_ref(), self.project.as_ref());
        self.settings_open = true;
    }

    pub fn auto_detect(&mut self) {
        self.kits = settings::detect_kits();
        if let Some(kit) = settings::default_kit(&self.kits) {
            self.settings_form.qmake = kit.qmake.display().to_string();
            self.settings_form.make = kit.make.display().to_string();
            self.settings_form.qt_bin = kit.qt_bin.display().to_string();
            self.settings_form.make_bin = kit.make_bin.display().to_string();
        }
        if let Some(project) = &self.project {
            self.settings_form.build_dir = project.build_dir.display().to_string();
            self.settings_form.run_target = project
                .run_target
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
        }
    }

    pub fn save_settings(&mut self) {
        let qmake = PathBuf::from(self.settings_form.qmake.trim());
        let make = PathBuf::from(self.settings_form.make.trim());
        if qmake.as_os_str().is_empty() || make.as_os_str().is_empty() {
            self.message("Укажите qmake и mingw32-make.".to_owned());
            return;
        }
        let name = self
            .kits
            .iter()
            .find(|kit| kit.qmake == qmake)
            .map(|kit| kit.name.clone())
            .unwrap_or_else(|| "Пользовательский комплект".to_owned());
        self.settings.kit = Some(Kit {
            name,
            qmake,
            make,
            qt_bin: PathBuf::from(self.settings_form.qt_bin.trim()),
            make_bin: PathBuf::from(self.settings_form.make_bin.trim()),
        });

        if let Some(project) = &mut self.project {
            let root = project.root.clone();
            let build_dir = resolve_path(&root, self.settings_form.build_dir.trim());
            if !build_dir.as_os_str().is_empty() {
                project.build_dir = build_dir.clone();
            }
            let run_raw = self.settings_form.run_target.trim();
            project.run_target = (!run_raw.is_empty()).then(|| resolve_path(&root, run_raw));
            self.settings.set_project_settings(
                &project.root,
                ProjectSettings {
                    build_dir: Some(project.build_dir.clone()),
                    run_target: project.run_target.clone(),
                },
            );
        }

        let _ = self.settings.save();
        self.settings_open = false;
    }

    fn drain_build(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.build_job else {
            return;
        };
        let lines = job.lines();
        let running = job.is_running();
        let failed = job.failed();
        self.console = lines;
        if running {
            ctx.request_repaint_after(Duration::from_millis(150));
            return;
        }
        self.build_state = if failed {
            BuildState::Failed
        } else {
            BuildState::Success
        };
        self.build_job = None;
        // Parse diagnostics once the full output is available, not per line
        // during the build (paths only resolve against the final layout).
        self.build_problems.clear();
        if let Some(project) = self.project.as_ref() {
            let root = project.root.clone();
            let build_dir = project.build_dir.clone();
            for line in &self.console {
                if let Some(problem) = parse_build_line(line, &root, &build_dir) {
                    // Dedupe key: (path, line, column, message) — severity is
                    // not part of it.
                    let fresh = !self.build_problems.iter().any(|p| {
                        p.path == problem.path
                            && p.line == problem.line
                            && p.column == problem.column
                            && p.message == problem.message
                    });
                    if fresh {
                        self.build_problems.push(problem);
                        if self.build_problems.len() >= BUILD_PROBLEMS_CAP {
                            break;
                        }
                    }
                }
            }
        }
        if self.build_state == BuildState::Success {
            if let Some(project) = &mut self.project {
                project.run_target =
                    project::detect_run_target(&project.build_dir, &project.target_name());
            }
        }
    }

    fn check_run(&mut self, ctx: &egui::Context) {
        let status = match &mut self.run_child {
            Some(child) => child.try_wait(),
            None => return,
        };
        match status {
            Ok(Some(status)) => {
                self.console.push(format!("Процесс завершён: {status}"));
                self.run_child = None;
            }
            Ok(None) => ctx.request_repaint_after(Duration::from_millis(500)),
            Err(err) => {
                self.console.push(format!("Ошибка процесса: {err}"));
                self.run_child = None;
            }
        }
    }
}

fn env_with(qt_bin: &Path, make_bin: &Path) -> String {
    let mut parts = Vec::new();
    if !qt_bin.as_os_str().is_empty() {
        parts.push(qt_bin.to_string_lossy().to_string());
    }
    if !make_bin.as_os_str().is_empty() {
        parts.push(make_bin.to_string_lossy().to_string());
    }
    if let Ok(path) = std::env::var("PATH") {
        parts.push(path);
    }
    parts.join(";")
}

/// Locate cmake: PATH first, then the standard Windows install directory.
pub fn find_cmake_exe() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';') {
            if dir.trim().is_empty() {
                continue;
            }
            candidates.push(PathBuf::from(dir).join("cmake.exe"));
        }
    }
    candidates.push(PathBuf::from(r"C:\Program Files\CMake\bin\cmake.exe"));
    candidates.into_iter().find(|path| path.is_file())
}

/// Pure configure arguments for a MinGW/Qt CMake project, so tests can check
/// the generator, export flag and compilers without running cmake.
fn cmake_configure_args(
    root: &Path,
    build_dir: &Path,
    qt_root: &Path,
    gcc: &Path,
    gxx: &Path,
) -> Vec<String> {
    let with_prefix = |prefix: &str, path: &Path| format!("{prefix}{}", path.display());
    vec![
        "-S".to_owned(),
        root.display().to_string(),
        "-B".to_owned(),
        build_dir.display().to_string(),
        "-G".to_owned(),
        "MinGW Makefiles".to_owned(),
        "-DCMAKE_BUILD_TYPE=Debug".to_owned(),
        with_prefix("-DCMAKE_PREFIX_PATH=", qt_root),
        with_prefix("-DCMAKE_C_COMPILER=", gcc),
        with_prefix("-DCMAKE_CXX_COMPILER=", gxx),
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".to_owned(),
    ]
}

fn resolve_path(root: &Path, value: &str) -> PathBuf {
    let path = PathBuf::from(value);
    if path.is_absolute() {
        path
    } else {
        root.join(path)
    }
}

/// Joins `rel` onto `base`, consuming `..` and `.` in memory instead of
/// leaving them in the stored path.
fn join_normalized(base: &Path, rel: &Path) -> PathBuf {
    let mut out = base.to_path_buf();
    for component in rel.components() {
        match component {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            component => out.push(component.as_os_str()),
        }
    }
    out
}

/// Parses `path:line:col: error|warning: message` (column optional) from
/// GCC/MinGW output; anything else (make summaries, bare `error:` notes)
/// yields None. Relative paths resolve against the project root, then the
/// build dir; if neither exists the build-dir-relative path is kept
/// best-effort (opening it will fail gracefully).
pub fn parse_build_line(line: &str, root: &Path, build_dir: &Path) -> Option<BuildProblem> {
    // Earliest marker wins: a warning message may itself quote `: error:`.
    let (idx, marker, error) = [
        (": fatal error:", true),
        (": error:", true),
        (": warning:", false),
    ]
    .into_iter()
    .filter_map(|(marker, error)| line.find(marker).map(|idx| (idx, marker, error)))
    .min_by_key(|(idx, _, _)| *idx)?;
    let loc = &line[..idx];
    // Strip an optional ":column" — only when the token before it is also a
    // number, so a Windows drive colon is never mistaken for a column.
    let mut tail = loc;
    let mut column = 0;
    if let Some((rest, num)) = loc.rsplit_once(':') {
        if let Ok(col) = num.parse::<usize>() {
            let prev_numeric = rest
                .rsplit_once(':')
                .and_then(|(_, prev)| prev.parse::<usize>().ok())
                .is_some();
            if prev_numeric {
                column = col;
                tail = rest;
            }
        }
    }
    let (raw, line_no) = tail.rsplit_once(':')?;
    let line_no = line_no.parse::<usize>().ok()?;
    let path = PathBuf::from(raw);
    let path = if path.is_absolute() {
        path
    } else {
        let from_root = join_normalized(root, &path);
        if from_root.exists() {
            from_root
        } else {
            join_normalized(build_dir, &path)
        }
    };
    let message = line[idx + marker.len()..].trim().to_owned();
    Some(BuildProblem {
        path,
        line: line_no,
        column,
        error,
        message,
    })
}
/// Rows painted in the completion popup; the selection never moves past
/// them, so Enter can only accept an item the user actually saw.
const COMPLETION_ROWS: usize = 12;

/// Visible quick open rows; longer lists scroll.
const QUICK_ROWS: usize = 12;

/// Parsed build diagnostics kept for the Ошибки tab; older ones drop off.
const BUILD_PROBLEMS_CAP: usize = 200;

/// Word-chunk under the caret (char indices), stopping at punctuation.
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

/// One literal, case-sensitive hit (byte offsets; 1-based line/column).
#[derive(Clone, Copy)]
pub struct FindMatch {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}

pub fn find_matches(text: &str, query: &str) -> Vec<FindMatch> {
    let mut matches = Vec::new();
    if query.is_empty() {
        return matches;
    }
    // Byte offset of every line start, so each hit costs O(log lines)
    // instead of a full scan back to the start of the text.
    let mut line_starts = vec![0usize];
    for (i, b) in text.as_bytes().iter().enumerate() {
        if *b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    for (start, _) in text.match_indices(query) {
        let line_idx = line_starts.partition_point(|&ls| ls <= start) - 1;
        let column = text[line_starts[line_idx]..start].chars().count() + 1;
        matches.push(FindMatch {
            start,
            end: start + query.len(),
            line: line_idx + 1,
            column,
        });
    }
    matches
}

pub fn replace_all(text: &str, query: &str, replacement: &str) -> String {
    if query.is_empty() {
        return text.to_owned();
    }
    text.replace(query, replacement)
}

fn preferred_file(project: &Project, mode: Mode) -> Option<PathBuf> {
    let candidates: &[&str] = match mode {
        Mode::Cpp => &["src/Core/main.cpp", "src/main.cpp", "main.cpp"],
        Mode::Qml => &["Forms/main.qml", "qml/Main.qml", "main.qml"],
        Mode::Widgets => &[],
    };
    for rel in candidates {
        let path = project.root.join(rel);
        if path.is_file() {
            return Some(path);
        }
    }
    first_file(project, mode)
}

fn first_file(project: &Project, mode: Mode) -> Option<PathBuf> {
    fn walk(nodes: &[FileNode], mode: Mode, out: &mut Option<PathBuf>) {
        for node in nodes {
            if node.kind != FileKind::Folder && node.kind.mode() == mode {
                *out = Some(node.path.clone());
                return;
            }
            if !node.children.is_empty() {
                walk(&node.children, mode, out);
                if out.is_some() {
                    return;
                }
            }
        }
    }
    let mut out = None;
    walk(&project.tree, mode, &mut out);
    out
}

impl Drop for FrameApp {
    fn drop(&mut self) {
        self.cleanup_embed();
        self.stop_debug();
        self.stop_lsp();
        if let Some(target) = self.preview_target.take() {
            win32::kill_image(&target);
        }
        if let Some(preview) = self.preview.take() {
            preview.stop();
        }
        if let Some(mut child) = self.run_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl eframe::App for FrameApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.drain_build(ui.ctx());
        self.drain_preview(ui.ctx());
        self.check_run(ui.ctx());
        self.poll_lsp(ui.ctx());
        self.drain_debug(ui.ctx());
        self.drain_project_search(ui.ctx());

        let ctrl = ui.input(|i| i.modifiers.ctrl);
        // Most specific shortcut first: Ctrl+Shift+F must not also open the
        // per-file find bar (consume_key matches modifiers logically).
        if ui
            .input_mut(|i| i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::F))
        {
            if self.search_open {
                self.search_open = false;
                self.stop_project_search();
            } else {
                self.open_project_search();
            }
        }
        if ui
            .input_mut(|i| i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::G))
        {
            if self.git_open {
                self.git_open = false;
            } else {
                self.open_git_panel();
            }
        }
        if ui
            .input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::P))
        {
            self.open_quick(QuickMode::Files);
        }
        // Consume before the plain Ctrl+O check below so Ctrl+Shift+O never
        // also opens the project picker.
        if ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::O)
        }) {
            self.open_quick(QuickMode::Symbols);
        }
        if ctrl && ui.input(|i| i.key_pressed(egui::Key::O)) {
            self.pick_project();
        }
        if ctrl && ui.input(|i| i.key_pressed(egui::Key::S)) {
            self.save_active();
        }
        if ui
            .input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F))
            && self.can_find()
        {
            self.open_find();
        }
        // While the find bar is open its field owns the keyboard; the global
        // shortcuts below must not fire under the user's typing.
        if !self.find_open {
            if ui.input(|i| i.key_pressed(egui::Key::F8)) {
                let direction = if ui.input(|i| i.modifiers.shift) { -1 } else { 1 };
                self.next_problem(direction);
            }
            if ui.input(|i| i.key_pressed(egui::Key::F9)) {
                let line = self
                    .documents
                    .get(self.active_doc)
                    .map(|doc| doc.caret_line);
                if let Some(line) = line {
                    self.toggle_breakpoint(line);
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::F12)) {
                self.request_definition();
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Space)) {
                self.request_completion();
            }
        }
        // The quick open popup owns Esc/Up/Down/Enter while it is open; the
        // find/search Esc handlers below never see them.
        let mut quick_close = false;
        let mut quick_accept = false;
        let mut quick_step = 0i32;
        if self.quick_open.is_some() {
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                    quick_close = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    quick_step = 1;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    quick_step = -1;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                    quick_accept = true;
                }
            });
        }
        if quick_close {
            self.close_quick();
        }
        if quick_step != 0 {
            if let Some(quick) = &mut self.quick_open {
                if !quick.items.is_empty() {
                    let count = quick.items.len() as i32;
                    let current = quick.index.min(quick.items.len() - 1) as i32;
                    quick.index = (current + quick_step).clamp(0, count - 1) as usize;
                }
            }
        }
        if quick_accept {
            self.refresh_quick();
            self.accept_quick();
            // Enter made egui's TextEdit give up focus; keep it usable when
            // nothing was accepted.
            if self.quick_open.is_some() {
                self.quick_focus = true;
            }
        }
        if self.find_open
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.close_find();
        }
        if self.search_open
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.search_open = false;
            self.stop_project_search();
        }
        // Focus left the editor: nothing keeps the anchor valid.
        if self.completion_open && self.last_caret_index.is_none() {
            self.close_completion();
        }
        // Handle popup keys before painting anything else, so the editor
        // never sees Enter/Tab/Esc/Up/Down while the popup is open. Esc
        // also cancels an in-flight request before the popup is visible.
        let mut close = false;
        let mut accept = false;
        let mut step = 0i32;
        if self.completion_open || self.completion_pending {
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                    close = true;
                }
                if self.completion_open {
                    if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                        step = 1;
                    }
                    if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                        step = -1;
                    }
                    if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                        || i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)
                    {
                        accept = true;
                    }
                }
            });
        }
        if close {
            self.close_completion();
        }
        if step != 0 {
            let count = self.completion_items.len().min(COMPLETION_ROWS);
            if count > 0 {
                let current = self.completion_index.min(count - 1) as i32;
                self.completion_index = (current + step).clamp(0, count as i32 - 1) as usize;
            }
        }
        if accept {
            self.accept_completion();
        }
        if self.screen == Screen::Project
            && self.mode == Mode::Widgets
            && ui.ctx().memory(|memory| memory.focused().is_none())
        {
            let shift = ui.input(|i| i.modifiers.shift);
            if ctrl && shift && ui.input(|i| i.key_pressed(egui::Key::Z)) {
                self.designer_redo();
            } else if ctrl && ui.input(|i| i.key_pressed(egui::Key::Z)) {
                self.designer_undo();
            }
            if ctrl && ui.input(|i| i.key_pressed(egui::Key::Y)) {
                self.designer_redo();
            }
            if ctrl && ui.input(|i| i.key_pressed(egui::Key::D)) {
                self.designer_duplicate();
            }
            if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
                self.designer_delete();
            }
        }

        egui::Panel::top("header")
            .default_size(52.0)
            .min_size(52.0)
            .max_size(52.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(crate::theme::TOP)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| ui::header(self, ui));

        match self.screen {
            Screen::Start => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(crate::theme::BG))
                    .show(ui, |ui| ui::start_screen(self, ui));
            }
            Screen::Project => {
                let preview_full =
                    self.preview_expanded && self.mode == Mode::Qml && self.is_preview_running();
                egui::Panel::bottom("status")
                    .default_size(30.0)
                    .min_size(30.0)
                    .max_size(30.0)
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::new()
                            .fill(crate::theme::TOP)
                            .inner_margin(egui::Margin::ZERO),
                    )
                    .show(ui, |ui| ui::status_bar(self, ui));

                if self.console_visible && !preview_full {
                    egui::Panel::bottom("console")
                        .default_size(170.0)
                        .min_size(90.0)
                        .max_size(420.0)
                        .resizable(true)
                        .show_separator_line(false)
                        .frame(
                            egui::Frame::new()
                                .fill(crate::theme::RAIL)
                                .inner_margin(egui::Margin::ZERO),
                        )
                        .show(ui, |ui| ui::console(self, ui));
                }

                if !(self.mode == Mode::Widgets && self.designer_preview) {
                    egui::Panel::left("sidebar")
                        .default_size(224.0)
                        .min_size(224.0)
                        .max_size(224.0)
                        .resizable(false)
                        .frame(
                            egui::Frame::new()
                                .fill(crate::theme::RAIL)
                                .inner_margin(egui::Margin::ZERO),
                        )
                        .show(ui, |ui| ui::sidebar(self, ui));
                }

                if self.debug_visible && self.mode == Mode::Cpp {
                    egui::Panel::right("debug-panel")
                        .default_size(280.0)
                        .min_size(220.0)
                        .max_size(420.0)
                        .resizable(true)
                        .show_separator_line(false)
                        .frame(
                            egui::Frame::new()
                                .fill(crate::theme::RAIL)
                                .inner_margin(egui::Margin::ZERO),
                        )
                        .show(ui, |ui| workspace::debug_panel(self, ui));
                }

                if self.search_open {
                    egui::Panel::right("search-panel")
                        .default_size(380.0)
                        .min_size(300.0)
                        .max_size(480.0)
                        .resizable(true)
                        .show_separator_line(false)
                        .frame(
                            egui::Frame::new()
                                .fill(crate::theme::RAIL)
                                .inner_margin(egui::Margin::same(12)),
                        )
                        .show(ui, |ui| self.search_panel(ui));
                }

                if self.git_open {
                    egui::Panel::right("git-panel")
                        .default_size(340.0)
                        .min_size(280.0)
                        .max_size(480.0)
                        .resizable(true)
                        .show_separator_line(false)
                        .frame(
                            egui::Frame::new()
                                .fill(crate::theme::RAIL)
                                .inner_margin(egui::Margin::same(12)),
                        )
                        .show(ui, |ui| ui::git_panel(self, ui));
                }

                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(crate::theme::BG))
                    .show(ui, |ui| {
                        if !preview_full {
                            ui::tabs(self, ui);
                            ui::breadcrumb(self, ui);
                        }
                        workspace::show(self, ui);
                    });
            }
        }

        if self.find_open {
            egui::Area::new(egui::Id::unique("find-bar"))
                .anchor(egui::Align2::RIGHT_TOP, [-18.0, 120.0])
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_min_width(360.0);
                        let font = crate::theme::mono(11.0);
                        ui.horizontal(|ui| {
                            let query_id = egui::Id::unique("find-query");
                            if self.find_focus {
                                ui.memory_mut(|m| m.request_focus(query_id));
                                self.find_focus = false;
                            }
                            let query = ui.add(
                                egui::TextEdit::singleline(&mut self.find_query)
                                    .hint_text("Найти")
                                    .id(query_id)
                                    .desired_width(220.0)
                                    .font(font.clone()),
                            );
                            if query.changed() {
                                self.refresh_matches();
                                self.find_index = 0;
                                self.jump_to_current();
                            }
                            if query.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                let dir = if ui.input(|i| i.modifiers.shift) {
                                    -1
                                } else {
                                    1
                                };
                                self.find_next(dir);
                                // egui gives up focus on Enter; re-grab so
                                // repeated Enter keeps navigating.
                                self.find_focus = true;
                            }
                            let counter = if self.find_matches.is_empty() {
                                "0/0".to_owned()
                            } else {
                                format!("{}/{}", self.find_index + 1, self.find_matches.len())
                            };
                            ui.label(
                                egui::RichText::new(counter)
                                    .font(crate::theme::mono(11.0))
                                    .color(crate::theme::QUIET),
                            );
                            if ui.button("↑").clicked() {
                                self.find_next(-1);
                                self.find_focus = true;
                            }
                            if ui.button("↓").clicked() {
                                self.find_next(1);
                                self.find_focus = true;
                            }
                            if ui.button("×").clicked() {
                                self.close_find();
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.find_replace)
                                    .hint_text("Заменить")
                                    .id(egui::Id::unique("find-replace"))
                                    .desired_width(220.0)
                                    .font(font),
                            );
                            if ui.button("Заменить").clicked() {
                                self.replace_current();
                                self.find_focus = true;
                            }
                            if ui.button("Все").clicked() {
                                self.replace_all_matches();
                                self.find_focus = true;
                            }
                        });
                    });
                });
        }

        if let Some(quick) = self.quick_open.as_mut() {
            let mut picked: Option<usize> = None;
            let mut changed = false;
            let focus = self.quick_focus;
            self.quick_focus = false;
            egui::Area::new(egui::Id::unique("quick-open"))
                .anchor(egui::Align2::CENTER_TOP, [0.0, 90.0])
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_min_width(520.0);
                        let query_id = egui::Id::unique("quick-query");
                        if focus {
                            ui.memory_mut(|memory| memory.request_focus(query_id));
                        }
                        let hint = match quick.mode {
                            QuickMode::Files => "Файл проекта…",
                            QuickMode::Symbols => "Символ в проекте…",
                        };
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut quick.query)
                                .hint_text(hint)
                                .id(query_id)
                                .desired_width(500.0)
                                .font(crate::theme::mono(12.0)),
                        );
                        changed = field.changed();
                        egui::ScrollArea::vertical()
                            .max_height(QUICK_ROWS as f32 * 18.0)
                            .show(ui, |ui| {
                                for (index, item) in quick.items.iter().enumerate() {
                                    let text = if item.detail.is_empty() {
                                        item.label.clone()
                                    } else {
                                        format!("{}  {}", item.label, item.detail)
                                    };
                                    let response = ui.selectable_label(
                                        index == quick.index,
                                        egui::RichText::new(text)
                                            .font(crate::theme::mono(11.0)),
                                    );
                                    if index == quick.index {
                                        response.scroll_to_me(Some(egui::Align::Min));
                                    }
                                    if response.clicked() {
                                        picked = Some(index);
                                    }
                                }
                            });
                    });
                });
            if changed {
                // A new query starts at its best match.
                if let Some(quick) = &mut self.quick_open {
                    quick.index = 0;
                }
                self.refresh_quick();
            }
            // Accept after the iteration, never inside it: the closure only
            // borrows `self.quick_open` mutably.
            if let Some(index) = picked {
                if let Some(quick) = &mut self.quick_open {
                    quick.index = index;
                }
                self.accept_quick();
            }
        }

        self.sync_preview_embed(frame, ui.ctx());

        if self.completion_open && !self.completion_items.is_empty() {
            if let Some(pos) = self.completion_pos {
                let mut picked: Option<usize> = None;
                egui::Area::new(egui::Id::unique("lsp-completion"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(pos + egui::vec2(0.0, 20.0))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.set_min_width(320.0);
                            for (index, item) in self
                                .completion_items
                                .iter()
                                .enumerate()
                                .take(COMPLETION_ROWS)
                            {
                                let selected = index == self.completion_index;
                                let text = if item.detail.is_empty() {
                                    item.label.clone()
                                } else {
                                    format!("{}  {}", item.label, item.detail)
                                };
                                let response = ui.selectable_label(
                                    selected,
                                    egui::RichText::new(text).font(crate::theme::mono(11.0)),
                                );
                                if response.clicked() {
                                    picked = Some(index);
                                }
                            }
                        });
                    });
                if let Some(index) = picked {
                    self.completion_index = index;
                    self.accept_completion();
                }
            }
        }

        if let Some((text, pos)) = &self.hover_text {
            let area = egui::Area::new(egui::Id::unique("lsp-hover"))
                .order(egui::Order::Tooltip)
                .fixed_pos(*pos + egui::vec2(14.0, 18.0))
                .interactable(false);
            area.show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(460.0);
                    ui.label(
                        egui::RichText::new(text)
                            .font(crate::theme::mono(11.0))
                            .color(crate::theme::TEXT),
                    );
                });
            });
        }

        if self.settings_open {
            ui::settings_window(self, ui.ctx());
        }
        if self.close_request.is_some() {
            ui::close_window(self, ui.ctx());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn configure_args_include_generator_and_export() {
        let args = cmake_configure_args(
            Path::new(r"D:\proj"),
            Path::new(r"D:\proj\build"),
            Path::new(r"D:\Qt\6.6.0\mingw_64"),
            Path::new(r"D:\mingw\bin\gcc.exe"),
            Path::new(r"D:\mingw\bin\g++.exe"),
        );
        assert!(args.windows(2).any(|w| w == ["-G", "MinGW Makefiles"]));
        assert!(args.contains(&"-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".to_owned()));
        assert!(args.contains(&"-DCMAKE_BUILD_TYPE=Debug".to_owned()));
        assert!(args
            .iter()
            .any(|a| a.contains("CMAKE_PREFIX_PATH=D:\\Qt\\6.6.0\\mingw_64")));
        assert!(args.iter().any(|a| a.contains("CMAKE_C_COMPILER=") && a.ends_with("gcc.exe")));
        assert!(args.iter().any(|a| a.contains("CMAKE_CXX_COMPILER=") && a.ends_with("g++.exe")));
        assert_eq!(
            args.iter().position(|a| a == "-S").map(|i| args[i + 1].as_str()),
            Some(r"D:\proj")
        );
    }

    #[test]
    fn parses_gcc_build_errors() {
        let root = Path::new(r"D:\p");
        let b = Path::new(r"D:\p\build");
        let e = parse_build_line(r"..\..\src\main.cpp:10:5: error: expected ';'", root, b).unwrap();
        assert_eq!(e.line, 10);
        assert_eq!(e.column, 5);
        assert!(e.error);
        assert!(e.path.ends_with("main.cpp"));
        let fatal = parse_build_line(r"..\..\src\main.cpp:3:10: fatal error: qapp.h: No such file", root, b).unwrap();
        assert!(fatal.error);
        assert_eq!(fatal.line, 3);
        assert_eq!(fatal.message, "qapp.h: No such file");
        assert!(parse_build_line("make: *** [all] Error 1", root, b).is_none());
    }

    #[test]
    fn parses_build_line_variants() {
        let root = Path::new(r"D:\p");
        let b = Path::new(r"D:\p\build");
        // No column.
        let n = parse_build_line("src/main.cpp:10: error: missing semicolon", root, b).unwrap();
        assert_eq!(n.line, 10);
        assert_eq!(n.column, 0);
        assert!(n.error);
        assert_eq!(n.message, "missing semicolon");
        // Warning with a drive-letter absolute path.
        let w = parse_build_line(r"C:\src\main.cpp:10:5: warning: unused variable", root, b).unwrap();
        assert!(!w.error);
        assert_eq!(w.line, 10);
        assert_eq!(w.column, 5);
        assert_eq!(w.path, Path::new(r"C:\src\main.cpp"));
    }

    #[test]
    fn parses_warning_quoting_error_marker() {
        let root = Path::new(r"D:\p");
        let b = Path::new(r"D:\p\build");
        let w =
            parse_build_line(r#"main.cpp:7:1: warning: found ": error:" in output"#, root, b)
                .unwrap();
        assert!(!w.error);
        assert_eq!(w.line, 7);
        assert_eq!(w.column, 1);
    }

    #[test]
    fn completion_prefix_stops_at_punctuation() {
        assert_eq!(completion_prefix_range("QGui", 4), (0, 4));
        assert_eq!(completion_prefix_range("foo(QGui", 8), (4, 8));
        assert_eq!(completion_prefix_range("a.bar", 5), (2, 5));
        assert_eq!(completion_prefix_range("abc", 0), (0, 0));
    }

    #[test]
    fn clearing_quick_query_resets_symbol_request_state() {
        let mut app = FrameApp::new();
        app.screen = Screen::Project;
        app.open_quick(QuickMode::Symbols);
        // Simulate a previous request so the dedupe marker is set.
        app.quick_sent = "foo".to_owned();
        app.quick_open.as_mut().unwrap().index = 3;
        app.refresh_quick(); // query is empty

        let quick = app.quick_open.as_ref().unwrap();
        assert!(quick.items.is_empty());
        assert_eq!(quick.index, 0);
        assert!(app.quick_sent.is_empty());
    }

    #[test]
    fn new_symbol_query_clears_stale_items() {
        let mut app = FrameApp::new();
        app.screen = Screen::Project;
        app.open_quick(QuickMode::Symbols);
        let quick = app.quick_open.as_mut().unwrap();
        quick.items = vec![QuickItem {
            label: "old".to_owned(),
            path: PathBuf::from("old.cpp"),
            line: 1,
            column: 1,
            detail: String::new(),
        }];
        app.quick_sent = "old".to_owned();
        app.refresh_quick(); // query is "new"

        let quick = app.quick_open.as_ref().unwrap();
        assert!(quick.items.is_empty());
        assert_eq!(quick.index, 0);
    }

    #[test]
    fn accept_completion_refuses_other_document() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "frame-completion-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.cpp");
        let b = dir.join("b.cpp");
        fs::write(&a, "int main() { QGui }\n").unwrap();
        fs::write(&b, "int other() { 0; }\n").unwrap();

        let mut app = FrameApp::new();
        app.open_file(a.clone());
        app.open_file(b.clone());
        let index_a = app.documents.iter().position(|d| d.path == a).unwrap();
        let index_b = app.active_doc;
        app.completion_items = vec![lsp::CompletionItem {
            label: "QGuiApplication".to_owned(),
            detail: String::new(),
            insert_text: "QGuiApplication".to_owned(),
        }];
        app.completion_open = true;
        app.completion_index = 0;
        app.completion_anchor = Some(13);
        app.completion_path = Some(a.clone());
        app.accept_completion();

        assert_eq!(app.documents[index_b].text, "int other() { 0; }\n");
        assert_eq!(app.documents[index_a].text, "int main() { QGui }\n");
        assert!(!app.completion_open);
        assert!(app.completion_items.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn accept_completion_inserts_into_anchored_document() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "frame-accept-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("main.cpp");
        fs::write(&path, "QGui\n").unwrap();

        let mut app = FrameApp::new();
        app.open_file(path.clone());
        app.completion_items = vec![lsp::CompletionItem {
            label: "QGuiApplication".to_owned(),
            detail: String::new(),
            insert_text: "QGuiApplication".to_owned(),
        }];
        app.completion_open = true;
        app.completion_index = 0;
        app.completion_anchor = Some(4);
        app.completion_path = Some(path);
        app.accept_completion();

        let doc = &app.documents[app.active_doc];
        assert_eq!(doc.text, "QGuiApplication\n");
        assert_eq!(doc.goto_line, Some(1));
        assert_eq!(doc.goto_column, Some(16));
        assert!(doc.dirty);
        assert!(!app.completion_open);
        assert!(app.completion_items.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn save_writes_active_document() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "frame-save-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("main.cpp");
        fs::write(&path, "old\n").unwrap();

        let mut app = FrameApp::new();
        app.open_file(path.clone());
        let index = app.active_doc;
        assert_eq!(app.documents[index].path, path);
        app.documents[index].text = "new\n".to_owned();
        app.documents[index].dirty = true;
        app.save_active();

        assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
        assert!(!app.documents[index].dirty);
        let _ = fs::remove_dir_all(dir);
    }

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

    #[test]
    fn relative_build_paths_resolve_from_root() {
        let root = Path::new("D:/Projects/GNSS_Software");
        assert_eq!(
            resolve_path(root, "build/kit"),
            PathBuf::from("D:/Projects/GNSS_Software").join("build/kit")
        );
        assert_eq!(
            resolve_path(root, "D:/absolute/kit"),
            PathBuf::from("D:/absolute/kit")
        );
    }

    #[test]
    fn dirty_tab_asks_before_closing() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "frame-close-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("main.cpp");
        fs::write(&path, "x\n").unwrap();

        let mut app = FrameApp::new();
        app.open_file(path);
        let index = app.active_doc;
        app.documents[index].dirty = true;
        app.close_doc(index);
        assert_eq!(app.close_request, Some(index));
        app.confirm_close(false);
        assert!(app.documents.is_empty());
        assert!(app.close_request.is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn designer_undo_redo_roundtrip() {
        const UI: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ui version="4.0">
 <class>Form</class>
 <widget class="QDialog" name="form">
  <property name="windowTitle"><string>Old</string></property>
  <layout class="QVBoxLayout" name="verticalLayout">
   <item><widget class="QPushButton" name="button"/></item>
  </layout>
 </widget>
</ui>"#;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "frame-designer-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("form.ui");
        fs::write(&path, UI).unwrap();

        let mut app = FrameApp::new();
        app.open_file(path.clone());
        app.ensure_designer();
        let root = app.designer.as_ref().unwrap().form.path.clone();
        app.designer_select(root);
        app.designer_set_property("windowTitle", "First");
        assert!(app.documents[app.active_doc].text.contains("First"));
        app.designer_undo();
        assert!(!app.documents[app.active_doc].text.contains("First"));
        app.designer_redo();
        assert!(app.documents[app.active_doc].text.contains("First"));
        app.save_active();
        assert!(fs::read_to_string(&path).unwrap().contains("First"));
        let _ = fs::remove_dir_all(dir);
    }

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

    #[test]
    fn find_matches_maps_multibyte_lines() {
        let matches = find_matches("aé\nfoo", "foo");
        assert_eq!(matches.len(), 1);
        assert_eq!((matches[0].line, matches[0].column), (2, 1));
    }

    #[test]
    fn replace_current_noop_keeps_clean() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "frame-find-noop-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("main.cpp");
        fs::write(&path, "aa\n").unwrap();

        let mut app = FrameApp::new();
        app.open_file(path.clone());
        app.screen = Screen::Project;
        app.find_query = "a".to_owned();
        app.find_replace = "a".to_owned();
        app.open_find();
        app.documents[app.active_doc].mark_saved();
        app.replace_current();
        assert_eq!(app.documents[app.active_doc].text, "aa\n");
        assert!(!app.documents[app.active_doc].dirty);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn replace_current_clamps_index_and_replace_all_jumps() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "frame-find-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("main.cpp");
        fs::write(&path, "one one\none\n").unwrap();

        let mut app = FrameApp::new();
        app.open_file(path.clone());
        app.screen = Screen::Project;
        app.find_query = "one".to_owned();
        app.find_replace = "x".to_owned();
        app.open_find();
        assert!(app.find_open);
        assert_eq!(app.find_matches.len(), 3);
        assert_eq!(app.find_index, 0);

        app.find_index = 2;
        app.replace_current();
        let doc = &app.documents[app.active_doc];
        assert_eq!(doc.text, "one one\nx\n");
        assert!(doc.dirty);
        assert_eq!(app.find_matches.len(), 2);
        assert_eq!(app.find_index, 1);

        // A replacement that still matches keeps a jump target alive.
        app.find_replace = "one1".to_owned();
        app.replace_all_matches();
        let doc = &app.documents[app.active_doc];
        assert_eq!(doc.text, "one1 one1\nx\n");
        assert_eq!(app.find_index, 0);
        assert_eq!(doc.goto_line, Some(1));
        assert_eq!(doc.goto_column, Some(1));

        // A no-op replace must not dirty the document.
        app.documents[app.active_doc].mark_saved();
        app.find_query = "zzz".to_owned();
        app.replace_all_matches();
        assert!(!app.documents[app.active_doc].dirty);

        app.close_find();
        assert!(!app.find_open);
        assert!(app.find_query.is_empty());
        assert!(app.find_matches.is_empty());
        let _ = fs::remove_dir_all(dir);
    }
}

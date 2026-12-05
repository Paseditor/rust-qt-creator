use eframe::egui;

use crate::model::{FileKind, Mode, Project, RecentProject, Tab};
use crate::theme;
use crate::{ui, workspace};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Start,
    Project,
}

pub struct FrameApp {
    pub screen: Screen,
    pub mode: Mode,
    pub project: Option<Project>,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub recent: Vec<RecentProject>,
    pub caret_line: usize,
    pub status: String,
}

impl FrameApp {
    pub fn new() -> Self {
        let mut app = Self {
            screen: Screen::Start,
            mode: Mode::Cpp,
            project: None,
            tabs: Vec::new(),
            active_tab: 0,
            recent: vec![RecentProject {
                name: "gnss-console".to_owned(),
                path: "~/projects/gnss-console".to_owned(),
            }],
            caret_line: 1,
            status: "Сборка".to_owned(),
        };
        // Test hook used by the screenshot verification step.
        if std::env::var_os("FRAME_OPEN_PROJECT").is_some() {
            app.open_project();
        }
        if let Ok(mode) = std::env::var("FRAME_MODE") {
            match mode.as_str() {
                "qml" => app.set_mode(Mode::Qml),
                "widgets" => app.set_mode(Mode::Widgets),
                _ => {}
            }
        }
        app
    }

    pub fn open_project(&mut self) {
        self.project = Some(Project::demo());
        self.tabs = vec![
            Tab::new("src/main.cpp", "main.cpp", FileKind::Cpp),
            Tab::new("qml/Main.qml", "Main.qml", FileKind::Qml),
            Tab::new(
                "widgets/ConnectionDialog.ui",
                "ConnectionDialog.ui",
                FileKind::Ui,
            ),
        ];
        self.active_tab = 0;
        self.mode = Mode::Cpp;
        self.caret_line = 16;
        self.screen = Screen::Project;
        self.status = "Сборка".to_owned();
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        if let Some(index) = self.tabs.iter().position(|t| t.kind.mode() == mode) {
            self.active_tab = index;
            self.caret_line = default_caret(&self.tabs[index].path);
        }
    }

    pub fn open_file(&mut self, path: &str) {
        let Some(kind) = self.project.as_ref().and_then(|p| p.find(path)).map(|n| n.kind) else {
            return;
        };
        if let Some(index) = self.tabs.iter().position(|t| t.path == path) {
            self.active_tab = index;
        } else {
            let title = path.rsplit('/').next().unwrap_or(path).to_owned();
            self.tabs.push(Tab::new(path, &title, kind));
            self.active_tab = self.tabs.len() - 1;
        }
        self.mode = kind.mode();
        self.caret_line = default_caret(path);
    }

    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len().saturating_sub(1);
        }
    }

    pub fn active_path(&self) -> Option<&str> {
        self.active_tab().map(|t| t.path.as_str())
    }
}

fn default_caret(path: &str) -> usize {
    if path.ends_with("main.cpp") {
        16
    } else if path.ends_with("Main.qml") {
        14
    } else {
        1
    }
}

impl eframe::App for FrameApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("header")
            .default_size(52.0)
            .min_size(52.0)
            .max_size(52.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::TOP)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ui, |ui| ui::header(self, ui));

        match self.screen {
            Screen::Start => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(theme::BG))
                    .show(ui, |ui| ui::start_screen(self, ui));
            }
            Screen::Project => {
                egui::Panel::bottom("status")
                    .default_size(30.0)
                    .min_size(30.0)
                    .max_size(30.0)
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::new()
                            .fill(theme::TOP)
                            .inner_margin(egui::Margin::ZERO),
                    )
                    .show(ui, |ui| ui::status_bar(self, ui));

                egui::Panel::left("sidebar")
                    .default_size(224.0)
                    .min_size(224.0)
                    .max_size(224.0)
                    .resizable(false)
                    .frame(
                        egui::Frame::new()
                            .fill(theme::RAIL)
                            .inner_margin(egui::Margin::ZERO),
                    )
                    .show(ui, |ui| ui::sidebar(self, ui));

                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(theme::BG))
                    .show(ui, |ui| {
                        ui::tabs(self, ui);
                        ui::breadcrumb(self, ui);
                        workspace::show(self, ui);
                    });
            }
        }
    }
}

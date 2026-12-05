use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind,
};

use crate::app::{FrameApp, Screen};
use crate::model::{FileKind, Mode};
use crate::theme::*;

fn svg(ui: &egui::Ui, center: Pos2, size: egui::Vec2, uri: &'static str, bytes: &'static [u8]) {
    let rect = Rect::from_center_size(center, size);
    egui::Image::from_bytes(uri, bytes).paint_at(ui, rect);
}

fn modes_width(mode: Mode) -> f32 {
    match mode {
        Mode::Cpp => 50.0,
        Mode::Qml => 50.0,
        Mode::Widgets => 79.0,
    }
}

pub fn header(app: &mut FrameApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let (bar, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 52.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(bar, 0, TOP);
    p.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, LINE),
    );

    match app.screen {
        Screen::Start => {
            p.text(
                Pos2::new(bar.left() + 16.0, bar.center().y),
                Align2::LEFT_CENTER,
                "Frame",
                mono_semibold(22.0),
                TEXT,
            );
        }
        Screen::Project => {
            let name = app
                .project
                .as_ref()
                .map(|p| p.name.clone())
                .unwrap_or_default();
            p.text(
                Pos2::new(bar.left() + 16.0, bar.center().y),
                Align2::LEFT_CENTER,
                &name,
                mono_medium(16.0),
                SUB,
            );
            let name_right = bar.left() + 16.0 + name.chars().count() as f32 * 9.6;
            let actions_left = bar.right() - 16.0 - 312.0;
            mode_switch(app, ui, &bar, (name_right + actions_left) / 2.0);
            actions(app, ui, &bar);
        }
    }
}

fn mode_switch(app: &mut FrameApp, ui: &mut egui::Ui, bar: &Rect, center_x: f32) {
    let p = ui.painter().clone();
    let gap = 4.0;
    let total: f32 = Mode::all()
        .iter()
        .map(|m| modes_width(*m) + if *m == app.mode { 14.0 } else { 0.0 })
        .sum::<f32>()
        + gap * 2.0;
    let mut x = center_x - total / 2.0;
    let y = bar.center().y - 16.0;

    for mode in Mode::all() {
        let w = modes_width(mode) + if mode == app.mode { 14.0 } else { 0.0 };
        let r = Rect::from_min_size(Pos2::new(x, y), egui::vec2(w, 32.0));
        let resp = ui.interact(r, ui.scope_id().with(("mode", mode as u8)), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            app.set_mode(mode);
        }
        if mode == app.mode {
            p.rect_filled(r, CornerRadius::same(6), SELECT);
            p.circle_filled(Pos2::new(r.left() + 17.0, r.center().y), 3.0, AMBER);
            p.text(
                Pos2::new(r.left() + 28.0, r.center().y),
                Align2::LEFT_CENTER,
                mode.label(),
                mono_medium(12.0),
                TEXT,
            );
        } else {
            p.text(
                Pos2::new(r.left() + 14.0, r.center().y),
                Align2::LEFT_CENTER,
                mode.label(),
                mono_medium(12.0),
                SUB,
            );
        }
        x += w + gap;
    }
}

fn actions(app: &mut FrameApp, ui: &mut egui::Ui, bar: &Rect) {
    let p = ui.painter().clone();
    let cy = bar.center().y;
    let right = bar.right() - 16.0;
    let play = Rect::from_min_size(Pos2::new(right - 106.0, cy - 16.0), egui::vec2(106.0, 32.0));
    let build = Rect::from_min_size(
        Pos2::new(play.left() - 8.0 - 96.0, cy - 16.0),
        egui::vec2(96.0, 32.0),
    );
    let search = Rect::from_min_size(
        Pos2::new(build.left() - 8.0 - 94.0, cy - 16.0),
        egui::vec2(94.0, 32.0),
    );

    let sr = ui.interact(search, ui.scope_id().with("cmd"), Sense::click());
    if sr.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    svg(
        ui,
        Pos2::new(search.left() + 16.0, cy),
        egui::vec2(16.0, 16.0),
        "search.svg",
        include_bytes!("../assets/icons/search.svg"),
    );
    let pill = Rect::from_min_size(Pos2::new(search.left() + 32.0, cy - 11.0), egui::vec2(54.0, 22.0));
    p.rect(
        pill,
        CornerRadius::same(4),
        Color32::TRANSPARENT,
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    p.text(
        pill.center(),
        Align2::CENTER_CENTER,
        "Ctrl K",
        mono_medium(11.0),
        QUIET,
    );

    let br = ui.interact(build, ui.scope_id().with("build"), Sense::click());
    if br.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.rect_filled(build, CornerRadius::same(6), FIELD);
    p.rect_stroke(
        build,
        CornerRadius::same(6),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    svg(
        ui,
        Pos2::new(build.left() + 19.0, cy),
        egui::vec2(16.0, 16.0),
        "build.svg",
        include_bytes!("../assets/icons/build.svg"),
    );
    p.text(
        Pos2::new(build.left() + 35.0, cy),
        Align2::LEFT_CENTER,
        "Собрать",
        golos_medium(12.0),
        TEXT,
    );

    let pr = ui.interact(play, ui.scope_id().with("run"), Sense::click());
    if pr.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.rect_filled(play, CornerRadius::same(6), WHITE);
    svg(
        ui,
        Pos2::new(play.left() + 18.0, cy),
        egui::vec2(16.0, 16.0),
        "play.svg",
        include_bytes!("../assets/icons/play.svg"),
    );
    p.text(
        Pos2::new(play.left() + 34.0, cy),
        Align2::LEFT_CENTER,
        "Запустить",
        golos_medium(12.0),
        BLACK,
    );

    if br.clicked() {
        app.status = "Сборка…".to_owned();
    }
    if pr.clicked() {
        app.status = "Запуск…".to_owned();
    }
}

pub fn start_screen(app: &mut FrameApp, ui: &mut egui::Ui) {
    let area = ui.max_rect();
    let p = ui.painter().clone();
    let w = 480.0;
    let heading = 20.0;
    let gap = 12.0;
    let card_h = 60.0;
    let total = heading + gap + card_h;
    let x = area.center().x - w / 2.0;
    let y = area.center().y - total / 2.0 + 4.0;

    p.text(
        Pos2::new(x, y),
        Align2::LEFT_TOP,
        "Недавние проекты",
        golos_medium(17.0),
        TEXT,
    );

    let card = Rect::from_min_size(Pos2::new(x, y + heading + gap), egui::vec2(w, card_h));
    let resp = ui.interact(card, ui.scope_id().with("recent"), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.rect_filled(
        card,
        CornerRadius::same(6),
        if resp.hovered() { SELECT } else { PANEL },
    );
    p.rect_stroke(
        card,
        CornerRadius::same(6),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );

    if let Some(recent) = app.recent.first() {
        p.text(
            Pos2::new(card.left() + 14.0, card.top() + 14.0),
            Align2::LEFT_TOP,
            &recent.name,
            mono_medium(14.0),
            TEXT,
        );
        p.text(
            Pos2::new(card.left() + 14.0, card.top() + 33.0),
            Align2::LEFT_TOP,
            &recent.path,
            mono(12.0),
            QUIET,
        );
        p.text(
            Pos2::new(card.right() - 14.0, card.center().y),
            Align2::RIGHT_CENTER,
            "Открыть",
            golos_medium(12.0),
            AMBER,
        );
    } else {
        p.text(
            card.center(),
            Align2::CENTER_CENTER,
            "Нет недавних проектов",
            golos_medium(12.0),
            QUIET,
        );
    }

    if resp.clicked() && !app.recent.is_empty() {
        app.open_project();
    }
}

pub fn status_bar(app: &mut FrameApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let (bar, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(bar, 0, TOP);
    p.line_segment(
        [bar.left_top(), bar.right_top()],
        Stroke::new(1.0, LINE),
    );
    let cy = bar.center().y;

    svg(
        ui,
        Pos2::new(bar.left() + 18.5, cy),
        egui::vec2(13.0, 13.0),
        "branch.svg",
        include_bytes!("../assets/icons/branch.svg"),
    );
    p.text(
        Pos2::new(bar.left() + 30.0, cy),
        Align2::LEFT_CENTER,
        "main",
        mono(12.0),
        QUIET,
    );
    p.line_segment(
        [
            Pos2::new(bar.left() + 56.0, cy),
            Pos2::new(bar.left() + 68.0, cy),
        ],
        Stroke::new(1.0, LINE),
    );
    svg(
        ui,
        Pos2::new(bar.left() + 76.5, cy),
        egui::vec2(13.0, 13.0),
        "check.svg",
        include_bytes!("../assets/icons/check.svg"),
    );
    p.text(
        Pos2::new(bar.left() + 89.0, cy),
        Align2::LEFT_CENTER,
        &app.status,
        mono(12.0),
        QUIET,
    );

    let lang = app.mode.language();
    let pos = match app.mode {
        Mode::Cpp => format!("Стр {}, стлб 5", app.caret_line),
        Mode::Qml => "Стр 14, стлб 9".to_owned(),
        Mode::Widgets => "420 × 260".to_owned(),
    };
    let right = format!("Qt 6.8 · Debug    {lang}    UTF-8    {pos}");
    p.text(
        Pos2::new(bar.right() - 12.0, cy),
        Align2::RIGHT_CENTER,
        right,
        mono(11.0),
        QUIET,
    );
}

pub fn sidebar(app: &mut FrameApp, ui: &mut egui::Ui) {
    let Some(project) = app.project.as_ref() else {
        return;
    };
    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let (full, _) = ui.allocate_exact_size(
        egui::vec2(224.0, ui.available_height()),
        Sense::hover(),
    );
    let p = ui.painter().clone();

    p.text(
        Pos2::new(full.left() + 16.0, full.top() + 28.0),
        Align2::LEFT_CENTER,
        "Проект",
        golos_medium(13.0),
        TEXT,
    );

    let rows: Vec<(usize, String, FileKind, String)> = project
        .rows()
        .into_iter()
        .map(|(indent, node)| (indent, node.name.clone(), node.kind, node.path.clone()))
        .collect();
    let active_path = app.active_path().map(|s| s.to_owned());
    let mut y = full.top() + 12.0 + 32.0 + 2.0;

    for (indent, name, kind, path) in rows {
        let row = Rect::from_min_size(Pos2::new(full.left() + 8.0, y), egui::vec2(208.0, 30.0));
        let selected = active_path.as_deref() == Some(path.as_str());
        let resp = ui.interact(row, ui.scope_id().with(("tree", path.as_str())), Sense::click());
        if resp.hovered() && kind != FileKind::Folder {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if selected {
            p.rect_filled(row, CornerRadius::same(6), SELECT);
        }

        let text_x = full.left() + 8.0 + if indent == 0 { 8.0 } else { 24.0 };
        if kind == FileKind::Folder {
            svg(
                ui,
                Pos2::new(text_x + 6.0, row.center().y),
                egui::vec2(12.0, 12.0),
                "down.svg",
                include_bytes!("../assets/icons/down.svg"),
            );
            svg(
                ui,
                Pos2::new(text_x + 27.0, row.center().y),
                egui::vec2(14.0, 14.0),
                "folder.svg",
                include_bytes!("../assets/icons/folder.svg"),
            );
            p.text(
                Pos2::new(text_x + 42.0, row.center().y),
                Align2::LEFT_CENTER,
                &name,
                mono(12.0),
                SUB,
            );
        } else {
            let badge_color = if selected { AMBER } else { QUIET };
            let name_color = if selected { TEXT } else { SUB };
            p.text(
                Pos2::new(text_x + 11.0, row.center().y),
                Align2::CENTER_CENTER,
                kind.badge(),
                mono_medium(10.0),
                badge_color,
            );
            p.text(
                Pos2::new(text_x + 30.0, row.center().y),
                Align2::LEFT_CENTER,
                &name,
                mono(12.0),
                name_color,
            );
        }

        if resp.clicked() && kind != FileKind::Folder {
            app.open_file(&path);
        }
        y += 30.0;
    }

    if app.mode == Mode::Widgets {
        let palette_top = full.top() + 356.0;
        p.line_segment(
            [
                Pos2::new(full.left() + 8.0, palette_top),
                Pos2::new(full.left() + 216.0, palette_top),
            ],
            Stroke::new(1.0, LINE),
        );
        p.text(
            Pos2::new(full.left() + 16.0, palette_top + 17.0),
            Align2::LEFT_CENTER,
            "Добавить виджет",
            golos_medium(12.0),
            SUB,
        );
        let items = ["QLabel", "QComboBox", "QLineEdit", "QPushButton", "QCheckBox"];
        let mut py = palette_top + 41.0;
        for label in items {
            let rect = Rect::from_min_size(Pos2::new(full.left() + 8.0, py), egui::vec2(208.0, 28.0));
            let resp = ui.interact(rect, ui.scope_id().with(("pal", label)), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                p.rect_filled(rect, CornerRadius::same(6), SELECT);
            }
            let cx = rect.left() + 14.0;
            let cy = rect.center().y;
            p.line_segment(
                [Pos2::new(cx - 5.0, cy), Pos2::new(cx + 5.0, cy)],
                Stroke::new(1.0, QUIET),
            );
            p.line_segment(
                [Pos2::new(cx, cy - 5.0), Pos2::new(cx, cy + 5.0)],
                Stroke::new(1.0, QUIET),
            );
            p.text(
                Pos2::new(rect.left() + 28.0, cy),
                Align2::LEFT_CENTER,
                label,
                mono(12.0),
                SUB,
            );
            py += 32.0;
        }
    }

    let footer_y = full.bottom() - 25.0;
    p.line_segment(
        [
            Pos2::new(full.left() + 8.0, footer_y),
            Pos2::new(full.left() + 216.0, footer_y),
        ],
        Stroke::new(1.0, LINE),
    );
    svg(
        ui,
        Pos2::new(full.left() + 18.5, footer_y + 17.0),
        egui::vec2(5.0, 5.0),
        "config-dot.svg",
        include_bytes!("../assets/icons/config-dot.svg"),
    );
    p.text(
        Pos2::new(full.left() + 29.0, footer_y + 17.0),
        Align2::LEFT_CENTER,
        "Desktop · Qt 6.8",
        mono(12.0),
        SUB,
    );
}

pub fn tabs(app: &mut FrameApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let (bar, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.0), Sense::hover());
    let full = bar;
    let p = ui.painter().clone();
    p.rect_filled(bar, 0, TOP);
    p.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, LINE),
    );

    let mut x = full.left() + 12.0;
    let mut clicked = None;
    let mut close = None;

    for (i, tab) in app.tabs.iter().enumerate() {
        let active = i == app.active_tab;
        let title_w = tab.title.chars().count() as f32 * 7.2;
        let w = 12.0 + 12.0 + 8.0 + title_w + if active { 8.0 + 12.0 } else { 0.0 } + 12.0;
        let r = Rect::from_min_size(Pos2::new(x, full.top()), egui::vec2(w, 44.0));
        let resp = ui.interact(r, ui.scope_id().with(("tab", i)), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        if active {
            p.rect_filled(
                Rect::from_min_size(Pos2::new(r.left(), r.top()), egui::vec2(w, 2.0)),
                0,
                AMBER,
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(r.left(), r.top() + 2.0), egui::vec2(w, 42.0)),
                0,
                BG,
            );
            p.text(
                Pos2::new(r.left() + 18.0, r.center().y),
                Align2::CENTER_CENTER,
                tab.kind.badge(),
                mono_medium(10.0),
                AMBER,
            );
            p.text(
                Pos2::new(r.left() + 32.0, r.center().y),
                Align2::LEFT_CENTER,
                &tab.title,
                mono_medium(12.0),
                TEXT,
            );
            let close_center = Pos2::new(r.right() - 18.0, r.center().y);
            svg(
                ui,
                close_center,
                egui::vec2(12.0, 12.0),
                "close.svg",
                include_bytes!("../assets/icons/close.svg"),
            );
            let cr = ui.interact(
                Rect::from_center_size(close_center, egui::vec2(20.0, 20.0)),
                ui.scope_id().with(("close", i)),
                Sense::click(),
            );
            if cr.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if cr.clicked() {
                close = Some(i);
            }
        } else {
            p.text(
                Pos2::new(r.left() + 18.0, r.center().y),
                Align2::CENTER_CENTER,
                tab.kind.badge(),
                mono_medium(10.0),
                QUIET,
            );
            p.text(
                Pos2::new(r.left() + 32.0, r.center().y),
                Align2::LEFT_CENTER,
                &tab.title,
                mono_medium(12.0),
                SUB,
            );
        }

        if resp.clicked() {
            clicked = Some(i);
        }
        x += w;
    }

    if let Some(i) = clicked {
        let path = app.tabs[i].path.clone();
        app.open_file(&path);
    }
    if let Some(i) = close {
        app.close_tab(i);
    }

    svg(
        ui,
        Pos2::new(full.right() - 20.0, full.top() + 22.0),
        egui::vec2(16.0, 16.0),
        "layout.svg",
        include_bytes!("../assets/icons/layout.svg"),
    );
}

pub fn breadcrumb(app: &mut FrameApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let (bar, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::hover());
    let full = bar;
    let p = ui.painter().clone();
    p.rect_filled(bar, 0, BG);
    p.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, LINE),
    );

    let (path, kind) = app
        .active_tab()
        .map(|t| (t.path.clone(), t.kind))
        .unwrap_or((String::new(), FileKind::Cpp));
    let (parent, name) = match path.rsplit_once('/') {
        Some((parent, name)) => (parent.to_owned(), name.to_owned()),
        None => (String::new(), path.clone()),
    };

    let cy = bar.center().y;
    let mut x = full.left() + 16.0;
    if !parent.is_empty() {
        p.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            &parent,
            mono(12.0),
            QUIET,
        );
        let parent_w = parent.chars().count() as f32 * 7.2;
        svg(
            ui,
            Pos2::new(x + parent_w + 14.0, cy),
            egui::vec2(12.0, 12.0),
            "chevron.svg",
            include_bytes!("../assets/icons/chevron.svg"),
        );
        x += parent_w + 34.0;
    }
    p.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        &name,
        mono_medium(12.0),
        SUB,
    );

    match app.mode {
        Mode::Qml => {
            let label = "Скрыть предпросмотр";
            let label_w = label.chars().count() as f32 * 7.0;
            let bx = bar.right() - 16.0 - label_w - 26.0;
            svg(
                ui,
                Pos2::new(bx + 7.0, cy),
                egui::vec2(16.0, 16.0),
                "layout.svg",
                include_bytes!("../assets/icons/layout.svg"),
            );
            p.text(
                Pos2::new(bx + 24.0, cy),
                Align2::LEFT_CENTER,
                label,
                golos_medium(12.0),
                SUB,
            );
        }
        _ => {
            p.text(
                Pos2::new(bar.right() - 16.0, cy),
                Align2::RIGHT_CENTER,
                kind.language(),
                mono(11.0),
                QUIET,
            );
        }
    }
}

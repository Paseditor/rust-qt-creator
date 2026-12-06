use std::path::PathBuf;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind,
    UiBuilder, Vec2,
};

use crate::app::{BuildState, ConsoleTab, FrameApp, Screen};
use crate::debug::DebugState;
use crate::lsp::{path_key, Severity};
use crate::model::{FileKind, Mode};
use crate::settings::Kit;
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

fn kit_short(kit: Option<&Kit>) -> String {
    let Some(kit) = kit else {
        return "Комплект не выбран".to_owned();
    };
    let parts: Vec<&str> = kit.name.split('·').map(str::trim).collect();
    if parts.len() >= 2 && parts[1].to_lowercase().contains("mingw") {
        format!("{} · MinGW", parts[0])
    } else {
        kit.name.chars().take(28).collect()
    }
}

fn short_name(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        name.to_owned()
    } else {
        let mut out: String = name.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn header(app: &mut FrameApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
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
            let actions_left = bar.right() - 16.0 - 402.0;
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
        Pos2::new(build.left() - 8.0 - 94.0 - 90.0, cy - 16.0),
        egui::vec2(94.0, 32.0),
    );
    let debug = Rect::from_min_size(
        Pos2::new(build.left() - 8.0 - 82.0, cy - 16.0),
        egui::vec2(82.0, 32.0),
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
    let pill = Rect::from_min_size(
        Pos2::new(search.left() + 32.0, cy - 11.0),
        egui::vec2(54.0, 22.0),
    );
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

    let active = app.debug_active();
    let dr = ui.interact(debug, ui.scope_id().with("debug"), Sense::click());
    if dr.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.rect_filled(debug, CornerRadius::same(6), FIELD);
    p.rect_stroke(
        debug,
        CornerRadius::same(6),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    if active {
        p.circle_filled(Pos2::new(debug.left() + 12.0, cy), 3.0, ERROR);
    }
    p.text(
        Pos2::new(debug.left() + 24.0, cy),
        Align2::LEFT_CENTER,
        if active { "Стоп" } else { "Отладка" },
        golos_medium(12.0),
        TEXT,
    );
    if dr.clicked() {
        if app.debug_active() || app.debug_state() == Some(DebugState::Paused) {
            app.stop_debug();
        } else {
            app.start_debug();
        }
    }

    let running = app.is_running();
    let pr = ui.interact(play, ui.scope_id().with("run"), Sense::click());
    if pr.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.rect_filled(play, CornerRadius::same(6), WHITE);
    if running {
        p.rect_filled(
            Rect::from_center_size(Pos2::new(play.left() + 18.0, cy), egui::vec2(9.0, 9.0)),
            CornerRadius::same(1),
            BLACK,
        );
    } else {
        svg(
            ui,
            Pos2::new(play.left() + 18.0, cy),
            egui::vec2(16.0, 16.0),
            "play.svg",
            include_bytes!("../assets/icons/play.svg"),
        );
    }
    p.text(
        Pos2::new(play.left() + 34.0, cy),
        Align2::LEFT_CENTER,
        if running { "Стоп" } else { "Запустить" },
        golos_medium(12.0),
        BLACK,
    );

    if br.clicked() {
        app.start_build();
    }
    if pr.clicked() {
        if running {
            app.stop_run();
        } else {
            app.start_run();
        }
    }
}

pub fn start_screen(app: &mut FrameApp, ui: &mut egui::Ui) {
    let area = ui.max_rect();
    let p = ui.painter().clone();
    let recents: Vec<(String, PathBuf)> = app
        .settings
        .recents
        .iter()
        .map(|r| (r.name.clone(), r.path.clone()))
        .collect();

    let w = 480.0;
    let heading = 20.0;
    let gap = 12.0;
    let card_h = 60.0;
    let card_gap = 8.0;
    let button_h = 40.0;
    let error_h = if app.start_error.is_some() { 26.0 } else { 0.0 };
    let cards_h = if recents.is_empty() {
        card_h
    } else {
        recents.len() as f32 * (card_h + card_gap) - card_gap
    };
    let total = heading + gap + cards_h + gap + button_h + error_h;
    let x = area.center().x - w / 2.0;
    let y = area.center().y - total / 2.0 + 4.0;

    p.text(
        Pos2::new(x, y),
        Align2::LEFT_TOP,
        "Недавние проекты",
        golos_medium(17.0),
        TEXT,
    );

    let mut cy = y + heading + gap;
    if recents.is_empty() {
        let card = Rect::from_min_size(Pos2::new(x, cy), egui::vec2(w, card_h));
        p.rect_filled(card, CornerRadius::same(6), PANEL);
        p.rect_stroke(
            card,
            CornerRadius::same(6),
            Stroke::new(1.0, LINE),
            StrokeKind::Inside,
        );
        p.text(
            card.center(),
            Align2::CENTER_CENTER,
            "Нет недавних проектов",
            golos_medium(12.0),
            QUIET,
        );
        cy += card_h + gap;
    } else {
        for (index, (name, path)) in recents.iter().enumerate() {
            let card = Rect::from_min_size(Pos2::new(x, cy), egui::vec2(w, card_h));
            let resp = ui.interact(
                card,
                ui.scope_id().with(("recent", index)),
                Sense::click(),
            );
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
            p.text(
                Pos2::new(card.left() + 14.0, card.top() + 14.0),
                Align2::LEFT_TOP,
                short_name(name, 42),
                mono_medium(14.0),
                TEXT,
            );
            p.text(
                Pos2::new(card.left() + 14.0, card.top() + 33.0),
                Align2::LEFT_TOP,
                short_name(&path.display().to_string(), 58),
                mono(12.0),
                QUIET,
            );
            p.text(
                Pos2::new(card.right() - 14.0, card.center().y),
                Align2::RIGHT_CENTER,
                if path.is_dir() { "Открыть" } else { "Нет папки" },
                golos_medium(12.0),
                AMBER,
            );
            if resp.clicked() && path.is_dir() {
                app.open_project(path.clone());
            }
            cy += card_h + card_gap;
        }
        cy += gap - card_gap;
    }

    let open = Rect::from_min_size(Pos2::new(x, cy), egui::vec2(w, button_h));
    let open_resp = ui.interact(open, ui.scope_id().with("open-project"), Sense::click());
    if open_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.rect_filled(
        open,
        CornerRadius::same(6),
        if open_resp.hovered() { SELECT } else { PANEL },
    );
    p.rect_stroke(
        open,
        CornerRadius::same(6),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    svg(
        ui,
        Pos2::new(open.left() + 22.0, open.center().y),
        egui::vec2(14.0, 14.0),
        "folder.svg",
        include_bytes!("../assets/icons/folder.svg"),
    );
    p.text(
        Pos2::new(open.left() + 38.0, open.center().y),
        Align2::LEFT_CENTER,
        "Открыть проект…",
        golos_medium(12.0),
        TEXT,
    );
    p.text(
        Pos2::new(open.right() - 14.0, open.center().y),
        Align2::RIGHT_CENTER,
        "Ctrl O",
        mono(10.0),
        QUIET,
    );
    if open_resp.clicked() {
        app.pick_project();
    }

    if let Some(error) = &app.start_error {
        p.text(
            Pos2::new(x, open.bottom() + 10.0),
            Align2::LEFT_TOP,
            short_name(error, 80),
            mono(11.0),
            ERROR,
        );
    }
}

pub fn status_bar(app: &mut FrameApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let (bar, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(bar, 0, TOP);
    p.line_segment([bar.left_top(), bar.right_top()], Stroke::new(1.0, LINE));
    let cy = bar.center().y;

    svg(
        ui,
        Pos2::new(bar.left() + 18.5, cy),
        egui::vec2(13.0, 13.0),
        "branch.svg",
        include_bytes!("../assets/icons/branch.svg"),
    );
    let branch_label = app.git_branch.clone().unwrap_or_else(|| "—".to_owned());
    let branch_text = short_name(&branch_label, 24);
    let branch_w = branch_text.chars().count() as f32 * 7.2;
    let branch_rect = Rect::from_min_size(
        Pos2::new(bar.left() + 8.0, cy - 15.0),
        Vec2::new(34.0 + branch_w, 30.0),
    );
    let bresp = ui.interact(branch_rect, ui.scope_id().with("status-branch"), Sense::click());
    if bresp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        p.rect_filled(branch_rect, CornerRadius::same(6), SELECT);
    }
    p.text(
        Pos2::new(bar.left() + 30.0, cy),
        Align2::LEFT_CENTER,
        &branch_text,
        mono(12.0),
        if app.git_open { AMBER } else { QUIET },
    );
    if bresp.clicked() {
        app.open_git_panel();
    }

    // Everything after the branch follows its width, so long branch names
    // never overlap the build state.
    let x = branch_rect.right() + 10.0;
    p.line_segment([Pos2::new(x, cy), Pos2::new(x + 12.0, cy)], Stroke::new(1.0, LINE));

    if app.build_state == BuildState::Failed {
        p.circle_filled(Pos2::new(x + 22.0, cy), 4.0, ERROR);
    } else {
        svg(
            ui,
            Pos2::new(x + 22.0, cy),
            egui::vec2(13.0, 13.0),
            "check.svg",
            include_bytes!("../assets/icons/check.svg"),
        );
    }
    p.text(
        Pos2::new(x + 34.0, cy),
        Align2::LEFT_CENTER,
        app.build_state.label(),
        mono(12.0),
        if app.build_state == BuildState::Failed {
            ERROR
        } else {
            QUIET
        },
    );

    let console_btn = Rect::from_min_size(
        Pos2::new(x + 112.0, cy - 11.0),
        egui::vec2(62.0, 22.0),
    );
    let kit_btn = Rect::from_min_size(
        Pos2::new(x + 182.0, cy - 11.0),
        egui::vec2(72.0, 22.0),
    );
    for (rect, label, active) in [
        (console_btn, "Консоль", app.console_visible),
        (kit_btn, "Комплект", app.settings_open),
    ] {
        let resp = ui.interact(
            rect,
            ui.scope_id().with(("status", label)),
            Sense::click(),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            golos_medium(11.0),
            if active { AMBER } else { QUIET },
        );
        if resp.clicked() {
            match label {
                "Консоль" => app.console_visible = !app.console_visible,
                _ => app.open_settings(),
            }
        }
    }

    let state = app.lsp_state();
    if !state.is_empty() {
        let count = app.lsp_count();
        let label = if count > 0 {
            format!("{state} · {count}")
        } else {
            state.to_owned()
        };
        let rect = Rect::from_min_size(
            Pos2::new(x + 256.0, cy - 11.0),
            Vec2::new(112.0, 22.0),
        );
        let resp = ui.interact(rect, ui.scope_id().with("status-problems"), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        p.text(
            Pos2::new(x + 264.0, cy),
            Align2::LEFT_CENTER,
            &label,
            mono(11.0),
            if resp.hovered() {
                TEXT
            } else if count > 0 {
                ERROR
            } else {
                QUIET
            },
        );
        if resp.clicked() && count > 0 {
            app.console_visible = true;
            app.console_tab = ConsoleTab::Problems;
        }
    }

    let lang = app.mode.language();
    let pos = app
        .documents
        .get(app.active_doc)
        .map(|d| format!("Стр {}, стлб 1", d.caret_line))
        .unwrap_or_default();
    let kit = kit_short(app.settings.kit.as_ref());
    let right = format!("{kit} · Debug    {lang}    UTF-8    {pos}");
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
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let (full, _) =
        ui.allocate_exact_size(egui::vec2(224.0, ui.available_height()), Sense::hover());
    let p = ui.painter().clone();

    p.text(
        Pos2::new(full.left() + 16.0, full.top() + 28.0),
        Align2::LEFT_CENTER,
        "Проект",
        golos_medium(13.0),
        TEXT,
    );

    let rows: Vec<(usize, PathBuf, String, FileKind, bool)> = project
        .rows()
        .into_iter()
        .map(|(indent, node)| {
            (
                indent,
                node.path.clone(),
                node.name.clone(),
                node.kind,
                node.expanded,
            )
        })
        .collect();
    let active_path = app.documents.get(app.active_doc).map(|d| d.path.clone());
    let dirty: Vec<PathBuf> = app
        .documents
        .iter()
        .filter(|d| d.dirty)
        .map(|d| d.path.clone())
        .collect();

    let show_palette = app.mode == Mode::Widgets
        && app
            .documents
            .get(app.active_doc)
            .map(|doc| doc.kind == FileKind::Ui)
            .unwrap_or(false);
    let palette_h = if show_palette { 360.0 } else { 0.0 };
    let tree_rect = Rect::from_min_max(
        Pos2::new(full.left(), full.top() + 44.0),
        Pos2::new(full.right(), full.bottom() - 40.0 - palette_h),
    );
    ui.scope_builder(UiBuilder::new().max_rect(tree_rect), |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for (indent, path, name, kind, expanded) in rows {
                    let (row, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 30.0),
                        Sense::click(),
                    );
                    let selected = active_path.as_deref() == Some(path.as_path());
                    let is_folder = kind == FileKind::Folder;
                    if resp.hovered() && !is_folder {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let bg = Rect::from_min_size(
                        Pos2::new(row.left() + 8.0, row.top()),
                        Vec2::new((row.width() - 16.0).max(0.0), 30.0),
                    );
                    let fill = if selected {
                        SELECT
                    } else if resp.hovered() {
                        PANEL
                    } else {
                        Color32::TRANSPARENT
                    };
                    if fill != Color32::TRANSPARENT {
                        ui.painter().rect_filled(bg, CornerRadius::same(6), fill);
                    }

                    let text_x = row.left() + 8.0 + indent as f32 * 16.0 + 8.0;
                    let painter = ui.painter().clone();
                    if is_folder {
                        let icon = if expanded { "down.svg" } else { "chevron.svg" };
                        let bytes: &'static [u8] = if expanded {
                            include_bytes!("../assets/icons/down.svg")
                        } else {
                            include_bytes!("../assets/icons/chevron.svg")
                        };
                        svg(
                            ui,
                            Pos2::new(text_x + 6.0, row.center().y),
                            Vec2::new(12.0, 12.0),
                            icon,
                            bytes,
                        );
                        svg(
                            ui,
                            Pos2::new(text_x + 27.0, row.center().y),
                            Vec2::new(14.0, 14.0),
                            "folder.svg",
                            include_bytes!("../assets/icons/folder.svg"),
                        );
                        painter.text(
                            Pos2::new(text_x + 42.0, row.center().y),
                            Align2::LEFT_CENTER,
                            short_name(&name, 22),
                            mono(12.0),
                            SUB,
                        );
                    } else {
                        let badge = kind.badge();
                        painter.text(
                            Pos2::new(text_x + 11.0, row.center().y),
                            Align2::CENTER_CENTER,
                            badge,
                            mono_medium(if badge.len() > 2 { 8.0 } else { 10.0 }),
                            if selected { AMBER } else { QUIET },
                        );
                        painter.text(
                            Pos2::new(text_x + 30.0, row.center().y),
                            Align2::LEFT_CENTER,
                            short_name(&name, 20),
                            mono(12.0),
                            if selected { TEXT } else { SUB },
                        );
                        if dirty.contains(&path) {
                            painter.circle_filled(
                                Pos2::new(row.right() - 18.0, row.center().y),
                                2.5,
                                AMBER,
                            );
                        }
                    }

                    if resp.clicked() {
                        if is_folder {
                            app.toggle_folder(&path);
                        } else {
                            app.open_file(path);
                        }
                    }
                }
            });
    });

    if show_palette {
        let palette_top = full.bottom() - 40.0 - palette_h;
        p.line_segment(
            [
                Pos2::new(full.left() + 8.0, palette_top),
                Pos2::new(full.left() + 216.0, palette_top),
            ],
            Stroke::new(1.0, LINE),
        );
        p.text(
            Pos2::new(full.left() + 16.0, palette_top + 18.0),
            Align2::LEFT_CENTER,
            "Добавить виджет",
            golos_medium(12.0),
            SUB,
        );
        let list_rect = Rect::from_min_max(
            Pos2::new(full.left(), palette_top + 40.0),
            Pos2::new(full.right(), full.bottom() - 40.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(list_rect), |ui| {
            egui::ScrollArea::vertical()
                .id_salt("designer-palette")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for kind in crate::designer::WidgetKind::all() {
                        let (row, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 30.0),
                            Sense::hover(),
                        );
                        let rect = Rect::from_min_size(
                            Pos2::new(row.left() + 8.0, row.top()),
                            Vec2::new(208.0, 28.0),
                        );
                        let resp = ui.interact(
                            rect,
                            ui.scope_id().with(("palette", kind.label())),
                            Sense::click_and_drag(),
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(if resp.dragged() {
                                CursorIcon::Grabbing
                            } else {
                                CursorIcon::Grab
                            });
                            ui.painter().rect_filled(rect, CornerRadius::same(6), SELECT);
                        }
                        if resp.drag_started() {
                            app.designer_drag = Some(kind);
                        }
                        let cx = rect.left() + 14.0;
                        let cy = rect.center().y;
                        let painter = ui.painter();
                        painter.line_segment(
                            [Pos2::new(cx - 5.0, cy), Pos2::new(cx + 5.0, cy)],
                            Stroke::new(1.0, QUIET),
                        );
                        painter.line_segment(
                            [Pos2::new(cx, cy - 5.0), Pos2::new(cx, cy + 5.0)],
                            Stroke::new(1.0, QUIET),
                        );
                        painter.text(
                            Pos2::new(rect.left() + 28.0, cy),
                            Align2::LEFT_CENTER,
                            kind.label(),
                            mono(12.0),
                            SUB,
                        );
                        if resp.clicked() {
                            app.designer_add(kind);
                        }
                        if resp.drag_stopped() {
                            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                                app.designer_drop(kind, pos);
                            } else {
                                app.designer_add(kind);
                            }
                        }
                    }
                });
        });
        if let Some(kind) = app.designer_drag {
            if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                let painter = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    ui.scope_id().with("designer-drag"),
                ));
                painter.text(
                    pos + Vec2::new(12.0, 12.0),
                    Align2::LEFT_TOP,
                    kind.label(),
                    mono(11.0),
                    AMBER,
                );
            }
            if ui.input(|i| !i.pointer.any_down()) {
                app.designer_drag = None;
            }
        }
    }

    let footer_y = full.bottom() - 40.0;
    p.line_segment(
        [
            Pos2::new(full.left() + 8.0, footer_y),
            Pos2::new(full.left() + 216.0, footer_y),
        ],
        Stroke::new(1.0, LINE),
    );
    let footer = Rect::from_min_size(
        Pos2::new(full.left(), footer_y),
        Vec2::new(full.width(), 40.0),
    );
    let footer_resp = ui.interact(
        footer,
        ui.scope_id().with("kit-footer"),
        Sense::click(),
    );
    if footer_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    svg(
        ui,
        Pos2::new(full.left() + 18.5, footer.center().y),
        Vec2::new(5.0, 5.0),
        "config-dot.svg",
        include_bytes!("../assets/icons/config-dot.svg"),
    );
    p.text(
        Pos2::new(full.left() + 29.0, footer.center().y),
        Align2::LEFT_CENTER,
        short_name(&kit_short(app.settings.kit.as_ref()), 24),
        mono(12.0),
        if footer_resp.hovered() { TEXT } else { SUB },
    );
    if footer_resp.clicked() {
        app.open_settings();
    }
}

pub fn tabs(app: &mut FrameApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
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

    for (i, doc) in app.documents.iter().enumerate() {
        let active = i == app.active_doc;
        let title_w = doc.title.chars().count() as f32 * 7.2;
        let badge_w = (doc.kind.badge().chars().count() as f32 * 6.0).max(12.0);
        let mut w = 12.0 + badge_w + 8.0 + title_w + 12.0;
        if active {
            w += 8.0 + 12.0;
        }
        if doc.dirty {
            w += 10.0;
        }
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
                Pos2::new(r.left() + 12.0 + badge_w / 2.0, r.center().y),
                Align2::CENTER_CENTER,
                doc.kind.badge(),
                mono_medium(if doc.kind.badge().len() > 2 { 8.0 } else { 10.0 }),
                AMBER,
            );
            p.text(
                Pos2::new(r.left() + 20.0 + badge_w, r.center().y),
                Align2::LEFT_CENTER,
                &doc.title,
                mono_medium(12.0),
                TEXT,
            );
            if doc.dirty {
                p.circle_filled(Pos2::new(r.right() - 40.0, r.center().y), 2.5, AMBER);
            }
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
                Pos2::new(r.left() + 12.0 + badge_w / 2.0, r.center().y),
                Align2::CENTER_CENTER,
                doc.kind.badge(),
                mono_medium(if doc.kind.badge().len() > 2 { 8.0 } else { 10.0 }),
                QUIET,
            );
            p.text(
                Pos2::new(r.left() + 20.0 + badge_w, r.center().y),
                Align2::LEFT_CENTER,
                &doc.title,
                mono_medium(12.0),
                SUB,
            );
            if doc.dirty {
                p.circle_filled(Pos2::new(r.right() - 12.0, r.center().y), 2.5, AMBER);
            }
        }

        if resp.clicked() {
            clicked = Some(i);
        }
        x += w;
    }

    if let Some(i) = clicked {
        app.close_completion();
        app.active_doc = i;
        if let Some(doc) = app.documents.get(i) {
            app.mode = doc.kind.mode();
        }
        if app.find_open {
            // Matches and highlights belong to the now-active document.
            app.refresh_matches();
            app.find_index = 0;
        }
    }
    if let Some(i) = close {
        app.close_doc(i);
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
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let (bar, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), Sense::hover());
    let full = bar;
    let p = ui.painter().clone();
    p.rect_filled(bar, 0, BG);
    p.line_segment(
        [bar.left_bottom(), bar.right_bottom()],
        Stroke::new(1.0, LINE),
    );

    let doc = app.documents.get(app.active_doc);
    let (relative, _kind) = doc
        .map(|d| {
            let rel = app
                .project
                .as_ref()
                .map(|p| p.relative(&d.path))
                .unwrap_or_else(|| d.path.display().to_string());
            (rel, d.kind)
        })
        .unwrap_or_else(|| {
            (
                app.project
                    .as_ref()
                    .map(|p| p.name.clone())
                    .unwrap_or_default(),
                FileKind::Text,
            )
        });
    let (parent, name) = match relative.rsplit_once('/') {
        Some((parent, name)) => (parent.to_owned(), name.to_owned()),
        None => (String::new(), relative.clone()),
    };

    let cy = bar.center().y;
    let mut x = full.left() + 16.0;
    if !parent.is_empty() {
        p.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            short_name(&parent, 36),
            mono(12.0),
            QUIET,
        );
        let parent_w = parent.chars().count().min(36) as f32 * 7.2;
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
    if app.mode == Mode::Qml {
        let label = if app.preview_visible {
            "Скрыть предпросмотр"
        } else {
            "Показать предпросмотр"
        };
        let label_w = label.chars().count() as f32 * 7.0;
        let bx = bar.right() - 16.0 - label_w - 26.0;
        let btn = Rect::from_min_size(
            Pos2::new(bx - 6.0, cy - 16.0),
            Vec2::new(label_w + 38.0, 32.0),
        );
        let resp = ui.interact(btn, ui.scope_id().with("preview-toggle"), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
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
            if resp.hovered() { TEXT } else { SUB },
        );
        if resp.clicked() {
            app.preview_visible = !app.preview_visible;
        }
    } else {
        p.text(
            Pos2::new(bar.right() - 16.0, cy),
            Align2::RIGHT_CENTER,
            app.mode.short_label(),
            mono(11.0),
            QUIET,
        );
    }
}

pub fn console(app: &mut FrameApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let (header, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(header, 0, TOP);
    p.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, LINE),
    );

    let problem_count = app.problems().len();
    let error_count = app.build_problems.len();
    let tabs = [
        (ConsoleTab::Build, "Сборка".to_owned()),
        (
            ConsoleTab::Problems,
            if problem_count > 0 {
                format!("Проблемы {problem_count}")
            } else {
                "Проблемы".to_owned()
            },
        ),
        (
            ConsoleTab::Errors,
            if error_count > 0 {
                format!("Ошибки {error_count}")
            } else {
                "Ошибки".to_owned()
            },
        ),
    ];
    let mut tab_x = header.left() + 12.0;
    for (tab, label) in tabs {
        let width = 60.0 + label.chars().count().saturating_sub(7) as f32 * 6.0;
        let rect = Rect::from_min_size(
            Pos2::new(tab_x, header.center().y - 11.0),
            Vec2::new(width, 22.0),
        );
        let resp = ui.allocate_rect(rect, Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let active = app.console_tab == tab;
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            &label,
            golos_medium(11.0),
            if active {
                TEXT
            } else if resp.hovered() {
                AMBER
            } else {
                QUIET
            },
        );
        if active {
            p.line_segment(
                [
                    Pos2::new(rect.left() + 6.0, rect.bottom() + 2.0),
                    Pos2::new(rect.right() - 6.0, rect.bottom() + 2.0),
                ],
                Stroke::new(2.0, AMBER),
            );
        }
        if resp.clicked() {
            app.console_tab = tab;
        }
        tab_x = rect.right() + 8.0;
    }

    let clear = Rect::from_min_size(
        Pos2::new(header.right() - 92.0, header.center().y - 11.0),
        Vec2::new(62.0, 22.0),
    );
    let close = Rect::from_min_size(
        Pos2::new(header.right() - 26.0, header.center().y - 11.0),
        Vec2::new(18.0, 22.0),
    );
    let clear_resp = ui.allocate_rect(clear, Sense::click());
    if clear_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.text(
        clear.center(),
        Align2::CENTER_CENTER,
        "Очистить",
        golos_medium(11.0),
        if clear_resp.hovered() { TEXT } else { QUIET },
    );
    let close_resp = ui.allocate_rect(close, Sense::click());
    if close_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    p.text(
        close.center(),
        Align2::CENTER_CENTER,
        "×",
        golos_medium(14.0),
        if close_resp.hovered() { TEXT } else { QUIET },
    );
    if clear_resp.clicked() {
        app.clear_console();
    }
    if close_resp.clicked() {
        app.console_visible = false;
    }

    if app.console_tab == ConsoleTab::Problems {
        problems(app, ui);
        return;
    }
    if app.console_tab == ConsoleTab::Errors {
        build_errors(app, ui);
        return;
    }

    if app.console.is_empty() {
        p.text(
            Pos2::new(header.left() + 12.0, header.bottom() + 18.0),
            Align2::LEFT_CENTER,
            "Нет вывода",
            mono(11.0),
            QUIET,
        );
        return;
    }

    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
            for line in &app.console {
                let color = if line.starts_with("Не удалось")
                    || line.starts_with("Ошибка")
                    || line.starts_with("Процесс завершился")
                    || line.contains("error:")
                {
                    ERROR
                } else {
                    SUB
                };
                ui.label(egui::RichText::new(line).font(mono(11.0)).color(color));
            }
        });
}

fn problems(app: &mut FrameApp, ui: &mut egui::Ui) {
    let problems = app.sorted_problems();
    if problems.is_empty() {
        ui.label(
            egui::RichText::new("Проблем не найдено")
                .font(mono(11.0))
                .color(QUIET),
        );
        return;
    }
    let root = app.project.as_ref().map(|project| project.root.clone());
    let mut jump = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);
            for (path, diagnostic) in &problems {
                let relative = root
                    .as_ref()
                    .and_then(|root| path.strip_prefix(root).ok())
                    .unwrap_or(path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let color = match diagnostic.severity {
                    Severity::Error => ERROR,
                    Severity::Warning => AMBER,
                    Severity::Info | Severity::Hint => TEAL,
                };
                let message = diagnostic.message.replace('\n', " ");
                let text = format!(
                    "● {relative}:{}:{}  {message}",
                    diagnostic.line, diagnostic.column
                );
                let (row, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 18.0),
                    Sense::hover(),
                );
                let response = ui.interact(
                    row,
                    ui.make_persistent_id(("problem", path.clone(), diagnostic.line)),
                    Sense::click(),
                );
                if response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    ui.painter().rect_filled(row, 0, SELECT);
                }
                ui.painter().text(
                    Pos2::new(row.left() + 4.0, row.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    mono(11.0),
                    if response.hovered() { TEXT } else { color },
                );
                if response.clicked() {
                    jump = Some((path.clone(), diagnostic.line));
                }
            }
        });
    if let Some((path, line)) = jump {
        app.open_file(path);
        if let Some(doc) = app.documents.get_mut(app.active_doc) {
            doc.goto_line = Some(line);
        }
    }
}

fn build_errors(app: &mut FrameApp, ui: &mut egui::Ui) {
    let problems = app.build_problems.clone();
    if problems.is_empty() {
        ui.label(
            egui::RichText::new("Ошибок нет")
                .font(mono(11.0))
                .color(QUIET),
        );
        return;
    }
    let root = app.project.as_ref().map(|project| project.root.clone());
    let mut jump = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);
            for (index, problem) in problems.iter().enumerate() {
                let relative = root
                    .as_ref()
                    .and_then(|root| problem.path.strip_prefix(root).ok())
                    .unwrap_or(&problem.path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let color = if problem.error { ERROR } else { AMBER };
                let text = format!(
                    "{}:{}:{}  {}",
                    relative,
                    problem.line,
                    problem.column.max(1),
                    problem.message
                );
                let (row, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 18.0),
                    Sense::hover(),
                );
                let response = ui.interact(
                    row,
                    ui.make_persistent_id(("build-error", index)),
                    Sense::click(),
                );
                if response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    ui.painter().rect_filled(row, 0, SELECT);
                }
                ui.painter().text(
                    Pos2::new(row.left() + 4.0, row.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    mono(11.0),
                    if response.hovered() { TEXT } else { color },
                );
                if response.clicked() {
                    jump = Some((problem.path.clone(), problem.line, problem.column));
                }
            }
        });
    if let Some((path, line, column)) = jump {
        let key = path_key(&path);
        app.open_file(path);
        // A best-effort path may not open; only jump when the click really
        // landed on the active document.
        if let Some(doc) = app.documents.get_mut(app.active_doc) {
            if path_key(&doc.path) == key {
                doc.goto_line = Some(line);
                doc.goto_column = Some(column);
            }
        }
    }
}

pub fn git_panel(app: &mut FrameApp, ui: &mut egui::Ui) {
    // One outer scroll: with a tall console or a small window the panel
    // shrinks to ~100 px, and without it the commit button clips.
    egui::ScrollArea::vertical()
        .id_salt("git-panel-body")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Git")
                        .font(golos_medium(13.0))
                        .color(TEXT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("×").clicked() {
                        app.git_open = false;
                    }
                });
            });

            if app.git_repo.is_none() {
                ui.add_space(8.0);
                // "git не найден" lives in git_error; without it the panel
                // falls back to the honest "not a repository" message.
                ui.label(
                    egui::RichText::new(
                        app.git_error
                            .as_deref()
                            .unwrap_or("Проект не является Git-репозиторием"),
                    )
                    .font(golos_medium(12.0))
                    .color(QUIET),
                );
                return;
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let branch = app.git_branch.clone().unwrap_or_else(|| "—".to_owned());
                ui.label(egui::RichText::new(branch).font(mono(12.0)).color(SUB));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Обновить").clicked() {
                        app.refresh_git();
                    }
                });
            });

            ui.add_space(8.0);
            let mut picked: Option<usize> = None;
            egui::ScrollArea::vertical()
                .id_salt("git-files")
                .max_height(150.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if app.git_entries.is_empty() {
                        ui.label(
                            egui::RichText::new(if app.git_error.is_some() {
                                "Статус недоступен"
                            } else {
                                "Нет изменений"
                            })
                            .font(mono(11.0))
                            .color(QUIET),
                        );
                        return;
                    }
                    for (index, entry) in app.git_entries.iter().enumerate() {
                        let label = format!("{}  {}", entry.code, entry.path.display());
                        let resp = ui.selectable_label(
                            app.git_selected == Some(index),
                            egui::RichText::new(label).font(mono(11.0)).color(TEXT),
                        );
                        if resp.clicked() {
                            picked = Some(index);
                        }
                    }
                });
            if let Some(index) = picked {
                app.git_selected = Some(index);
                app.git_diff_selected();
            }

            ui.add_space(4.0);
            // Untracked files are not in the index: unstaging them is a
            // no-op, so the button stays disabled instead of turning red.
            let unstaged_ok = app
                .git_selected
                .and_then(|index| app.git_entries.get(index))
                .map(|entry| entry.code != "??")
                .unwrap_or(false);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(app.git_selected.is_some(), |ui| {
                    if ui.button("Индексировать").clicked() {
                        app.git_stage_selected();
                    }
                });
                ui.add_enabled_ui(unstaged_ok, |ui| {
                    if ui.button("Снять с индекса").clicked() {
                        app.git_unstage_selected();
                    }
                });
            });

            // Commit controls sit above the diff so a tall diff preview
            // never pushes them out of the panel.
            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::singleline(&mut app.git_message)
                    .hint_text("Сообщение коммита")
                    .id_salt("git-message")
                    .desired_width(ui.available_width())
                    .font(mono(11.0)),
            );
            ui.add_space(4.0);
            ui.add_enabled_ui(!app.git_message.trim().is_empty(), |ui| {
                if ui.button("Закоммитить").clicked() {
                    app.git_commit();
                }
            });

            if let Some(err) = app.git_error.clone() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(err).font(mono(11.0)).color(ERROR));
            }

            ui.add_space(8.0);
            let total = app.git_diff.lines().count();
            egui::ScrollArea::vertical()
                .id_salt("git-diff")
                .max_height(180.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // ponytail: render cap, a huge diff would stall the frame
                    for line in app.git_diff.lines().take(2000) {
                        ui.label(egui::RichText::new(line).font(mono(10.0)).color(SUB));
                    }
                    if total > 2000 {
                        ui.label(egui::RichText::new("…").font(mono(10.0)).color(QUIET));
                    }
                });
        });
}

pub fn settings_window(app: &mut FrameApp, ctx: &egui::Context) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.settings_open = false;
    }
    egui::Window::new("Комплект и сборка")
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(760.0)
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "Текущий комплект: {}",
                    kit_short(app.settings.kit.as_ref())
                ))
                .font(golos_medium(12.0))
                .color(QUIET),
            );
            ui.add_space(8.0);

            let field = |ui: &mut egui::Ui, label: &str, value: &mut String| {
                ui.label(
                    egui::RichText::new(label)
                        .font(golos_medium(12.0))
                        .color(SUB),
                );
                ui.add(
                    egui::TextEdit::singleline(value)
                        .font(mono(11.0))
                        .desired_width(f32::INFINITY),
                );
                ui.end_row();
            };

            egui::Grid::new("frame-settings")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    field(ui, "qmake", &mut app.settings_form.qmake);
                    field(ui, "mingw32-make", &mut app.settings_form.make);
                    field(ui, "Qt bin", &mut app.settings_form.qt_bin);
                    field(ui, "Make bin", &mut app.settings_form.make_bin);
                    field(ui, "Папка сборки", &mut app.settings_form.build_dir);
                    field(ui, "Запускать", &mut app.settings_form.run_target);
                });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Определить автоматически").clicked() {
                    app.auto_detect();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Сохранить").clicked() {
                        app.save_settings();
                    }
                    if ui.button("Отмена").clicked() {
                        app.settings_open = false;
                    }
                });
            });
        });
}

pub fn close_window(app: &mut FrameApp, ctx: &egui::Context) {
    let Some(index) = app.close_request else {
        return;
    };
    let title = app
        .documents
        .get(index)
        .map(|d| d.title.clone())
        .unwrap_or_default();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.cancel_close();
        return;
    }
    egui::Window::new("Несохранённые изменения")
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new(format!("Сохранить «{title}» перед закрытием?"))
                    .font(golos_medium(13.0))
                    .color(TEXT),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Сохранить").clicked() {
                    app.confirm_close(true);
                }
                if ui.button("Не сохранять").clicked() {
                    app.confirm_close(false);
                }
                if ui.button("Отмена").clicked() {
                    app.cancel_close();
                }
            });
        });
}

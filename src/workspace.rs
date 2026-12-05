use eframe::egui::{
    self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, UiBuilder, Vec2,
};

use crate::app::FrameApp;
use crate::editor;
use crate::model::{FileKind, Mode};
use crate::project::{FileNode, Project};
use crate::theme::*;

pub fn show(app: &mut FrameApp, ui: &mut egui::Ui) {
    match app.mode {
        Mode::Cpp => cpp_body(app, ui),
        Mode::Qml => qml_body(app, ui),
        Mode::Widgets => widgets_body(ui, app),
    }
}

fn empty_state(ui: &mut egui::Ui, text: &str) {
    let r = ui.available_rect_before_wrap();
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        golos_medium(13.0),
        QUIET,
    );
}

fn cpp_body(app: &mut FrameApp, ui: &mut egui::Ui) {
    let index = app.active_doc;
    let Some(doc) = app.documents.get_mut(index) else {
        empty_state(ui, "Нет открытых файлов");
        return;
    };
    let lang = doc.kind.lang();
    let changed = editor::code_editor(ui, &mut doc.text, lang, &mut doc.caret_line);
    if changed {
        doc.dirty = true;
    }
}

fn qml_body(app: &mut FrameApp, ui: &mut egui::Ui) {
    let index = app.active_doc;
    let Some(doc) = app.documents.get_mut(index) else {
        empty_state(ui, "Нет открытых файлов");
        return;
    };
    let area = ui.available_rect_before_wrap();
    let left = Rect::from_min_size(
        area.min,
        Vec2::new((area.width() * 0.55).max(320.0), area.height()),
    );
    let right = Rect::from_min_size(
        Pos2::new(left.right() + 1.0, area.top()),
        Vec2::new((area.right() - left.right() - 1.0).max(160.0), area.height()),
    );
    ui.painter().line_segment(
        [left.right_top(), left.right_bottom()],
        Stroke::new(1.0, LINE),
    );
    let lang = doc.kind.lang();
    ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
        let changed = editor::code_editor(ui, &mut doc.text, lang, &mut doc.caret_line);
        if changed {
            doc.dirty = true;
        }
    });
    ui.scope_builder(UiBuilder::new().max_rect(right), qml_preview);
}

fn qml_preview(ui: &mut egui::Ui) {
    let r = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(r, 0, BG);

    let header = Rect::from_min_size(r.min, Vec2::new(r.width(), 40.0));
    p.rect_filled(header, 0, TOP);
    p.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, LINE),
    );
    p.circle_filled(Pos2::new(r.left() + 15.0, header.center().y), 2.5, GREEN);
    p.text(
        Pos2::new(r.left() + 26.0, header.center().y),
        Align2::LEFT_CENTER,
        "Предпросмотр",
        golos_medium(13.0),
        SUB,
    );
    p.text(
        Pos2::new(r.right() - 12.0, header.center().y),
        Align2::RIGHT_CENTER,
        "800 × 480    48%    макет",
        mono(11.0),
        QUIET,
    );

    let footer = Rect::from_min_size(
        Pos2::new(r.left(), r.bottom() - 36.0),
        Vec2::new(r.width(), 36.0),
    );
    p.rect_filled(footer, 0, TOP);
    p.line_segment(
        [footer.left_top(), footer.right_top()],
        Stroke::new(1.0, LINE),
    );
    p.text(
        Pos2::new(r.left() + 12.0, footer.center().y),
        Align2::LEFT_CENTER,
        "Данные предпросмотра",
        mono(11.0),
        QUIET,
    );
    p.text(
        Pos2::new(r.right() - 12.0, footer.center().y),
        Align2::RIGHT_CENTER,
        "Демо-приёмник",
        mono(11.0),
        QUIET,
    );

    let canvas = Rect::from_min_max(
        Pos2::new(r.left(), header.bottom() + 1.0),
        Pos2::new(r.right(), footer.top() - 1.0),
    );
    let cw = 384.0_f32.min((canvas.width() - 40.0).max(240.0));
    let ch = (cw * 230.0 / 384.0).min((canvas.height() - 70.0).max(160.0));
    let card = Rect::from_center_size(canvas.center() - Vec2::new(0.0, 8.0), Vec2::new(cw, ch));

    let card_bg = Color32::from_rgb(0x10, 0x1c, 0x22);
    let card_line = Color32::from_rgb(0x2c, 0x3a, 0x40);
    let card_text = Color32::from_rgb(0xdf, 0xe6, 0xe6);
    p.rect_filled(card, CornerRadius::same(8), card_bg);
    p.rect_stroke(
        card,
        CornerRadius::same(8),
        Stroke::new(1.0, card_line),
        StrokeKind::Inside,
    );

    let inner = card.shrink(19.0);
    p.text(
        inner.min,
        Align2::LEFT_TOP,
        "GNSS Console",
        golos_medium(17.0),
        card_text,
    );
    p.circle_filled(
        Pos2::new(inner.right() - 34.0, inner.top() + 8.0),
        2.5,
        GREEN,
    );
    p.text(
        Pos2::new(inner.right(), inner.top() + 8.0),
        Align2::RIGHT_CENTER,
        "3D FIX",
        mono(10.0),
        GREEN,
    );
    p.line_segment(
        [
            Pos2::new(inner.left(), inner.top() + 28.0),
            Pos2::new(inner.right(), inner.top() + 28.0),
        ],
        Stroke::new(1.0, card_line),
    );

    let label = |s: &str| s.to_owned();
    let lat = label("LAT");
    let lon = label("LON");
    p.text(
        Pos2::new(inner.left(), inner.top() + 44.0),
        Align2::LEFT_TOP,
        lat,
        mono(10.0),
        QUIET,
    );
    p.text(
        Pos2::new(inner.left(), inner.top() + 62.0),
        Align2::LEFT_TOP,
        "59.9375° N",
        mono_medium(25.0),
        card_text,
    );
    p.text(
        Pos2::new(inner.left() + inner.width() * 0.57, inner.top() + 44.0),
        Align2::LEFT_TOP,
        lon,
        mono(10.0),
        QUIET,
    );
    p.text(
        Pos2::new(inner.left() + inner.width() * 0.57, inner.top() + 62.0),
        Align2::LEFT_TOP,
        "30.3086° E",
        mono_medium(25.0),
        card_text,
    );
    p.line_segment(
        [
            Pos2::new(inner.left(), inner.top() + 104.0),
            Pos2::new(inner.right(), inner.top() + 104.0),
        ],
        Stroke::new(1.0, card_line),
    );

    let tele = inner.top() + 120.0;
    p.text(
        Pos2::new(inner.left(), tele),
        Align2::LEFT_TOP,
        "SATELLITES",
        mono(10.0),
        QUIET,
    );
    p.text(
        Pos2::new(inner.left(), tele + 16.0),
        Align2::LEFT_TOP,
        "18 / 27",
        mono_medium(17.0),
        card_text,
    );
    let hx = inner.left() + inner.width() * 0.47;
    p.text(
        Pos2::new(hx, tele),
        Align2::LEFT_TOP,
        "HDOP",
        mono(10.0),
        QUIET,
    );
    p.text(
        Pos2::new(hx, tele + 16.0),
        Align2::LEFT_TOP,
        "0.8",
        mono_medium(17.0),
        card_text,
    );
    p.text(
        Pos2::new(inner.right(), tele),
        Align2::RIGHT_TOP,
        "UPDATE",
        mono(10.0),
        QUIET,
    );
    p.text(
        Pos2::new(inner.right(), tele + 16.0),
        Align2::RIGHT_TOP,
        "1 Hz",
        mono_medium(17.0),
        card_text,
    );

    p.text(
        Pos2::new(card.center().x, card.bottom() + 18.0),
        Align2::CENTER_CENTER,
        "root   ApplicationWindow",
        mono(11.0),
        QUIET,
    );
}

fn widgets_body(ui: &mut egui::Ui, app: &mut FrameApp) {
    let index = app.active_doc;
    let is_ui = app
        .documents
        .get(index)
        .map(|doc| doc.kind == FileKind::Ui)
        .unwrap_or(false);
    if !is_ui {
        if let Some(path) = app.project.as_ref().and_then(first_ui) {
            app.open_file(path);
        }
    }
    let index = app.active_doc;
    let Some(doc) = app.documents.get_mut(index) else {
        empty_state(ui, "В проекте нет .ui-файлов");
        return;
    };
    if doc.kind != FileKind::Ui {
        empty_state(ui, "В проекте нет .ui-файлов");
        return;
    }

    let area = ui.available_rect_before_wrap();
    let left = Rect::from_min_size(
        area.min,
        Vec2::new((area.width() * 0.45).max(300.0), area.height()),
    );
    let right = Rect::from_min_size(
        Pos2::new(left.right() + 1.0, area.top()),
        Vec2::new((area.right() - left.right() - 1.0).max(240.0), area.height()),
    );
    ui.painter().line_segment(
        [left.right_top(), left.right_bottom()],
        Stroke::new(1.0, LINE),
    );
    let lang = doc.kind.lang();
    ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
        let changed = editor::code_editor(ui, &mut doc.text, lang, &mut doc.caret_line);
        if changed {
            doc.dirty = true;
        }
    });
    ui.scope_builder(UiBuilder::new().max_rect(right), widgets_designer);
}

fn first_ui(project: &Project) -> Option<std::path::PathBuf> {
    fn walk(nodes: &[FileNode], out: &mut Option<std::path::PathBuf>) {
        for node in nodes {
            if node.kind == FileKind::Ui {
                *out = Some(node.path.clone());
                return;
            }
            if !node.children.is_empty() {
                walk(&node.children, out);
                if out.is_some() {
                    return;
                }
            }
        }
    }
    let mut out = None;
    walk(&project.tree, &mut out);
    out
}

fn widgets_designer(ui: &mut egui::Ui) {
    let area = ui.available_rect_before_wrap();
    let inspector_w = 256.0;
    let canvas_w = (area.width() - inspector_w - 1.0).max(320.0);
    let canvas = Rect::from_min_size(area.min, Vec2::new(canvas_w, area.height()));
    let divider_x = canvas.right();
    let inspector = Rect::from_min_size(
        Pos2::new(divider_x + 1.0, area.top()),
        Vec2::new((area.right() - divider_x - 1.0).max(160.0), area.height()),
    );
    let p = ui.painter().clone();
    p.line_segment(
        [
            Pos2::new(divider_x, area.top()),
            Pos2::new(divider_x, area.bottom()),
        ],
        Stroke::new(1.0, LINE),
    );

    let header = Rect::from_min_size(canvas.min, Vec2::new(canvas.width(), 40.0));
    p.rect_filled(header, 0, TOP);
    p.line_segment(
        [header.left_bottom(), header.right_bottom()],
        Stroke::new(1.0, LINE),
    );
    for dx in [-3.0_f32, 1.0] {
        for dy in [-3.0_f32, 1.0] {
            p.rect_stroke(
                Rect::from_min_size(
                    Pos2::new(header.left() + 16.0 + dx, header.center().y - 2.0 + dy),
                    Vec2::new(3.0, 3.0),
                ),
                CornerRadius::ZERO,
                Stroke::new(1.0, QUIET),
                StrokeKind::Inside,
            );
        }
    }
    p.text(
        Pos2::new(header.left() + 32.0, header.center().y),
        Align2::LEFT_CENTER,
        "Сетка 8 px",
        mono(11.0),
        QUIET,
    );
    p.text(
        Pos2::new(header.right() - 12.0, header.center().y),
        Align2::RIGHT_CENTER,
        "420 × 260    95%",
        mono(11.0),
        QUIET,
    );

    let body = Rect::from_min_max(
        Pos2::new(canvas.left(), header.bottom() + 1.0),
        canvas.max,
    );
    let dw = 420.0_f32.min((body.width() - 80.0).max(300.0));
    let dh = 260.0_f32.min((body.height() - 80.0).max(200.0));
    let dialog = Rect::from_center_size(body.center(), Vec2::new(dw, dh));

    p.text(
        Pos2::new(dialog.left(), dialog.top() - 14.0),
        Align2::LEFT_CENTER,
        "ConnectionDialog",
        mono(10.0),
        SUB,
    );
    p.text(
        Pos2::new(dialog.right(), dialog.top() - 14.0),
        Align2::RIGHT_CENTER,
        "QDialog",
        mono(10.0),
        QUIET,
    );

    let dialog_bg = Color32::from_rgb(0xf2, 0xf0, 0xe7);
    let dialog_text = Color32::from_rgb(0x22, 0x24, 0x21);
    let field_bg = Color32::from_rgb(0xfa, 0xf9, 0xf4);
    let field_line = Color32::from_rgb(0xd9, 0xd6, 0xcc);
    p.rect_filled(dialog, CornerRadius::same(8), dialog_bg);
    p.rect_stroke(
        dialog,
        CornerRadius::same(8),
        Stroke::new(1.0, field_line),
        StrokeKind::Inside,
    );

    p.text(
        Pos2::new(dialog.left() + 16.0, dialog.top() + 20.0),
        Align2::LEFT_CENTER,
        "Подключение приёмника",
        golos_medium(14.0),
        dialog_text,
    );
    let xc = Pos2::new(dialog.right() - 18.0, dialog.top() + 20.0);
    p.line_segment(
        [
            Pos2::new(xc.x - 4.0, xc.y - 4.0),
            Pos2::new(xc.x + 4.0, xc.y + 4.0),
        ],
        Stroke::new(1.0, QUIET),
    );
    p.line_segment(
        [
            Pos2::new(xc.x - 4.0, xc.y + 4.0),
            Pos2::new(xc.x + 4.0, xc.y - 4.0),
        ],
        Stroke::new(1.0, QUIET),
    );
    p.line_segment(
        [
            Pos2::new(dialog.left(), dialog.top() + 40.0),
            Pos2::new(dialog.right(), dialog.top() + 40.0),
        ],
        Stroke::new(1.0, field_line),
    );

    let row = |p: &egui::Painter, y: f32, label: &str, value: &str| {
        p.text(
            Pos2::new(dialog.left() + 16.0, y),
            Align2::LEFT_CENTER,
            label,
            golos_medium(12.0),
            dialog_text,
        );
        let field = Rect::from_min_size(
            Pos2::new(dialog.left() + 150.0, y - 14.0),
            Vec2::new(dialog.width() - 166.0, 28.0),
        );
        p.rect_filled(field, CornerRadius::same(4), field_bg);
        p.rect_stroke(
            field,
            CornerRadius::same(4),
            Stroke::new(1.0, field_line),
            StrokeKind::Inside,
        );
        p.text(
            Pos2::new(field.left() + 8.0, field.center().y),
            Align2::LEFT_CENTER,
            value,
            mono(11.0),
            dialog_text,
        );
        let cx = field.right() - 12.0;
        let cy = field.center().y;
        p.line_segment(
            [Pos2::new(cx - 3.0, cy - 1.5), Pos2::new(cx, cy + 1.5)],
            Stroke::new(1.0, QUIET),
        );
        p.line_segment(
            [Pos2::new(cx, cy + 1.5), Pos2::new(cx + 3.0, cy - 1.5)],
            Stroke::new(1.0, QUIET),
        );
    };
    row(&p, dialog.top() + 72.0, "Порт", "/dev/ttyUSB0");
    row(&p, dialog.top() + 112.0, "Скорость, бод", "9600");

    let check = Rect::from_min_size(
        Pos2::new(dialog.left() + 16.0, dialog.top() + 150.0),
        Vec2::new(14.0, 14.0),
    );
    p.rect_filled(check, CornerRadius::same(2), field_bg);
    p.rect_stroke(
        check,
        CornerRadius::same(2),
        Stroke::new(1.0, field_line),
        StrokeKind::Inside,
    );
    p.text(
        Pos2::new(check.right() + 8.0, check.center().y),
        Align2::LEFT_CENTER,
        "Подключаться автоматически",
        golos_medium(11.0),
        dialog_text,
    );

    p.line_segment(
        [
            Pos2::new(dialog.left(), dialog.bottom() - 52.0),
            Pos2::new(dialog.right(), dialog.bottom() - 52.0),
        ],
        Stroke::new(1.0, field_line),
    );
    p.text(
        Pos2::new(dialog.right() - 150.0, dialog.bottom() - 26.0),
        Align2::RIGHT_CENTER,
        "Отмена",
        golos_medium(12.0),
        dialog_text,
    );
    let connect = Rect::from_min_size(
        Pos2::new(dialog.right() - 16.0 - 112.0, dialog.bottom() - 42.0),
        Vec2::new(112.0, 32.0),
    );
    p.rect_filled(connect, CornerRadius::same(4), dialog_bg);
    p.rect_stroke(
        connect,
        CornerRadius::same(4),
        Stroke::new(1.0, AMBER),
        StrokeKind::Inside,
    );
    p.text(
        connect.center(),
        Align2::CENTER_CENTER,
        "Подключить",
        golos_medium(12.0),
        dialog_text,
    );

    p.text(
        Pos2::new(dialog.left(), dialog.bottom() + 12.0),
        Align2::LEFT_CENTER,
        "connectButton",
        mono(10.0),
        SUB,
    );
    p.text(
        Pos2::new(dialog.right(), dialog.bottom() + 12.0),
        Align2::RIGHT_CENTER,
        "QPushButton",
        mono(10.0),
        QUIET,
    );

    draw_inspector(&p, inspector);
}

fn draw_inspector(p: &egui::Painter, r: Rect) {
    p.rect_filled(r, 0, BG);
    p.text(
        Pos2::new(r.left() + 12.0, r.top() + 18.0),
        Align2::LEFT_CENTER,
        "Объекты",
        golos_medium(13.0),
        TEXT,
    );

    let objects = [
        ("connectionDialog", "QDialog", false),
        ("portCombo", "QComboBox", false),
        ("baudCombo", "QComboBox", false),
        ("connectButton", "QPushButton", true),
    ];
    let mut y = r.top() + 48.0;
    for (name, ty, selected) in objects {
        let row = Rect::from_min_size(Pos2::new(r.left(), y - 14.0), Vec2::new(r.width(), 26.0));
        if selected {
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(r.left() + 8.0, y - 14.0),
                    Vec2::new(r.width() - 16.0, 26.0),
                ),
                CornerRadius::same(4),
                SELECT,
            );
        }
        p.text(
            Pos2::new(r.left() + 12.0, y),
            Align2::LEFT_CENTER,
            name,
            mono(12.0),
            if selected { TEXT } else { SUB },
        );
        let name_w = name.chars().count() as f32 * 7.2;
        p.text(
            Pos2::new(r.left() + 12.0 + name_w + 8.0, y),
            Align2::LEFT_CENTER,
            ty,
            mono(9.0),
            QUIET,
        );
        let _ = row;
        y += 30.0;
    }

    p.text(
        Pos2::new(r.left() + 12.0, y + 14.0),
        Align2::LEFT_CENTER,
        "Свойства",
        golos_medium(13.0),
        TEXT,
    );
    p.text(
        Pos2::new(r.left() + 12.0, y + 34.0),
        Align2::LEFT_CENTER,
        "QPushButton",
        mono(10.0),
        QUIET,
    );

    let props = [
        ("objectName", "connectButton"),
        ("text", "Подключить"),
        ("enabled", "true"),
        ("default", "true"),
        ("minimumWidth", "112"),
    ];
    let mut py = y + 60.0;
    for (name, value) in props {
        p.text(
            Pos2::new(r.left() + 12.0, py),
            Align2::LEFT_CENTER,
            name,
            golos_medium(11.0),
            SUB,
        );
        let field = Rect::from_min_size(
            Pos2::new(r.right() - 128.0, py - 12.0),
            Vec2::new(116.0, 24.0),
        );
        p.rect_filled(field, CornerRadius::same(4), FIELD);
        p.rect_stroke(
            field,
            CornerRadius::same(4),
            Stroke::new(1.0, LINE),
            StrokeKind::Inside,
        );
        p.text(
            Pos2::new(field.left() + 7.0, field.center().y),
            Align2::LEFT_CENTER,
            value,
            mono(10.0),
            SUB,
        );
        py += 30.0;
    }
}

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke,
};

// Figma palette ("Frame · Лёгкая IDE для Qt").
pub const BG: Color32 = Color32::from_rgb(0x18, 0x18, 0x17);
pub const TOP: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1c);
pub const RAIL: Color32 = Color32::from_rgb(0x15, 0x15, 0x14);
pub const LINE: Color32 = Color32::from_rgb(0x34, 0x33, 0x2e);
pub const PANEL: Color32 = Color32::from_rgb(0x21, 0x21, 0x1e);
pub const FIELD: Color32 = Color32::from_rgb(0x25, 0x25, 0x22);
pub const SELECT: Color32 = Color32::from_rgb(0x2b, 0x2a, 0x25);
pub const TEXT: Color32 = Color32::from_rgb(0xeb, 0xea, 0xe3);
pub const SUB: Color32 = Color32::from_rgb(0xbd, 0xba, 0xb0);
pub const QUIET: Color32 = Color32::from_rgb(0x99, 0x96, 0x8b);
pub const DIM: Color32 = Color32::from_rgb(0x82, 0x7f, 0x74);
pub const AMBER: Color32 = Color32::from_rgb(0xe9, 0xb7, 0x7b);
pub const WHITE: Color32 = Color32::from_rgb(0xf2, 0xf0, 0xe7);
pub const BLACK: Color32 = Color32::from_rgb(0x22, 0x24, 0x21);
pub const VIOLET: Color32 = Color32::from_rgb(0xbe, 0xb2, 0xd0);
pub const TEAL: Color32 = Color32::from_rgb(0xa4, 0xbf, 0xc4);
pub const GREEN: Color32 = Color32::from_rgb(0xa6, 0xc8, 0xa2);
/// Muted terracotta for build/run errors (semantic, not decoration).
pub const ERROR: Color32 = Color32::from_rgb(0xc9, 0x8a, 0x7a);

pub const RADIUS_WINDOW: u8 = 10;
pub const RADIUS_CONTROL: u8 = 6;

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
pub fn mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono-medium".into()))
}
pub fn mono_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono-semibold".into()))
}
pub fn golos_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("golos-medium".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };

    add(
        "golos",
        include_bytes!("../assets/fonts/GolosText-Regular.ttf"),
    );
    add(
        "golos-medium",
        include_bytes!("../assets/fonts/GolosText-Medium.ttf"),
    );
    add(
        "plex",
        include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf"),
    );
    add(
        "plex-medium",
        include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf"),
    );
    add(
        "plex-semibold",
        include_bytes!("../assets/fonts/IBMPlexMono-SemiBold.ttf"),
    );

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "golos".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "plex".to_owned());
    fonts.families.insert(
        FontFamily::Name("mono-medium".into()),
        vec!["plex-medium".to_owned(), "plex".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name("mono-semibold".into()),
        vec!["plex-semibold".to_owned(), "plex".to_owned()],
    );
    fonts.families.insert(
        FontFamily::Name("golos-medium".into()),
        vec!["golos-medium".to_owned(), "golos".to_owned()],
    );
    ctx.set_fonts(fonts);

    let mut style_builder = |style: &mut egui::Style| {
        style.animation_time = 0.08;
        style.spacing.item_spacing = egui::vec2(8.0, 4.0);
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        style.spacing.interact_size = egui::vec2(0.0, 28.0);
        style.spacing.window_margin = egui::Margin::ZERO;
        style.spacing.menu_margin = egui::Margin::ZERO;

        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = TOP;
        v.extreme_bg_color = FIELD;
        v.faint_bg_color = PANEL;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = AMBER;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(RADIUS_WINDOW);
        v.menu_corner_radius = CornerRadius::same(RADIUS_CONTROL);
        v.selection = egui::style::Selection {
            bg_fill: SELECT,
            stroke: Stroke::new(1.0, AMBER),
        };

        let r = CornerRadius::same(RADIUS_CONTROL);
        v.widgets.noninteractive.bg_fill = TOP;
        v.widgets.noninteractive.weak_bg_fill = TOP;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.noninteractive.corner_radius = r;
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);

        v.widgets.inactive.bg_fill = PANEL;
        v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.inactive.corner_radius = r;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, SUB);

        v.widgets.hovered.bg_fill = SELECT;
        v.widgets.hovered.weak_bg_fill = SELECT;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, LINE);
        v.widgets.hovered.corner_radius = r;
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);

        v.widgets.active.bg_fill = SELECT;
        v.widgets.active.weak_bg_fill = SELECT;
        v.widgets.active.bg_stroke = Stroke::new(1.0, AMBER);
        v.widgets.active.corner_radius = r;
        v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);

        v.widgets.open = v.widgets.inactive;
        style.visuals = v;
    };
    ctx.all_styles_mut(&mut style_builder);
}

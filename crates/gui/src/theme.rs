//! Neutral greys, so they never tint your picture, and the blue and navy of the icon.
//! Blue marks one thing at a time: the next step.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Shadow, Stroke,
    TextStyle, vec2,
};

pub const ROOM: Color32 = Color32::from_gray(0x24);
/// The two sides.
pub const PANE: Color32 = Color32::from_gray(0x1b);
/// What's typed into, and the track of a choice.
pub const WELL: Color32 = Color32::from_gray(0x16);
/// The bar with the key, and anything that floats.
pub const DOCK: Color32 = Color32::from_gray(0x2f);
pub const RAISED: Color32 = Color32::from_gray(0x40);
pub const HOVER: Color32 = Color32::from_gray(0x4d);
pub const LINE: Color32 = Color32::from_gray(0x36);
pub const INK: Color32 = Color32::from_gray(0xf2);
pub const MUTED: Color32 = Color32::from_gray(0xb0);
pub const FAINT: Color32 = Color32::from_gray(0x8a);
pub const BLUE: Color32 = Color32::from_rgb(0x06, 0x95, 0xfe);
pub const BLUE_HOVER: Color32 = Color32::from_rgb(0x3d, 0xae, 0xff);
/// Text on blue. White would be too faint to read there.
pub const ON_BLUE: Color32 = Color32::from_rgb(0x04, 0x16, 0x28);
pub const NAVY: Color32 = Color32::from_rgb(0x3e, 0x4d, 0x6c);
pub const AMBER: Color32 = Color32::from_rgb(0xff, 0xc2, 0x4b);
pub const PROBLEM: Color32 = Color32::from_rgb(0xff, 0x8a, 0x7a);

pub const FLOATING: Shadow =
    Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(120) };

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn heavy(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("heavy".into()))
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

static ICONS: AtomicBool = AtomicBool::new(false);

/// Whether the system has the icons. Without them every button shows its name.
pub fn has_icons() -> bool {
    ICONS.load(Ordering::Relaxed)
}

/// Codes shared by Windows 11's icon font and Windows 10's.
pub mod icon {
    pub const OPEN: char = '\u{e838}';
    pub const PASTE: char = '\u{e77f}';
    pub const REMOVE: char = '\u{e711}';
    pub const COPY: char = '\u{e8c8}';
    pub const SAVE: char = '\u{e74e}';
    pub const SHOW: char = '\u{e7b3}';
    pub const HIDE: char = '\u{ed1a}';
    pub const NEW: char = '\u{e72c}';
    pub const HELP: char = '\u{e897}';
    pub const CLEAR: char = '\u{e74d}';
    pub const KEY: char = '\u{e8d7}';
    pub const BACK: char = '\u{e72b}';
    pub const WARNING: char = '\u{e7ba}';
    pub const DONE: char = '\u{e73e}';
    pub const LOCK: char = '\u{e72e}';
    pub const UNLOCK: char = '\u{e785}';
}

fn system_icons() -> Option<Vec<u8>> {
    let fonts = std::path::PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts");
    ["SegoeIcons.ttf", "segmdl2.ttf"].iter().find_map(|name| std::fs::read(fonts.join(name)).ok())
}

pub fn install(ctx: &egui::Context) {
    const TEXT: &[u8] = include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext.ttf");
    const MONO: &[u8] = include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono.ttf");
    let mut fonts = FontDefinitions::empty();
    for (name, bytes, weight) in
        [("text", TEXT, 400.0), ("bold", TEXT, 620.0), ("heavy", TEXT, 780.0), ("mono", MONO, 450.0)]
    {
        let tweak = FontTweak { coords: VariationCoords::new([(b"wght", weight)]), ..Default::default() };
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes).tweak(tweak)));
    }
    let mut icons = "text";
    if let Some(bytes) = system_icons() {
        fonts.font_data.insert("icons".into(), Arc::new(FontData::from_owned(bytes)));
        icons = "icons";
        ICONS.store(true, Ordering::Relaxed);
    }
    for (family, name) in [
        (FontFamily::Proportional, "text"),
        (FontFamily::Name("bold".into()), "bold"),
        (FontFamily::Name("heavy".into()), "heavy"),
        (FontFamily::Name("icons".into()), icons),
        (FontFamily::Monospace, "mono"),
    ] {
        fonts.families.insert(family, vec![name.into()]);
    }
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(13.0)),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::proportional(14.5)),
            (TextStyle::Heading, bold(17.0)),
            (TextStyle::Monospace, FontId::monospace(15.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(12.0, 5.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.scroll = egui::style::ScrollStyle::thin();

        let v = &mut style.visuals;
        v.panel_fill = ROOM;
        v.window_fill = DOCK;
        v.window_stroke = Stroke::new(1.0, RAISED);
        v.window_corner_radius = CornerRadius::same(14);
        v.window_shadow = FLOATING;
        v.popup_shadow = FLOATING;
        v.menu_corner_radius = CornerRadius::same(7);
        v.extreme_bg_color = WELL;
        v.override_text_color = None;
        v.selection.bg_fill = BLUE.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0, INK);
        v.text_cursor.stroke = Stroke::new(2.0, BLUE);
        v.disabled_alpha = 0.4;
        let widgets = &mut v.widgets;
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, INK);
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        for (state, fill, outline) in [
            (&mut widgets.inactive, RAISED, Color32::TRANSPARENT),
            (&mut widgets.hovered, HOVER, Color32::TRANSPARENT),
            // Also how the control with keyboard focus looks.
            (&mut widgets.active, HOVER, BLUE),
            (&mut widgets.open, HOVER, Color32::TRANSPARENT),
        ] {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::new(1.5, outline);
            state.fg_stroke = Stroke::new(1.0, INK);
            state.corner_radius = CornerRadius::same(7);
            state.expansion = 0.0;
        }
    });
}

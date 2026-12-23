//! Draws the window: the input on the left, the result on the right, and one bar under
//! both with the key and the main button, in the same place for every tool.

use eframe::egui::{
    self, Align, Align2, Button, Color32, CursorIcon, Event, FontId, Frame, Id, Key, Layout, Margin, Mesh,
    Modal, Modifiers, Panel, Rect, Response, RichText, Role, ScrollArea, Sense, Shape, Stroke, TextEdit,
    TextureHandle, Ui, UiBuilder, Vec2, ViewportCommand, pos2, vec2,
};
use imagnito_core::steganos::Level;

use crate::app::{Action, App, Ask, Body, Outcome, Settings, TOOLS, TextBox, Tone, Tool, count, duration};
use crate::media::{Photo, Secret};
use crate::theme::{
    BLUE, BLUE_HOVER, DOCK, FAINT, FLOATING, HOVER, INK, MUTED, ON_BLUE, PANE, PROBLEM, ROOM, WELL, bold,
    has_icons, heavy, icon, icon_font,
};
use crate::tiles::{self, Scene};

/// Space around and between the two sides.
const GAP: f32 = 12.0;
/// The height of the picture to hide text in.
const STRIP: f32 = 104.0;
/// The size of text someone writes or reads.
const WRITING: f32 = 16.0;
/// How bright a picture's glow is.
const GLOW: u8 = 105;
/// How long a finished operation says so, in seconds, and how long that takes to fade.
const DONE: f64 = 2.0;
const DONE_FADE: f64 = 0.35;
/// How long a result takes to appear, in seconds.
const REVEAL: f64 = 0.65;

pub struct View {
    pub app: App,
}

impl eframe::App for View {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value::<Settings>(storage, eframe::APP_KEY, &self.app.settings);
    }

    /// egui would also keep what was typed, keys included.
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let app = &mut self.app;
        app.poll();
        take_input(app, ui);

        let blocked = app.viewer.is_some() || app.help || app.closing;
        ui.add_enabled_ui(!blocked, |ui| {
            let frame = |margin| Frame::new().fill(ROOM).inner_margin(margin);
            let edge = GAP as i8;
            Panel::top("tools")
                .frame(frame(Margin { left: 24, right: edge, top: 6, bottom: 8 }))
                .show_separator_line(false)
                .show(ui, |ui| header(app, ui));
            Panel::bottom("dock")
                .frame(frame(Margin::same(edge)))
                .show_separator_line(false)
                .show(ui, |ui| dock(app, ui));
            let sides_area = egui::CentralPanel::default()
                .frame(frame(Margin { left: edge, right: edge, top: 0, bottom: 0 }))
                .show(ui, |ui| sides(app, ui))
                .response
                .rect;
            // Clear of the picture strip, which has buttons.
            let strip = if app.settings.tool == Tool::Hide && app.desk().make { STRIP + GAP } else { 0.0 };
            notice(app, ui, sides_area.bottom() - strip - 46.0);
        });

        viewer(app, ui);
        help(app, ui);
        confirm_close(app, ui);
        drop_hint(ui);
        app.show_dialog(frame);
        if app.busy.is_some() {
            // The label waits a moment before it shows.
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

fn take_input(app: &mut App, ui: &Ui) {
    let ctx = ui.ctx().clone();
    if ctx.input(|i| i.viewport().close_requested()) && app.has_unsaved() && !app.closing {
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        app.closing = true;
    }
    if app.closing || app.help {
        return;
    }
    let dropped: Vec<_> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
    if !dropped.is_empty() {
        app.viewer = None;
        app.open_files(dropped, false);
    }
    if app.viewer.is_some() {
        return;
    }
    let pasted = ctx.input(|i| {
        i.events
            .iter()
            .find_map(|e| if let Event::PasteImage(image) = e { Some(image.clone()) } else { None })
    });
    if let Some(image) = pasted {
        let bytes = image.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
        if let Some(picture) = image::RgbaImage::from_raw(image.width() as u32, image.height() as u32, bytes)
        {
            app.use_pasted(picture);
        }
    }
    let pressed = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
    for (tool, key) in TOOLS.into_iter().zip([Key::Num1, Key::Num2, Key::Num3]) {
        if pressed(Modifiers::COMMAND, key) {
            choose_tool(app, tool);
        }
    }
    if pressed(Modifiers::COMMAND, Key::Enter) {
        app.run();
    }
    if pressed(Modifiers::COMMAND, Key::S) && app.desk().result().is_some() {
        app.ask = Some(Ask::Save);
    }
    if pressed(Modifiers::COMMAND, Key::O) {
        let text = app.desk().tool == Tool::Picture && app.desk().make;
        app.ask = Some(if text { Ask::OpenText } else { Ask::OpenPhoto });
    }
    if pressed(Modifiers::COMMAND, Key::K) {
        ctx.memory_mut(|m| m.request_focus(key_id()));
    }
    if pressed(Modifiers::NONE, Key::F1) {
        app.help = true;
    }
}

fn key_id() -> Id {
    Id::unique("key")
}

fn choose_tool(app: &mut App, tool: Tool) {
    if app.settings.tool != tool {
        app.settings.tool = tool;
        app.notice = None;
    }
}

// Small pieces

#[derive(Clone, Copy, PartialEq)]
enum Look {
    /// The next step. Only one button at a time has this.
    Next,
    Raised,
    /// No background until it's pointed at.
    Quiet,
}

impl Look {
    fn next_if(on: bool) -> Self {
        if on { Look::Next } else { Look::Raised }
    }
}

/// The outline of the focused control is for the keyboard. The mouse doesn't need it.
fn unfocus_after_click(response: &Response) {
    if response.clicked_by(egui::PointerButton::Primary) {
        response.surrender_focus();
    }
}

/// A button with an icon, and its name unless `named` is off. Then the name is a tooltip.
fn push(ui: &mut Ui, symbol: Option<char>, name: &str, named: bool, look: Look, height: f32) -> Response {
    let symbol = symbol.filter(|_| has_icons());
    let named = named || symbol.is_none();
    let response = ui
        .scope(|ui| {
            let widgets = &mut ui.visuals_mut().widgets;
            match look {
                Look::Next => {
                    for (state, fill) in [
                        (&mut widgets.inactive, BLUE),
                        (&mut widgets.hovered, BLUE_HOVER),
                        (&mut widgets.active, BLUE_HOVER),
                    ] {
                        state.weak_bg_fill = fill;
                        state.fg_stroke.color = ON_BLUE;
                    }
                    widgets.active.bg_stroke.color = INK;
                }
                Look::Raised => {}
                Look::Quiet => {
                    widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    widgets.inactive.fg_stroke.color = MUTED;
                    widgets.hovered.weak_bg_fill = HOVER;
                }
            }
            let mut job = egui::text::LayoutJob::default();
            let format = |font| egui::TextFormat {
                font_id: font,
                color: Color32::PLACEHOLDER,
                valign: Align::Center,
                ..Default::default()
            };
            if let Some(symbol) = symbol {
                job.append(&symbol.to_string(), 0.0, format(icon_font(height * 0.2 + 9.5)));
            }
            if named {
                let gap = if symbol.is_some() { 8.0 } else { 0.0 };
                let size = if height > 40.0 { 16.5 } else { 14.5 };
                let font = if look == Look::Quiet { FontId::proportional(size) } else { bold(size) };
                job.append(name, gap, format(font));
            }
            let sides = if named { (height * 0.36).round() } else { 0.0 };
            ui.spacing_mut().button_padding = vec2(sides, 0.0);
            ui.spacing_mut().interact_size.y = height;
            let width = if named { ui.spacing().interact_size.x } else { height + 2.0 };
            ui.add(Button::new(job).min_size(vec2(width, height)).corner_radius(if height > 40.0 {
                9
            } else {
                7
            }))
        })
        .inner;
    if look != Look::Quiet && response.enabled() {
        // Light catches the top edge.
        let edge = response.rect.shrink2(vec2(6.0, 0.0));
        let shine = Color32::from_white_alpha(if look == Look::Next { 70 } else { 22 });
        ui.painter().hline(edge.x_range(), edge.top() + 0.5, Stroke::new(1.0, shine));
    }
    unfocus_after_click(&response);
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(Role::Button, enabled, name));
    if named { response } else { response.on_hover_text(name) }
}

/// A row of options with one chosen. Returns the one just clicked.
fn choice(ui: &mut Ui, options: &[(Option<char>, &str, &str)], chosen: usize) -> Option<usize> {
    let mut clicked = None;
    Frame::new().fill(WELL).corner_radius(9).inner_margin(3).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // From the right, the last one has to go in first.
            let from_right = ui.layout().prefer_right_to_left();
            for n in 0..options.len() {
                let i = if from_right { options.len() - 1 - n } else { n };
                let (symbol, name, about) = options[i];
                let on = i == chosen;
                let look = if on { Look::Raised } else { Look::Quiet };
                let mut response = push(ui, symbol, name, true, look, 30.0);
                response.widget_info(|| egui::WidgetInfo::selected(Role::RadioButton, true, on, name));
                if !about.is_empty() {
                    response = response.on_hover_text(about);
                }
                if response.clicked() && !on {
                    clicked = Some(i);
                }
            }
        });
    });
    clicked
}

fn note(ui: &mut Ui, text: impl Into<String>, color: Color32) -> Response {
    ui.add(egui::Label::new(RichText::new(text).size(14.0).color(color)).truncate())
}

/// What to do next, which is the one thing in blue.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Write,
    Open,
    Key,
    Run,
    Save,
}

fn next_step(app: &App) -> Step {
    let desk = app.desk();
    let unsaved = |r: &Outcome| r.saved.is_none() && !r.doubtful && matches!(r.body, Body::Photo(_));
    if desk.result().is_some_and(unsaved) {
        Step::Save
    } else if desk.takes_text() && desk.text.text.is_empty() {
        Step::Write
    } else if desk.takes_photo() && desk.photo().is_none() {
        Step::Open
    } else if desk.missing().is_some() {
        Step::Key
    } else {
        Step::Run
    }
}

// The window's parts

fn header(app: &mut App, ui: &mut Ui) {
    let animate = app.animate;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 28.0;
        let mut marked = Rect::NOTHING;
        for (i, tool) in TOOLS.into_iter().enumerate() {
            let on = app.settings.tool == tool;
            let galley = ui.painter().layout_no_wrap(tool.name().into(), heavy(22.0), Color32::PLACEHOLDER);
            let (area, response) = ui.allocate_exact_size(vec2(galley.size().x, 44.0), Sense::click());
            let response =
                response.on_hover_text(format!("Ctrl+{}", i + 1)).on_hover_cursor(CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::selected(Role::Tab, true, on, tool.name()));
            let color = if on {
                INK
            } else if response.hovered() || response.has_focus() {
                MUTED
            } else {
                FAINT
            };
            ui.painter().galley(pos2(area.left(), area.top() + 6.0), galley, color);
            if response.has_focus() {
                let ring = area.expand2(vec2(6.0, 0.0));
                ui.painter().rect_stroke(ring, 7.0, Stroke::new(1.5, BLUE), egui::StrokeKind::Inside);
            }
            if on {
                marked = area;
            }
            unfocus_after_click(&response);
            if response.clicked() {
                choose_tool(app, tool);
            }
        }
        let time = if animate { 0.18 } else { 0.0 };
        let left = ui.ctx().animate_value_with_time(Id::unique("mark"), marked.left(), time);
        let width = ui.ctx().animate_value_with_time(Id::unique("mark width"), marked.width(), time);
        let line = Rect::from_min_size(pos2(left, marked.bottom() - 6.0), vec2(width, 3.0));
        ui.painter().rect_filled(line, 1.5, BLUE);

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if push(ui, Some(icon::HELP), "Help", false, Look::Quiet, 34.0).on_hover_text("F1").clicked() {
                app.help = true;
            }
            ui.add_enabled_ui(!app.desk().is_empty() && app.busy.is_none(), |ui| {
                let clear = push(ui, Some(icon::CLEAR), "Clear", false, Look::Quiet, 34.0);
                if clear.on_hover_text("Empty this tool. You can undo it.").clicked() {
                    app.clear();
                }
            });
            ui.add_space(8.0);
            let [make, open] = app.settings.tool.verbs();
            let chosen = usize::from(!app.desk().make);
            let options = [(Some(icon::LOCK), make, ""), (Some(icon::UNLOCK), open, "")];
            if let Some(direction) = choice(ui, &options, chosen) {
                app.desk_mut().make = direction == 0;
                app.notice = None;
            }
        });
    });
}

fn sides(app: &mut App, ui: &mut Ui) {
    let area = ui.available_rect_before_wrap();
    let width = (area.width() - GAP) / 2.0;
    let left = Rect::from_min_size(area.min, vec2(width, area.height()));
    let right = left.translate(vec2(width + GAP, 0.0));
    ui.scope_builder(UiBuilder::new().id_salt("input").max_rect(left), |ui| {
        if app.desk().takes_text() { text_input(app, ui) } else { photo_input(app, ui) }
    });
    ui.scope_builder(UiBuilder::new().id_salt("result").max_rect(right), |ui| result(app, ui));
}

/// One side of the window: a title with buttons to its right, the body, and a line under it.
/// `buttons` hears whether there's room for their names. Returns what they did, and where
/// the other two parts go.
fn side<R>(ui: &mut Ui, title: &str, buttons: impl FnOnce(&mut Ui, bool) -> R) -> (R, Rect, Rect) {
    let area = ui.max_rect();
    ui.painter().rect_filled(area, 12.0, PANE);
    let head = Rect::from_min_size(area.min, vec2(area.width(), 48.0));
    let clicked = inside(ui, "head", head.shrink2(vec2(9.0, 0.0)), |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clicked = ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                buttons(ui, area.width() > 540.0)
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add_space(9.0);
                ui.add(egui::Label::new(RichText::new(title).heading()).truncate());
            });
            clicked.inner
        })
        .inner
    });
    let foot = Rect::from_min_max(pos2(area.left(), area.bottom() - 36.0), area.max);
    let body = Rect::from_min_max(pos2(area.left(), head.bottom()), foot.right_top());
    (clicked, body, foot.shrink2(vec2(18.0, 0.0)))
}

fn inside<R>(ui: &mut Ui, name: &str, area: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().id_salt(name).max_rect(area), add).inner
}

/// The line under a side.
fn footer(ui: &mut Ui, area: Rect, text: impl Into<String>, color: Color32) {
    inside(ui, "foot", area, |ui| {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| note(ui, text, color))
    });
}

/// Paint the tile picture, on its way from how it looked before.
fn art(ui: &Ui, body: Rect, name: &str, animate: bool, target: Scene) {
    let time = if animate { 0.8 } else { 0.0 };
    let part = |what: &str, value| {
        ui.ctx().animate_value_with_time(Id::unique("art").with((name, what)), value, time)
    };
    let scene = Scene {
        scrambled: part("scrambled", target.scrambled),
        letters: part("letters", target.letters),
        tiles: part("tiles", target.tiles),
    };
    tiles::paint(ui, body, scene);
}

fn photo_input(app: &mut App, ui: &mut Ui) {
    let idle = app.busy.is_none();
    let photo = app.desk().photo().cloned();
    let title = match app.settings.tool {
        Tool::Scramble if app.desk().make => "Your picture",
        Tool::Scramble => "Encrypted picture",
        Tool::Hide => "Picture with hidden text",
        Tool::Picture => "Picture made from text",
    };
    let (mut open, mut paste, mut remove, mut enlarge) = (false, false, false, false);
    let ((), body, foot) = side(ui, title, |ui, named| {
        if photo.is_some() {
            ui.add_enabled_ui(idle, |ui| {
                remove = push(ui, Some(icon::REMOVE), "Remove", false, Look::Quiet, 32.0).clicked();
                paste = push(ui, Some(icon::PASTE), "Paste", named, Look::Quiet, 32.0)
                    .on_hover_text("Ctrl+V")
                    .clicked();
                open = push(ui, Some(icon::OPEN), "Open…", named, Look::Quiet, 32.0)
                    .on_hover_text("Ctrl+O")
                    .clicked();
            });
        }
    });
    if let Some(photo) = &photo {
        enlarge = picture(ui, body, photo, None);
        footer(ui, foot, describe(photo), MUTED);
    } else {
        let scene = match (app.settings.tool, app.desk().make) {
            (Tool::Hide, _) => Scene { scrambled: 0.0, letters: 1.0, tiles: 1.0 },
            (Tool::Scramble, true) => Scene { scrambled: 0.0, letters: 0.0, tiles: 1.0 },
            _ => Scene { scrambled: 1.0, letters: 0.0, tiles: 1.0 },
        };
        art(ui, body, "left", app.animate, scene);
        let look = Look::next_if(next_step(app) == Step::Open);
        (open, paste) = invitation(ui, body, idle, look);
        footer(ui, foot, "PNG, JPEG, WebP, BMP, GIF or TIFF", FAINT);
    }
    if open {
        app.ask = Some(Ask::OpenPhoto);
    }
    if paste {
        app.paste_photo();
    }
    if remove {
        app.remove_photo();
    }
    if let (true, Some(photo)) = (enlarge, &photo) {
        app.enlarge(photo);
    }
}

fn describe(photo: &Photo) -> String {
    let secret = match photo.secret {
        Some(Secret::Steganos(Level::KeyInside) | Secret::OldPicIt { needs_key: false }) => {
            ". Has hidden text, and the key to it"
        }
        Some(_) => ". Has hidden text, locked with a key",
        None => "",
    };
    let size = format!("{} × {}", count(photo.width, ""), count(photo.height, ""));
    format!("{}, {size}{secret}", photo.name)
}

/// A plate over the tile picture, with room for `size`.
fn plate<R>(ui: &mut Ui, body: Rect, size: Vec2, add: impl FnOnce(&mut Ui) -> R) -> R {
    let area = Rect::from_center_size(body.center(), size);
    ui.painter().add(FLOATING.as_shape(area, 12));
    ui.painter().rect_filled(area, 12.0, PANE);
    inside(ui, "plate", area.shrink2(vec2(20.0, 18.0)), |ui| ui.vertical_centered(add).inner)
}

/// What an empty picture side says. Returns whether to open and to paste.
fn invitation(ui: &mut Ui, body: Rect, idle: bool, look: Look) -> (bool, bool) {
    let (mut open, mut paste) = (false, false);
    plate(ui, body, vec2(276.0, 124.0), |ui| {
        ui.label(RichText::new("Drop a picture here").font(bold(18.0)));
        ui.add_space(12.0);
        ui.add_enabled_ui(idle, |ui| {
            ui.horizontal(|ui| {
                // Two buttons of the same width, across the plate.
                ui.spacing_mut().interact_size.x = (ui.available_width() - 8.0) / 2.0;
                let button = push(ui, Some(icon::OPEN), "Open…", true, look, 38.0);
                open = button.on_hover_text("Ctrl+O").clicked();
                let button = push(ui, Some(icon::PASTE), "Paste", true, Look::Raised, 38.0);
                paste = button.on_hover_text("Ctrl+V").clicked();
            });
        });
    });
    (open, paste)
}

fn fit(body: Rect, photo: &Photo) -> Rect {
    let size = vec2(photo.width as f32, photo.height as f32);
    let room = body.shrink(22.0).size();
    let mut scale = (room.x / size.x).min(room.y / size.y);
    // Only pictures made from text are this small. Those are shown larger, the rest never are.
    let most = if photo.width.max(photo.height) <= 256 { 30.0 } else { 1.0 };
    scale = scale.min(most);
    Rect::from_center_size(body.center(), size * scale)
}

const WHOLE: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

/// Draw a picture in the light it gives off. True when clicked, to see it larger.
fn picture(ui: &mut Ui, body: Rect, photo: &Photo, reveal: Option<(&Photo, f32)>) -> bool {
    let area = fit(body, photo);
    if let Some((before, progress)) = reveal {
        ui.painter().image(before.glow.id(), body, WHOLE, Color32::from_gray(GLOW));
        let over = Color32::from_gray(GLOW).gamma_multiply(progress);
        ui.painter().image(photo.glow.id(), body, WHOLE, over);
    } else {
        ui.painter().image(photo.glow.id(), body, WHOLE, Color32::from_gray(GLOW));
    }
    let shadow = egui::Shadow { offset: [0, 6], blur: 26, spread: 0, color: Color32::from_black_alpha(130) };
    ui.painter().add(shadow.as_shape(area, 0));
    match reveal {
        Some((before, progress)) => swap_tiles(ui, area, &before.preview, &photo.preview, progress),
        None => drop(ui.painter().image(photo.preview.id(), area, WHOLE, Color32::WHITE)),
    }
    let response =
        ui.interact(area, ui.scope_id().with("picture"), Sense::click()).on_hover_cursor(CursorIcon::ZoomIn);
    response.widget_info(|| egui::WidgetInfo::labeled(Role::Button, true, "Enlarge the picture"));
    if response.has_focus() {
        ui.painter().rect_stroke(area, 0.0, Stroke::new(2.0, BLUE), egui::StrokeKind::Outside);
    }
    response.clicked()
}

/// Swap one picture for another tile by tile, in no order the eye can follow, which is
/// what the cipher does to the pixels.
fn swap_tiles(ui: &Ui, area: Rect, before: &TextureHandle, after: &TextureHandle, progress: f32) {
    let across = (area.width() / 14.0).ceil().max(1.0) as u32;
    let down = (area.height() / 14.0).ceil().max(1.0) as u32;
    let mut meshes = [Mesh::with_texture(before.id()), Mesh::with_texture(after.id())];
    for y in 0..down {
        for x in 0..across {
            let turn =
                (y * across + x).wrapping_mul(2_654_435_761).rotate_left(13).wrapping_mul(2_246_822_519);
            let done = (turn >> 16) as f32 / 65536.0 < progress;
            let uv = Rect::from_min_max(
                pos2(x as f32 / across as f32, y as f32 / down as f32),
                pos2((x + 1) as f32 / across as f32, (y + 1) as f32 / down as f32),
            );
            let place =
                Rect::from_min_max(area.lerp_inside(uv.min.to_vec2()), area.lerp_inside(uv.max.to_vec2()));
            meshes[usize::from(done)].add_rect_with_uv(place, uv, Color32::WHITE);
        }
    }
    ui.painter().extend(meshes.map(Shape::mesh));
}

fn text_input(app: &mut App, ui: &mut Ui) {
    let area = ui.max_rect();
    let mut text_area = area;
    if app.settings.tool == Tool::Hide {
        text_area.max.y -= STRIP + GAP;
        let cover_area = Rect::from_min_max(pos2(area.left(), area.bottom() - STRIP), area.max);
        ui.scope_builder(UiBuilder::new().id_salt("cover").max_rect(cover_area), |ui| {
            cover(app, ui, cover_area)
        });
    }
    let idle = app.busy.is_none();
    let (capacity, room_known) = (app.desk().capacity(), app.settings.tool == Tool::Hide);
    let mut open = false;
    let text = &mut app.desk_mut().text;
    let line = match capacity {
        Some(room) if text.size > room => {
            Some((format!("{} too long for this picture", count(text.size - room, "character")), PROBLEM))
        }
        Some(room) if room_known => Some((format!("{}, {} fit", text.describe(), count(room, "")), MUTED)),
        _ if !text.text.is_empty() => Some((text.describe(), MUTED)),
        _ => None,
    };
    let mut clear = false;
    inside(ui, "text", text_area, |ui| {
        let ((), body, foot) = side(ui, "Your text", |ui, _| {
            ui.add_enabled_ui(idle, |ui| {
                clear = !text.text.is_empty()
                    && push(ui, Some(icon::REMOVE), "Remove", false, Look::Quiet, 32.0).clicked();
                open = push(ui, Some(icon::OPEN), "Open text file…", true, Look::Quiet, 32.0).clicked();
            });
        });
        inside(ui, "body", body, |ui| {
            if text.is_long() {
                return long_text(ui, text);
            }
            let editor = ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let hint = "Type or paste your text, or drop a text file here.";
                ui.add(
                    TextEdit::multiline(&mut text.text)
                        .id_salt("text")
                        .font(FontId::proportional(WRITING))
                        .hint_text(RichText::new(hint).size(WRITING).color(FAINT))
                        .frame(Frame::new().inner_margin(Margin::symmetric(18, 4)))
                        .desired_width(f32::INFINITY)
                        .min_size(ui.available_size()),
                )
            });
            if editor.inner.changed() {
                text.measure();
            }
        });
        if let Some((line, color)) = line {
            footer(ui, foot, line, color);
        }
    });
    if clear {
        *text = TextBox::default();
    }
    if open {
        app.ask = Some(Ask::OpenText);
    }
}

fn long_text(ui: &mut Ui, text: &TextBox) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        Frame::new().inner_margin(Margin::symmetric(18, 4)).show(ui, |ui| {
            let about = format!("Showing the start of {}. All of it is used.", text.describe());
            ui.label(RichText::new(about).color(MUTED));
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(text.start()).size(WRITING)).wrap());
        });
    });
}

/// The picture that text gets hidden in, as a strip under the text.
fn cover(app: &mut App, ui: &mut Ui, area: Rect) {
    ui.painter().rect_filled(area, 12.0, PANE);
    let photo = app.desk().photo().cloned();
    let idle = app.busy.is_none();
    let thumb = Rect::from_min_size(area.min + vec2(12.0, 12.0), vec2(116.0, area.height() - 24.0));
    if let Some(photo) = &photo {
        // Filled edge to edge, with what doesn't fit cut off.
        let (ratio, wanted) = (photo.width as f32 / photo.height as f32, thumb.aspect_ratio());
        let part = if ratio > wanted { vec2(wanted / ratio, 1.0) } else { vec2(1.0, ratio / wanted) };
        let uv = Rect::from_center_size(pos2(0.5, 0.5), part);
        let shape = egui::epaint::RectShape::filled(thumb, 6.0, Color32::WHITE);
        ui.painter().add(shape.with_texture(photo.preview.id(), uv));
        let response = ui.interact(thumb, ui.scope_id().with("cover"), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(Role::Button, true, "Enlarge the picture"));
        if response.has_focus() {
            ui.painter().rect_stroke(thumb, 6.0, Stroke::new(2.0, BLUE), egui::StrokeKind::Outside);
        }
        if response.on_hover_cursor(CursorIcon::ZoomIn).clicked() {
            app.enlarge(photo);
        }
    } else {
        tiles::paint(ui, thumb, Scene { scrambled: 0.0, letters: 0.0, tiles: 0.3 });
    }
    let words = Rect::from_min_max(pos2(thumb.right() + 16.0, area.top()), area.max - vec2(12.0, 0.0));
    let look = Look::next_if(next_step(app) == Step::Open);
    ui.scope_builder(UiBuilder::new().max_rect(words).layout(Layout::right_to_left(Align::Center)), |ui| {
        ui.add_enabled_ui(idle, |ui| {
            if push(ui, Some(icon::PASTE), "Paste", false, Look::Raised, 34.0).clicked() {
                app.paste_photo();
            }
            if push(ui, Some(icon::OPEN), "Open…", words.width() > 380.0, look, 34.0)
                .on_hover_text("Ctrl+O")
                .clicked()
            {
                app.ask = Some(Ask::OpenPhoto);
            }
        });
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add_space((words.height() - 44.0).max(0.0) / 2.0);
                ui.add(egui::Label::new(RichText::new("Picture to hide it in").heading()).truncate());
                let line = photo.as_ref().map_or("Drop one here, or open it.".into(), describe);
                note(ui, line, MUTED);
            });
        });
    });
}

fn result(app: &mut App, ui: &mut Ui) {
    let now = ui.input(|i| i.time);
    let (tool, make, animate) = (app.settings.tool, app.desk().make, app.animate);
    if let Some(result) = &mut app.desk_mut().results[usize::from(make)]
        && result.born.is_none()
    {
        result.born = Some(now);
    }
    let outcome = app.desk().result().cloned();
    let idle = app.busy.is_none();
    let working = app.busy.as_ref().filter(|b| now - b.since > 0.15).map_or("", |b| b.label);
    let title = match (tool, make) {
        (Tool::Scramble, true) => "Encrypted picture",
        (Tool::Scramble, false) => "Decrypted picture",
        (Tool::Hide, true) => "Picture with your text in it",
        (Tool::Picture, true) => "Picture of your text",
        _ => "Text",
    };
    let look = Look::next_if(next_step(app) == Step::Save);
    let (mut save, mut copy, mut carry_on, mut enlarge) = (false, false, false, false);
    let ((), body, foot) = side(ui, title, |ui, named| {
        let Some(outcome) = &outcome else { return };
        ui.add_enabled_ui(idle, |ui| {
            save = push(ui, Some(icon::SAVE), "Save as…", true, look, 32.0).on_hover_text("Ctrl+S").clicked();
            copy = push(ui, Some(icon::COPY), "Copy", named, Look::Quiet, 32.0).clicked();
            if matches!(outcome.body, Body::Photo(_)) {
                let back = tool.verbs()[usize::from(make)].to_lowercase();
                let about = format!("Move it to the left, ready to {back}");
                let button = push(ui, Some(icon::BACK), "Use as input", named, Look::Quiet, 32.0);
                carry_on = button.on_hover_text(about).clicked();
            }
        });
    });
    match &outcome {
        Some(Outcome { body: Body::Photo(photo), before, born, .. }) => {
            let progress = born.map_or(1.0, |born| (now - born) / REVEAL);
            let reveal = before.as_ref().filter(|_| animate && progress < 1.0);
            if reveal.is_some() {
                ui.ctx().request_repaint();
            }
            enlarge = picture(ui, body, photo, reveal.map(|b| (b, progress as f32)));
        }
        Some(Outcome { body: Body::Text(text), .. }) => inside(ui, "body", body, |ui| {
            if text.is_long() {
                return long_text(ui, text);
            }
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                // Borrowed text can be selected and copied, but not changed.
                ui.add(
                    TextEdit::multiline(&mut text.text.as_str())
                        .id_salt("result")
                        .font(FontId::proportional(WRITING))
                        .frame(Frame::new().inner_margin(Margin::symmetric(18, 4)))
                        .desired_width(f32::INFINITY)
                        .min_size(ui.available_size()),
                );
            });
        }),
        None => {
            let (text, scene) = match (tool, make) {
                (Tool::Scramble, true) => {
                    ("The encrypted picture appears here", Scene { scrambled: 1.0, letters: 0.0, tiles: 0.3 })
                }
                (Tool::Scramble, false) => {
                    ("The original picture appears here", Scene { scrambled: 0.0, letters: 0.0, tiles: 0.3 })
                }
                (Tool::Hide, true) => {
                    ("The finished picture appears here", Scene { scrambled: 0.0, letters: 0.4, tiles: 0.3 })
                }
                (Tool::Picture, true) => {
                    ("The finished picture appears here", Scene { scrambled: 1.0, letters: 0.0, tiles: 0.3 })
                }
                (_, false) => ("The text appears here", Scene { scrambled: 0.0, letters: 0.4, tiles: 0.0 }),
            };
            art(ui, body, "right", animate, scene);
            let text = if working.is_empty() { text.to_owned() } else { format!("{working}…") };
            let galley = ui.painter().layout_no_wrap(text, bold(16.0), INK);
            let area = Rect::from_center_size(body.center(), galley.size() + vec2(36.0, 24.0));
            ui.painter().rect_filled(area, 10.0, PANE);
            ui.painter().galley(area.center() - galley.size() / 2.0, galley, INK);
        }
    }
    if !working.is_empty() {
        footer(ui, foot, format!("{working}…"), INK);
    } else if let Some(outcome) = &outcome {
        let mut line = match (&outcome.body, &outcome.saved) {
            (Body::Text(text), _) => text.describe(),
            (Body::Photo(photo), saved) => {
                let size = format!("{} × {}", count(photo.width, ""), count(photo.height, ""));
                format!("{size}, {}", if saved.is_some() { "saved" } else { "not saved yet" })
            }
        };
        let took = format!("Took {}", duration(outcome.took));
        line = format!("{line}. {took}");
        if outcome.doubtful {
            // Only what matters then, so it fits a narrow window too.
            line = format!("{} {took}", outcome.note);
        } else if !outcome.note.is_empty() {
            line = format!("{line}. {}", outcome.note);
        }
        let age = outcome.born.map_or(f64::MAX, |born| now - born);
        let left = done(ui, foot, app.desk().done(outcome.doubtful), age, animate);
        footer(ui, left, line, if outcome.doubtful { PROBLEM } else { MUTED });
    }
    if save {
        app.ask = Some(Ask::Save);
    }
    if copy {
        app.copy_result();
    }
    if carry_on {
        app.use_result();
    }
    if let (true, Some(Outcome { body: Body::Photo(photo), .. })) = (enlarge, &outcome) {
        app.enlarge(photo);
    }
}

/// Say that it's done, at the end of the line just above the main button, and then fade.
/// Returns what's left of the line.
fn done(ui: &Ui, foot: Rect, text: &str, age: f64, animate: bool) -> Rect {
    let fade = if animate { DONE_FADE } else { 0.0 };
    if age >= DONE + fade {
        return foot;
    }
    let shown = if age < DONE { 1.0 } else { 1.0 - ((age - DONE) / fade) as f32 };
    let wait = if age < DONE { DONE - age } else { 0.0 };
    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(wait));

    let painter = ui.painter();
    let galley = painter.layout_no_wrap(text.into(), FontId::proportional(14.0), INK);
    let mut left = foot.right() - galley.size().x;
    let top = foot.center().y - galley.size().y / 2.0;
    painter.add(egui::epaint::TextShape::new(pos2(left, top), galley, INK).with_opacity_factor(shown));
    if has_icons() {
        left -= 14.0;
        let at = pos2(left, foot.center().y);
        painter.text(at, Align2::CENTER_CENTER, icon::DONE, icon_font(13.0), BLUE.gamma_multiply(shown));
        left -= 7.0;
    }
    foot.with_max_x(left - 14.0)
}

const LEVELS: [(Level, &str, &str); 3] = [
    (Level::Checked, "Needs the key", "A wrong key is refused."),
    (
        Level::Unchecked,
        "Needs the key, no warning",
        "A wrong key gives garbled text, with no sign that it's wrong.",
    ),
    (Level::KeyInside, "Key stored in the picture", "Anyone with Imagnito can read the text."),
];

/// The bar with the key and the main button.
fn dock(app: &mut App, ui: &mut Ui) {
    let frame = Frame::new().fill(DOCK).corner_radius(14).inner_margin(Margin::symmetric(14, 12));
    let response = frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                main_button(app, ui);
                ui.add_space(6.0);
                key_controls(app, ui);
            });
        });
        if app.settings.tool == Tool::Hide && app.desk().make {
            ui.horizontal(|ui| {
                let options = LEVELS.map(|(_, name, about)| (None, name, about));
                let chosen = LEVELS.iter().position(|l| l.0 == app.desk().level).unwrap_or(0);
                if let Some(i) = choice(ui, &options, chosen) {
                    app.desk_mut().level = LEVELS[i].0;
                    app.notice = None;
                }
                ui.add_space(6.0);
                note(ui, LEVELS[chosen].2, MUTED);
            });
        }
    });
    let edge = response.response.rect;
    let shine = Stroke::new(1.0, Color32::from_white_alpha(16));
    ui.painter().hline(edge.shrink(13.0).x_range(), edge.top() + 0.5, shine);
}

fn key_controls(app: &mut App, ui: &mut Ui) {
    let own_key = app.desk().has_own_key();
    let next = next_step(app) == Step::Key;
    ui.add_enabled_ui(!own_key, |ui| {
        ui.add_enabled_ui(!app.desk().key.is_empty(), |ui| {
            let copy = push(ui, Some(icon::COPY), "Copy key", false, Look::Raised, 46.0);
            if copy.clicked() {
                app.copy_key();
            }
        });
        if app.desk().make {
            let new = push(ui, Some(icon::NEW), "New key", true, Look::next_if(next), 46.0);
            if new.on_hover_text("Make up a strong key").clicked() {
                app.new_key();
            }
        }
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        ui.painter().rect_filled(area, 9.0, WELL);
        let mut within = area.shrink2(vec2(6.0, 0.0));
        if has_icons() {
            let at = pos2(area.left() + 24.0, area.center().y);
            ui.painter().text(at, Align2::CENTER_CENTER, icon::KEY, icon_font(18.0), MUTED);
            within.min.x += 34.0;
        }
        let layout = Layout::right_to_left(Align::Center);
        ui.scope_builder(UiBuilder::new().id_salt("key").max_rect(within).layout(layout), |ui| {
            let show = app.settings.show_key;
            let (symbol, name) = if show { (icon::HIDE, "Hide key") } else { (icon::SHOW, "Show key") };
            if push(ui, Some(symbol), name, false, Look::Quiet, 34.0).clicked() {
                app.settings.show_key = !show;
            }
            if !own_key && !app.desk().key.is_empty() {
                key_tiles(ui, &app.desk().key);
            }
            let hint = match (own_key, app.desk().make) {
                (true, _) => "This picture has its own key",
                (_, true) => "Type a key, or make a new one",
                (_, false) => "Type the key it was made with",
            };
            let mut nothing = String::new();
            let key = if own_key { &mut nothing } else { &mut app.desk_mut().key };
            let field = ui.add_sized(
                vec2(ui.available_width(), 40.0),
                TextEdit::singleline(key)
                    .id(key_id())
                    .password(!show)
                    .font(FontId::monospace(16.0))
                    .hint_text(RichText::new(hint).font(FontId::proportional(15.5)).color(FAINT))
                    .align(Align2::LEFT_CENTER)
                    .frame(Frame::new().inner_margin(Margin::symmetric(8, 8))),
            );
            ui.ctx().accesskit_node_builder(field.id, |node| node.set_label("Key"));
            if field.has_focus() {
                ui.painter().rect_stroke(area, 9.0, Stroke::new(1.5, BLUE), egui::StrokeKind::Inside);
            }
            if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                app.run();
            }
        });
    });
}

fn key_tiles(ui: &mut Ui, key: &str) {
    let (area, response) = ui.allocate_exact_size(vec2(5.0 * 15.0 + 8.0, 34.0), Sense::hover());
    for (i, color) in tiles::key_colors(key).into_iter().enumerate() {
        let corner = pos2(area.left() + 4.0 + i as f32 * 15.0, area.center().y - 7.0);
        ui.painter().rect_filled(Rect::from_min_size(corner, vec2(13.5, 14.0)), 1.0, color);
    }
    response
        .on_hover_text("This key's colours. If they differ from last time, the key was typed differently.");
}

fn main_button(app: &mut App, ui: &mut Ui) {
    let symbol = if app.desk().make { icon::LOCK } else { icon::UNLOCK };
    let look = Look::next_if(next_step(app) == Step::Run);
    let enabled = app.busy.is_none();
    // Until everything is there, a click says what's missing.
    let button = ui.add_enabled_ui(enabled, |ui| {
        ui.spacing_mut().interact_size.x = 150.0;
        push(ui, Some(symbol), app.desk().verb(), true, look, 46.0)
    });
    if button.inner.on_hover_text("Ctrl+Enter").clicked() {
        app.run();
    }
}

/// What just happened, floating over the sides so nothing has to move for it.
fn notice(app: &mut App, ui: &Ui, bottom: f32) {
    let Some(notice) = &app.notice else { return };
    let (symbol, color) =
        if notice.tone == Tone::Problem { (icon::WARNING, PROBLEM) } else { (icon::DONE, BLUE) };
    let action = notice.action.as_ref().map(Action::name);
    let text = notice.text.clone();
    let idle = app.busy.is_none();
    let (mut act, mut close) = (false, false);
    let screen = ui.ctx().content_rect();
    egui::Area::new(Id::unique("notice"))
        .order(egui::Order::Middle)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(pos2(screen.center().x, bottom))
        .show(ui.ctx(), |ui| {
            let margin = Margin { left: 18, right: 8, top: 8, bottom: 8 };
            let frame = Frame::new().fill(DOCK).stroke(Stroke::new(1.0, HOVER)).corner_radius(12);
            frame.shadow(FLOATING).inner_margin(margin).show(ui, |ui| {
                ui.set_max_width(screen.width() - 120.0);
                ui.horizontal(|ui| {
                    if has_icons() {
                        ui.label(RichText::new(symbol).font(icon_font(16.0)).color(color));
                    }
                    ui.label(RichText::new(text));
                    ui.add_space(6.0);
                    if let Some(name) = action {
                        act = ui
                            .add_enabled_ui(idle, |ui| push(ui, None, name, true, Look::Raised, 32.0))
                            .inner
                            .clicked();
                    }
                    close = push(ui, Some(icon::REMOVE), "Dismiss", false, Look::Quiet, 32.0).clicked();
                });
            });
        });
    if act && let Some(action) = app.notice.take().and_then(|n| n.action) {
        app.act(action);
    } else if close {
        app.notice = None;
    }
}

// Over the window

fn sheet() -> Frame {
    Frame::new().fill(DOCK).corner_radius(16).shadow(FLOATING).inner_margin(26)
}

fn viewer(app: &mut App, ui: &mut Ui) {
    let Some(viewer) = &mut app.viewer else { return };
    let screen = ui.ctx().content_rect();
    let mut close = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    egui::Area::new(Id::unique("viewer")).order(egui::Order::Foreground).fixed_pos(screen.min).show(
        ui.ctx(),
        |ui| {
            ui.set_min_size(screen.size());
            ui.painter().rect_filled(screen, 0.0, WELL);
            let response = ui.interact(screen, ui.scope_id().with("canvas"), Sense::click_and_drag());

            let points = viewer.size / ui.ctx().pixels_per_point();
            let fitted = ((screen.width() - 40.0) / points.x).min((screen.height() - 110.0) / points.y);
            // Small pictures fill the window too. There's nothing else to look at.
            let fitted = if viewer.size.max_elem() <= 256.0 { fitted } else { fitted.min(1.0) };
            let old = viewer.zoom.unwrap_or(fitted);
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let factor = (scroll / 300.0).exp() * pinch;
            if factor != 1.0 {
                let zoom = (old * factor).clamp(fitted.min(0.05), fitted.max(32.0));
                // Keep what's under the pointer where it is.
                let pointer = response.hover_pos().unwrap_or(screen.center()) - screen.center();
                viewer.offset = pointer - (pointer - viewer.offset) * (zoom / old);
                viewer.zoom = Some(zoom);
            }
            viewer.offset += response.drag_delta();
            if viewer.zoom.is_none() {
                viewer.offset = Vec2::ZERO;
            }
            let zoom = viewer.zoom.unwrap_or(fitted);
            let area = Rect::from_center_size(screen.center() + viewer.offset, points * zoom);
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(viewer.texture.id(), area, whole, Color32::WHITE);
            response.on_hover_cursor(CursorIcon::Grab);

            let bar =
                Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 34.0), vec2(312.0, 52.0));
            ui.painter().add(FLOATING.as_shape(bar, 14));
            ui.painter().rect_filled(bar, 14.0, DOCK);
            ui.scope_builder(UiBuilder::new().max_rect(bar.shrink(9.0)), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_sized(vec2(58.0, 30.0), egui::Label::new(format!("{:.0}%", zoom * 100.0)));
                    ui.spacing_mut().interact_size.x = 68.0;
                    if push(ui, None, "Fit", true, Look::Raised, 34.0).clicked() {
                        viewer.zoom = None;
                    }
                    if push(ui, None, "100%", true, Look::Raised, 34.0).clicked() {
                        (viewer.zoom, viewer.offset) = (Some(1.0), Vec2::ZERO);
                    }
                    let button = push(ui, None, "Close", true, Look::Raised, 34.0);
                    close |= button.on_hover_text("Esc").clicked();
                });
            });
        },
    );
    if close {
        app.viewer = None;
    }
}

fn help(app: &mut App, ui: &mut Ui) {
    if !app.help {
        return;
    }
    let modal = Modal::new(Id::unique("help")).frame(sheet()).show(ui.ctx(), |ui| {
        ui.set_width(560.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        for (name, about) in [
            (
                "Image Encryptor",
                "Turns a picture into coloured noise that only the key turns back. Opens pictures from \
                 version 6.0.0 of the original and later.",
            ),
            (
                "Steganos",
                "Hides text in a picture without a visible change. Opens pictures from the original too.",
            ),
            (
                "PicIt",
                "Turns text into a small picture. Opens pictures from version 1.1.0 of the original and later.",
            ),
        ] {
            ui.label(RichText::new(name).heading());
            ui.label(RichText::new(about).color(MUTED));
            ui.add_space(8.0);
        }
        ui.label(RichText::new("Sharing pictures").heading());
        ui.label(
            RichText::new(
                "Send them as files. Chat apps and social networks often convert pictures to JPEG, which \
                 destroys what's inside. These ciphers keep curious eyes out, but they aren't meant for \
                 secrets that someone would work hard to get.",
            )
            .color(MUTED),
        );
        ui.add_space(8.0);
        ui.label(RichText::new("Shortcuts").heading());
        ui.spacing_mut().interact_size.y = 20.0;
        egui::Grid::new("shortcuts").num_columns(4).spacing(vec2(16.0, 6.0)).show(ui, |ui| {
            for row in [
                ["Ctrl+Enter", "Run", "Ctrl+1, 2, 3", "Switch tool"],
                ["Ctrl+O", "Open", "Ctrl+K", "Go to the key"],
                ["Ctrl+V", "Paste a picture", "Ctrl+S", "Save the result"],
            ] {
                for (i, text) in row.into_iter().enumerate() {
                    ui.label(RichText::new(text).color(if i % 2 == 0 { INK } else { MUTED }));
                }
                ui.end_row();
            }
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let close = push(ui, None, "Close", true, Look::Next, 36.0).clicked();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                note(ui, concat!("Imagnito ", env!("CARGO_PKG_VERSION")), FAINT);
            });
            close
        })
        .inner
    });
    if modal.inner || modal.should_close() {
        app.help = false;
    }
}

fn confirm_close(app: &mut App, ui: &mut Ui) {
    if !app.closing {
        return;
    }
    let modal = Modal::new(Id::unique("closing")).frame(sheet()).show(ui.ctx(), |ui| {
        ui.set_width(380.0);
        ui.label(RichText::new("Close without saving?").heading());
        ui.label(
            RichText::new("You made a picture that hasn't been saved. Closing discards it.").color(MUTED),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let keep = push(ui, None, "Keep it open", true, Look::Next, 36.0).clicked();
            if push(ui, None, "Close without saving", true, Look::Raised, 36.0).clicked() {
                // `closing` stays set, so this time it goes through.
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
            keep
        })
        .inner
    });
    if modal.inner || modal.should_close() {
        app.closing = false;
    }
}

fn drop_hint(ui: &Ui) {
    if ui.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let screen = ui.ctx().content_rect();
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("drop")));
    painter.rect_filled(screen, 0.0, Color32::from_black_alpha(190));
    painter.rect_stroke(screen.shrink(12.0), 14.0, Stroke::new(3.0, BLUE), egui::StrokeKind::Inside);
    painter.text(screen.center(), Align2::CENTER_CENTER, "Drop to open", heavy(30.0), INK);
}

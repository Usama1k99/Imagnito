//! What the window works on, and everything that can be done to it.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui::{Context, TextureHandle, Vec2};
use imagnito_core::picit::{self, Chance};
use imagnito_core::scramble::{self, Version};
use imagnito_core::steganos::{self, Level};
use imagnito_core::{Error, Key};
use serde::{Deserialize, Serialize};

use crate::media::{self, Photo, SIGNATURES, Secret, file_name};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Tool {
    #[default]
    Scramble,
    Hide,
    Picture,
}

pub const TOOLS: [Tool; 3] = [Tool::Scramble, Tool::Hide, Tool::Picture];

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Scramble => "Image Encryptor",
            Tool::Hide => "Steganos",
            Tool::Picture => "PicIt",
        }
    }

    /// What the main button says, in either direction.
    pub fn verbs(self) -> [&'static str; 2] {
        match self {
            Tool::Scramble => ["Encrypt", "Decrypt"],
            Tool::Hide => ["Hide", "Reveal"],
            Tool::Picture => ["Create", "Read"],
        }
    }
}

/// Remembered between runs. Never keys, text or pictures.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub tool: Tool,
    pub show_key: bool,
    pub folder: Option<PathBuf>,
}

#[derive(Clone, Default)]
pub struct TextBox {
    pub text: String,
    /// How much room it takes in a picture.
    pub size: usize,
}

impl TextBox {
    /// Longer texts are shown in part and can't be edited: laying them out would stall the window.
    const EDITABLE: usize = 100_000;

    pub fn new(text: String) -> Self {
        let mut text = TextBox { text, size: 0 };
        text.measure();
        text
    }

    pub fn measure(&mut self) {
        self.size = if self.text.is_empty() { 0 } else { steganos::size(&self.text) };
    }

    pub fn is_long(&self) -> bool {
        self.text.len() > Self::EDITABLE
    }

    pub fn start(&self) -> &str {
        &self.text[..self.text.floor_char_boundary(20_000)]
    }

    /// "1 character", or bytes once those differ.
    pub fn describe(&self) -> String {
        let characters = if self.text.is_ascii() { self.text.len() } else { self.text.chars().count() };
        count(characters, "character")
    }
}

pub fn count(n: usize, what: &str) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if what.is_empty() { grouped } else { format!("{grouped} {what}{}", if n == 1 { "" } else { "s" }) }
}

/// "0.26 ms", "115 ms" or "1.97 s"
pub fn duration(took: Duration) -> String {
    let ms = took.as_secs_f64() * 1000.0;
    match ms {
        ..0.01 => "under 0.01 ms".into(),
        ..9.995 => format!("{ms:.2} ms"),
        ..999.5 => format!("{ms:.0} ms"),
        _ => format!("{:.2} s", ms / 1000.0),
    }
}

#[derive(Clone)]
pub enum Body {
    Photo(Photo),
    Text(TextBox),
}

#[derive(Clone)]
pub struct Outcome {
    pub body: Body,
    pub note: String,
    /// The note is about a problem.
    pub doubtful: bool,
    pub saved: Option<PathBuf>,
    pub file_name: String,
    /// How long the operation itself took, without preparing the preview.
    pub took: Duration,
    /// The input, for the moment it takes to turn into the result.
    pub before: Option<Photo>,
    pub born: Option<f64>,
}

impl Outcome {
    fn new(body: Body, note: impl Into<String>, file_name: String, took: Duration) -> Self {
        Outcome {
            body,
            note: note.into(),
            doubtful: false,
            saved: None,
            file_name,
            took,
            before: None,
            born: None,
        }
    }
}

/// One tool's work. `make` is the direction: encrypt, hide or create, as opposed to the
/// way back. Each direction has its own input and result, at `usize::from(make)`.
#[derive(Clone)]
pub struct Desk {
    pub tool: Tool,
    pub make: bool,
    pub key: String,
    pub level: Level,
    pub text: TextBox,
    photos: [Option<Photo>; 2],
    pub results: [Option<Outcome>; 2],
}

impl Desk {
    fn new(tool: Tool) -> Self {
        Desk {
            tool,
            make: true,
            key: String::new(),
            level: Level::Checked,
            text: TextBox::default(),
            photos: [None, None],
            results: [None, None],
        }
    }

    /// Encrypting and decrypting share their input. The others don't.
    fn photo_index(&self) -> usize {
        usize::from(self.make && self.tool != Tool::Scramble)
    }

    pub fn photo(&self) -> Option<&Photo> {
        self.photos[self.photo_index()].as_ref()
    }

    pub fn result(&self) -> Option<&Outcome> {
        self.results[usize::from(self.make)].as_ref()
    }

    pub fn verb(&self) -> &'static str {
        self.tool.verbs()[usize::from(!self.make)]
    }

    pub fn takes_text(&self) -> bool {
        self.make && self.tool != Tool::Scramble
    }

    pub fn takes_photo(&self) -> bool {
        !(self.make && self.tool == Tool::Picture)
    }

    /// The picture on the desk brings its own key.
    pub fn has_own_key(&self) -> bool {
        let own = [Secret::Steganos(Level::KeyInside), Secret::OldPicIt { needs_key: false }];
        !self.make
            && self.tool != Tool::Scramble
            && self.photo().is_some_and(|p| p.secret.is_some_and(|s| own.contains(&s)))
    }

    /// What the result says for a moment once it's there.
    pub fn done(&self, doubtful: bool) -> &'static str {
        match (self.tool, self.make) {
            // Next to a warning that it may have gone wrong, more would be a claim.
            _ if doubtful => "Finished",
            (Tool::Scramble, true) => "Encrypted",
            (Tool::Scramble, false) => "Decrypted",
            (Tool::Hide, true) => "Text hidden",
            (Tool::Hide, false) => "Text revealed",
            (Tool::Picture, true) => "Picture created",
            (Tool::Picture, false) => "Text read",
        }
    }

    /// What's still missing before the main button can do anything.
    pub fn missing(&self) -> Option<&'static str> {
        if self.takes_text() && self.text.text.is_empty() {
            Some("Enter some text first.")
        } else if self.takes_photo() && self.photo().is_none() {
            Some("Open a picture first.")
        } else if self.key.is_empty() && !self.has_own_key() {
            Some("Enter a key first.")
        } else {
            None
        }
    }

    /// How much text fits, in bytes. None while there's nothing to hide it in.
    pub fn capacity(&self) -> Option<usize> {
        // Without a key yet, count the shortest there is.
        let key = Key::parse(&self.key).or_else(|_| Key::parse("k")).ok()?;
        match self.tool {
            Tool::Scramble => None,
            Tool::Hide => Some(steganos::capacity(self.photo()?.shape(), &key, self.level, SIGNATURES[0])),
            Tool::Picture => Some(picit::capacity(&key)),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
            && self.text.text.is_empty()
            && self.photos.iter().all(Option::is_none)
            && self.results.iter().all(Option::is_none)
    }

    /// Whether closing would lose a picture that was made but not saved.
    fn has_unsaved(&self) -> bool {
        self.results.iter().flatten().any(|r| r.saved.is_none() && matches!(r.body, Body::Photo(_)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Problem,
}

pub enum Action {
    Undo(Box<Desk>),
    ShowInFolder(PathBuf),
    CopyKey,
    Reveal(Box<Photo>),
}

impl Action {
    pub fn name(&self) -> &'static str {
        match self {
            Action::Undo(_) => "Undo",
            Action::ShowInFolder(_) => "Show in folder",
            Action::CopyKey => "Copy key",
            Action::Reveal(_) => "Read it",
        }
    }
}

pub struct Notice {
    pub text: String,
    pub tone: Tone,
    pub action: Option<Action>,
}

type Apply = Box<dyn FnOnce(&mut App) + Send>;

pub struct Busy {
    pub label: &'static str,
    pub since: f64,
    done: Receiver<Apply>,
}

pub struct Viewer {
    pub texture: TextureHandle,
    pub size: Vec2,
    /// None fits the window.
    pub zoom: Option<f32>,
    pub offset: Vec2,
}

/// A file dialog to open once the window can be its parent.
pub enum Ask {
    OpenPhoto,
    OpenText,
    Save,
}

pub struct App {
    pub ctx: Context,
    pub settings: Settings,
    pub desks: [Desk; 3],
    pub notice: Option<Notice>,
    pub busy: Option<Busy>,
    pub viewer: Option<Viewer>,
    pub ask: Option<Ask>,
    pub help: bool,
    pub closing: bool,
    pub animate: bool,
}

impl App {
    pub fn new(ctx: Context, settings: Settings) -> Self {
        App {
            ctx,
            settings,
            desks: TOOLS.map(Desk::new),
            notice: None,
            busy: None,
            viewer: None,
            ask: None,
            help: false,
            closing: false,
            animate: crate::platform::animations_enabled(),
        }
    }

    pub fn desk(&self) -> &Desk {
        &self.desks[self.settings.tool as usize]
    }

    pub fn desk_mut(&mut self) -> &mut Desk {
        &mut self.desks[self.settings.tool as usize]
    }

    fn say(&mut self, text: impl Into<String>, action: Option<Action>) {
        self.notice = Some(Notice { text: text.into(), tone: Tone::Plain, action });
    }

    fn complain(&mut self, text: impl Into<String>) {
        self.notice = Some(Notice { text: text.into(), tone: Tone::Problem, action: None });
    }

    pub fn has_unsaved(&self) -> bool {
        self.desks.iter().any(Desk::has_unsaved)
    }

    // Work in the background

    /// Run `job` on its own thread, then apply what it returns. One at a time.
    fn work(&mut self, label: &'static str, job: impl FnOnce(&Context) -> Apply + Send + 'static) {
        if self.busy.is_some() {
            return;
        }
        let (send, done) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(job(&ctx));
            drop(send);
            ctx.request_repaint();
        });
        self.busy = Some(Busy { label, since: self.ctx.input(|i| i.time), done });
    }

    pub fn poll(&mut self) {
        let Some(busy) = &self.busy else { return };
        match busy.done.try_recv() {
            Err(TryRecvError::Empty) => {}
            Ok(apply) => {
                self.busy = None;
                apply(self);
            }
            Err(TryRecvError::Disconnected) => {
                self.busy = None;
                self.complain("That stopped unexpectedly. Nothing was changed.");
            }
        }
    }

    // Bringing things in

    /// Open files that were dropped on the window or passed when it started.
    pub fn open_files(&mut self, paths: Vec<PathBuf>, choose_tool: bool) {
        self.work("Opening", move |ctx| {
            let opened: Vec<Result<Body, String>> = paths
                .iter()
                .map(|path| match Photo::open(ctx, path) {
                    Ok(photo) => Ok(Body::Photo(photo)),
                    Err(problem) => {
                        let text = media::open_text(path).map(|text| Body::Text(TextBox::new(text)));
                        text.map_err(|_| problem)
                    }
                })
                .collect();
            Box::new(move |app| {
                app.notice = None;
                for body in opened {
                    match body {
                        Ok(Body::Photo(photo)) => app.take_photo(photo, choose_tool),
                        Ok(Body::Text(text)) => app.take_text(text),
                        Err(problem) => app.complain(problem),
                    }
                }
            })
        });
    }

    pub fn paste_photo(&mut self) {
        self.work("Pasting", |ctx| {
            let pasted = Photo::paste(ctx);
            Box::new(move |app| match pasted {
                Ok(photo) => app.take_photo(photo, false),
                Err(problem) => app.complain(problem),
            })
        });
    }

    pub fn use_pasted(&mut self, picture: image::RgbaImage) {
        self.work("Pasting", move |ctx| {
            let photo =
                Photo::from_image(ctx, "Pasted picture".into(), image::DynamicImage::ImageRgba8(picture));
            Box::new(move |app| app.take_photo(photo, false))
        });
    }

    /// Put a picture where it makes sense: in the direction it needs, and with
    /// `choose_tool` in the tool that made it.
    fn take_photo(&mut self, photo: Photo, choose_tool: bool) {
        let home = match photo.secret {
            Some(Secret::Steganos(_)) => Some(Tool::Hide),
            Some(Secret::OldPicIt { .. }) => Some(Tool::Picture),
            None => None,
        };
        if choose_tool {
            self.settings.tool = home.unwrap_or_default();
        }
        let tool = self.settings.tool;
        let hint = photo.clone();
        let desk = self.desk_mut();
        let old = desk.clone();
        match tool {
            Tool::Scramble => {
                desk.make = !photo.scrambled;
                desk.results = [None, None];
            }
            Tool::Hide => {
                desk.make &= !choose_tool;
                let direction = usize::from(desk.make);
                desk.results[direction] = None;
            }
            Tool::Picture => {
                desk.make = false;
                desk.results[0] = None;
            }
        }
        let index = desk.photo_index();
        desk.photos[index] = Some(photo);
        let (making, lost) = (desk.make, old.has_unsaved() && !desk.has_unsaved());

        if lost {
            self.say("The last result wasn't saved.", Some(Action::Undo(Box::new(old))));
        } else if home.is_some() && (home != Some(tool) || making) {
            self.say("There's hidden text in this picture.", Some(Action::Reveal(Box::new(hint))));
        } else if tool == Tool::Hide && !making && home.is_none() {
            self.complain(nothing_found(&hint));
        }
    }

    fn take_text(&mut self, text: TextBox) {
        if self.settings.tool == Tool::Scramble {
            return self.complain("That's a text file. Use it in Steganos or PicIt.");
        }
        let desk = self.desk_mut();
        desk.make = true;
        desk.text = text;
    }

    pub fn remove_photo(&mut self) {
        let desk = self.desk_mut();
        let index = desk.photo_index();
        desk.photos[index] = None;
    }

    /// Carry on with the result, in the other direction.
    pub fn use_result(&mut self) {
        let desk = self.desk_mut();
        let Some(Outcome { body: Body::Photo(photo), saved, file_name, .. }) = desk.result().cloned() else {
            return;
        };
        let mut photo = photo;
        photo.name = saved.as_deref().map_or(file_name, media::file_name);
        photo.path = saved;
        desk.make = !desk.make;
        let (index, direction) = (desk.photo_index(), usize::from(desk.make));
        desk.photos[index] = Some(photo);
        desk.results[direction] = None;
        self.notice = None;
    }

    pub fn clear(&mut self) {
        let desk = self.desk_mut();
        let mut empty = Desk::new(desk.tool);
        (empty.make, empty.level) = (desk.make, desk.level);
        let old = std::mem::replace(desk, empty);
        self.say("Cleared.", Some(Action::Undo(Box::new(old))));
    }

    pub fn act(&mut self, action: Action) {
        self.notice = None;
        match action {
            Action::Undo(desk) => {
                let index = desk.tool as usize;
                self.desks[index] = *desk;
            }
            Action::ShowInFolder(path) => crate::platform::show_in_folder(&path),
            Action::CopyKey => self.copy_key(),
            Action::Reveal(photo) => {
                self.settings.tool = if matches!(photo.secret, Some(Secret::Steganos(_))) {
                    Tool::Hide
                } else {
                    Tool::Picture
                };
                let desk = self.desk_mut();
                desk.make = false;
                desk.photos[0] = Some(*photo);
                desk.results[0] = None;
            }
        }
    }

    // Keys

    pub fn new_key(&mut self) {
        // Without 0, O, 1, l and I, which are easy to mix up when copied by hand.
        const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789";
        let mut key = String::new();
        while key.len() < 24 {
            let mut bytes = [0; 64];
            if getrandom::fill(&mut bytes).is_err() {
                return self.complain("The system couldn't supply random numbers. Type a key instead.");
            }
            // Beyond the last whole round of the letters, some would come up more often.
            let fair = bytes.iter().filter(|&&b| usize::from(b) < 256 / LETTERS.len() * LETTERS.len());
            key.extend(fair.take(24 - key.len()).map(|&b| LETTERS[usize::from(b) % LETTERS.len()] as char));
        }
        self.desk_mut().key = key;
        self.say("New key. Keep a copy: nobody can open the picture without it.", Some(Action::CopyKey));
    }

    pub fn copy_key(&mut self) {
        self.ctx.copy_text(self.desk().key.clone());
        self.say("Key copied.", None);
    }

    // The main button

    pub fn run(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let desk = self.desk();
        if let Some(missing) = desk.missing() {
            return self.complain(missing);
        }
        let key = if desk.has_own_key() { None } else { Some(Key::parse(&desk.key)) };
        let key = match key.transpose() {
            Ok(key) => key,
            Err(problem) => return self.complain(problem.to_string()),
        };
        let (tool, make, level) = (desk.tool, desk.make, desk.level);
        let photo = desk.photo().cloned();
        let text = if desk.takes_text() { desk.text.text.clone() } else { String::new() };
        let label = match (tool, make) {
            (Tool::Scramble, true) => "Encrypting",
            (Tool::Scramble, false) => "Decrypting",
            (Tool::Hide, true) => "Hiding the text",
            (Tool::Picture, true) => "Creating the picture",
            _ => "Reading",
        };
        self.notice = None;
        self.work(label, move |ctx| {
            let result = perform(ctx, tool, make, level, photo, text, key);
            Box::new(move |app| match result {
                Ok(outcome) => app.desks[tool as usize].results[usize::from(make)] = Some(outcome),
                Err(problem) => app.complain(problem),
            })
        });
    }

    // Taking things out

    pub fn copy_result(&mut self) {
        match self.desk().result().map(|r| r.body.clone()) {
            Some(Body::Text(text)) => {
                self.ctx.copy_text(text.text);
                self.say("Text copied.", None);
            }
            Some(Body::Photo(photo)) => self.work("Copying", move |_| {
                let copied = photo.copy();
                Box::new(move |app| match copied {
                    Ok(()) => app.say("Picture copied.", None),
                    Err(problem) => app.complain(problem),
                })
            }),
            None => {}
        }
    }

    /// Open the dialog that was asked for.
    pub fn show_dialog(&mut self, window: &eframe::Frame) {
        let Some(ask) = self.ask.take() else { return };
        if self.busy.is_some() {
            return;
        }
        let mut dialog = rfd::FileDialog::new().set_parent(window);
        if let Some(folder) = self.settings.folder.as_ref().filter(|f| f.is_dir()) {
            dialog = dialog.set_directory(folder);
        }
        let dialog = match ask {
            Ask::OpenPhoto => dialog
                .set_title("Open a picture")
                .add_filter("Pictures", &["png", "jpg", "jpeg", "jfif", "bmp", "gif", "tif", "tiff", "webp"])
                .add_filter("All files", &["*"]),
            Ask::OpenText => dialog
                .set_title("Open a text file")
                .add_filter("Text", &["txt", "md", "csv", "json", "log"])
                .add_filter("All files", &["*"]),
            Ask::Save => {
                let Some(result) = self.desk().result() else { return };
                let filter: (&str, &[&str]) = match result.body {
                    Body::Photo(_) => ("PNG picture", &["png"]),
                    Body::Text(_) => ("Text file", &["txt"]),
                };
                dialog.set_title("Save as").set_file_name(&result.file_name).add_filter(filter.0, filter.1)
            }
        };
        self.work("", move |_| {
            let path = if matches!(ask, Ask::Save) { dialog.save_file() } else { dialog.pick_file() };
            Box::new(move |app| {
                let Some(path) = path else { return };
                app.settings.folder = path.parent().map(Path::to_path_buf);
                match ask {
                    Ask::OpenPhoto | Ask::OpenText => app.open_files(vec![path], false),
                    Ask::Save => app.save_to(path),
                }
            })
        });
    }

    pub fn save_to(&mut self, mut path: PathBuf) {
        let (tool, direction) = (self.settings.tool, usize::from(self.desk().make));
        let Some(result) = self.desk().result() else { return };
        let body = result.body.clone();
        if let Body::Photo(_) = body
            && path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("png"))
        {
            // Added, not swapped, so "photo.v2" doesn't lose its end.
            path.as_mut_os_string().push(".png");
        }
        self.work("Saving", move |_| {
            let saved = match &body {
                Body::Photo(photo) => photo.save(&path),
                Body::Text(text) => media::save_text(&path, &text.text),
            };
            Box::new(move |app| match saved {
                Ok(()) => {
                    let name = file_name(&path);
                    if let Some(result) = &mut app.desks[tool as usize].results[direction] {
                        result.saved = Some(path.clone());
                    }
                    app.say(format!("Saved as {name}."), Some(Action::ShowInFolder(path)));
                }
                Err(problem) => app.complain(problem),
            })
        });
    }

    pub fn enlarge(&mut self, photo: &Photo) {
        let photo = photo.clone();
        self.work("Opening", move |ctx| {
            let texture = photo.large_texture(ctx);
            let size = Vec2::new(photo.width as f32, photo.height as f32);
            Box::new(move |app| app.viewer = Some(Viewer { texture, size, zoom: None, offset: Vec2::ZERO }))
        });
    }
}

fn nothing_found(photo: &Photo) -> String {
    let mut text = Error::NotSteganos.to_string();
    if photo.is_jpeg() {
        text += " Saving as JPEG destroys it, so ask for the original PNG.";
    }
    text
}

/// "photo" from "photo encrypted.png"
fn base_name(name: &str) -> &str {
    let stem = Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    [" encrypted", " decrypted", " with text"].iter().find_map(|end| stem.strip_suffix(end)).unwrap_or(stem)
}

fn random_byte() -> u8 {
    let mut byte = [0];
    // Only decides which way the text runs. Any value works.
    let _ = getrandom::fill(&mut byte);
    byte[0]
}

fn perform(
    ctx: &Context,
    tool: Tool,
    make: bool,
    level: Level,
    photo: Option<Photo>,
    text: String,
    key: Option<Key>,
) -> Result<Outcome, String> {
    let problem = |e: Error| e.to_string();
    let need_photo = || photo.as_ref().ok_or("Open a picture first.");
    let need_key = || key.as_ref().ok_or(Error::KeyNeeded.to_string());
    let base = photo.as_ref().map_or("", |p| base_name(&p.name));
    let started = Instant::now();
    match (tool, make) {
        (Tool::Scramble, _) => {
            let (photo, key) = (need_photo()?, need_key()?);
            let mut rgb = photo.rgb();
            let (mut note, mut doubtful) = (String::new(), false);
            if make {
                scramble::encrypt(&mut rgb, key, Version::Current);
                if photo.channels == 4 {
                    note = "Transparent areas became solid.".into();
                }
            } else {
                let result = scramble::decrypt_any(&mut rgb, photo.width, key);
                doubtful = result.suspicious;
                if doubtful && photo.is_jpeg() {
                    note = "Still scrambled. JPEG files lose detail, so use the original PNG.".into();
                } else if doubtful {
                    note = "This still looks scrambled. Check the key.".into();
                } else if result.version == Version::V6 {
                    note = "Made with Image Encryptor 6.0.0.".into();
                }
            }
            let took = started.elapsed();
            let name = format!("{base} {}.png", if make { "encrypted" } else { "decrypted" });
            let result = Photo::new(ctx, name.clone(), photo.width, photo.height, 3, rgb);
            let mut outcome = Outcome::new(Body::Photo(result), note, name, took);
            outcome.doubtful = doubtful;
            outcome.before = Some(photo.clone());
            Ok(outcome)
        }
        (Tool::Hide, true) => {
            let (photo, key) = (need_photo()?, need_key()?);
            let mut pixels = photo.pixels.to_vec();
            let vertical = random_byte() & 1 == 0;
            steganos::hide(&mut pixels, photo.shape(), &text, key, level, SIGNATURES[0], vertical)
                .map_err(problem)?;
            let took = started.elapsed();
            let name = format!("{base} with text.png");
            let result = Photo::new(ctx, name.clone(), photo.width, photo.height, photo.channels, pixels);
            Ok(Outcome::new(Body::Photo(result), "Looks the same, and holds your text.", name, took))
        }
        (Tool::Hide, false) => {
            let photo = need_photo()?;
            let (found, signature) = photo.find().ok_or_else(|| nothing_found(photo))?;
            let revealed = found.reveal(key.as_ref(), signature).map_err(problem)?;
            Ok(text_outcome(revealed.text, revealed.verified, base, started.elapsed()))
        }
        (Tool::Picture, true) => {
            let chance = Chance { vertical: random_byte() & 1 == 0, filler: random_byte() };
            let picture = picit::create(&text, need_key()?, chance).map_err(problem)?;
            let took = started.elapsed();
            let name = "Text picture.png".to_owned();
            let result = Photo::new(ctx, name.clone(), picture.side, picture.side, 3, picture.rgb);
            Ok(Outcome::new(Body::Photo(result), "", name, took))
        }
        (Tool::Picture, false) => {
            let photo = need_photo()?;
            let mut hint = problem(Error::NotPicIt);
            if photo.is_jpeg() {
                hint += " Saving as JPEG destroys the text, so ask for the original PNG.";
            }
            let picture =
                photo.square().ok_or("This picture wasn't made from text. Those are always square.")?;
            let read = match picit::find_old(&picture) {
                Some(old) => old.read(key.as_ref()).map_err(problem)?,
                None => picit::read(&picture, need_key()?)
                    .map_err(|e| if e == Error::NotPicIt { hint } else { e.to_string() })?,
            };
            Ok(text_outcome(read.text, read.verified, base, started.elapsed()))
        }
    }
}

fn text_outcome(text: String, verified: bool, base: &str, took: Duration) -> Outcome {
    let text = TextBox::new(text);
    let note = if verified { "" } else { "If this looks garbled, the key is wrong." };
    let mut outcome = Outcome::new(Body::Text(text), note, format!("{base}.txt"), took);
    outcome.doubtful = !verified;
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photo(ctx: &Context, width: usize, height: usize) -> Photo {
        let pixel = |i: usize| ((i / 3 % width) * 200 / width + (i / 3 / width) * 50 / height) as u8;
        let pixels = (0..width * height * 3).map(pixel).collect();
        Photo::new(ctx, "holiday.jpeg".into(), width, height, 3, pixels)
    }

    fn app() -> App {
        App::new(Context::default(), Settings::default())
    }

    fn finish(app: &mut App) {
        while app.busy.is_some() {
            app.poll();
            std::thread::yield_now();
        }
    }

    fn notice(app: &App) -> &str {
        app.notice.as_ref().map_or("", |n| &n.text)
    }

    fn result_text(app: &App) -> &str {
        match &app.desk().result().unwrap().body {
            Body::Text(text) => &text.text,
            Body::Photo(_) => panic!("a picture"),
        }
    }

    #[test]
    fn encrypt_use_result_decrypt() {
        let mut app = app();
        let original = photo(&app.ctx, 120, 90);
        app.run();
        assert_eq!(notice(&app), "Open a picture first.");
        app.take_photo(original.clone(), false);
        app.run();
        assert_eq!(notice(&app), "Enter a key first.");
        app.new_key();
        assert_eq!(app.desk().key.len(), 24);
        app.run();
        finish(&mut app);
        assert!(app.has_unsaved());
        assert!(app.desk().result().unwrap().took > Duration::ZERO);
        assert_eq!(app.desk().result().unwrap().file_name, "holiday encrypted.png");

        app.use_result();
        assert!(!app.desk().make && app.desk().photo().unwrap().scrambled);
        app.run();
        finish(&mut app);
        let result = app.desk().result().unwrap();
        assert_eq!((result.file_name.as_str(), result.doubtful), ("holiday decrypted.png", false));
        assert!(matches!(&result.body, Body::Photo(p) if p.pixels == original.pixels));

        app.desk_mut().key.push('!');
        app.run();
        finish(&mut app);
        assert!(app.desk().result().unwrap().doubtful);
    }

    #[test]
    fn hide_and_reveal_at_every_level() {
        for level in [Level::KeyInside, Level::Unchecked, Level::Checked] {
            let mut app = app();
            app.settings.tool = Tool::Hide;
            let cover = photo(&app.ctx, 120, 90);
            app.take_photo(cover, false);
            app.take_text(TextBox::new("سلام 👋".into()));
            let desk = app.desk_mut();
            (desk.level, desk.key) = (level, "key".into());
            app.run();
            finish(&mut app);
            app.use_result();
            assert_eq!(app.desk().has_own_key(), level == Level::KeyInside);
            app.run();
            finish(&mut app);
            assert_eq!(result_text(&app), "سلام 👋");

            app.desk_mut().key = "other".into();
            app.run();
            finish(&mut app);
            match level {
                Level::KeyInside => assert_eq!(result_text(&app), "سلام 👋"),
                Level::Unchecked => assert!(app.desk().result().unwrap().doubtful),
                Level::Checked => assert_eq!(notice(&app), "That key doesn't open this picture."),
            }
        }
    }

    #[test]
    fn text_to_picture_and_back() {
        let mut app = app();
        app.settings.tool = Tool::Picture;
        app.take_text(TextBox::new("a".into()));
        app.desk_mut().key = "key".into();
        app.run();
        finish(&mut app);
        app.use_result();
        app.run();
        finish(&mut app);
        assert_eq!(result_text(&app), "a");
    }

    #[test]
    fn pictures_go_where_they_belong() {
        let mut app = app();
        let ctx = app.ctx.clone();
        app.settings.tool = Tool::Hide;
        app.take_photo(photo(&ctx, 120, 90), false);
        app.take_text(TextBox::new("text".into()));
        app.desk_mut().key = "key".into();
        app.run();
        finish(&mut app);
        let Body::Photo(hidden) = app.desk().result().unwrap().body.clone() else { panic!() };

        // Opened from Explorer, it goes straight to where it can be read.
        app.settings.tool = Tool::Scramble;
        app.take_photo(hidden.clone(), true);
        assert!(app.settings.tool == Tool::Hide && !app.desk().make);

        // Opened on purpose somewhere else, it stays there with a hint.
        app.settings.tool = Tool::Scramble;
        app.take_photo(hidden, false);
        assert_eq!(app.settings.tool, Tool::Scramble);
        let Some(Notice { action: Some(action), .. }) = app.notice.take() else { panic!() };
        app.act(action);
        assert!(app.settings.tool == Tool::Hide && !app.desk().make && app.desk().photo().is_some());
    }

    #[test]
    fn clearing_and_replacing_can_be_undone() {
        let mut app = app();
        let ctx = app.ctx.clone();
        app.take_photo(photo(&ctx, 60, 50), false);
        app.desk_mut().key = "key".into();
        app.run();
        finish(&mut app);
        for replace in [true, false] {
            if replace {
                app.take_photo(photo(&ctx, 30, 30), false)
            } else {
                app.clear()
            }
            assert!(app.desk().result().is_none());
            let Some(Notice { action: Some(action), .. }) = app.notice.take() else { panic!() };
            app.act(action);
            assert!(app.desk().result().is_some() && app.desk().photo().unwrap().width == 60);
        }
    }

    #[test]
    fn saving_keeps_the_whole_name() {
        let mut app = app();
        let ctx = app.ctx.clone();
        app.take_photo(photo(&ctx, 60, 50), false);
        app.desk_mut().key = "key".into();
        app.run();
        finish(&mut app);
        let folder = std::env::temp_dir().join(format!("imagnito-save-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        app.save_to(folder.join("photo.v2"));
        finish(&mut app);
        assert!(folder.join("photo.v2.png").is_file());
        assert!(!app.has_unsaved());
        assert_eq!(notice(&app), "Saved as photo.v2.png.");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn durations_stay_short() {
        let read = |micros| duration(Duration::from_micros(micros));
        assert_eq!(read(3), "under 0.01 ms");
        assert_eq!(read(264), "0.26 ms");
        assert_eq!(read(9_994), "9.99 ms");
        assert_eq!(read(9_996), "10 ms");
        assert_eq!(read(115_400), "115 ms");
        assert_eq!(read(999_600), "1.00 s");
        assert_eq!(read(5_620_000), "5.62 s");
    }

    #[test]
    fn counts_read_naturally() {
        assert_eq!(count(1, "character"), "1 character");
        assert_eq!(count(1234567, "character"), "1,234,567 characters");
        assert_eq!(count(100, ""), "100");
        assert_eq!(base_name("a.b encrypted.png"), "a.b");
    }
}

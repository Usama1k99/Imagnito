//! Pictures and text files, in and out of memory.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{
    Color32, ColorImage, Context, TextureFilter, TextureHandle, TextureOptions, TextureWrapMode,
};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, ExtendedColorType, ImageBuffer, ImageDecoder, ImageEncoder, ImageReader, Pixel};
use imagnito_core::steganos::{self, Found, Level, Shape, Signature};
use imagnito_core::{picit, scramble};

/// The longest side of the copy shown beside the controls.
const PREVIEW: usize = 1600;
/// The most text any of the tools can store, and so the largest file worth loading.
const MAX_TEXT_FILE: u64 = 64 << 20;

/// Pictures are written with the first, and read with either. The second is what builds
/// without the original's signature use.
pub const SIGNATURES: &[Signature] = {
    const PUBLIC: Signature = Signature { text: "Imagnito-Signature", prefix: "Imagnito" };
    const ORIGINAL: Signature =
        Signature { text: env!("IMAGNITO_SIGNATURE"), prefix: env!("IMAGNITO_PREFIX") };
    if ORIGINAL.text.is_empty() || ORIGINAL.prefix.is_empty() { &[PUBLIC] } else { &[ORIGINAL, PUBLIC] }
};

/// Text found in a picture without needing a key.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    Steganos(Level),
    OldPicIt { needs_key: bool },
}

#[derive(Clone)]
pub struct Photo {
    pub name: String,
    pub path: Option<PathBuf>,
    pub width: usize,
    pub height: usize,
    /// 3, or 4 if some of it is transparent.
    pub channels: usize,
    pub pixels: Arc<Vec<u8>>,
    pub preview: TextureHandle,
    /// The picture as a soft blur, to light the space around it.
    pub glow: TextureHandle,
    pub scrambled: bool,
    pub secret: Option<Secret>,
}

impl Photo {
    pub fn new(
        ctx: &Context,
        name: String,
        width: usize,
        height: usize,
        channels: usize,
        pixels: Vec<u8>,
    ) -> Self {
        let scrambled = channels == 3 && scramble::looks_scrambled(&pixels, width);
        let shown = shown(&pixels, width, height, channels, scrambled, PREVIEW);
        let glow = ctx.load_texture("glow", blur(&shown, scrambled), TextureOptions::LINEAR);
        let mut photo = Photo {
            name,
            path: None,
            width,
            height,
            channels,
            preview: load(ctx, shown),
            glow,
            pixels: Arc::new(pixels),
            scrambled,
            secret: None,
        };
        photo.secret = photo.find_secret();
        photo
    }

    pub fn open(ctx: &Context, path: &Path) -> Result<Self, String> {
        let name = file_name(path);
        let not_a_picture = |_| format!("{name} isn't a picture Imagnito can open.");
        let read = |e: io::Error| format!("Couldn't open {name}: {e}");
        let reader = ImageReader::open(path).map_err(read)?.with_guessed_format().map_err(read)?;
        let mut decoder = reader.into_decoder().map_err(not_a_picture)?;
        let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut picture = DynamicImage::from_decoder(decoder)
            .map_err(|e| format!("{name} is damaged or too large to open ({e})."))?;
        picture.apply_orientation(orientation);
        let mut photo = Self::from_image(ctx, name, picture);
        photo.path = Some(path.to_path_buf());
        Ok(photo)
    }

    pub fn from_image(ctx: &Context, name: String, picture: DynamicImage) -> Self {
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        if picture.color().has_alpha() {
            let rgba = picture.into_rgba8();
            if rgba.pixels().any(|p| p.0[3] != 255) {
                return Self::new(ctx, name, width, height, 4, rgba.into_raw());
            }
            return Self::new(ctx, name, width, height, 3, without_alpha(&rgba));
        }
        Self::new(ctx, name, width, height, 3, picture.into_rgb8().into_raw())
    }

    pub fn shape(&self) -> Shape {
        Shape { width: self.width, height: self.height, channels: self.channels }
    }

    /// A copy of the colours alone.
    pub fn rgb(&self) -> Vec<u8> {
        if self.channels == 3 { self.pixels.to_vec() } else { without_alpha(&self.pixels) }
    }

    pub fn find(&self) -> Option<(Found, Signature<'static>)> {
        SIGNATURES
            .iter()
            .find_map(|&s| steganos::find(&self.pixels, self.shape(), s).ok().map(|found| (found, s)))
    }

    pub fn square(&self) -> Option<picit::Picture> {
        // Larger than PicIt makes, but not by enough to be worth a different message.
        (self.width == self.height && self.width <= 2400)
            .then(|| picit::Picture { side: self.width, rgb: self.rgb() })
    }

    fn find_secret(&self) -> Option<Secret> {
        if let Some((found, _)) = self.find() {
            return Some(Secret::Steganos(found.level));
        }
        let old = picit::find_old(&self.square()?)?;
        Some(Secret::OldPicIt { needs_key: old.needs_key() })
    }

    /// Whether the file lost detail when it was saved, which ruins anything hidden in it.
    pub fn is_jpeg(&self) -> bool {
        let extension = self.path.as_deref().and_then(Path::extension);
        extension.is_some_and(|e| ["jpg", "jpeg", "jfif"].iter().any(|j| e.eq_ignore_ascii_case(j)))
    }

    /// A sharper copy for the large view.
    pub fn large_texture(&self, ctx: &Context) -> TextureHandle {
        let limit = ctx.input(|i| i.max_texture_side).min(8192);
        load(ctx, shown(&self.pixels, self.width, self.height, self.channels, self.scrambled, limit))
    }

    /// Always PNG: any format that loses detail would destroy what's inside.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let color = if self.channels == 3 { ExtendedColorType::Rgb8 } else { ExtendedColorType::Rgba8 };
        // Noise doesn't compress, so trying only takes time.
        let (compression, filter) = if self.scrambled {
            (CompressionType::Uncompressed, FilterType::NoFilter)
        } else {
            (CompressionType::Fast, FilterType::Adaptive)
        };
        replace_file(path, |file| {
            PngEncoder::new_with_quality(file, compression, filter)
                .write_image(&self.pixels, self.width as u32, self.height as u32, color)
                .map_err(io::Error::other)
        })
    }

    pub fn copy(&self) -> Result<(), String> {
        let mut rgba = Vec::with_capacity(self.width * self.height * 4);
        for pixel in self.pixels.chunks_exact(self.channels) {
            rgba.extend([pixel[0], pixel[1], pixel[2], pixel.get(3).copied().unwrap_or(255)]);
        }
        let data = arboard::ImageData { width: self.width, height: self.height, bytes: rgba.into() };
        arboard::Clipboard::new()
            .and_then(|mut c| c.set_image(data))
            .map_err(|e| format!("Couldn't copy: {e}"))
    }

    pub fn paste(ctx: &Context) -> Result<Self, String> {
        let data = arboard::Clipboard::new()
            .and_then(|mut c| c.get_image())
            .map_err(|_| "There's no picture on the clipboard.".to_owned())?;
        let rgba = ImageBuffer::from_raw(data.width as u32, data.height as u32, data.bytes.into_owned())
            .ok_or("The picture on the clipboard is damaged.")?;
        Ok(Self::from_image(ctx, "Pasted picture".into(), DynamicImage::ImageRgba8(rgba)))
    }
}

fn without_alpha(rgba: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    for pixel in rgba.as_chunks::<4>().0 {
        rgb.extend_from_slice(&pixel[..3]);
    }
    rgb
}

/// The picture as it's drawn, no larger than `limit`.
fn shown(
    pixels: &[u8],
    width: usize,
    height: usize,
    channels: usize,
    scrambled: bool,
    limit: usize,
) -> ColorImage {
    if width.max(height) <= limit {
        color_image(pixels, width, height, channels)
    } else if channels == 3 {
        let picture = ImageBuffer::<image::Rgb<u8>, _>::from_raw(width as u32, height as u32, pixels);
        shrink(&picture.expect("the size matches"), limit, scrambled)
    } else {
        let picture = ImageBuffer::<image::Rgba<u8>, _>::from_raw(width as u32, height as u32, pixels);
        shrink(&picture.expect("the size matches"), limit, scrambled)
    }
}

/// 32 by 32 averages, softened. Stretched out, that's a smooth glow.
fn blur(picture: &ColorImage, scrambled: bool) -> ColorImage {
    const SIDE: usize = 32;
    if scrambled {
        // Noise averages out to a murky slab, so it stays dark.
        return ColorImage::filled([1, 1], Color32::from_gray(0x36));
    }
    let [width, height] = picture.resolution();
    let small = image::RgbImage::from_fn(SIDE as u32, SIDE as u32, |x, y| {
        let mut sum = [0; 3];
        for i in 0..64 {
            // 64 samples spread over the cell.
            let px = (x as usize * 8 + i % 8) * width / (SIDE * 8);
            let py = (y as usize * 8 + i / 8) * height / (SIDE * 8);
            let [r, g, b, _] = picture.pixels()[py * width + px].to_array();
            for (total, value) in sum.iter_mut().zip([r, g, b]) {
                *total += u32::from(value);
            }
        }
        image::Rgb(sum.map(|s| (s / 64) as u8))
    });
    let soft = image::imageops::blur(&small, 3.0);
    ColorImage::from_rgb([SIDE, SIDE], &soft)
}

fn load(ctx: &Context, shown: ColorImage) -> TextureHandle {
    let options = TextureOptions {
        // Pictures made from text are tiny. Enlarged, their pixels should stay square.
        magnification: TextureFilter::Nearest,
        minification: TextureFilter::Linear,
        wrap_mode: TextureWrapMode::ClampToEdge,
        mipmap_mode: Some(TextureFilter::Linear),
    };
    ctx.load_texture("picture", shown, options)
}

fn shrink<P: Pixel<Subpixel = u8> + 'static>(
    picture: &ImageBuffer<P, &[u8]>,
    limit: usize,
    scrambled: bool,
) -> ColorImage {
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let scale = limit as f64 / width.max(height) as f64;
    let size = |side: usize| ((side as f64 * scale) as u32).max(1);
    // Averaging noise gives flat grey. Skipping pixels shows it as it is.
    let small = if scrambled {
        image::imageops::resize(picture, size(width), size(height), image::imageops::FilterType::Nearest)
    } else {
        image::imageops::thumbnail(picture, size(width), size(height))
    };
    let (width, height) = (small.width() as usize, small.height() as usize);
    color_image(&small.into_raw(), width, height, P::CHANNEL_COUNT.into())
}

fn color_image(pixels: &[u8], width: usize, height: usize, channels: usize) -> ColorImage {
    if channels == 3 {
        ColorImage::from_rgb([width, height], pixels)
    } else {
        ColorImage::from_rgba_unmultiplied([width, height], pixels)
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// Write next to the file and then move it into place, so a failure leaves the old one be.
fn replace_file(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> Result<(), String> {
    let mut partial = path.as_os_str().to_owned();
    partial.push(".part");
    let partial = PathBuf::from(partial);
    let run = || {
        let mut file = BufWriter::with_capacity(1 << 20, File::create(&partial)?);
        write(&mut file)?;
        file.flush()?;
        drop(file);
        fs::rename(&partial, path)
    };
    run().map_err(|e| {
        let _ = fs::remove_file(&partial);
        format!("Couldn't save {}: {e}", file_name(path))
    })
}

pub fn save_text(path: &Path, text: &str) -> Result<(), String> {
    replace_file(path, |file| file.write_all(text.as_bytes()))
}

pub fn open_text(path: &Path) -> Result<String, String> {
    let name = file_name(path);
    let failed = |e| format!("Couldn't open {name}: {e}");
    if fs::metadata(path).map_err(failed)?.len() > MAX_TEXT_FILE {
        return Err(format!("{name} is too large. No picture can hold that much text."));
    }
    let bytes = fs::read(path).map_err(failed)?;
    text_from(bytes).ok_or_else(|| format!("{name} isn't a text file."))
}

/// UTF-8, UTF-16 with a marker, or else Latin-1, with line ends as `\n`.
fn text_from(bytes: Vec<u8>) -> Option<String> {
    let wide = |from: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|&b| from(b)).collect();
        String::from_utf16(&units).ok()
    };
    let text = match bytes.as_slice() {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes)?,
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes)?,
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok()?,
        _ => String::from_utf8(bytes).unwrap_or_else(|e| e.as_bytes().iter().map(|&b| b as char).collect()),
    };
    // Text has no control characters besides tabs and line ends.
    let binary = text.chars().take(4096).any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0c'));
    if binary || text.contains('\0') { None } else { Some(text.replace("\r\n", "\n")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_usual_encodings() {
        let read = |bytes: &[u8]| text_from(bytes.to_vec());
        assert_eq!(read(b"a\r\nb").as_deref(), Some("a\nb"));
        assert_eq!(read("سلام".as_bytes()).as_deref(), Some("سلام"));
        assert_eq!(read(b"\xef\xbb\xbfhi").as_deref(), Some("hi"));
        assert_eq!(read(b"\xff\xfeh\0i\0").as_deref(), Some("hi"));
        assert_eq!(read(b"caf\xe9").as_deref(), Some("café"));
        assert_eq!(read(b"\x89PNG\r\n\x1a\n\0\0"), None);
        assert_eq!(read(b"").as_deref(), Some(""));
    }

    #[test]
    fn saved_pictures_open_unchanged() {
        let ctx = Context::default();
        let folder = std::env::temp_dir().join(format!("imagnito-test-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for channels in [3, 4] {
            let pixels: Vec<u8> = (0..50 * 40 * channels).map(|i| (i * 37 % 251) as u8).collect();
            let photo = Photo::new(&ctx, "x".into(), 50, 40, channels, pixels.clone());
            let path = folder.join(format!("{channels}.png"));
            photo.save(&path).unwrap();
            let opened = Photo::open(&ctx, &path).unwrap();
            assert_eq!((opened.width, opened.height, opened.channels), (50, 40, channels));
            assert!(*opened.pixels == pixels);
        }
        assert!(Photo::new(&ctx, "x".into(), 1, 1, 3, vec![0; 3]).save(&folder.join("no/such.png")).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}

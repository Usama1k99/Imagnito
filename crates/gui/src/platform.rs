//! The few things that differ between operating systems.

use std::path::Path;
use std::process::Command;

/// Whether the system asks programs to animate.
pub fn animations_enabled() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
        };
        let mut on: i32 = 1;
        // SAFETY: this query writes one BOOL to the pointer, which outlives the call.
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
        on != 0
    }
    #[cfg(not(windows))]
    true
}

/// Open the file's folder, with the file selected where the system can.
pub fn show_in_folder(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer reads its own command line, so the quotes have to be exactly these.
        let _ = Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
}

/// Group the window under its own taskbar entry.
pub fn set_app_id() {
    #[cfg(windows)]
    {
        let id: Vec<u16> = "Imagnito.App\0".encode_utf16().collect();
        // SAFETY: the string is NUL-terminated and outlives the call.
        unsafe { windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    }
}

/// Give the title bar the window's own colour. Windows 10 leaves it as it was.
pub fn blend_title_bar(window: &impl raw_window_handle::HasWindowHandle, color: [u8; 3]) {
    #[cfg(windows)]
    if let Ok(handle) = window.window_handle()
        && let raw_window_handle::RawWindowHandle::Win32(handle) = handle.as_raw()
    {
        use windows_sys::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
        let color = u32::from_le_bytes([color[0], color[1], color[2], 0]);
        // SAFETY: the window is alive, and the attribute reads four bytes from the pointer.
        unsafe {
            DwmSetWindowAttribute(
                handle.hwnd.get() as _,
                DWMWA_CAPTION_COLOR as u32,
                (&raw const color).cast(),
                4,
            )
        };
    }
    #[cfg(not(windows))]
    let _ = (window, color);
}

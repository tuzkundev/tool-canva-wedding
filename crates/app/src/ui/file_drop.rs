//! Where files dragged from Finder are dropped. winit on macOS reports hovered/dropped files without
//! a position and stops sending cursor moves during an OS drag, so the pointer is read directly from
//! CoreGraphics and converted to window coordinates.
use egui::Pos2;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: *const std::ffi::c_void) -> *mut std::ffi::c_void;
    fn CGEventGetLocation(event: *mut std::ffi::c_void) -> CGPoint;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const std::ffi::c_void);
}

/// Global mouse location in points, origin at the top-left of the main display.
fn global_pointer() -> Option<Pos2> {
    // SAFETY: CGEventCreate(NULL) returns a new event owned by us (or NULL); it is only read and then
    // released exactly once.
    unsafe {
        let event = CGEventCreate(std::ptr::null());
        if event.is_null() {
            return None;
        }
        let p = CGEventGetLocation(event);
        CFRelease(event);
        Some(Pos2::new(p.x as f32, p.y as f32))
    }
}

/// Pointer position inside the window (egui points), even while files are dragged over it.
pub fn pointer_in_window(ctx: &egui::Context) -> Option<Pos2> {
    let inner = ctx.input(|i| i.viewport().inner_rect)?;
    let global = global_pointer()?;
    Some((global - inner.min).to_pos2())
}

/// Files dropped this frame with the pointer position where they landed.
pub fn take_dropped(ctx: &egui::Context) -> Option<(Vec<std::path::PathBuf>, Option<Pos2>)> {
    let files: Vec<std::path::PathBuf> = ctx.input(|i| {
        i.raw
            .dropped_files
            .iter()
            .filter_map(|f| f.path.clone())
            .collect()
    });
    if files.is_empty() {
        return None;
    }
    Some((files, pointer_in_window(ctx)))
}

/// Whether files are being dragged over the window, and the pointer position if known.
pub fn hovering(ctx: &egui::Context) -> Option<Option<Pos2>> {
    ctx.input(|i| !i.raw.hovered_files.is_empty())
        .then(|| pointer_in_window(ctx))
}

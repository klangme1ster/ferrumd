// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Linux/NVIDIA: WebKitGTK may render a blank window with the DMABUF renderer.
/// Opt-in via `TBD_DMABUF_WORKAROUND=1` (decided in spike S1).
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn apply_webview_workarounds() {
    if std::env::var("TBD_DMABUF_WORKAROUND").as_deref() == Ok("1") {
        // SAFETY: called first thing in `main`, before the webview or any other thread is started.
        unsafe {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn apply_webview_workarounds() {}

fn main() {
    apply_webview_workarounds();
    if let Err(e) = tauri::Builder::default().run(tauri::generate_context!()) {
        eprintln!("error while running TBD-Editor: {e}");
        std::process::exit(1);
    }
}

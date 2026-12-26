//! The program's icon on its window. `tools/gen_icons.py` makes the files from the logo.

use winit::window::WindowAttributes;

/// Under Wayland the desktop finds the icon through `ferrumd.desktop`, which has this name; X11
/// gets the pixels as well.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn apply(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::wayland::WindowAttributesExtWayland;
    use winit::window::Icon;

    let pixels = include_bytes!("../assets/icon-64.rgba").to_vec();
    attributes
        .with_name("ferrumd", "ferrumd")
        .with_window_icon(Icon::from_rgba(pixels, 64, 64).ok())
}

/// Title bar and task bar show the icon that `build.rs` puts into the program.
#[cfg(windows)]
pub fn apply(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;

    attributes
        .with_window_icon(resource(16))
        .with_taskbar_icon(resource(32))
}

/// The icon of the program file in the given size, if it was linked with one.
#[cfg(windows)]
fn resource(size: u32) -> Option<winit::window::Icon> {
    use winit::dpi::PhysicalSize;
    use winit::platform::windows::IconExtWindows;

    winit::window::Icon::from_resource(1, Some(PhysicalSize::new(size, size))).ok()
}

/// macOS takes icons from application bundles only.
#[cfg(target_os = "macos")]
pub fn apply(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(all(unix, not(target_os = "macos")))]
    fn the_window_gets_an_icon() {
        let attributes = super::apply(winit::window::Window::default_attributes());
        assert!(attributes.window_icon.is_some());
    }

    #[test]
    #[cfg(all(windows, target_env = "msvc"))]
    fn the_program_contains_its_icon() {
        for size in [16, 20, 24, 32, 48, 256] {
            assert!(super::resource(size).is_some(), "{size}");
        }
    }
}

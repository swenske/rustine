//! The window's icon: title bar, task bar, window switcher. (The icon of
//! the Windows executable itself comes from `build.rs`.)

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::NonSendMarker;
use bevy::image::{CompressedImageFormats, Image, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::PrimaryWindow;
use bevy::winit::WINIT_WINDOWS;
use winit::window::Icon;

const PNG: &[u8] = include_bytes!("../assets/icon/rustine-64.png");

pub struct IconPlugin;

impl Plugin for IconPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, set_icon);
    }
}

/// Waits for the window to exist, then gives it its icon, once. Windows
/// belong to the main thread, hence the marker.
fn set_icon(
    window: Query<Entity, With<PrimaryWindow>>,
    mut done: Local<bool>,
    _main_thread: NonSendMarker,
) {
    if *done {
        return;
    }
    let Ok(entity) = window.single() else {
        return;
    };
    WINIT_WINDOWS.with_borrow(|windows| {
        let Some(window) = windows.get_window(entity) else {
            return;
        };
        *done = true;
        match rgba() {
            Some((pixels, width, height)) => match Icon::from_rgba(pixels, width, height) {
                Ok(icon) => window.set_window_icon(Some(icon)),
                Err(e) => warn!("window icon refused: {e}"),
            },
            None => warn!("window icon unreadable"),
        }
    });
}

/// The icon as RGBA bytes, with its width and height.
fn rgba() -> Option<(Vec<u8>, u32, u32)> {
    let image = Image::from_buffer(
        PNG,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::MAIN_WORLD,
    )
    .ok()?
    .convert(TextureFormat::Rgba8UnormSrgb)?;
    let size = image.size();
    Some((image.data?, size.x, size.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_decodes() {
        let (pixels, width, height) = rgba().unwrap();
        assert_eq!((width, height), (64, 64));
        assert_eq!(pixels.len(), 64 * 64 * 4);
        // Transparent corner, opaque centre.
        assert_eq!(pixels[3], 0);
        let centre = (32 * 64 + 32) * 4;
        assert_eq!(pixels[centre + 3], 255);
    }
}

//! The video settings (`config::Video`) in Godot: the window, and how
//! the picture is smoothed (`rustine_game::picture::Picture`; the light's
//! part of it is `light.rs`'s).

use godot::builtin::Vector2i;
use godot::classes::display_server::VSyncMode;
use godot::classes::viewport::{Msaa, ScreenSpaceAa};
use godot::classes::window::Mode;
use godot::classes::{DisplayServer, Viewport, Window};
use godot::obj::{Gd, Singleton};
use rustine_game::config::{AntiAliasing, Video};
use rustine_game::picture::Picture;
use rustine_game::window::window_size;

/// The window as the settings have it: the whole screen, or a window of
/// the chosen size as far as the screen has room; `asked` (`--size`) is
/// a window of that size, and left alone.
pub fn window(window: &mut Gd<Window>, video: &Video, asked: Option<(u32, u32)>) {
    let mut display = DisplayServer::singleton();
    display.window_set_vsync_mode(if video.vsync {
        VSyncMode::ENABLED
    } else {
        VSyncMode::DISABLED
    });
    if let Some((width, height)) = asked {
        window.set_mode(Mode::WINDOWED);
        window.set_size(Vector2i::new(width as i32, height as i32));
        return;
    }
    if video.fullscreen {
        window.set_mode(Mode::FULLSCREEN);
        return;
    }
    let screen = display
        .screen_get_size_ex()
        .screen(window.get_current_screen())
        .done();
    let known = (screen.x > 0 && screen.y > 0).then_some((screen.x as u32, screen.y as u32));
    let (width, height) = window_size(video.size, known);
    window.set_mode(Mode::WINDOWED);
    window.set_size(Vector2i::new(width as i32, height as i32));
    window.move_to_center();
}

/// How the edges are smoothed.
pub fn smoothing(viewport: &mut Gd<Viewport>, picture: &Picture) {
    let way = picture.anti_aliasing;
    viewport.set_use_taa(way == AntiAliasing::Temporal);
    viewport.set_msaa_3d(if way == AntiAliasing::Multisample {
        Msaa::MSAA_4X
    } else {
        Msaa::DISABLED
    });
    viewport.set_screen_space_aa(if way == AntiAliasing::Fxaa {
        ScreenSpaceAa::FXAA
    } else {
        ScreenSpaceAa::DISABLED
    });
}

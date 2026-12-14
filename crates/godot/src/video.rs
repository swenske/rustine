//! The video settings (`config::Video`) in Godot: the window, and how
//! the picture is smoothed (`rustine_game::picture::Picture`; the light's
//! part of it is `light.rs`'s).

use godot::builtin::Vector2i;
use godot::classes::display_server::VSyncMode;
use godot::classes::viewport::{Msaa, Scaling3DMode, ScreenSpaceAa};
use godot::classes::window::Mode;
use godot::classes::{DisplayServer, Viewport, Window};
use godot::obj::{Gd, Singleton};
use rustine_game::config::{AntiAliasing, Video};
use rustine_game::picture::Picture;
use rustine_game::window::window_size;

/// The window as the settings have it: the whole screen, or a window of
/// the chosen size as far as the screen has room; `asked` (`--size`) is
/// a window of that size, and left alone. The Accueil's (`accueil`) is a
/// window whatever the settings say for the game: theirs where they ask
/// for one, else the size of a first start. On Android, the whole screen
/// always.
pub fn window(window: &mut Gd<Window>, video: &Video, asked: Option<(u32, u32)>, accueil: bool) {
    let mut display = DisplayServer::singleton();
    display.window_set_vsync_mode(if video.vsync {
        VSyncMode::ENABLED
    } else {
        VSyncMode::DISABLED
    });
    // A tablet has one screen, the game's whole, without the system's
    // bars (which a window brings back).
    if cfg!(target_os = "android") {
        window.set_mode(Mode::FULLSCREEN);
        return;
    }
    if let Some((width, height)) = asked {
        window.set_mode(Mode::WINDOWED);
        window.set_size(Vector2i::new(width as i32, height as i32));
        return;
    }
    if video.fullscreen && !accueil {
        window.set_mode(Mode::FULLSCREEN);
        return;
    }
    let screen = display
        .screen_get_size_ex()
        .screen(window.get_current_screen())
        .done();
    let known = (screen.x > 0 && screen.y > 0).then_some((screen.x as u32, screen.y as u32));
    // A size chosen for a window, not one left from before the whole
    // screen was ticked.
    let chosen = video.size.filter(|_| !video.fullscreen);
    let (width, height) = window_size(chosen, known);
    window.set_mode(Mode::WINDOWED);
    window.set_size(Vector2i::new(width as i32, height as i32));
    window.move_to_center();
}

/// How sharp FSR makes the picture (0 the sharpest, 2 the softest):
/// asked, and not.
const SHARP: f32 = 0.2;
const SOFT: f32 = 2.0;

/// How the edges are smoothed, and how many pixels the world is drawn
/// with: FSR 2 takes the temporal smoothing's place where the picture is
/// sharpened or made larger (it smooths over the frames itself), FSR 1
/// makes it larger after the other ways.
pub fn smoothing(viewport: &mut Gd<Viewport>, picture: &Picture) {
    let way = picture.anti_aliasing;
    let smaller = picture.render_scale < 1.0;
    let fsr2 = way == AntiAliasing::Temporal && (picture.sharpening || smaller);
    viewport.set_use_taa(way == AntiAliasing::Temporal && !fsr2);
    viewport.set_msaa_3d(if way == AntiAliasing::Multisample {
        Msaa::MSAA_4X
    } else {
        Msaa::DISABLED
    });
    viewport.set_screen_space_aa(match way {
        AntiAliasing::Fxaa => ScreenSpaceAa::FXAA,
        AntiAliasing::Smaa => ScreenSpaceAa::SMAA,
        _ => ScreenSpaceAa::DISABLED,
    });
    viewport.set_scaling_3d_mode(if fsr2 {
        Scaling3DMode::FSR2
    } else if smaller {
        Scaling3DMode::FSR
    } else {
        Scaling3DMode::BILINEAR
    });
    viewport.set_scaling_3d_scale(picture.render_scale);
    // No bands where a dark colour fades into another.
    viewport.set_use_debanding(true);
    viewport.set_fsr_sharpness(if picture.sharpening { SHARP } else { SOFT });
}

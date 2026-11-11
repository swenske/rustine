//! The window, and the machine the game is shown on: what the video
//! settings say of the first, and what they need to know of the second.
//!
//! The settings are the configuration's (`config::Video`); what the
//! picture is made with is `scene::apply_quality`'s. Here: the whole
//! screen or a window, its size, and whether frames wait for the screen.
//! `--size` asks for a window of that size and is left alone.

use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::window::{
    Monitor, MonitorSelection, PresentMode, PrimaryMonitor, PrimaryWindow, WindowMode,
    WindowResolution,
};

use crate::Args;
use crate::config::{Config, Video};
use crate::dlss::DlssSupport;
use crate::raytracing::{GaveUp, RayTracing};

/// The window of a first start, where the screen has room for it.
pub const DEFAULT_SIZE: (u32, u32) = (1600, 900);
/// Share of the screen that window may take.
const SCREEN_SHARE: f32 = 0.9;
/// The sizes a window can be asked to have, where the screen has room.
const SIZES: [(u32, u32); 7] = [
    (1280, 720),
    (1600, 900),
    (1920, 1080),
    (2560, 1080),
    (2560, 1440),
    (3440, 1440),
    (3840, 2160),
];

/// What the game knows of the machine it is shown on.
#[derive(Resource, Default)]
pub struct Display {
    /// The screen's size, in the units a window's size is in; none until
    /// it is known.
    pub screen: Option<(u32, u32)>,
    /// The graphics card, as its driver names it.
    pub gpu: String,
    /// Whether it traces rays, and does in this game.
    pub ray_tracing: RayTracing,
    /// The last game that did ended badly, and the setting was turned
    /// off.
    pub ray_tracing_gave_up: bool,
    /// What DLSS does here, if anything.
    pub dlss: DlssSupport,
}

impl Display {
    /// The window sizes to offer: those the screen has room for.
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        sizes_for(self.screen)
    }
}

fn sizes_for(screen: Option<(u32, u32)>) -> Vec<(u32, u32)> {
    SIZES
        .into_iter()
        .filter(|size| screen.is_none_or(|screen| size.0 <= screen.0 && size.1 <= screen.1))
        .collect()
}

pub fn parse_size(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once(['x', 'X'])?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// The largest size no bigger than `wanted` that fits in `available`, with
/// the same proportions.
fn fitted(wanted: (f32, f32), available: (f32, f32)) -> (f32, f32) {
    let k = (available.0 / wanted.0)
        .min(available.1 / wanted.1)
        .min(1.0);
    ((wanted.0 * k).floor(), (wanted.1 * k).floor())
}

/// The size of the window when it is not the whole screen: the one that
/// was chosen, as far as the screen has room for it; without a choice,
/// the default one, on no more than a share of the screen.
fn window_size(chosen: Option<(u32, u32)>, screen: Option<(u32, u32)>) -> (f32, f32) {
    let (wanted, share) = match chosen {
        Some(size) => (size, 1.0),
        None => (DEFAULT_SIZE, SCREEN_SHARE),
    };
    let wanted = (wanted.0 as f32, wanted.1 as f32);
    match screen {
        Some(screen) => fitted(wanted, (screen.0 as f32 * share, screen.1 as f32 * share)),
        None => wanted,
    }
}

fn present_mode(vsync: bool) -> PresentMode {
    if vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    }
}

/// The window the game opens with: as the settings have it, so that it
/// does not open one way and change at once.
pub fn first_window(args: &Args, video: &Video) -> Window {
    let asked = args.size.as_deref().and_then(parse_size);
    let (width, height) = asked.or(video.size).unwrap_or(DEFAULT_SIZE);
    Window {
        title: "Rustine".to_string(),
        resolution: WindowResolution::new(width, height),
        mode: if video.fullscreen && asked.is_none() {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        },
        present_mode: present_mode(video.vsync),
        ..default()
    }
}

/// What of the settings and of the screen the window was last made to
/// follow.
#[derive(Clone, Copy, PartialEq)]
struct Followed {
    fullscreen: bool,
    size: Option<(u32, u32)>,
    vsync: bool,
    screen: Option<(u32, u32)>,
}

/// Makes the window follow the settings: at start, once the screen is
/// known, and whenever one of them changes. Between two changes the
/// window is the player's to resize.
fn follow_settings(
    args: Res<Args>,
    config: Res<Config>,
    monitor: Query<&Monitor, With<PrimaryMonitor>>,
    mut window: Query<&mut Window, With<PrimaryWindow>>,
    mut display: ResMut<Display>,
    mut followed: Local<Option<Followed>>,
) {
    if let Ok(monitor) = monitor.single() {
        let scale = monitor.scale_factor as f32;
        let screen = (
            (monitor.physical_width as f32 / scale) as u32,
            (monitor.physical_height as f32 / scale) as u32,
        );
        if display.screen != Some(screen) {
            display.screen = Some(screen);
        }
    }
    let video = config.video;
    let now = Followed {
        fullscreen: video.fullscreen,
        size: video.size,
        vsync: video.vsync,
        screen: display.screen,
    };
    if *followed == Some(now) {
        return;
    }
    let Ok(mut window) = window.single_mut() else {
        return;
    };
    // The screen becoming known is only news to a window that has to fit
    // on it.
    let first = followed.is_none();
    let resized = followed.is_none_or(|before| {
        (before.fullscreen, before.size, before.screen) != (now.fullscreen, now.size, now.screen)
    });
    *followed = Some(now);
    if window.present_mode != present_mode(video.vsync) {
        window.present_mode = present_mode(video.vsync);
    }
    // A size asked for on the command line is left alone.
    if args.size.is_some() || !resized {
        return;
    }
    if video.fullscreen {
        if window.mode == WindowMode::Windowed {
            window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
        }
        return;
    }
    if window.mode != WindowMode::Windowed {
        window.mode = WindowMode::Windowed;
    }
    let size = window_size(video.size, display.screen);
    if size != (window.width(), window.height()) {
        if !first {
            info!("window {}x{}", size.0, size.1);
        }
        window.resolution.set(size.0, size.1);
    }
}

/// F11 goes to the whole screen and back, wherever the game is.
fn toggle_fullscreen(keys: Res<ButtonInput<KeyCode>>, mut config: ResMut<Config>) {
    if keys.just_pressed(KeyCode::F11) {
        config.video.fullscreen = !config.video.fullscreen;
        let _ = config.save();
    }
}

fn know_the_machine(
    adapter: Option<Res<RenderAdapterInfo>>,
    ray_tracing: Res<RayTracing>,
    gave_up: Res<GaveUp>,
    dlss: Res<DlssSupport>,
    mut display: ResMut<Display>,
) {
    display.dlss = *dlss;
    display.ray_tracing = *ray_tracing;
    display.ray_tracing_gave_up = gave_up.0;
    if let Some(adapter) = adapter {
        display.gpu = adapter.name.clone();
        info!(
            "graphics: {} ({:?}, {:?})",
            adapter.name, adapter.device_type, adapter.backend
        );
    }
}

pub struct VideoPlugin;

impl Plugin for VideoPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Display>()
            .add_systems(Startup, know_the_machine)
            .add_systems(Update, (toggle_fullscreen, follow_settings).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_sizes() {
        assert_eq!(parse_size("1600x900"), Some((1600, 900)));
        assert_eq!(parse_size("1280X720"), Some((1280, 720)));
        assert_eq!(parse_size("big"), None);
    }

    #[test]
    fn the_default_window_fits_small_screens() {
        // A full HD screen has room for it.
        assert_eq!(fitted((1600.0, 900.0), (1728.0, 972.0)), (1600.0, 900.0));
        // A smaller screen: smaller, same proportions.
        assert_eq!(fitted((1600.0, 900.0), (1280.0, 760.0)), (1280.0, 720.0));
        // A tall narrow screen is limited by its width.
        assert_eq!(fitted((1600.0, 900.0), (800.0, 2000.0)), (800.0, 450.0));
    }

    #[test]
    fn a_window_is_as_chosen_where_the_screen_has_room() {
        let full_hd = Some((1920, 1080));
        // No choice: the default, on a share of the screen.
        assert_eq!(window_size(None, full_hd), (1600.0, 900.0));
        assert_eq!(window_size(None, Some((1366, 768))), (1228.0, 691.0));
        // A choice is taken as it is, up to the whole screen.
        assert_eq!(window_size(Some((1920, 1080)), full_hd), (1920.0, 1080.0));
        assert_eq!(window_size(Some((1280, 720)), full_hd), (1280.0, 720.0));
        // One made on a larger screen is brought down to this one.
        assert_eq!(window_size(Some((2560, 1440)), full_hd), (1920.0, 1080.0));
        // Before the screen is known: as asked.
        assert_eq!(window_size(Some((2560, 1440)), None), (2560.0, 1440.0));
    }

    #[test]
    fn only_sizes_the_screen_has_room_for_are_offered() {
        assert_eq!(
            sizes_for(Some((1920, 1080))),
            vec![(1280, 720), (1600, 900), (1920, 1080)]
        );
        // An ultra-wide screen gets its own, not what is taller than it.
        assert!(sizes_for(Some((3440, 1440))).contains(&(3440, 1440)));
        assert!(!sizes_for(Some((3440, 1440))).contains(&(3840, 2160)));
        // Everything while the screen is not known.
        assert_eq!(sizes_for(None).len(), SIZES.len());
    }
}

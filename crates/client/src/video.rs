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
pub use rustine_game::window::DEFAULT_SIZE;
use rustine_game::window::{parse_size, sizes_for, window_size};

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

//! The game's window: the sizes it can have, and the one it opens with.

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

/// The height the menus and the HUD are drawn for: on a taller window
/// they are drawn larger, as much larger as it is (never smaller).
pub const UI_HEIGHT: f32 = 1080.0;

/// How much larger the menus and the HUD are drawn on a window `height`
/// pixels high: in full screen on a large screen they would otherwise
/// shrink to nothing.
pub fn ui_scale(height: u32) -> f32 {
    let k = (height as f32 / UI_HEIGHT).clamp(1.0, 3.0);
    // In twentieths: a few pixels more or less are not worth drawing
    // everything again.
    (k * 20.0).floor() / 20.0
}

pub fn sizes_for(screen: Option<(u32, u32)>) -> Vec<(u32, u32)> {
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
pub fn window_size(chosen: Option<(u32, u32)>, screen: Option<(u32, u32)>) -> (f32, f32) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menus_grow_with_the_screen() {
        assert_eq!(ui_scale(900), 1.0);
        assert_eq!(ui_scale(1080), 1.0);
        assert_eq!(ui_scale(1440), 1.3);
        assert_eq!(ui_scale(1600), 1.45);
        assert_eq!(ui_scale(2160), 2.0);
        assert_eq!(ui_scale(0), 1.0);
    }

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

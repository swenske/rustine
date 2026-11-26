//! How see-through a colour laid over the picture is to be, where the
//! picture is kept as the light is.
//!
//! The menus and the HUD lay their colours over the world, and a window
//! mixes them the way it keeps its picture: an ordinary one as a file
//! keeps colours (along sRGB's curve), one handed to a screen in its high
//! dynamic range as light mixes. The same opacity does not show the same
//! thing: in light, a dark panel lets through more of a bright sky, and a
//! pale line stands out more on a dark panel. Every opacity of the game
//! was chosen by eye the first way: [`in_light`] says the one that shows
//! as much the second.
//!
//! No single opacity does for whatever lies under: it is worked out for
//! what usually does (the world by day under a dark panel, a panel under
//! a pale line), and is near enough for the rest (tested).

/// What usually lies under a dark colour laid over the picture (the
/// world by day), and under a light one (a panel of ink), as a file
/// keeps them.
const UNDER_DARK: f32 = 0.7;
const UNDER_LIGHT: f32 = 0.2;
/// From this lightness on (as a file keeps it), a colour is a light one.
const LIGHT_FROM: f32 = 0.4;

/// A colour's component as a file keeps it (sRGB), as light.
pub fn light(kept: f32) -> f32 {
    if kept <= 0.040_45 {
        kept / 12.92
    } else {
        ((kept + 0.055) / 1.055).powf(2.4)
    }
}

/// Light, as a file keeps it (sRGB).
pub fn kept(light: f32) -> f32 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1.0 / 2.4) - 0.055
    }
}

/// How light a colour is, as a file keeps it: its components weighed as
/// the eye weighs them.
pub fn lightness(colour: [f32; 3]) -> f32 {
    0.2126 * colour[0] + 0.7152 * colour[1] + 0.0722 * colour[2]
}

/// The opacity that shows, mixed as light mixes, what `alpha` shows mixed
/// as a file keeps colours, for a `colour` (as a file keeps it) laid over
/// what usually lies under one so light. Nothing and everything stay so.
pub fn in_light(alpha: f32, colour: [f32; 3]) -> f32 {
    if alpha.is_nan() || alpha <= 0.0 {
        return 0.0;
    }
    if alpha >= 1.0 {
        return 1.0;
    }
    let over = lightness(colour).clamp(0.0, 1.0);
    let under = if over < LIGHT_FROM {
        UNDER_DARK
    } else {
        UNDER_LIGHT
    };
    // What is seen, as a file keeps it; then the share of the colour's
    // light that makes as much.
    let shown = over * alpha + under * (1.0 - alpha);
    let span = light(under) - light(over);
    if span.abs() < 1e-4 {
        return alpha;
    }
    ((light(under) - light(shown)) / span).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The menus' ink and their warm white, as a file keeps them.
    const INK: [f32; 3] = [43.0 / 255.0, 45.0 / 255.0, 66.0 / 255.0];
    const TEXT: [f32; 3] = [244.0 / 255.0, 239.0 / 255.0, 230.0 / 255.0];

    /// What shows of a grey `over` laid on a grey `under`, mixed as a
    /// file keeps colours, and as light mixes (both as a file keeps
    /// them).
    fn as_kept(over: f32, alpha: f32, under: f32) -> f32 {
        over * alpha + under * (1.0 - alpha)
    }

    fn as_light(over: f32, alpha: f32, under: f32) -> f32 {
        kept(light(over) * alpha + light(under) * (1.0 - alpha))
    }

    #[test]
    fn the_curve_goes_there_and_back() {
        for k in 0..=255 {
            let v = k as f32 / 255.0;
            assert!((kept(light(v)) - v).abs() < 1e-5, "{v}");
        }
        assert_eq!((light(0.0), light(1.0)), (0.0, 1.0));
        // A screen's middle grey is a fifth of white's light.
        assert!((light(0.5) - 0.214).abs() < 0.001);
    }

    #[test]
    fn nothing_and_everything_stay_so_and_more_is_more() {
        for colour in [INK, TEXT, [0.0; 3], [1.0; 3], [0.5; 3]] {
            assert_eq!(in_light(0.0, colour), 0.0);
            assert_eq!(in_light(1.0, colour), 1.0);
            assert_eq!(in_light(-1.0, colour), 0.0);
            assert_eq!(in_light(f32::NAN, colour), 0.0);
            let mut before = 0.0;
            for k in 1..=100 {
                let now = in_light(k as f32 / 100.0, colour);
                assert!(
                    now >= before && (0.0..=1.0).contains(&now),
                    "{colour:?} {k}"
                );
                before = now;
            }
        }
    }

    #[test]
    fn a_dark_panel_hides_the_world_as_much_in_light() {
        let ink = lightness(INK);
        // The HUD's panels and the menus': from the night to a bright
        // sky under them.
        for alpha in [200.0 / 255.0, 215.0 / 255.0, 235.0 / 255.0] {
            // More opaque in light: a panel lets more of the light under
            // it through.
            let seen = in_light(alpha, INK);
            assert!(seen > alpha, "{alpha} {seen}");
            let mut worst = 0.0_f32;
            let mut untouched = 0.0_f32;
            for k in 1..=18 {
                let under = k as f32 / 20.0;
                let wanted = as_kept(ink, alpha, under);
                worst = worst.max((as_light(ink, seen, under) - wanted).abs());
                untouched = untouched.max((as_light(ink, alpha, under) - wanted).abs());
            }
            // Within a few steps of a file's 255, where it was off by
            // some twenty.
            assert!(worst < 0.025, "{alpha}: {worst}");
            assert!(untouched > 3.0 * worst, "{alpha}: {untouched} {worst}");
        }
    }

    #[test]
    fn a_pale_line_stands_out_as_little_on_a_panel_in_light() {
        let text = lightness(TEXT);
        for alpha in [18.0 / 255.0, 40.0 / 255.0, 90.0 / 255.0, 150.0 / 255.0] {
            // Less opaque in light: a little white goes a long way on
            // the dark.
            let seen = in_light(alpha, TEXT);
            assert!(seen < alpha, "{alpha} {seen}");
            let mut worst = 0.0_f32;
            let mut untouched = 0.0_f32;
            // Over a panel of ink, and one a little lighter or darker.
            for under in [0.12, 0.18, 0.2, 0.25, 0.3] {
                let wanted = as_kept(text, alpha, under);
                worst = worst.max((as_light(text, seen, under) - wanted).abs());
                untouched = untouched.max((as_light(text, alpha, under) - wanted).abs());
            }
            // Within a few steps of a file's 255 again, on a panel that
            // is not quite the one reckoned with.
            assert!(worst < 0.035, "{alpha}: {worst}");
            assert!(untouched > 2.5 * worst, "{alpha}: {untouched} {worst}");
        }
    }

    #[test]
    fn the_dark_at_a_road_s_end_falls_as_it_did() {
        // Black over the picture, half way: over a day's picture it
        // leaves half of what a file keeps, not half the light, which is
        // nearly three quarters of it.
        let seen = in_light(0.5, [0.0; 3]);
        for under in [0.3, 0.5, 0.7, 0.9] {
            let wanted = as_kept(0.0, 0.5, under);
            assert!(
                (as_light(0.0, seen, under) - wanted).abs() < 0.03,
                "{under}"
            );
        }
        for under in [0.5, 0.7, 0.9] {
            let wanted = as_kept(0.0, 0.5, under);
            assert!((as_light(0.0, 0.5, under) - wanted).abs() > 0.1, "{under}");
        }
    }
}

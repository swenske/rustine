//! What the picture is made with: the video settings (`config::Video`),
//! as far as the light mode (`--low`, or the shortcut "lighter
//! graphics") lets them. A game shell makes its picture from this.

use crate::config::{AntiAliasing, Video};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    pub anti_aliasing: AntiAliasing,
    /// How many of the window's pixels the world is drawn with, 0.5 to 1.
    pub render_scale: f32,
    pub bloom: bool,
    pub sharpening: bool,
    pub bokeh: bool,
    pub ambient_occlusion: bool,
    pub light_shafts: bool,
    /// The water mirrors what the screen shows around it.
    pub reflections: bool,
    /// The rain and the snow are drops and flakes of their own.
    pub falling: bool,
    /// What grows sways in the wind.
    pub wind: bool,
    /// What things are made of shows on them.
    pub materials: bool,
    pub fine_shadows: bool,
    /// The sun's shadows sampled as finely as can be: each pixel draws its
    /// own few samples of a soft shadow, and only the temporal smoothing
    /// evens them out from a frame to the next. Without it, some pixels
    /// find nothing in the sun's way and shine in the shade: a rider
    /// speckled with dots.
    pub even_shadows: bool,
}

impl Picture {
    pub fn of(low: bool, video: &Video) -> Self {
        let render_scale = f32::from(video.render_scale.clamp(50, 100)) / 100.0;
        if low {
            // The picture with nothing added but the glow, as many pixels
            // as said.
            return Self {
                anti_aliasing: AntiAliasing::Multisample,
                render_scale,
                bloom: video.bloom,
                sharpening: false,
                bokeh: false,
                ambient_occlusion: false,
                light_shafts: false,
                reflections: false,
                falling: false,
                wind: false,
                materials: false,
                fine_shadows: false,
                even_shadows: false,
            };
        }
        Self {
            anti_aliasing: video.anti_aliasing,
            render_scale,
            bloom: video.bloom,
            // Only FSR sharpens: with the temporal smoothing, or making
            // the picture larger.
            sharpening: video.sharpening && sharpens(video),
            bokeh: video.bokeh,
            // The darkened corners are worked out from a depth that has
            // one sample a pixel.
            ambient_occlusion: video.ambient_occlusion
                && video.anti_aliasing != AntiAliasing::Multisample,
            light_shafts: video.light_shafts,
            reflections: video.reflections,
            falling: video.falling,
            wind: video.wind,
            materials: video.materials,
            fine_shadows: video.fine_shadows,
            even_shadows: video.fine_shadows && video.anti_aliasing != AntiAliasing::Temporal,
        }
    }
}

/// Whether the picture can be sharpened, as the settings have it: FSR
/// does it, which takes the place of the temporal smoothing, or makes a
/// picture drawn with fewer pixels larger.
pub fn sharpens(video: &Video) -> bool {
    video.anti_aliasing == AntiAliasing::Temporal || video.render_scale < 100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_mode_has_its_say_on_the_picture() {
        let video = Video {
            sharpening: true,
            ..Video::default()
        };
        // As the settings have it.
        let full = Picture::of(false, &video);
        assert!(full.ambient_occlusion && full.light_shafts && full.reflections);
        assert!(full.bokeh && full.sharpening && full.fine_shadows);
        assert_eq!(full.anti_aliasing, AntiAliasing::Temporal);
        // The light mode: the picture with nothing added but the glow.
        let low = Picture::of(true, &video);
        assert_eq!(low.anti_aliasing, AntiAliasing::Multisample);
        assert!(!low.ambient_occlusion && !low.light_shafts && !low.bokeh);
        assert!(!low.sharpening && !low.fine_shadows && low.bloom);
        assert!(!low.reflections && !low.falling && !low.wind && !low.materials);
        // The temporal smoothing evens the soft shadows out; without it
        // they are sampled finely, where they are to be fine.
        assert!(!full.even_shadows && !low.even_shadows);
        for (fine_shadows, even) in [(true, true), (false, false)] {
            let video = Video {
                anti_aliasing: AntiAliasing::Multisample,
                fine_shadows,
                ..Video::default()
            };
            assert_eq!(Picture::of(false, &video).even_shadows, even);
        }
        assert!(full.falling && full.wind && full.materials);
        // Unticked, none in the full picture either.
        let plain = Video {
            reflections: false,
            falling: false,
            wind: false,
            materials: false,
            ..Video::default()
        };
        let plain = Picture::of(false, &plain);
        assert!(!plain.reflections && !plain.falling && !plain.wind && !plain.materials);
        // No darkened corners with several samples a pixel.
        let msaa = Video {
            anti_aliasing: AntiAliasing::Multisample,
            sharpening: true,
            ..Video::default()
        };
        assert!(!Picture::of(false, &msaa).ambient_occlusion);
        // Nor sharpening without FSR: unless the picture is made larger.
        assert!(!Picture::of(false, &msaa).sharpening);
        let smaller = Video {
            render_scale: 75,
            ..msaa
        };
        assert!(Picture::of(false, &smaller).sharpening);
        // The scale is the settings', in the light mode too, within what
        // is offered.
        assert_eq!(Picture::of(true, &smaller).render_scale, 0.75);
        assert_eq!(full.render_scale, 1.0);
        let tiny = Video {
            render_scale: 10,
            ..Video::default()
        };
        assert_eq!(Picture::of(false, &tiny).render_scale, 0.5);
    }
}

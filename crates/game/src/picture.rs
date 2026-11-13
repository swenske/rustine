//! What the picture is made with: the video settings (`config::Video`),
//! as far as the light mode (`--low`, or the shortcut "lighter
//! graphics") lets them. A game shell makes its picture from this.

use crate::config::{AntiAliasing, Video};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    pub anti_aliasing: AntiAliasing,
    pub bloom: bool,
    pub sharpening: bool,
    pub bokeh: bool,
    pub ambient_occlusion: bool,
    pub light_shafts: bool,
    pub fine_shadows: bool,
}

impl Picture {
    pub fn of(low: bool, video: &Video) -> Self {
        if low {
            // The picture with nothing added but the glow.
            return Self {
                anti_aliasing: AntiAliasing::Multisample,
                bloom: video.bloom,
                sharpening: false,
                bokeh: false,
                ambient_occlusion: false,
                light_shafts: false,
                fine_shadows: false,
            };
        }
        Self {
            anti_aliasing: video.anti_aliasing,
            bloom: video.bloom,
            sharpening: video.sharpening,
            bokeh: video.bokeh,
            // The darkened corners are worked out from a depth that has
            // one sample a pixel.
            ambient_occlusion: video.ambient_occlusion
                && video.anti_aliasing != AntiAliasing::Multisample,
            light_shafts: video.light_shafts,
            fine_shadows: video.fine_shadows,
        }
    }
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
        assert!(full.ambient_occlusion && full.light_shafts);
        assert!(full.bokeh && full.sharpening && full.fine_shadows);
        assert_eq!(full.anti_aliasing, AntiAliasing::Temporal);
        // The light mode: the picture with nothing added but the glow.
        let low = Picture::of(true, &video);
        assert_eq!(low.anti_aliasing, AntiAliasing::Multisample);
        assert!(!low.ambient_occlusion && !low.light_shafts && !low.bokeh);
        assert!(!low.sharpening && !low.fine_shadows && low.bloom);
        // No darkened corners with several samples a pixel.
        let msaa = Video {
            anti_aliasing: AntiAliasing::Multisample,
            ..Video::default()
        };
        assert!(!Picture::of(false, &msaa).ambient_occlusion);
    }
}

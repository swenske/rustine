//! The countries' flags: one picture of them all (`assets/flags.png`,
//! written by `scripts/make-flags.sh` from flag-icons, MIT), in the order
//! of `rustine_net::countries::CODES`, sixteen to a row, then Listenbourg's
//! (`assets/listenbourg.svg`, ours: red and white, a golden eagle); a
//! country's flag is its square of it. Made into a texture once, on the
//! main thread.

use std::cell::RefCell;

use godot::builtin::{PackedByteArray, Rect2, Vector2};
use godot::classes::{AtlasTexture, Image, ImageTexture};
use godot::global::Error;
use godot::obj::{Gd, NewGd};
use rustine_game::listenbourg;
use rustine_net::countries::CODES;

const ATLAS: &[u8] = include_bytes!("../assets/flags.png");
/// Flags in a row of the picture, and the size of each, pixels.
const ROW: usize = 16;
pub const WIDTH: f32 = 64.0;
pub const HEIGHT: f32 = 48.0;

thread_local! {
    static TEXTURE: RefCell<Option<Gd<ImageTexture>>> = const { RefCell::new(None) };
}

/// Lets the flags' picture go, while Godot is still there to take it back:
/// what a thread keeps is let go when the library is unloaded, after
/// Godot has stopped, which a texture cannot be then.
pub fn forget() {
    TEXTURE.with_borrow_mut(|texture| *texture = None);
}

fn texture() -> Option<Gd<ImageTexture>> {
    TEXTURE.with(|texture| {
        let mut texture = texture.borrow_mut();
        if texture.is_none() {
            let mut image = Image::new_gd();
            if image.load_png_from_buffer(&PackedByteArray::from(ATLAS)) == Error::OK {
                *texture = ImageTexture::create_from_image(&image);
            }
        }
        texture.clone()
    })
}

/// The flag of the country `code` (`FR`, or Listenbourg's,
/// `rustine_game::listenbourg::FLAG`); none for a code the list does not
/// know.
pub fn flag(code: &str) -> Option<Gd<AtlasTexture>> {
    let k = if code == listenbourg::FLAG {
        CODES.len()
    } else {
        CODES.binary_search(&code).ok()?
    };
    let mut flag = AtlasTexture::new_gd();
    flag.set_atlas(&texture()?);
    flag.set_region(Rect2::new(
        Vector2::new((k % ROW) as f32 * WIDTH, (k / ROW) as f32 * HEIGHT),
        Vector2::new(WIDTH, HEIGHT),
    ));
    Some(flag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_holds_a_flag_for_every_country() {
        // A PNG's width and height, in its header.
        let size = |at: usize| u32::from_be_bytes(ATLAS[at..at + 4].try_into().unwrap());
        // And Listenbourg's.
        let rows = (CODES.len() + 1).div_ceil(ROW);
        assert_eq!(size(16) as usize, ROW * WIDTH as usize);
        assert_eq!(size(20) as usize, rows * HEIGHT as usize);
    }
}

//! Pictures taken from a browser, read as far as it takes to know what
//! they are and to keep only that: a WebP or a JPEG, its size, and its
//! picture without what a camera or an editor wrote beside it (where it
//! was taken, with what, by whom, a colour profile, comments).
//!
//! Nothing is decoded: the containers are walked, the size is the one the
//! picture's own header says, and the file kept is made again from the
//! parts a browser needs to show it.

use rustine_net::home::Format;

/// A picture as it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    /// The file, with nothing but the picture in it.
    pub bytes: Vec<u8>,
}

/// The picture `bytes` are, by what they start with; None for anything
/// else, and for one that moves (an animated WebP).
pub fn read(bytes: &[u8]) -> Option<Picture> {
    if bytes.starts_with(b"RIFF") {
        webp(bytes)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        jpeg(bytes)
    } else {
        None
    }
}

fn le(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .rev()
        .fold(0, |value, byte| value << 8 | u32::from(*byte))
}

fn be16(bytes: &[u8]) -> u32 {
    u32::from(bytes[0]) << 8 | u32::from(bytes[1])
}

/// The size a WebP bitstream says in its own header: a lossy key frame's,
/// or a lossless picture's.
fn bitstream_size(kind: &[u8], data: &[u8]) -> Option<(u32, u32)> {
    match kind {
        b"VP8 " if data.len() >= 10 && data[0] & 1 == 0 && data[3..6] == [0x9d, 0x01, 0x2a] => {
            Some((le(&data[6..8]) & 0x3fff, le(&data[8..10]) & 0x3fff))
        }
        b"VP8L" if data.len() >= 5 && data[0] == 0x2f => {
            let bits = le(&data[1..5]);
            Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
        }
        _ => None,
    }
}

fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
    out.extend_from_slice(kind);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    if !data.len().is_multiple_of(2) {
        out.push(0);
    }
}

/// A WebP picture: one image, lossy (with its transparency when it has
/// some) or lossless; its metadata and colour profile let go.
fn webp(bytes: &[u8]) -> Option<Picture> {
    if bytes.len() < 20 || &bytes[8..12] != b"WEBP" {
        return None;
    }
    // What the container says it holds, which is there.
    let end = (le(&bytes[4..8]) as usize).checked_add(8)?;
    if end > bytes.len() || end < 20 {
        return None;
    }
    let (mut at, mut image, mut alpha) = (12, None, None);
    while at + 8 <= end {
        let kind = &bytes[at..at + 4];
        let size = le(&bytes[at + 4..at + 8]) as usize;
        let data = bytes.get(at + 8..(at + 8).checked_add(size)?)?;
        if at + 8 + size > end {
            return None;
        }
        match kind {
            b"VP8 " | b"VP8L" if image.is_none() => image = Some((kind, data)),
            b"ALPH" if image.is_none() && alpha.is_none() => alpha = Some(data),
            // Two pictures, or one that moves: not a picture of ours.
            b"VP8 " | b"VP8L" | b"ALPH" | b"ANIM" | b"ANMF" => return None,
            // Its size again, a colour profile, what a camera wrote,
            // anything else: let go.
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    let (kind, data) = image?;
    let (width, height) = bitstream_size(kind, data)?;
    if width == 0 || height == 0 {
        return None;
    }
    let mut body = b"WEBP".to_vec();
    match alpha {
        // A lossy picture's transparency is a part of its own, which only
        // a file "with more in it" may hold: its flag, and its size.
        Some(alpha) if kind == b"VP8 " => {
            let mut more = [0u8; 10];
            more[0] = 0x10;
            more[4..7].copy_from_slice(&(width - 1).to_le_bytes()[..3]);
            more[7..10].copy_from_slice(&(height - 1).to_le_bytes()[..3]);
            chunk(&mut body, b"VP8X", &more);
            chunk(&mut body, b"ALPH", alpha);
        }
        _ => {}
    }
    chunk(&mut body, kind, data);
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Some(Picture {
        format: Format::Webp,
        width,
        height,
        bytes: out,
    })
}

/// A JPEG picture, as browsers show them (baseline or progressive): its
/// tables, its frame and its scans; EXIF, ICC, comments and whatever
/// follows its end let go.
fn jpeg(bytes: &[u8]) -> Option<Picture> {
    let mut out = vec![0xff, 0xd8];
    let (mut at, mut size, mut scans) = (2, None, 0);
    loop {
        // A marker: FF, as many more as fill the gap, then its code.
        if *bytes.get(at)? != 0xff {
            return None;
        }
        while *bytes.get(at + 1)? == 0xff {
            at += 1;
        }
        let code = bytes[at + 1];
        at += 2;
        if code == 0xd9 {
            out.extend_from_slice(&[0xff, 0xd9]);
            break;
        }
        // Stuffing and restarts belong inside a scan, a start nowhere.
        if matches!(code, 0x00 | 0x01 | 0xd0..=0xd8) {
            return None;
        }
        let length = be16(bytes.get(at..at + 2)?) as usize;
        if length < 2 {
            return None;
        }
        let segment = bytes.get(at..at + length)?;
        at += length;
        let keep = match code {
            // The tables: Huffman's, the quantisation's, the restarts'.
            0xc4 | 0xdb | 0xdd => true,
            // The frame: baseline, extended or progressive, once.
            0xc0..=0xc2 => {
                if size.is_some() || segment.len() < 8 {
                    return None;
                }
                size = Some((be16(&segment[5..7]), be16(&segment[3..5])));
                true
            }
            // Lossless, arithmetic, hierarchical: no browser shows them.
            0xc3 | 0xc5..=0xcf => return None,
            0xda => {
                size?;
                scans += 1;
                true
            }
            // That it is a JFIF file, and how Adobe's keep their colours.
            0xe0 | 0xee => true,
            _ => false,
        };
        if keep {
            out.extend_from_slice(&[0xff, code]);
            out.extend_from_slice(segment);
        }
        if code == 0xda {
            // The scan itself, up to the next marker that is neither a
            // stuffed FF nor a restart.
            let start = at;
            loop {
                if *bytes.get(at)? != 0xff {
                    at += 1;
                    continue;
                }
                match *bytes.get(at + 1)? {
                    0x00 | 0xd0..=0xd7 => at += 2,
                    0xff => at += 1,
                    _ => break,
                }
            }
            out.extend_from_slice(&bytes[start..at]);
        }
    }
    let (width, height) = size?;
    if scans == 0 || width == 0 || height == 0 {
        return None;
    }
    Some(Picture {
        format: Format::Jpeg,
        width,
        height,
        bytes: out,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A lossy WebP of this size, as a canvas writes one, with the parts
    /// a camera or an editor would add when `dressed`.
    pub fn webp_of(width: u32, height: u32, dressed: bool) -> Vec<u8> {
        let mut frame = vec![0x10, 0x02, 0x00, 0x9d, 0x01, 0x2a];
        frame.extend_from_slice(&(width as u16).to_le_bytes());
        frame.extend_from_slice(&(height as u16).to_le_bytes());
        frame.extend_from_slice(&[7, 7, 7]);
        let mut body = b"WEBP".to_vec();
        if dressed {
            let mut more = [0u8; 10];
            more[0] = 0x2c;
            more[4..7].copy_from_slice(&(width - 1).to_le_bytes()[..3]);
            more[7..10].copy_from_slice(&(height - 1).to_le_bytes()[..3]);
            chunk(&mut body, b"VP8X", &more);
            chunk(&mut body, b"ICCP", b"a profile");
        }
        chunk(&mut body, b"VP8 ", &frame);
        if dressed {
            chunk(&mut body, b"EXIF", b"Exif\0\0 48.8566 N, 2.3522 E");
            chunk(&mut body, b"XMP ", b"<x:xmpmeta>Lea</x:xmpmeta>");
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    /// A JPEG of this size, dressed the same way.
    pub fn jpeg_of(width: u32, height: u32, dressed: bool) -> Vec<u8> {
        let segment = |code: u8, data: &[u8]| {
            let mut bytes = vec![0xff, code];
            bytes.extend_from_slice(&((data.len() + 2) as u16).to_be_bytes());
            bytes.extend_from_slice(data);
            bytes
        };
        let mut out = vec![0xff, 0xd8];
        out.extend(segment(0xe0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0"));
        if dressed {
            out.extend(segment(0xe1, b"Exif\0\0 48.8566 N, 2.3522 E"));
            out.extend(segment(0xe2, b"ICC_PROFILE\0 a profile"));
            out.extend(segment(0xfe, b"taken by Lea"));
        }
        out.extend(segment(0xdb, &[0; 65]));
        let mut frame = vec![8];
        frame.extend_from_slice(&(height as u16).to_be_bytes());
        frame.extend_from_slice(&(width as u16).to_be_bytes());
        frame.extend_from_slice(&[1, 1, 0x11, 0]);
        out.extend(segment(0xc0, &frame));
        out.extend(segment(0xc4, &[0; 20]));
        out.extend(segment(0xda, &[1, 1, 0, 0, 63, 0]));
        // The scan: a stuffed FF, a restart, then its end.
        out.extend_from_slice(&[0x12, 0xff, 0x00, 0x34, 0xff, 0xd0, 0x56, 0xff, 0xd9]);
        if dressed {
            out.extend_from_slice(b"what follows the end");
        }
        out
    }

    fn holds(bytes: &[u8], what: &[u8]) -> bool {
        bytes.windows(what.len()).any(|window| window == what)
    }

    #[test]
    fn a_webp_is_kept_as_its_picture_alone() {
        let plain = webp_of(1240, 698, false);
        let read_plain = read(&plain).unwrap();
        assert_eq!(
            (read_plain.format, read_plain.width, read_plain.height),
            (Format::Webp, 1240, 698)
        );
        // Nothing to take out: the same file.
        assert_eq!(read_plain.bytes, plain);
        // Where it was taken, by whom and its colour profile are let go,
        // and what is left is the plain file.
        let dressed = webp_of(1240, 698, true);
        assert!(holds(&dressed, b"48.8566") && holds(&dressed, b"xmpmeta"));
        let kept = read(&dressed).unwrap();
        assert_eq!(kept.bytes, plain);
        assert_eq!(
            rustine_net::routes::webp_size(&kept.bytes),
            Some((1240, 698))
        );
        // One of the website's own reads, and still does once kept.
        let poster = include_bytes!("../web/img/opening.webp");
        let kept = read(poster).unwrap();
        assert_eq!((kept.width, kept.height), (1240, 698));
        assert_eq!(read(&kept.bytes).unwrap(), kept);
    }

    #[test]
    fn a_lossy_webp_keeps_its_transparency_and_a_lossless_one_reads() {
        let frame = [0x10, 0x02, 0x00, 0x9d, 0x01, 0x2a, 20, 0, 10, 0, 1, 2];
        let mut body = b"WEBP".to_vec();
        let mut more = [0u8; 10];
        more[0] = 0x18;
        more[4] = 19;
        more[7] = 9;
        chunk(&mut body, b"VP8X", &more);
        chunk(&mut body, b"ALPH", &[0, 1, 2]);
        chunk(&mut body, b"VP8 ", &frame);
        chunk(&mut body, b"EXIF", b"where");
        let mut file = b"RIFF".to_vec();
        file.extend_from_slice(&(body.len() as u32).to_le_bytes());
        file.extend_from_slice(&body);
        let kept = read(&file).unwrap();
        assert_eq!((kept.width, kept.height), (20, 10));
        assert!(holds(&kept.bytes, b"ALPH") && holds(&kept.bytes, b"VP8X"));
        assert!(!holds(&kept.bytes, b"EXIF") && !holds(&kept.bytes, b"where"));
        // Only the transparency's flag is left of what it said it held.
        assert_eq!(kept.bytes[20], 0x10);
        assert_eq!(rustine_net::routes::webp_size(&kept.bytes), Some((20, 10)));
        assert_eq!(read(&kept.bytes).unwrap(), kept);

        let bits: u32 = (800 - 1) | (450 - 1) << 14;
        let mut body = b"WEBP".to_vec();
        chunk(
            &mut body,
            b"VP8L",
            &[&[0x2f][..], &bits.to_le_bytes(), &[0, 0]].concat(),
        );
        let mut file = b"RIFF".to_vec();
        file.extend_from_slice(&(body.len() as u32).to_le_bytes());
        file.extend_from_slice(&body);
        let kept = read(&file).unwrap();
        assert_eq!((kept.width, kept.height), (800, 450));
    }

    #[test]
    fn a_jpeg_is_kept_as_its_picture_alone() {
        let plain = jpeg_of(1240, 698, false);
        let kept = read(&plain).unwrap();
        assert_eq!(
            (kept.format, kept.width, kept.height),
            (Format::Jpeg, 1240, 698)
        );
        assert_eq!(kept.bytes, plain);
        let dressed = jpeg_of(1240, 698, true);
        assert!(holds(&dressed, b"48.8566") && holds(&dressed, b"taken by Lea"));
        assert_eq!(read(&dressed).unwrap().bytes, plain);
    }

    #[test]
    fn what_is_no_picture_is_none() {
        let webp = webp_of(1240, 698, false);
        let jpeg = jpeg_of(1240, 698, false);
        // Cut short, anywhere.
        for cut in [0, 3, 12, 19, 25, webp.len() - 1] {
            assert_eq!(read(&webp[..cut]), None, "a WebP cut at {cut}");
        }
        for cut in [0, 2, 3, 30, jpeg.len() - 2] {
            assert_eq!(read(&jpeg[..cut]), None, "a JPEG cut at {cut}");
        }
        // Something else under a picture's first bytes.
        assert_eq!(
            read(b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0aaaaaaaaaaaaaaaaaaaaaaaa"),
            None
        );
        assert_eq!(read(b"\x89PNG\r\n\x1a\n"), None);
        assert_eq!(read(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), None);
        assert_eq!(read(b"GIF89a"), None);
        // A WebP that moves, or holds two pictures.
        let mut moving = webp.clone();
        moving.extend_from_slice(b"ANIM\x06\0\0\0\0\0\0\0\0\0");
        let size = (moving.len() - 8) as u32;
        moving[4..8].copy_from_slice(&size.to_le_bytes());
        assert_eq!(read(&moving), None);
        let mut two = webp.clone();
        two.extend_from_slice(&webp[12..]);
        let size = (two.len() - 8) as u32;
        two[4..8].copy_from_slice(&size.to_le_bytes());
        assert_eq!(read(&two), None);
        // A chunk that says it is longer than the file.
        let mut long = webp.clone();
        long[16..20].copy_from_slice(&1_000_000u32.to_le_bytes());
        assert_eq!(read(&long), None);
        // A JPEG no browser shows (lossless), or without a scan.
        let mut lossless = jpeg.clone();
        let frame = lossless
            .windows(2)
            .position(|pair| pair == [0xff, 0xc0])
            .unwrap();
        lossless[frame + 1] = 0xc3;
        assert_eq!(read(&lossless), None);
        assert_eq!(read(&[0xff, 0xd8, 0xff, 0xd9]), None);
    }
}

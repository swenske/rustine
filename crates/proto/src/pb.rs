//! Minimal protobuf reader, enough to look inside messages whose schema is
//! not known yet. Once a schema is settled it gets proper types.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value<'a> {
    Varint(u64),
    Fixed64(u64),
    Bytes(&'a [u8]),
    Fixed32(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field<'a> {
    pub number: u32,
    pub value: Value<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Truncated,
    VarintTooLong,
    UnsupportedWireType(u8),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated message"),
            Self::VarintTooLong => write!(f, "varint longer than 10 bytes"),
            Self::UnsupportedWireType(t) => write!(f, "unsupported wire type {t}"),
        }
    }
}

impl std::error::Error for Error {}

fn varint(buf: &[u8], pos: &mut usize) -> Result<u64, Error> {
    let mut value = 0u64;
    for shift in (0..70).step_by(7) {
        let byte = *buf.get(*pos).ok_or(Error::Truncated)?;
        *pos += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(Error::VarintTooLong)
}

fn take<'a>(buf: &'a [u8], pos: &mut usize, len: usize) -> Result<&'a [u8], Error> {
    let end = pos.checked_add(len).ok_or(Error::Truncated)?;
    let slice = buf.get(*pos..end).ok_or(Error::Truncated)?;
    *pos = end;
    Ok(slice)
}

/// Splits a protobuf message into its top-level fields, in wire order.
pub fn fields(buf: &[u8]) -> Result<Vec<Field<'_>>, Error> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < buf.len() {
        let key = varint(buf, &mut pos)?;
        let number = u32::try_from(key >> 3).map_err(|_| Error::Truncated)?;
        let value = match (key & 0x7) as u8 {
            0 => Value::Varint(varint(buf, &mut pos)?),
            1 => Value::Fixed64(u64::from_le_bytes(
                take(buf, &mut pos, 8)?
                    .try_into()
                    .map_err(|_| Error::Truncated)?,
            )),
            2 => {
                let len = usize::try_from(varint(buf, &mut pos)?).map_err(|_| Error::Truncated)?;
                Value::Bytes(take(buf, &mut pos, len)?)
            }
            5 => Value::Fixed32(u32::from_le_bytes(
                take(buf, &mut pos, 4)?
                    .try_into()
                    .map_err(|_| Error::Truncated)?,
            )),
            other => return Err(Error::UnsupportedWireType(other)),
        };
        out.push(Field { number, value });
    }
    Ok(out)
}

/// Decodes a zigzag-encoded `sint32`/`sint64` varint.
pub fn zigzag(value: u64) -> i64 {
    ((value >> 1) as i64) ^ -((value & 1) as i64)
}

/// One-line rendering of a message for logs, e.g. `1=12 2=[08 01]`.
/// Nested messages are shown as raw bytes: whether bytes are a string, a
/// packed array or a sub-message is up to the schema.
pub fn describe(buf: &[u8]) -> String {
    match fields(buf) {
        Ok(fields) => fields
            .iter()
            .map(|f| match f.value {
                Value::Varint(v) => format!("{}={v}", f.number),
                Value::Fixed64(v) => format!("{}=0x{v:016x}", f.number),
                Value::Fixed32(v) => format!("{}=0x{v:08x}", f.number),
                Value::Bytes(b) => format!("{}=[{}]", f.number, crate::hex(b)),
            })
            .collect::<Vec<_>>()
            .join(" "),
        Err(e) => format!("<{e}>"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_fields() {
        // 1: varint 150, 2: bytes "hi", 3: fixed32 1
        let buf = [
            0x08, 0x96, 0x01, 0x12, 0x02, b'h', b'i', 0x1d, 0x01, 0x00, 0x00, 0x00,
        ];
        let got = fields(&buf).unwrap();
        assert_eq!(
            got,
            vec![
                Field {
                    number: 1,
                    value: Value::Varint(150)
                },
                Field {
                    number: 2,
                    value: Value::Bytes(b"hi")
                },
                Field {
                    number: 3,
                    value: Value::Fixed32(1)
                },
            ]
        );
        assert_eq!(describe(&buf), "1=150 2=[68 69] 3=0x00000001");
    }

    #[test]
    fn rejects_truncated() {
        assert_eq!(fields(&[0x12, 0x05, 0x01]), Err(Error::Truncated));
        assert_eq!(fields(&[0x08, 0x80]), Err(Error::Truncated));
    }

    #[test]
    fn zigzag_decodes() {
        assert_eq!(zigzag(0), 0);
        assert_eq!(zigzag(1), -1);
        assert_eq!(zigzag(2), 1);
        assert_eq!(zigzag(3), -2);
    }
}

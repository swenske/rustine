//! FIT activity files: the format training sites and watches exchange
//! rides in. This writes one ride, as an indoor ("virtual") bike ride.
//!
//! Written from the public description of the format: a 14-byte header,
//! then messages, then a checksum. A *definition* message says which
//! fields the next *data* messages of a kind hold, each field by its
//! number, its size and its type; everything is little-endian here. A
//! value a field cannot give is that type's "invalid" value (all ones).
//!
//! The file holds, in this order: who made it (`file_id`, see [`Maker`]),
//! the ride's name as a workout's (`workout`, where it has one), a timer
//! start, one `record` per second, a timer stop, one `lap`, one `session`
//! (its activity profile's name the ride's too) and one `activity`. A column nobody filled (heart rate without a strap,
//! positions on the velodrome when they are left out) is not defined at
//! all rather than written as invalid.

/// Seconds between the Unix epoch and the format's own: the last day of
/// 1989, midnight UTC.
const EPOCH: i64 = 631_065_600;

// The kinds of messages (their "global message numbers").
const FILE_ID: u16 = 0;
const SESSION: u16 = 18;
const LAP: u16 = 19;
const RECORD: u16 = 20;
const EVENT: u16 = 21;
const ACTIVITY: u16 = 34;
const WORKOUT: u16 = 26;

// The types of fields, as the format numbers them.
const ENUM: u8 = 0x00;
const UINT8: u8 = 0x02;
const UINT16: u8 = 0x84;
const SINT32: u8 = 0x85;
const UINT32: u8 = 0x86;
const UINT32Z: u8 = 0x8c;
const STRING: u8 = 0x07;

/// How long a name the file says, bytes, its end included.
const NAME_BYTES: usize = 64;

/// Every message ends with when it was written.
const TIMESTAMP: u8 = 253;

/// One second of a ride.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Record {
    /// Seconds since the start of the ride.
    pub elapsed_s: u32,
    /// Metres since the start.
    pub distance_m: f64,
    pub speed_mps: f32,
    pub power_w: u16,
    pub cadence_rpm: u8,
    pub heart_bpm: Option<u8>,
    /// Metres above sea level.
    pub altitude_m: Option<f32>,
    /// Latitude and longitude, degrees.
    pub position: Option<(f64, f64)>,
}

/// Who the file says made it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maker {
    /// No registered maker: the format's "development" (255).
    Rustine,
    /// A Garmin Edge 830 (Garmin is maker 1, the Edge 830 its product
    /// 3122). Garmin Connect counts a ride in its rider's training load
    /// only when its file comes from one of Garmin's devices or from a few
    /// partners of theirs; an independent game has no way in. The file a
    /// player imports there says it is an Edge 830's: the owner's choice
    /// of 2026-11-18, tried on his own account first. The rides sent to
    /// Strava and the files saved for anything else say `Rustine`.
    GarminEdge830,
}

impl Maker {
    /// The maker's and the product's numbers.
    fn numbers(self) -> (u16, u16) {
        match self {
            Self::Rustine => (255, 0),
            Self::GarminEdge830 => (1, 3122),
        }
    }
}

/// A ride to write.
#[derive(Debug, Clone, Copy)]
pub struct Activity<'a> {
    /// Who the file says made it.
    pub maker: Maker,
    /// When its first record was taken: Unix time, seconds.
    pub started_at: i64,
    /// How far east of UTC the rider's clock was, seconds: the summary
    /// also gives the local time.
    pub utc_offset_s: i32,
    /// A number of its own, so that two rides are two files.
    pub serial: u32,
    /// What the ride is called. The format has no title of an activity:
    /// it goes as the name of the workout ridden, which Garmin Connect
    /// names an activity it takes in after, and as the session's activity
    /// profile's.
    pub name: Option<&'a str>,
    pub records: &'a [Record],
}

/// The checksum of the format (CRC-16, reflected polynomial 0xA001).
pub fn crc(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0u16, |mut crc, byte| {
        crc ^= u16::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xa001
            } else {
                crc >> 1
            };
        }
        crc
    })
}

/// A value of a field, with the type it is written as.
#[derive(Debug, Clone, Copy)]
enum Value {
    Enum(u8),
    U8(u8),
    U16(u16),
    U32(u32),
    U32z(u32),
    I32(i32),
    /// Words in UTF-8, ended by a zero byte: so many bytes of these.
    Text([u8; NAME_BYTES], u8),
}

impl Value {
    /// `words` as the format writes them: UTF-8, cut short at a
    /// character's end to fit [`NAME_BYTES`] with the zero that ends them.
    fn text(words: &str) -> Self {
        let mut end = words.len().min(NAME_BYTES - 1);
        while !words.is_char_boundary(end) {
            end -= 1;
        }
        let mut bytes = [0u8; NAME_BYTES];
        bytes[..end].copy_from_slice(&words.as_bytes()[..end]);
        Self::Text(bytes, end as u8 + 1)
    }

    fn kind(self) -> (u8, u8) {
        match self {
            Self::Enum(_) => (1, ENUM),
            Self::U8(_) => (1, UINT8),
            Self::U16(_) => (2, UINT16),
            Self::U32(_) => (4, UINT32),
            Self::U32z(_) => (4, UINT32Z),
            Self::I32(_) => (4, SINT32),
            Self::Text(_, size) => (size, STRING),
        }
    }

    fn write(self, out: &mut Vec<u8>) {
        match self {
            Self::Enum(v) | Self::U8(v) => out.push(v),
            Self::U16(v) => out.extend_from_slice(&v.to_le_bytes()),
            Self::U32(v) | Self::U32z(v) => out.extend_from_slice(&v.to_le_bytes()),
            Self::I32(v) => out.extend_from_slice(&v.to_le_bytes()),
            Self::Text(bytes, size) => out.extend_from_slice(&bytes[..usize::from(size)]),
        }
    }
}

/// What the messages under a local number were last said to be: their
/// kind, and for each field its number, its size and its type.
type Shape = (u16, Vec<(u8, u8, u8)>);

/// The messages of a file, one after the other.
struct Writer {
    out: Vec<u8>,
    /// What each local number was last defined as.
    defined: [Option<Shape>; 16],
}

impl Writer {
    /// Writes a message of kind `global` under the local number `local`,
    /// saying first what its fields are unless the last message under
    /// that number had the same.
    fn message(&mut self, local: u8, global: u16, fields: &[(u8, Value)]) {
        let shape: Vec<(u8, u8, u8)> = fields
            .iter()
            .map(|(number, value)| {
                let (size, kind) = value.kind();
                (*number, size, kind)
            })
            .collect();
        let known = &self.defined[usize::from(local)];
        if known.as_ref() != Some(&(global, shape.clone())) {
            // A definition: reserved byte, little-endian, the kind, the fields.
            self.out.extend_from_slice(&[0x40 | local, 0, 0]);
            self.out.extend_from_slice(&global.to_le_bytes());
            self.out.push(shape.len() as u8);
            for (number, size, kind) in &shape {
                self.out.extend_from_slice(&[*number, *size, *kind]);
            }
            self.defined[usize::from(local)] = Some((global, shape));
        }
        self.out.push(local);
        for (_, value) in fields {
            value.write(&mut self.out);
        }
    }
}

/// Degrees as the format counts angles: 2^31 "semicircles" to half a turn.
fn semicircles(degrees: f64) -> i32 {
    (degrees * (f64::from(1u32 << 31) / 180.0)).round() as i32
}

/// Writes a ride as a FIT activity file. The same ride always gives the
/// same bytes.
pub fn encode(activity: &Activity) -> Vec<u8> {
    let records = activity.records;
    let stamp = |elapsed_s: u32| -> Value {
        Value::U32((activity.started_at - EPOCH).max(0) as u32 + elapsed_s)
    };
    let start = stamp(0);
    let last = records.last().copied().unwrap_or_default();
    let end = stamp(last.elapsed_s);
    // Which columns the ride has.
    let with_heart = records.iter().any(|r| r.heart_bpm.is_some());
    let with_altitude = records.iter().any(|r| r.altitude_m.is_some());
    let with_position = records.iter().any(|r| r.position.is_some());

    let mut w = Writer {
        out: Vec::with_capacity(64 + records.len() * 28),
        defined: Default::default(),
    };
    // Who made the file: an activity (4), by its maker.
    let (maker, product) = activity.maker.numbers();
    w.message(
        0,
        FILE_ID,
        &[
            (0, Value::Enum(4)),
            (1, Value::U16(maker)),
            (2, Value::U16(product)),
            (3, Value::U32z(activity.serial.max(1))),
            (4, start),
        ],
    );
    // The ride's name, as a workout's: cycling (2), virtual (58), no
    // steps of its own.
    let name = activity.name.map(str::trim).filter(|name| !name.is_empty());
    if let Some(name) = name {
        w.message(
            6,
            WORKOUT,
            &[
                (4, Value::Enum(2)),
                (6, Value::U16(0)),
                (8, Value::text(name)),
                (11, Value::Enum(58)),
            ],
        );
    }
    // The timer starts (event 0 = timer, type 0 = start).
    let timer =
        |at: Value, kind: u8| [(TIMESTAMP, at), (0, Value::Enum(0)), (1, Value::Enum(kind))];
    w.message(1, EVENT, &timer(start, 0));
    for record in records {
        let mut fields = vec![(TIMESTAMP, stamp(record.elapsed_s))];
        if with_position {
            let (lat, lon) = record.position.map_or((i32::MAX, i32::MAX), |(lat, lon)| {
                (semicircles(lat), semicircles(lon))
            });
            fields.push((0, Value::I32(lat)));
            fields.push((1, Value::I32(lon)));
        }
        if with_altitude {
            // A fifth of a metre, from 500 m below the sea.
            let altitude = record.altitude_m.map_or(u16::MAX, |m| {
                ((m + 500.0) * 5.0).round().clamp(0.0, 65_534.0) as u16
            });
            fields.push((2, Value::U16(altitude)));
        }
        if with_heart {
            fields.push((3, Value::U8(record.heart_bpm.unwrap_or(u8::MAX))));
        }
        fields.push((4, Value::U8(record.cadence_rpm)));
        // Centimetres, then millimetres a second.
        fields.push((
            5,
            Value::U32((record.distance_m.max(0.0) * 100.0).round() as u32),
        ));
        fields.push((6, Value::U16(millimetres(record.speed_mps))));
        fields.push((7, Value::U16(record.power_w)));
        w.message(2, RECORD, &fields);
    }
    // The timer stops for good (type 4 = stop all).
    w.message(1, EVENT, &timer(end, 4));

    // What the ride adds up to: once as its only lap, once as its session.
    let seconds = last.elapsed_s.max(1);
    let total_ms = Value::U32(seconds.saturating_mul(1000));
    let distance = Value::U32((last.distance_m.max(0.0) * 100.0).round() as u32);
    let count = records.len().max(1) as f64;
    let work_j: f64 = records.iter().map(|r| f64::from(r.power_w)).sum();
    let avg_power = (work_j / count).round() as u16;
    let max_power = records.iter().map(|r| r.power_w).max().unwrap_or(0);
    let avg_speed = millimetres((last.distance_m / f64::from(seconds)) as f32);
    let max_speed = millimetres(records.iter().map(|r| r.speed_mps).fold(0.0, f32::max));
    let turning: Vec<f64> = records
        .iter()
        .filter(|r| r.cadence_rpm > 0)
        .map(|r| f64::from(r.cadence_rpm))
        .collect();
    let avg_cadence = if turning.is_empty() {
        u8::MAX
    } else {
        (turning.iter().sum::<f64>() / turning.len() as f64).round() as u8
    };
    let beats: Vec<u8> = records.iter().filter_map(|r| r.heart_bpm).collect();
    let (avg_heart, max_heart) = if beats.is_empty() {
        (u8::MAX, u8::MAX)
    } else {
        let sum: f64 = beats.iter().map(|b| f64::from(*b)).sum();
        (
            (sum / beats.len() as f64).round() as u8,
            beats.iter().copied().max().unwrap_or(u8::MAX),
        )
    };
    let mut climbed = 0.0f32;
    let mut before: Option<f32> = None;
    for altitude in records.iter().filter_map(|r| r.altitude_m) {
        if let Some(before) = before {
            climbed += (altitude - before).max(0.0);
        }
        before = Some(altitude);
    }
    let ascent = if with_altitude {
        climbed.round().min(65_534.0) as u16
    } else {
        u16::MAX
    };
    // A cyclist burns about as many kilocalories as the kilojoules they
    // put in the pedals.
    let calories = (work_j / 1000.0).round().min(65_534.0) as u16;

    // A lap (event 9), stopped (type 1); cycling (2), virtual (58).
    w.message(
        3,
        LAP,
        &[
            (TIMESTAMP, end),
            (0, Value::Enum(9)),
            (1, Value::Enum(1)),
            (2, start),
            (7, total_ms),
            (8, total_ms),
            (9, distance),
            (11, Value::U16(calories)),
            (13, Value::U16(avg_speed)),
            (14, Value::U16(max_speed)),
            (15, Value::U8(avg_heart)),
            (16, Value::U8(max_heart)),
            (17, Value::U8(avg_cadence)),
            (19, Value::U16(avg_power)),
            (20, Value::U16(max_power)),
            (21, Value::U16(ascent)),
            (25, Value::Enum(2)),
            (39, Value::Enum(58)),
            (254, Value::U16(0)),
        ],
    );
    // The session (event 8), stopped; its first lap is lap 0, of one; its
    // activity profile's name the ride's.
    let mut session = vec![
        (TIMESTAMP, end),
        (0, Value::Enum(8)),
        (1, Value::Enum(1)),
        (2, start),
        (5, Value::Enum(2)),
        (6, Value::Enum(58)),
        (7, total_ms),
        (8, total_ms),
        (9, distance),
        (11, Value::U16(calories)),
        (14, Value::U16(avg_speed)),
        (15, Value::U16(max_speed)),
        (16, Value::U8(avg_heart)),
        (17, Value::U8(max_heart)),
        (18, Value::U8(avg_cadence)),
        (20, Value::U16(avg_power)),
        (21, Value::U16(max_power)),
        (22, Value::U16(ascent)),
        (25, Value::U16(0)),
        (26, Value::U16(1)),
        (254, Value::U16(0)),
    ];
    if let Some(name) = name {
        session.push((110, Value::text(name)));
    }
    w.message(4, SESSION, &session);
    // The activity: one session, recorded by hand (type 0), ended (event
    // 26, type 1), and the rider's own time.
    let local = (activity.started_at - EPOCH + i64::from(activity.utc_offset_s)).max(0) as u32;
    w.message(
        5,
        ACTIVITY,
        &[
            (TIMESTAMP, end),
            (0, total_ms),
            (1, Value::U16(1)),
            (2, Value::Enum(0)),
            (3, Value::Enum(26)),
            (4, Value::Enum(1)),
            (5, Value::U32(local + last.elapsed_s)),
        ],
    );

    // The header: its size, the versions of the format (2.0) and of its
    // profile (21.00), the size of what follows, ".FIT", and its own
    // checksum; then the messages, then the checksum of the whole.
    let mut file = Vec::with_capacity(w.out.len() + 16);
    file.extend_from_slice(&[14, 0x20]);
    file.extend_from_slice(&2100u16.to_le_bytes());
    file.extend_from_slice(&(w.out.len() as u32).to_le_bytes());
    file.extend_from_slice(b".FIT");
    let head = crc(&file);
    file.extend_from_slice(&head.to_le_bytes());
    file.extend_from_slice(&w.out);
    let whole = crc(&file);
    file.extend_from_slice(&whole.to_le_bytes());
    file
}

/// Metres a second as the format counts speed: millimetres a second.
fn millimetres(mps: f32) -> u16 {
    (mps.max(0.0) * 1000.0).round().min(65_534.0) as u16
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// A message read back: its kind, and its fields by number.
    type Message = (u16, HashMap<u8, Vec<u8>>);

    /// Reads a file the way a reader would: the header, then definitions
    /// and data until the checksum.
    fn read(file: &[u8]) -> Vec<Message> {
        assert_eq!(file[0], 14, "header size");
        assert_eq!(&file[8..12], b".FIT");
        assert_eq!(crc(&file[..12]), u16::from_le_bytes([file[12], file[13]]));
        let size = u32::from_le_bytes([file[4], file[5], file[6], file[7]]) as usize;
        assert_eq!(file.len(), 14 + size + 2);
        // The checksum of a file that ends with its own checksum is zero.
        assert_eq!(crc(file), 0);
        let data = &file[14..14 + size];
        let mut shapes: HashMap<u8, (u16, Vec<(u8, u8)>)> = HashMap::new();
        let (mut at, mut messages) = (0, Vec::new());
        while at < data.len() {
            let header = data[at];
            at += 1;
            let local = header & 0x0f;
            if header & 0x40 != 0 {
                assert_eq!(&data[at..at + 2], &[0, 0], "reserved, little-endian");
                let global = u16::from_le_bytes([data[at + 2], data[at + 3]]);
                let count = usize::from(data[at + 4]);
                at += 5;
                let fields = (0..count)
                    .map(|k| (data[at + 3 * k], data[at + 3 * k + 1]))
                    .collect();
                at += 3 * count;
                shapes.insert(local, (global, fields));
            } else {
                let (global, fields) = shapes.get(&local).expect("data after its definition");
                let mut values = HashMap::new();
                for (number, size) in fields {
                    values.insert(*number, data[at..at + usize::from(*size)].to_vec());
                    at += usize::from(*size);
                }
                messages.push((*global, values));
            }
        }
        messages
    }

    fn number(message: &Message, field: u8) -> u32 {
        let bytes = &message.1[&field];
        let mut wide = [0u8; 4];
        wide[..bytes.len()].copy_from_slice(bytes);
        u32::from_le_bytes(wide)
    }

    fn ride() -> Vec<Record> {
        (0..4u32)
            .map(|k| Record {
                elapsed_s: k,
                distance_m: f64::from(k) * 8.5,
                speed_mps: 8.5,
                power_w: 200 + 10 * k as u16,
                cadence_rpm: 90,
                heart_bpm: (k != 2).then_some(140 + k as u8),
                altitude_m: Some(100.0 + k as f32 * 0.5),
                position: Some((48.5 + f64::from(k) * 1e-4, 2.25)),
            })
            .collect()
    }

    #[test]
    fn the_checksum_is_the_one_everybody_knows() {
        assert_eq!(crc(b"123456789"), 0xbb3d);
        assert_eq!(crc(b""), 0);
    }

    #[test]
    fn a_ride_is_written_as_a_reader_expects() {
        let records = ride();
        let started_at = 1_794_400_000;
        let activity = Activity {
            maker: Maker::Rustine,
            started_at,
            utc_offset_s: 3600,
            serial: 0xfeed,
            name: None,
            records: &records,
        };
        let file = encode(&activity);
        // The same ride, the same file.
        assert_eq!(file, encode(&activity));
        let messages = read(&file);
        let kinds: Vec<u16> = messages.iter().map(|m| m.0).collect();
        assert_eq!(
            kinds,
            [
                FILE_ID, EVENT, RECORD, RECORD, RECORD, RECORD, EVENT, LAP, SESSION, ACTIVITY
            ]
        );
        let stamp = (started_at - EPOCH) as u32;
        // An activity file, of no registered maker, with its own number
        // and its date.
        assert_eq!(number(&messages[0], 0), 4);
        assert_eq!((number(&messages[0], 1), number(&messages[0], 2)), (255, 0));
        assert_eq!(number(&messages[0], 3), 0xfeed);
        assert_eq!(number(&messages[0], 4), stamp);
        // The timer starts, then stops for good at the last record.
        assert_eq!((number(&messages[1], 0), number(&messages[1], 1)), (0, 0));
        assert_eq!(
            (number(&messages[6], 1), number(&messages[6], TIMESTAMP)),
            (4, stamp + 3)
        );
        // The third record: 17 m, 8.5 m/s, 220 W, no heart beat heard.
        let third = &messages[4];
        assert_eq!(number(third, TIMESTAMP), stamp + 2);
        assert_eq!(number(third, 5), 1700);
        assert_eq!(number(third, 6), 8500);
        assert_eq!(number(third, 7), 220);
        assert_eq!(number(third, 4), 90);
        assert_eq!(number(third, 3), 0xff);
        assert_eq!(number(third, 2), ((101.0f32 + 500.0) * 5.0) as u32);
        // 48.5002 degrees north, 2.25 east.
        let lat = number(third, 0) as i32;
        assert!((f64::from(lat) * 180.0 / 2f64.powi(31) - 48.5002).abs() < 1e-6);
        assert!((f64::from(number(third, 1) as i32) * 180.0 / 2f64.powi(31) - 2.25).abs() < 1e-6);
        // The session: cycling, virtual, three seconds, 25.5 m, 215 W.
        let session = &messages[8];
        assert_eq!((number(session, 5), number(session, 6)), (2, 58));
        assert_eq!(number(session, 7), 3000);
        assert_eq!(number(session, 9), 2550);
        assert_eq!((number(session, 20), number(session, 21)), (215, 230));
        assert_eq!((number(session, 16), number(session, 17)), (141, 143));
        assert_eq!(number(session, 18), 90);
        // It climbed a metre and a half: two, rounded.
        assert_eq!(number(session, 22), 2);
        assert_eq!((number(session, 25), number(session, 26)), (0, 1));
        // The lap says the same.
        let lap = &messages[7];
        assert_eq!(
            (number(lap, 7), number(lap, 9), number(lap, 19)),
            (3000, 2550, 215)
        );
        assert_eq!((number(lap, 25), number(lap, 39)), (2, 58));
        // The activity: one session, and the rider's own clock.
        let whole = &messages[9];
        assert_eq!(number(whole, 1), 1);
        assert_eq!(number(whole, 5), stamp + 3 + 3600);
    }

    #[test]
    fn what_a_ride_does_not_have_is_not_in_the_file() {
        // The velodrome without a strap: no heart rate, no altitude, no
        // position.
        let records: Vec<Record> = ride()
            .into_iter()
            .map(|r| Record {
                heart_bpm: None,
                altitude_m: None,
                position: None,
                ..r
            })
            .collect();
        let file = encode(&Activity {
            maker: Maker::Rustine,
            started_at: 1_794_400_000,
            utc_offset_s: 0,
            serial: 1,
            name: None,
            records: &records,
        });
        let messages = read(&file);
        let record = &messages[2];
        for field in [0u8, 1, 2, 3] {
            assert!(!record.1.contains_key(&field), "field {field}");
        }
        assert_eq!(number(record, 7), 200);
        // Nothing climbed is not "climbed nothing": the value is left out.
        assert_eq!(number(&messages[8], 22), 0xffff);
        assert_eq!(number(&messages[8], 16), 0xff);
        // A ride of no record at all is still a file a reader gets through.
        let empty = encode(&Activity {
            maker: Maker::Rustine,
            started_at: 1_794_400_000,
            utc_offset_s: 0,
            serial: 0,
            name: None,
            records: &[],
        });
        assert_eq!(read(&empty).len(), 6);
    }

    #[test]
    fn a_file_for_garmin_connect_names_an_edge_830_and_nothing_else_changes() {
        let records = ride();
        let ours = Activity {
            maker: Maker::Rustine,
            started_at: 1_794_400_000,
            utc_offset_s: 3600,
            serial: 7,
            name: None,
            records: &records,
        };
        let garmin = encode(&Activity {
            maker: Maker::GarminEdge830,
            ..ours
        });
        let messages = read(&garmin);
        assert_eq!(messages[0].0, FILE_ID);
        assert_eq!(
            (number(&messages[0], 1), number(&messages[0], 2)),
            (1, 3122)
        );
        // The same ride otherwise.
        assert_eq!(&messages[1..], &read(&encode(&ours))[1..]);
    }

    #[test]
    fn the_ride_s_name_goes_as_its_workout_s_and_its_profile_s() {
        let records = ride();
        let named = |name: &str| {
            read(&encode(&Activity {
                maker: Maker::GarminEdge830,
                started_at: 1_794_400_000,
                utc_offset_s: 0,
                serial: 3,
                name: Some(name),
                records: &records,
            }))
        };
        let text = |message: &Message, field: u8| {
            let bytes = &message.1[&field];
            assert_eq!(bytes.last(), Some(&0), "ended by a zero");
            String::from_utf8(bytes[..bytes.len() - 1].to_vec()).unwrap()
        };
        let messages = named("Col du Lurenberg (3 tours)");
        // Right after who made it, a workout of that name: cycling,
        // virtual, no steps.
        let workout = &messages[1];
        assert_eq!(workout.0, WORKOUT);
        assert_eq!(text(workout, 8), "Col du Lurenberg (3 tours)");
        assert_eq!((number(workout, 4), number(workout, 11)), (2, 58));
        let session = messages.iter().find(|m| m.0 == SESSION).unwrap();
        assert_eq!(text(session, 110), "Col du Lurenberg (3 tours)");
        // A long name is cut at a character's end, its zero kept.
        let long = "Échauffement au Vélodrome de Lurenberg — Côte de l'Été (12 tours)";
        let cut = text(&named(long)[1], 8);
        assert!(cut.len() < NAME_BYTES && long.starts_with(&cut), "{cut}");
        // No name, no workout: the file as it was.
        let none = read(&encode(&Activity {
            maker: Maker::GarminEdge830,
            started_at: 1_794_400_000,
            utc_offset_s: 0,
            serial: 3,
            name: None,
            records: &records,
        }));
        assert!(none.iter().all(|m| m.0 != WORKOUT));
        assert!(
            !none
                .iter()
                .find(|m| m.0 == SESSION)
                .unwrap()
                .1
                .contains_key(&110)
        );
    }
}

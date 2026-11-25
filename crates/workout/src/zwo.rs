//! Workout files as Zwift writes them (`.zwo`), which TrainingPeaks,
//! intervals.icu and many others export: read from the format as the
//! community describes it (h4l's zwift-workout-file-reference), never a
//! session of Zwift's. A file's blocks become a session's parts
//! ([`Workout`]): its warm-up and cool-down ramps, steady states, ramps,
//! intervals (a repeat of an effort and a rest), free rides and efforts
//! all out, powers in shares of the FTP, a cadence where one is said.
//! Names of elements and attributes are read whatever their case; what
//! the reader does not know is let go and counted ([`Read::skipped`]),
//! and so are the texts a file shows along the way ([`Read::texts`]).

use crate::model::{Cadence, MAX_TARGET, Part, Problem, Role, Step, Target, Workout};

/// A file read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// Its name and what it says of itself, as written (trimmed, short).
    pub name: String,
    pub description: String,
    pub workout: Workout,
    /// The blocks it has that this reader does not know, let go.
    pub skipped: usize,
    /// The texts it shows along the way, not shown.
    pub texts: usize,
}

/// Why a file is not a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Not XML.
    NotXml,
    /// XML, but no `workout_file` with a `workout` in it.
    NotAWorkout,
    /// A block that says what no session can be (a power beyond three
    /// times the FTP, no duration), or a session too long.
    Bad,
    /// No block this reader knows.
    Empty,
}

/// The longest a name or a description is kept, characters.
const MAX_TEXT: usize = 400;

/// The rest at a below this share of the FTP, thousandths; an effort
/// above.
const EFFORT_FROM: u16 = 560;
/// An all-out effort's floor, thousandths of the FTP.
const ALL_OUT: u16 = 1200;
/// Half the range of a cadence said as one figure, rpm.
const CADENCE_HALF: u8 = 5;

/// An attribute, whatever the case of its name.
fn attr<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name().eq_ignore_ascii_case(name))
        .map(|a| a.value())
}

fn number(node: roxmltree::Node<'_, '_>, name: &str) -> Option<f64> {
    attr(node, name)?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// A duration, whole seconds: one at least.
fn seconds(node: roxmltree::Node<'_, '_>, name: &str) -> Result<u32, Error> {
    let s = number(node, name).ok_or(Error::Bad)?;
    if !(0.5..=f64::from(crate::model::MAX_SECONDS)).contains(&s) {
        return Err(Error::Bad);
    }
    Ok(s.round() as u32)
}

/// A share of the FTP (`0.88`), thousandths.
fn share(value: f64) -> Result<u16, Error> {
    let pm = (value * 1000.0).round();
    if !(0.0..=f64::from(MAX_TARGET)).contains(&pm) {
        return Err(Error::Bad);
    }
    Ok(pm as u16)
}

fn power(node: roxmltree::Node<'_, '_>, name: &str) -> Result<Option<u16>, Error> {
    number(node, name).map(share).transpose()
}

/// A cadence said as one figure, or as a range.
fn cadence(node: roxmltree::Node<'_, '_>, one: &str) -> Option<Cadence> {
    let rpm = |v: f64| v.round().clamp(0.0, 250.0) as u8;
    if let (Some(low), Some(high)) = (number(node, "CadenceLow"), number(node, "CadenceHigh")) {
        let (low, high) = (rpm(low), rpm(high));
        return (low <= high && high > 0).then_some(Cadence { low, high });
    }
    let c = rpm(number(node, one)?);
    (c > 0).then(|| Cadence {
        low: c.saturating_sub(CADENCE_HALF),
        high: c.saturating_add(CADENCE_HALF),
    })
}

/// An effort or a rest, by the higher of its powers.
fn role_of(from: u16, to: u16) -> Role {
    if from.max(to) >= EFFORT_FROM {
        Role::Work
    } else {
        Role::Rest
    }
}

fn step(seconds: u32, role: Role, target: Target, cadence: Option<Cadence>) -> Part {
    Part::Step(Step {
        seconds,
        role,
        target,
        cadence,
    })
}

/// A ramp: from `PowerLow` to `PowerHigh` (a cool-down's are written from
/// high to low as well).
fn ramp(node: roxmltree::Node<'_, '_>, role: Option<Role>) -> Result<Part, Error> {
    let s = seconds(node, "Duration")?;
    let from = power(node, "PowerLow")?
        .or(power(node, "Power")?)
        .ok_or(Error::Bad)?;
    let to = power(node, "PowerHigh")?.unwrap_or(from);
    let role = role.unwrap_or(role_of(from, to));
    Ok(step(
        s,
        role,
        Target::Power { from, to },
        cadence(node, "Cadence"),
    ))
}

/// One block of the file, or none for one this reader does not know.
fn block(node: roxmltree::Node<'_, '_>) -> Result<Option<Part>, Error> {
    let name = node.tag_name().name().to_ascii_lowercase();
    Ok(Some(match name.as_str() {
        "warmup" => ramp(node, Some(Role::WarmUp))?,
        "cooldown" => ramp(node, Some(Role::CoolDown))?,
        "ramp" => ramp(node, None)?,
        "steadystate" => {
            let s = seconds(node, "Duration")?;
            let pm = match power(node, "Power")? {
                Some(pm) => pm,
                None => {
                    let low = power(node, "PowerLow")?.ok_or(Error::Bad)?;
                    let high = power(node, "PowerHigh")?.unwrap_or(low);
                    ((u32::from(low) + u32::from(high)) / 2) as u16
                }
            };
            step(
                s,
                role_of(pm, pm),
                Target::Power { from: pm, to: pm },
                cadence(node, "Cadence"),
            )
        }
        "intervalst" => {
            let times = number(node, "Repeat").unwrap_or(1.0).round();
            if !(1.0..=f64::from(u16::MAX)).contains(&times) {
                return Err(Error::Bad);
            }
            let on = seconds(node, "OnDuration")?;
            let off = seconds(node, "OffDuration")?;
            let on_pm = power(node, "OnPower")?
                .or(power(node, "PowerOnHigh")?)
                .ok_or(Error::Bad)?;
            let off_pm = power(node, "OffPower")?
                .or(power(node, "PowerOffLow")?)
                .ok_or(Error::Bad)?;
            Part::Repeat {
                times: times as u16,
                parts: vec![
                    step(
                        on,
                        Role::Work,
                        Target::Power {
                            from: on_pm,
                            to: on_pm,
                        },
                        cadence(node, "Cadence"),
                    ),
                    step(
                        off,
                        Role::Rest,
                        Target::Power {
                            from: off_pm,
                            to: off_pm,
                        },
                        cadence(node, "CadenceResting"),
                    ),
                ],
            }
        }
        "freeride" => step(seconds(node, "Duration")?, Role::Rest, Target::Free, None),
        "maxeffort" => step(
            seconds(node, "Duration")?,
            Role::Work,
            Target::Max { floor: ALL_OUT },
            None,
        ),
        _ => return Ok(None),
    }))
}

/// A short text of the file's: trimmed, on one line, `MAX_TEXT` long at
/// most.
fn text_of(node: Option<roxmltree::Node<'_, '_>>) -> String {
    let words = node.and_then(|n| n.text()).unwrap_or_default();
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(MAX_TEXT).collect()
}

/// Reads a `.zwo` file's text.
pub fn read(text: &str) -> Result<Read, Error> {
    let doc = roxmltree::Document::parse(text).map_err(|_| Error::NotXml)?;
    let root = doc.root_element();
    if !root.tag_name().name().eq_ignore_ascii_case("workout_file") {
        return Err(Error::NotAWorkout);
    }
    let child = |name: &str| {
        root.children()
            .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case(name))
    };
    let blocks = child("workout").ok_or(Error::NotAWorkout)?;
    let mut parts = Vec::new();
    let (mut skipped, mut texts) = (0, 0);
    for node in blocks.children().filter(|n| n.is_element()) {
        match block(node)? {
            Some(part) => parts.push(part),
            None if node
                .tag_name()
                .name()
                .to_ascii_lowercase()
                .starts_with("text") =>
            {
                texts += 1
            }
            None => skipped += 1,
        }
        texts += node
            .children()
            .filter(|n| {
                n.is_element() && n.tag_name().name().to_ascii_lowercase().starts_with("text")
            })
            .count();
    }
    if parts.is_empty() {
        return Err(Error::Empty);
    }
    let workout = Workout { parts };
    match workout.check() {
        Ok(()) => {}
        Err(Problem::Empty) => return Err(Error::Empty),
        Err(_) => return Err(Error::Bad),
    }
    Ok(Read {
        name: text_of(child("name")),
        description: text_of(child("description")),
        workout,
        skipped,
        texts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file written here, in Zwift's format: what a rider would export
    /// from a planner.
    const PYRAMID: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<workout_file>
    <author>Rustine</author>
    <name>  Pyramide
      du mardi </name>
    <description>Un échauffement, une pyramide, un retour au calme.</description>
    <sportType>bike</sportType>
    <tags><tag name="vo2"/></tags>
    <workout>
        <Warmup Duration="600" PowerLow="0.45" PowerHigh="0.75" Cadence="90"/>
        <SteadyState Duration="300" Power="0.88">
            <textevent timeoffset="10" message="Relâche les épaules"/>
        </SteadyState>
        <IntervalsT Repeat="4" OnDuration="60" OffDuration="60" OnPower="1.2" OffPower="0.5"
            Cadence="100" CadenceResting="85"/>
        <ramp duration="180.4" powerlow="0.6" powerhigh="0.9"/>
        <FreeRide Duration="300" FlatRoad="1"/>
        <MaxEffort Duration="20"/>
        <SolidState Duration="60"/>
        <Cooldown Duration="600" PowerLow="0.7" PowerHigh="0.4"/>
    </workout>
</workout_file>"#;

    #[test]
    fn a_file_s_blocks_become_a_session() {
        let read = read(PYRAMID).unwrap();
        assert_eq!(read.name, "Pyramide du mardi");
        assert!(read.description.starts_with("Un échauffement"));
        assert_eq!((read.skipped, read.texts), (1, 1));
        let parts = &read.workout.parts;
        assert_eq!(parts.len(), 7);
        assert_eq!(
            parts[0],
            step(
                600,
                Role::WarmUp,
                Target::Power { from: 450, to: 750 },
                Some(Cadence { low: 85, high: 95 })
            )
        );
        assert_eq!(
            parts[1],
            step(300, Role::Work, Target::Power { from: 880, to: 880 }, None)
        );
        let Part::Repeat {
            times,
            parts: on_off,
        } = &parts[2]
        else {
            panic!("intervals")
        };
        assert_eq!(*times, 4);
        assert_eq!(
            on_off[1],
            step(
                60,
                Role::Rest,
                Target::Power { from: 500, to: 500 },
                Some(Cadence { low: 80, high: 90 })
            )
        );
        // Whatever the case of its names; its duration rounded.
        assert_eq!(
            parts[3],
            step(180, Role::Work, Target::Power { from: 600, to: 900 }, None)
        );
        assert_eq!(parts[4], step(300, Role::Rest, Target::Free, None));
        assert_eq!(
            parts[5],
            step(20, Role::Work, Target::Max { floor: ALL_OUT }, None)
        );
        // A cool-down written from high to low.
        assert_eq!(
            parts[6],
            step(
                600,
                Role::CoolDown,
                Target::Power { from: 700, to: 400 },
                None
            )
        );
        assert_eq!(
            read.workout.length_s(),
            600 + 300 + 480 + 180 + 300 + 20 + 600
        );
    }

    #[test]
    fn what_is_not_a_session() {
        assert_eq!(read("not xml <"), Err(Error::NotXml));
        assert_eq!(read("<gpx/>"), Err(Error::NotAWorkout));
        assert_eq!(read("<workout_file/>"), Err(Error::NotAWorkout));
        let only = |blocks: &str| {
            read(&format!(
                "<workout_file><workout>{blocks}</workout></workout_file>"
            ))
        };
        assert_eq!(only(""), Err(Error::Empty));
        assert_eq!(only(r#"<Unknown Duration="60"/>"#), Err(Error::Empty));
        // Four times the FTP, no duration, a power that is not one.
        assert_eq!(
            only(r#"<SteadyState Duration="60" Power="4"/>"#),
            Err(Error::Bad)
        );
        assert_eq!(only(r#"<SteadyState Power="0.8"/>"#), Err(Error::Bad));
        assert_eq!(
            only(r#"<SteadyState Duration="60" Power="lots"/>"#),
            Err(Error::Bad)
        );
        // Longer than a session can be.
        assert_eq!(
            only(r#"<SteadyState Duration="30000" Power="0.6"/>"#),
            Err(Error::Bad)
        );
        // A name that is not there is none.
        let read = only(r#"<steadystate duration="60" power="0.6"/>"#).unwrap();
        assert_eq!(read.name, "");
    }
}

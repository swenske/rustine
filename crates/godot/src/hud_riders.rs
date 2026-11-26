//! Who rides here, around the rider, in one of three looks: A, a list
//! (those ahead above the rider's own row, those behind under it, each
//! with their flag and how far); B, a ruler to scale (the rider in its
//! middle, every rider within its reach a mark at their gap, their names
//! kept apart); C, a line of their pictures (their initials on a colour
//! of their own). Ghosts are drawn paler; a sign a rider sent shows by
//! their name for a few seconds.

use godot::builtin::{Color, Vector2};
use godot::classes::control::SizeFlags;
use godot::classes::{Control, Label, Line2D, PanelContainer};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::hud::{Hud, More, Others, Row, gap_short, ruler};
use rustine_game::hud_layout::Look;
use rustine_game::i18n::t;
use rustine_game::{tr, trn};

use crate::hud_kit::{
    Flag, ON_COLOUR, PANEL_ALPHA, caption, column, dot, dressed, empty, label, line, move_dot,
    paint, panel, patch, quiet, redraw, rimmed, row, spring, swatch, tint,
};
use crate::menus::ui::{ACCENT, SOFT, TEXT, rgb, rgba};

/// The pictures' colours, one per rider by their name.
const AVATARS: [u32; 7] = [
    0x5fa8e8, 0x6cc58a, 0xf2cc4b, 0xb98cf0, 0xf4a261, 0x8ecae6, 0xf0565a,
];
/// The ruler's height, and how far it reaches each way (metres).
const RULER_H: f32 = 340.0;

/// A rider's initials: the first letters of their name's first two words
/// (a pacer's said power left out).
fn initials(name: &str) -> String {
    let name = name.split(" · ").next().unwrap_or(name);
    name.split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphabetic()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

fn avatar_colour(name: &str) -> u32 {
    let sum: u32 = name.bytes().map(u32::from).sum();
    AVATARS[sum as usize % AVATARS.len()]
}

/// A row of the list: flag, name, speed, a sign, how far.
struct ListRow {
    root: Gd<Control>,
    flag: Flag,
    name: Gd<Label>,
    sub: Gd<Label>,
    sign: Gd<Label>,
    gap: Gd<Label>,
    /// Its picture, in look C.
    picture: Option<(Gd<PanelContainer>, Gd<Label>)>,
}

impl ListRow {
    fn new(high: f32, picture: bool) -> Self {
        let mut root = row(12);
        root.set_custom_minimum_size(Vector2::new(0.0, high));
        let picture = picture.then(|| {
            let mut circle = patch(rgb(AVATARS[0]), 18, (0.0, 0.0));
            circle.set_custom_minimum_size(Vector2::new(36.0, 36.0));
            circle.set_v_size_flags(SizeFlags::SHRINK_CENTER);
            let mut letters = label(14, ON_COLOUR, true);
            letters.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
            letters.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
            circle.add_child(&letters);
            root.add_child(&circle);
            (circle, letters)
        });
        let flag = Flag::new(if picture.is_some() { 22.0 } else { 30.0 }, 20.0);
        root.add_child(&flag.root);
        let mut words = column(-2);
        words.set_h_size_flags(SizeFlags::EXPAND_FILL);
        words.set_v_size_flags(SizeFlags::SHRINK_CENTER);
        let mut name = label(if picture.is_some() { 19 } else { 21 }, TEXT, true);
        name.set_clip_text(true);
        name.set_text_overrun_behavior(godot::classes::text_server::OverrunBehavior::TRIM_ELLIPSIS);
        let sub = label(14, SOFT, false);
        words.add_child(&name);
        if picture.is_none() {
            words.add_child(&sub);
        }
        root.add_child(&words);
        let sign = label(26, TEXT, false);
        root.add_child(&sign);
        let mut gap = label(if picture.is_some() { 19 } else { 22 }, TEXT, true);
        gap.set_v_size_flags(SizeFlags::SHRINK_CENTER);
        root.add_child(&gap);
        Self {
            root: root.upcast(),
            flag,
            name,
            sub,
            sign,
            gap,
            picture,
        }
    }

    fn show(&mut self, rider: Option<&Row>) {
        // An empty row keeps its place: the rider's own stays put.
        self.root.set_modulate(if rider.is_some() {
            Color::WHITE
        } else {
            Color::from_rgba(1.0, 1.0, 1.0, 0.0)
        });
        let Some(rider) = rider else {
            return;
        };
        self.flag.show(rider.country.as_deref());
        self.name.set_text(&rider.name);
        let pale = if rider.ghost { SOFT } else { TEXT };
        tint(&mut self.name, rgb(pale));
        self.sub.set_text(&rider.speed);
        self.sign
            .set_text(rider.emote.map_or("", |emote| emote.glyph()));
        self.gap.set_text(&gap_short(rider.gap_m));
        tint(
            &mut self.gap,
            rgb(if rider.gap_m >= 0.0 { TEXT } else { SOFT }),
        );
        if let Some((circle, letters)) = &mut self.picture {
            letters.set_text(&initials(&rider.name));
            tint(letters, rgb(if rider.ghost { TEXT } else { ON_COLOUR }));
            // A ghost's is a ring, a rider's a disc of its own colour.
            let (ghost, colour) = (rider.ghost, avatar_colour(&rider.name));
            dressed(circle, i64::from(colour) | i64::from(ghost) << 32, || {
                let mut look = godot::classes::StyleBoxFlat::new_gd();
                look.set_corner_radius_all(18);
                if ghost {
                    look.set_bg_color(rgba(TEXT, 40));
                    look.set_border_width_all(2);
                    look.set_border_color(rgb(TEXT));
                } else {
                    look.set_bg_color(rgb(colour));
                }
                look
            });
        }
    }
}

/// A rider on the ruler: its mark, the line to its name, its name.
struct Mark {
    dot: Gd<Line2D>,
    leader: Gd<Line2D>,
    tag: Gd<Control>,
    flag: Flag,
    name: Gd<Label>,
    sign: Gd<Label>,
    gap: Gd<Label>,
}

/// The rider's own row: who (their flag and their name, as the others
/// see them; "Toi" without an account), a sign, the speed.
struct Own {
    flag: Flag,
    name: Gd<Label>,
    /// Their initials on their picture, in look C.
    letters: Option<Gd<Label>>,
    sign: Gd<Label>,
    speed: Gd<Label>,
    per_kg: Option<Gd<Label>>,
}

pub struct RidersView {
    pub root: Gd<Control>,
    built: Option<(Look, usize, usize, (i32, i32))>,
    title: Option<Gd<Label>>,
    count: Option<Gd<Label>>,
    word: Option<Gd<Label>>,
    more_ahead: Option<Gd<Label>>,
    more_behind: Option<Gd<Label>>,
    ahead: Vec<ListRow>,
    behind: Vec<ListRow>,
    own: Option<Own>,
    /// The ruler's area and marks.
    area: Option<Gd<Control>>,
    marks: Vec<Mark>,
}

impl RidersView {
    pub fn new() -> Self {
        Self {
            root: quiet(Control::new_alloc()),
            built: None,
            title: None,
            count: None,
            word: None,
            more_ahead: None,
            more_behind: None,
            ahead: Vec::new(),
            behind: Vec::new(),
            own: None,
            area: None,
            marks: Vec::new(),
        }
    }

    fn build(&mut self, look: Look, ahead: usize, behind: usize, size: Vector2) {
        empty(&mut self.root);
        self.ahead.clear();
        self.behind.clear();
        self.marks.clear();
        self.area = None;
        self.more_ahead = None;
        self.more_behind = None;
        let mut shell = panel(PANEL_ALPHA, (12.0, 12.0));
        shell.set_size(size);
        shell.set_custom_minimum_size(size);
        self.root.set_clip_contents(true);
        let mut inside = column(4);
        let mut head = row(8);
        let title = caption("", 15);
        head.add_child(&title);
        head.add_child(&spring());
        let count = label(14, SOFT, false);
        head.add_child(&count);
        inside.add_child(&head);
        let mut word = label(17, SOFT, false);
        word.set_autowrap_mode(godot::classes::text_server::AutowrapMode::WORD_SMART);
        inside.add_child(&word);
        // The rider's own row: with their picture (C), with what they
        // push a kilo under their name (A), or one line (B's ruler).
        let own_row = |picture: bool, under: bool| {
            let mut own = rimmed(rgba(ACCENT, 60), rgb(ACCENT), 12);
            let mut r = row(12);
            r.set_custom_minimum_size(Vector2::new(
                0.0,
                if picture {
                    40.0
                } else if under {
                    46.0
                } else {
                    32.0
                },
            ));
            let letters = picture.then(|| {
                let mut circle = patch(rgb(ACCENT), 22, (0.0, 0.0));
                circle.set_custom_minimum_size(Vector2::new(40.0, 40.0));
                let mut letters = label(13, ON_COLOUR, true);
                letters.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
                letters.set_vertical_alignment(godot::global::VerticalAlignment::CENTER);
                circle.add_child(&letters);
                r.add_child(&circle);
                letters
            });
            // No room for a flag until there is one to show.
            let mut flag = Flag::new(if picture { 22.0 } else { 30.0 }, 20.0);
            flag.root.set_visible(false);
            r.add_child(&flag.root);
            let mut words = column(-2);
            words.set_h_size_flags(SizeFlags::EXPAND_FILL);
            words.set_v_size_flags(SizeFlags::SHRINK_CENTER);
            let mut me = label(if picture { 19 } else { 21 }, TEXT, true);
            me.set_clip_text(true);
            me.set_text_overrun_behavior(
                godot::classes::text_server::OverrunBehavior::TRIM_ELLIPSIS,
            );
            words.add_child(&me);
            let per_kg = (!picture && under).then(|| {
                let per_kg = label(14, TEXT, false);
                words.add_child(&per_kg);
                per_kg
            });
            r.add_child(&words);
            let sign = label(26, TEXT, false);
            r.add_child(&sign);
            let mut speed = label(if picture { 19 } else { 22 }, ACCENT, true);
            speed.set_v_size_flags(SizeFlags::SHRINK_CENTER);
            r.add_child(&speed);
            own.add_child(&r);
            (
                own,
                Own {
                    flag,
                    name: me,
                    letters,
                    sign,
                    speed,
                    per_kg,
                },
            )
        };
        match look {
            Look::A | Look::C => {
                let picture = look == Look::C;
                let high = if picture { 40.0 } else { 50.0 };
                let mut list = column(4);
                let more_ahead = label(15, SOFT, false);
                list.add_child(&more_ahead);
                for _ in 0..ahead {
                    let r = ListRow::new(high, picture);
                    list.add_child(&r.root);
                    self.ahead.push(r);
                }
                let (own, parts) = own_row(picture, !picture);
                list.add_child(&own);
                self.own = Some(parts);
                for _ in 0..behind {
                    let r = ListRow::new(high, picture);
                    list.add_child(&r.root);
                    self.behind.push(r);
                }
                let more_behind = label(15, SOFT, false);
                list.add_child(&more_behind);
                inside.add_child(&list);
                self.more_ahead = Some(more_ahead);
                self.more_behind = Some(more_behind);
            }
            Look::B => {
                let mut area = quiet(Control::new_alloc());
                area.set_custom_minimum_size(Vector2::new(340.0, RULER_H));
                let middle = RULER_H / 2.0;
                let reach = middle - 12.0;
                let mark_y = |gap: f32| {
                    middle
                        - gap.signum()
                            * reach
                            * (gap.abs().min(rustine_game::hud::RULER_M)
                                / rustine_game::hud::RULER_M)
                                .sqrt()
                };
                for metres in [50.0, 200.0, 500.0, 1000.0] {
                    for sign in [1.0f32, -1.0] {
                        let y = mark_y(metres * sign);
                        let mut tick = swatch(rgba(SOFT, 150), 12.0, 1.0);
                        tick.set_position(Vector2::new(56.0, y));
                        area.add_child(&tick);
                        let mut words = label(12, SOFT, false);
                        words.set_text(&gap_short(metres * sign));
                        words.set_horizontal_alignment(godot::global::HorizontalAlignment::RIGHT);
                        words.set_position(Vector2::new(0.0, y - 9.0));
                        words.set_size(Vector2::new(52.0, 18.0));
                        area.add_child(&words);
                    }
                }
                let mut axis = swatch(rgba(TEXT, 64), 4.0, RULER_H);
                axis.set_position(Vector2::new(69.0, 0.0));
                area.add_child(&axis);
                // The rider in the middle.
                let me = dot(Vector2::new(71.0, middle), 10.0, Color::WHITE);
                area.add_child(&me);
                let me_in = dot(Vector2::new(71.0, middle), 7.0, rgb(ACCENT));
                area.add_child(&me_in);
                let (mut own, parts) = own_row(false, false);
                own.set_position(Vector2::new(92.0, middle - 17.0));
                own.set_size(Vector2::new(248.0, 34.0));
                area.add_child(&own);
                self.own = Some(parts);
                inside.add_child(&area);
                self.area = Some(area);
            }
        }
        shell.add_child(&inside);
        self.root.add_child(&shell);
        self.title = Some(title);
        self.count = Some(count);
        self.word = Some(word);
    }

    /// Shows who rides here as `hud` and `more` say, in `look`, `size` big,
    /// with room for `rows` riders ahead and behind; whether there is
    /// anything to show.
    pub fn show(
        &mut self,
        hud: &Hud,
        more: &More,
        look: Look,
        rows: (usize, usize),
        size: Vector2,
    ) -> bool {
        let (title, word) = match &hud.others {
            Others::Nobody => return false,
            Others::Word(word) => (None, Some(word.as_str())),
            Others::Riders { title, .. } => (Some(title.as_str()), None),
        };
        let wanted = (look, rows.0, rows.1, (size.x as i32, size.y as i32));
        if self.built != Some(wanted) {
            self.build(look, wanted.1, wanted.2, size);
            self.built = Some(wanted);
        }
        if let Some(label) = &mut self.title {
            label.set_text(title.unwrap_or(""));
        }
        if let Some(label) = &mut self.word {
            label.set_visible(word.is_some());
            label.set_text(word.unwrap_or(""));
        }
        let everyone = more.everyone.len() + 1;
        if let Some(label) = &mut self.count {
            label.set_visible(word.is_none());
            label.set_text(&trn!("hud.riders_count", everyone));
        }
        let ladder = &more.ladder;
        let shown_ahead = ladder.ahead.len();
        let slots = self.ahead.len();
        for (k, r) in self.ahead.iter_mut().enumerate() {
            let from = slots.saturating_sub(shown_ahead);
            r.show(if k >= from {
                ladder.ahead.get(k - from)
            } else {
                None
            });
        }
        for (k, r) in self.behind.iter_mut().enumerate() {
            r.show(ladder.behind.get(k));
        }
        if let Some(label) = &mut self.more_ahead {
            label.set_text(&if ladder.more_ahead > 0 {
                trn!("hud.more_ahead", ladder.more_ahead)
            } else {
                String::new()
            });
        }
        if let Some(label) = &mut self.more_behind {
            label.set_text(&if ladder.more_behind > 0 {
                trn!("hud.more_behind", ladder.more_behind)
            } else {
                String::new()
            });
        }
        if let Some(own) = &mut self.own {
            let speed = hud
                .band
                .east
                .iter()
                .find(|f| f.name == t("hud.speed"))
                .map(|f| tr!("hud.speed_short", kmh = f.value.as_str()))
                .unwrap_or_default();
            own.speed.set_text(&speed);
            // Who they are, as the others read it; "Toi" for nobody.
            let country = more.me.as_ref().and_then(|me| me.country.as_deref());
            own.flag.show(country);
            let flagged = own.flag.shows();
            if own.flag.root.is_visible() != flagged {
                own.flag.root.set_visible(flagged);
            }
            match &more.me {
                Some(me) => {
                    own.name.set_text(&me.name);
                    if let Some(letters) = &mut own.letters {
                        letters.set_text(&initials(&me.name));
                    }
                }
                None => {
                    own.name.set_text(t("hud.you"));
                    if let Some(letters) = &mut own.letters {
                        letters.set_text(t("hud.you_initials"));
                    }
                }
            }
            own.sign
                .set_text(more.emote.map_or("", |emote| emote.glyph()));
            if let Some(per_kg) = &mut own.per_kg {
                per_kg.set_text(&hud.band.per_kg);
            }
        }
        if let Some(area) = &mut self.area {
            let rows = &more.everyone;
            while self.marks.len() < rows.len() {
                self.marks.push(new_mark(area));
            }
            let places = ruler(rows, RULER_H);
            for (k, mark) in self.marks.iter_mut().enumerate() {
                let Some(rider) = rows.get(k) else {
                    mark.dot.set_visible(false);
                    mark.leader.set_visible(false);
                    mark.tag.set_visible(false);
                    continue;
                };
                let (at, name_at) = places[k];
                mark.dot.set_visible(true);
                mark.leader.set_visible(true);
                mark.tag.set_visible(true);
                let colour = if rider.ghost {
                    rgba(TEXT, 120)
                } else {
                    rgb(0x8ecae6)
                };
                paint(&mut mark.dot, colour);
                move_dot(&mut mark.dot, Vector2::new(71.0, at));
                redraw(
                    &mut mark.leader,
                    &[Vector2::new(78.0, at), Vector2::new(90.0, name_at)],
                );
                mark.tag.set_position(Vector2::new(92.0, name_at - 13.0));
                mark.flag.show(rider.country.as_deref());
                mark.name.set_text(&rider.name);
                tint(&mut mark.name, rgb(if rider.ghost { SOFT } else { TEXT }));
                mark.sign
                    .set_text(rider.emote.map_or("", |emote| emote.glyph()));
                mark.gap.set_text(&gap_short(rider.gap_m));
            }
        }
        true
    }
}

fn new_mark(area: &mut Gd<Control>) -> Mark {
    let dot = dot(Vector2::ZERO, 6.0, rgb(0x8ecae6));
    area.add_child(&dot);
    let leader = line(&[Vector2::ZERO, Vector2::ZERO], 1.3, rgba(SOFT, 180));
    area.add_child(&leader);
    let mut tag = row(8);
    tag.set_size(Vector2::new(248.0, 26.0));
    let flag = Flag::new(24.0, 16.0);
    tag.add_child(&flag.root);
    let mut name = label(18, TEXT, true);
    name.set_h_size_flags(SizeFlags::EXPAND_FILL);
    name.set_clip_text(true);
    name.set_text_overrun_behavior(godot::classes::text_server::OverrunBehavior::TRIM_ELLIPSIS);
    tag.add_child(&name);
    let sign = label(20, TEXT, false);
    tag.add_child(&sign);
    let gap = label(18, TEXT, true);
    tag.add_child(&gap);
    area.add_child(&tag);
    Mark {
        dot,
        leader,
        tag: tag.upcast(),
        flag,
        name,
        sign,
        gap,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rider_s_initials_leave_a_pacer_s_power_out() {
        assert_eq!(initials("Léa M."), "LM");
        assert_eq!(initials("Pierre Kiroule · 3,0 W/kg"), "PK");
        assert_eq!(initials("jo"), "J");
    }
}

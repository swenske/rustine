//! The power and the heart of the last minutes, at the bottom of the HUD
//! when the player wants them: A, a bar a second in the colour of its
//! zone of power under the line of the heart, the FTP dashed across; C,
//! the power above a line and the heart under it, each bar in the colour
//! of its zone.

use godot::builtin::{Color, Vector2};
use godot::classes::control::SizeFlags;
use godot::classes::{ColorRect, Control, Label, Line2D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::hud::{Hud, More};
use rustine_game::hud_layout::Look;
use rustine_game::i18n::t;
use rustine_game::trn;
use rustine_game::zones::Zone;

use crate::hud_kit::{
    ON_COLOUR, PANEL_ALPHA, area, caption, column, empty, label, line, panel, quiet, redraw, row,
    swatch,
};
use crate::menus::ui::{SOFT, TEXT, rgb, rgba, zone_colour};

/// The heart's scale, beats a minute.
const HEART_LOW: f32 = 80.0;
const HEART_HIGH: f32 = 200.0;

pub struct HistogramView {
    pub root: Gd<Control>,
    built: Option<(Look, (i32, i32), usize)>,
    chart: Option<Gd<Control>>,
    chart_size: Vector2,
    up: Vec<Gd<ColorRect>>,
    down: Vec<Gd<ColorRect>>,
    heart: Option<(Gd<Line2D>, Gd<Line2D>)>,
    ftp: Option<Gd<Line2D>>,
    minutes: Option<Gd<Label>>,
    power: Option<Gd<Label>>,
    beats: Option<Gd<Label>>,
    /// What names the heart: hidden while none beats.
    heart_key: Vec<Gd<Control>>,
    /// What the bars were last drawn from.
    drawn: Option<(usize, u32)>,
}

impl HistogramView {
    pub fn new() -> Self {
        Self {
            root: quiet(Control::new_alloc()),
            built: None,
            chart: None,
            chart_size: Vector2::ZERO,
            up: Vec::new(),
            down: Vec::new(),
            heart: None,
            ftp: None,
            minutes: None,
            power: None,
            beats: None,
            heart_key: Vec::new(),
            drawn: None,
        }
    }

    fn build(&mut self, look: Look, size: Vector2, seconds: usize) {
        empty(&mut self.root);
        self.up.clear();
        self.down.clear();
        self.heart = None;
        self.ftp = None;
        self.drawn = None;
        self.heart_key.clear();
        let mut shell = panel(PANEL_ALPHA, (18.0, 12.0));
        shell.set_size(size);
        shell.set_custom_minimum_size(size);
        self.root.set_clip_contents(true);
        let mut inside = row(20);
        let mut legend = column(4);
        legend.set_custom_minimum_size(Vector2::new(140.0, 0.0));
        legend.add_child(&caption(t("hud.power"), 14));
        let power = label(26, TEXT, true);
        let minutes = label(14, SOFT, false);
        let beats = label(24, TEXT, true);
        let side = 140.0 + 20.0 + 36.0;
        let chart_size = Vector2::new(
            size.x - side - if look == Look::A { 120.0 + 20.0 } else { 0.0 },
            size.y - 24.0,
        );
        let mut chart = area(chart_size.x, chart_size.y);
        chart.set_clip_contents(true);
        let bar_w = chart_size.x / seconds.max(1) as f32;
        let gap = if bar_w > 4.0 { 2.0 } else { 1.0 };
        match look {
            Look::C => {
                legend.add_child(&power);
                let mut spring = crate::hud_kit::spring();
                spring.set_v_size_flags(SizeFlags::EXPAND_FILL);
                legend.add_child(&spring);
                legend.add_child(&beats);
                let named = caption(t("hud.heart"), 14);
                legend.add_child(&named);
                self.heart_key.push(named.upcast());
                let middle = chart_size.y * 0.58;
                let mut axis = swatch(rgba(TEXT, 180), chart_size.x, 2.0);
                axis.set_position(Vector2::new(0.0, middle - 1.0));
                chart.add_child(&axis);
                for k in 0..seconds {
                    let mut up = swatch(rgb(SOFT), bar_w - gap, 0.0);
                    up.set_position(Vector2::new(k as f32 * bar_w, middle));
                    chart.add_child(&up);
                    self.up.push(up);
                    let mut down = swatch(rgb(SOFT), bar_w - gap, 0.0);
                    down.set_position(Vector2::new(k as f32 * bar_w, middle + 2.0));
                    chart.add_child(&down);
                    self.down.push(down);
                }
            }
            _ => {
                legend.add_child(&minutes);
                let mut spring = crate::hud_kit::spring();
                spring.set_v_size_flags(SizeFlags::EXPAND_FILL);
                legend.add_child(&spring);
                let mut key = row(8);
                let mut stroke = swatch(rgb(TEXT), 22.0, 3.0);
                stroke.set_v_size_flags(SizeFlags::SHRINK_CENTER);
                key.add_child(&stroke);
                key.add_child(&caption(t("hud.heart"), 14));
                legend.add_child(&key);
                self.heart_key.push(key.upcast());
                for k in 0..seconds {
                    let mut up = swatch(rgb(SOFT), bar_w - gap, 0.0);
                    up.set_position(Vector2::new(k as f32 * bar_w, chart_size.y));
                    chart.add_child(&up);
                    self.up.push(up);
                }
                let ftp = line(&[Vector2::ZERO, Vector2::ZERO], 2.0, rgba(TEXT, 150));
                chart.add_child(&ftp);
                self.ftp = Some(ftp);
                let under = line(&[], 5.0, rgb(ON_COLOUR));
                chart.add_child(&under);
                let over = line(&[], 2.5, rgb(TEXT));
                chart.add_child(&over);
                self.heart = Some((under, over));
            }
        }
        inside.add_child(&legend);
        inside.add_child(&chart);
        if look == Look::A {
            let mut now = column(4);
            now.set_custom_minimum_size(Vector2::new(120.0, 0.0));
            let mut power_now = power.clone();
            power_now.set_horizontal_alignment(godot::global::HorizontalAlignment::RIGHT);
            now.add_child(&power);
            let mut spring = crate::hud_kit::spring();
            spring.set_v_size_flags(SizeFlags::EXPAND_FILL);
            now.add_child(&spring);
            let mut beats_now = beats.clone();
            beats_now.set_horizontal_alignment(godot::global::HorizontalAlignment::RIGHT);
            now.add_child(&beats);
            inside.add_child(&now);
        }
        shell.add_child(&inside);
        self.root.add_child(&shell);
        self.chart = Some(chart);
        self.chart_size = chart_size;
        self.minutes = Some(minutes);
        self.power = Some(power);
        self.beats = Some(beats);
    }

    /// Shows the last minutes `more` says, in `look`, `size` big, over
    /// `minutes` minutes.
    pub fn show(&mut self, hud: &Hud, more: &More, look: Look, minutes: u8, size: Vector2) {
        let seconds = usize::from(minutes.clamp(1, 5)) * 60;
        let key = (look, (size.x as i32, size.y as i32), seconds);
        if self.built != Some(key) {
            self.build(look, size, seconds);
            self.built = Some(key);
        }
        if let Some(words) = &mut self.minutes {
            words.set_text(&trn!("hud.last_minutes", usize::from(minutes.clamp(1, 5))));
        }
        if let Some(power) = &mut self.power {
            power.set_text(&format!("{} W", hud.band.power.value));
            power.add_theme_color_override("font_color", rgb(zone_colour(hud.band.power.zone)));
        }
        let heart_now = hud.band.west.iter().find(|f| f.name == t("hud.heart"));
        let beating = heart_now.is_some() || more.seconds.iter().any(|(_, b)| b.is_some());
        for key in &mut self.heart_key {
            key.set_visible(beating);
        }
        if let Some(beats) = &mut self.beats {
            match heart_now {
                Some(heart) => {
                    beats.set_text(&format!("{} bpm", heart.value));
                    beats.add_theme_color_override("font_color", rgb(zone_colour(heart.zone)));
                }
                None => beats.set_text(""),
            }
        }
        // The bars once a second, when a second came.
        let last = more.seconds.last().map_or(0, |(w, _)| (w * 10.0) as u32);
        if self.drawn == Some((more.seconds.len(), last)) {
            return;
        }
        self.drawn = Some((more.seconds.len(), last));
        let size = self.chart_size;
        let ftp = f32::from(more.zones.ftp_w.unwrap_or(250).max(1));
        let top = more
            .seconds
            .iter()
            .map(|(w, _)| *w)
            .fold(ftp * 1.8, f32::max)
            * 1.05;
        let colour_w = |w: f32| {
            rgb(more
                .zones
                .power(w)
                .map_or(SOFT, |z| zone_colour(Some(Zone::Power(z)))))
        };
        let colour_hr = |bpm: u16| {
            rgb(more
                .zones
                .heart(bpm)
                .map_or(SOFT, |z| zone_colour(Some(Zone::Heart(z)))))
        };
        // The latest at the right end.
        let n = self.up.len();
        let skip = n.saturating_sub(more.seconds.len());
        let bar_w = size.x / n.max(1) as f32;
        let gap = if bar_w > 4.0 { 2.0 } else { 1.0 };
        let mut heart_line = Vec::new();
        match look {
            Look::C => {
                let middle = size.y * 0.58;
                for k in 0..n {
                    let second = k.checked_sub(skip).and_then(|i| more.seconds.get(i));
                    let (w, bpm) = second.copied().unwrap_or((0.0, None));
                    let up_h = (w / top).clamp(0.0, 1.0) * (middle - 2.0);
                    let up = &mut self.up[k];
                    up.set_color(colour_w(w));
                    up.set_position(Vector2::new(k as f32 * bar_w, middle - 1.0 - up_h));
                    up.set_size(Vector2::new(bar_w - gap, up_h));
                    let down_h = bpm.map_or(0.0, |b| {
                        ((f32::from(b) - HEART_LOW) / (HEART_HIGH - HEART_LOW)).clamp(0.04, 1.0)
                    }) * (size.y - middle - 3.0);
                    let down = &mut self.down[k];
                    down.set_color(bpm.map_or(Color::TRANSPARENT_BLACK, colour_hr));
                    down.set_size(Vector2::new(bar_w - gap, down_h));
                }
            }
            _ => {
                for (k, up) in self.up.iter_mut().enumerate() {
                    let second = k.checked_sub(skip).and_then(|i| more.seconds.get(i));
                    let (w, bpm) = second.copied().unwrap_or((0.0, None));
                    let h = (w / top).clamp(0.0, 1.0) * size.y;
                    up.set_color(colour_w(w));
                    up.set_position(Vector2::new(k as f32 * bar_w, size.y - h));
                    up.set_size(Vector2::new(bar_w - gap, h));
                    if let Some(b) = bpm {
                        let y = size.y
                            * (1.0
                                - ((f32::from(b) - HEART_LOW) / (HEART_HIGH - HEART_LOW))
                                    .clamp(0.0, 1.0));
                        heart_line.push(Vector2::new(k as f32 * bar_w + bar_w / 2.0, y));
                    }
                }
                if let Some((under, over)) = &mut self.heart {
                    redraw(under, &heart_line);
                    redraw(over, &heart_line);
                }
                if let Some(mark) = &mut self.ftp {
                    let y = size.y * (1.0 - ftp / top);
                    redraw(mark, &[Vector2::new(0.0, y), Vector2::new(size.x, y)]);
                    mark.set_visible(more.zones.ftp_w.is_some());
                }
            }
        }
    }
}

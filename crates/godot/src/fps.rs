//! The frames drawn a second, when the video settings say so
//! (`config::Video::fps`), and under them the graphics card that draws
//! them; under those, smaller and dimmer, the technical details when the
//! settings say so too (`config::Video::details`, `details.rs`): over
//! everything (the menus, the HUD, the photo mode's panel), in the top
//! left corner during a ride, which the HUD leaves free, and in the bottom
//! left one in the menus, under whose bar the top is. A picture of the
//! photo mode, rendered apart, never has them.

use godot::builtin::{Side, Vector2};
use godot::classes::control::MouseFilter;
use godot::classes::performance::Monitor;
use godot::classes::{
    CanvasLayer, Engine, Label, PanelContainer, Performance, RenderingServer, VBoxContainer,
};
use godot::obj::{Gd, NewAlloc, Singleton};
use rustine_game::details::{self, Frames, Machine};
use rustine_game::presence::Talk;
use rustine_game::tr;

use crate::menus::ui::{INK, SOFT, STRONG, TEXT, rgb, rgba, style, theme};

/// Above the menus and the HUD (1) and the photo mode's panel (3).
const LAYER: i32 = 4;
/// How far from the edges: the HUD's, and in the menus as high as the
/// devices' corner.
const MARGIN: f32 = 24.0;
const MENUS_BOTTOM: f32 = 40.0;
/// How often the count is written again, seconds.
const EVERY_S: f32 = 0.5;

pub struct FpsView {
    pub layer: Gd<CanvasLayer>,
    panel: Gd<PanelContainer>,
    count: Gd<Label>,
    card: Option<Gd<Label>>,
    details: Gd<Label>,
    /// Measured only while the details are shown.
    machine: Option<Machine>,
    /// Whether the viewport's frames are timed (only while the details
    /// are shown: it costs a little), or all along ([`FpsView::time_always`]).
    timed: bool,
    always: bool,
    /// Seconds since the count was written.
    since: f32,
    /// How long the last frame was and how much of it the game's own
    /// work took, milliseconds ([`FpsView::paced`]); and those of the
    /// frames since the details were written, added up.
    last: (f64, f64),
    summed: (f64, f64, u32),
}

fn label(size: i32, hex: u32, strong: bool) -> Gd<Label> {
    let mut label = Label::new_alloc();
    label.add_theme_font_size_override("font_size", size);
    label.add_theme_color_override("font_color", rgb(hex));
    if strong {
        label.set_theme_type_variation(STRONG);
    }
    label.set_mouse_filter(MouseFilter::IGNORE);
    label
}

impl FpsView {
    /// `gpu`: the graphics card, as its driver names it.
    pub fn new(gpu: &str) -> Self {
        let mut layer = CanvasLayer::new_alloc();
        layer.set_layer(LAYER);
        layer.set_visible(false);
        let mut look = style(rgba(INK, 190), 10, 6.0);
        look.set_content_margin(Side::LEFT, 12.0);
        look.set_content_margin(Side::RIGHT, 12.0);
        let mut panel = PanelContainer::new_alloc();
        panel.add_theme_stylebox_override("panel", &look);
        panel.set_mouse_filter(MouseFilter::IGNORE);
        panel.set_theme(&theme());
        let mut column = VBoxContainer::new_alloc();
        column.add_theme_constant_override("separation", 0);
        column.set_mouse_filter(MouseFilter::IGNORE);
        let count = label(22, TEXT, true);
        column.add_child(&count);
        let card = (!gpu.is_empty()).then(|| {
            let mut card = label(13, SOFT, false);
            card.set_text(gpu);
            column.add_child(&card);
            card
        });
        let mut details = label(12, SOFT, false);
        details.set_modulate(godot::builtin::Color::from_rgba(1.0, 1.0, 1.0, 0.85));
        column.add_child(&details);
        panel.add_child(&column);
        layer.add_child(&panel);
        Self {
            layer,
            panel,
            count,
            card,
            details,
            machine: None,
            timed: false,
            always: false,
            since: EVERY_S,
            last: (0.0, 0.0),
            summed: (0.0, 0.0, 0),
        }
    }

    /// A frame is over: it was `frame_ms` long, `own_ms` of which the
    /// game's own work.
    pub fn paced(&mut self, frame_ms: f64, own_ms: f64) {
        self.last = (frame_ms, own_ms);
        self.summed.0 += frame_ms;
        self.summed.1 += own_ms;
        self.summed.2 += 1;
    }

    /// The frames are timed whatever is shown: a run that captures says
    /// what they took in its log (`rustine_game::screenshot`).
    pub fn time_always(&mut self) {
        self.always = true;
    }

    /// What the last frame took and drew.
    pub fn frames(&self) -> Frames {
        let monitors = Performance::singleton();
        let pipelines = [
            Monitor::PIPELINE_COMPILATIONS_CANVAS,
            Monitor::PIPELINE_COMPILATIONS_MESH,
            Monitor::PIPELINE_COMPILATIONS_SURFACE,
            Monitor::PIPELINE_COMPILATIONS_DRAW,
            Monitor::PIPELINE_COMPILATIONS_SPECIALIZATION,
        ]
        .into_iter()
        .map(|monitor| monitors.get_monitor(monitor) as u64)
        .sum();
        let (gpu_ms, render_ms) = self.frame_times();
        Frames {
            frame_ms: self.last.0,
            own_ms: self.last.1,
            setup_ms: RenderingServer::singleton().get_frame_setup_time_cpu(),
            draw_calls: monitors.get_monitor(Monitor::RENDER_TOTAL_DRAW_CALLS_IN_FRAME) as u64,
            primitives: monitors.get_monitor(Monitor::RENDER_TOTAL_PRIMITIVES_IN_FRAME) as u64,
            video_bytes: monitors.get_monitor(Monitor::RENDER_VIDEO_MEM_USED) as u64,
            gpu_ms,
            render_ms,
            pipelines,
        }
    }

    /// Shown or not (the frames a second, `fps`, the technical details,
    /// `details`, what riding together does, `talk`, and the Bluetooth
    /// does, `devices`), in the corner of a
    /// ride (from `top` down, under what the HUD has there) or of the
    /// menus, in a window of `size`; `dt` the frame's seconds.
    pub fn show(
        &mut self,
        (fps, details): (bool, bool),
        talk: Option<Talk>,
        devices: &rustine_game::devices::Devices,
        riding: Option<f32>,
        size: Vector2,
        dt: f32,
    ) {
        let shown = fps || details;
        if self.layer.is_visible() != shown {
            self.layer.set_visible(shown);
        }
        if self.count.is_visible() != fps {
            self.count.set_visible(fps);
            if let Some(card) = &mut self.card {
                card.set_visible(fps);
            }
        }
        if self.details.is_visible() != details {
            self.details.set_visible(details);
        }
        if !details {
            self.machine = None;
        }
        self.time_frames(details || self.always);
        if !shown {
            // Written at once when shown again.
            self.since = EVERY_S;
            return;
        }
        if details {
            self.machine.get_or_insert_with(Machine::new).step();
        }
        self.since += dt;
        if self.since >= EVERY_S {
            self.since = 0.0;
            let fps = Engine::singleton().get_frames_per_second().round() as u32;
            self.count.set_text(&tr!("hud.fps", fps = fps));
            if let Some(machine) = &self.machine {
                // A frame of those since they were last written: one
                // frame's own time says little.
                let (frame_ms, own_ms, frames) = std::mem::take(&mut self.summed);
                let frames = f64::from(frames.max(1));
                let mean = Frames {
                    frame_ms: frame_ms / frames,
                    own_ms: own_ms / frames,
                    ..self.frames()
                };
                let mut lines = details::lines(&mean, machine, talk.as_ref());
                lines.extend(details::bluetooth(devices));
                self.details.set_text(&lines.join("\n"));
            }
        }
        let height = self.panel.get_combined_minimum_size().y;
        let y = match riding {
            Some(top) => top.max(MARGIN),
            None => size.y - MENUS_BOTTOM - height,
        };
        let at = Vector2::new(MARGIN, y.max(0.0));
        if self.panel.get_position() != at {
            self.panel.set_position(at);
        }
    }
}

impl FpsView {
    /// Times the window's frames, or stops.
    fn time_frames(&mut self, on: bool) {
        if self.timed == on {
            return;
        }
        let Some(viewport) = self.layer.get_viewport() else {
            return;
        };
        RenderingServer::singleton()
            .viewport_set_measure_render_time(viewport.get_viewport_rid(), on);
        self.timed = on;
    }

    /// How long the last frame took the graphics card (none before it is
    /// measured) and the processor to tell it what to draw, milliseconds.
    fn frame_times(&self) -> (Option<f64>, f64) {
        let Some(viewport) = self.layer.get_viewport().filter(|_| self.timed) else {
            return (None, 0.0);
        };
        let rid = viewport.get_viewport_rid();
        let server = RenderingServer::singleton();
        let gpu = server.viewport_get_measured_render_time_gpu(rid);
        let cpu = server.viewport_get_measured_render_time_cpu(rid);
        ((gpu > 0.0).then_some(gpu), cpu)
    }
}

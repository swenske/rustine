//! The look of the menus: colours, text sizes and the card every screen is
//! drawn in.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, FontId, RichText, TextStyle};

use crate::i18n::{self, Lang, t, tr};

// Palette for the interface: warm paper, dark ink, a coral accent.
pub const PAPER: Color32 = Color32::from_rgb(0xfb, 0xf5, 0xea);
pub const INK: Color32 = Color32::from_rgb(0x2b, 0x2d, 0x42);
pub const ACCENT: Color32 = Color32::from_rgb(0xe7, 0x6f, 0x51);
pub const MUTED: Color32 = Color32::from_rgb(0x8d, 0x86, 0x7a);

pub fn style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.window_fill = PAPER;
    visuals.panel_fill = PAPER;
    visuals.override_text_color = Some(INK);
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.window_stroke = egui::Stroke::NONE;
    visuals.selection.bg_fill = ACCENT;
    visuals.hyperlink_color = ACCENT;
    for w in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.noninteractive,
    ] {
        w.corner_radius = CornerRadius::same(10);
    }
    visuals.extreme_bg_color = Color32::from_rgb(0xff, 0xfd, 0xf8);
    // Always the light, warm look, whatever the system theme.
    ctx.set_theme(egui::Theme::Light);
    ctx.set_visuals_of(egui::Theme::Light, visuals);
    ctx.style_mut_of(egui::Theme::Light, |style| {
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(30.0));
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(18.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(18.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(14.0));
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(16.0, 9.0);
        style.spacing.interact_size.y = 34.0;
    });
}

/// What the last line of a card shows besides the version.
pub struct Footer {
    /// The way to the video settings: not where one already is there.
    pub video: bool,
    /// The way to the trainer's: the same.
    pub trainer: bool,
}

/// What the player asked for in a card's last line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FooterAction {
    OpenLogs,
    /// The settings of the window and the picture.
    OpenVideo,
    /// The trainer's.
    OpenTrainer,
    SetLanguage(Lang),
}

pub fn card(
    ctx: &egui::Context,
    title: &str,
    subtitle: &str,
    footer: &Footer,
    body: impl FnOnce(&mut egui::Ui),
) -> Option<FooterAction> {
    let mut action = None;
    egui::Area::new(egui::Id::new("card"))
        .anchor(Align2::LEFT_CENTER, [72.0, 0.0])
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(PAPER)
                .corner_radius(CornerRadius::same(18))
                .inner_margin(32)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 28,
                    spread: 0,
                    color: Color32::from_black_alpha(60),
                })
                .show(ui, |ui| {
                    ui.set_width(440.0);
                    ui.label(RichText::new("Rustine").size(16.0).color(ACCENT).strong());
                    ui.heading(title);
                    if !subtitle.is_empty() {
                        ui.label(RichText::new(subtitle).color(MUTED));
                    }
                    ui.add_space(8.0);
                    // A long form on a small screen scrolls rather than
                    // leaving it.
                    let room = (ui.ctx().content_rect().height() - 240.0).max(160.0);
                    egui::ScrollArea::vertical().max_height(room).show(ui, body);
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        let small = |text: &str| RichText::new(text).size(12.0);
                        let version = tr!("footer.version", version = env!("CARGO_PKG_VERSION"));
                        ui.label(small(&version).color(MUTED));
                        if ui.link(small(t("footer.logs"))).clicked() {
                            action = Some(FooterAction::OpenLogs);
                        }
                        if footer.video
                            && ui
                                .link(small(t("footer.video")))
                                .on_hover_text(t("footer.video_hint"))
                                .clicked()
                        {
                            action = Some(FooterAction::OpenVideo);
                        }
                        if footer.trainer
                            && ui
                                .link(small(t("footer.trainer")))
                                .on_hover_text(t("footer.trainer_hint"))
                                .clicked()
                        {
                            action = Some(FooterAction::OpenTrainer);
                        }
                        // The languages, each under its own name.
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for lang in Lang::ALL {
                            let code = lang.code().to_uppercase();
                            if lang == i18n::language() {
                                ui.label(small(&code).strong());
                            } else if ui.link(small(&code)).on_hover_text(lang.name()).clicked() {
                                action = Some(FooterAction::SetLanguage(lang));
                            }
                        }
                    });
                });
        });
    action
}

pub fn field(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    password: bool,
    hint: &str,
) -> egui::Response {
    ui.label(RichText::new(label).small().color(MUTED));
    ui.add(
        egui::TextEdit::singleline(value)
            .password(password)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .margin(egui::vec2(10.0, 8.0)),
    )
}

pub fn primary(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    let button = egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
        .fill(ACCENT)
        .min_size(egui::vec2(ui.available_width(), 42.0));
    ui.add_enabled(enabled, button).clicked()
}

pub fn show_error(ui: &mut egui::Ui, error: &Option<String>) {
    if let Some(e) = error {
        ui.label(RichText::new(e).color(Color32::from_rgb(0xc0, 0x39, 0x2b)));
    }
}

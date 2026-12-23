//! Colours, fonts and the handful of widgets egui doesn't already have.

use std::sync::Arc;

use eframe::egui::{
    self, Align, Button, Color32, ComboBox, CornerRadius, CursorIcon, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Layout, Response, RichText, Role, Sense, Stroke, TextStyle, Theme,
    Ui, WidgetInfo, pos2, vec2,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub bad: Color32,
}

const DARK: Palette = Palette {
    background: Color32::from_rgb(0x14, 0x17, 0x1c),
    sidebar: Color32::from_rgb(0x0f, 0x12, 0x16),
    card: Color32::from_rgb(0x1c, 0x20, 0x27),
    control: Color32::from_rgb(0x29, 0x2f, 0x38),
    control_hover: Color32::from_rgb(0x35, 0x3d, 0x48),
    line: Color32::from_rgb(0x2a, 0x30, 0x39),
    text: Color32::from_rgb(0xe8, 0xeb, 0xef),
    weak: Color32::from_rgb(0x9a, 0xa4, 0xb1),
    accent: Color32::PLACEHOLDER,
    on_accent: Color32::PLACEHOLDER,
    bad: Color32::from_rgb(0xff, 0x8a, 0x80),
};

const LIGHT: Palette = Palette {
    background: Color32::from_rgb(0xf5, 0xf6, 0xf8),
    sidebar: Color32::from_rgb(0xea, 0xed, 0xf0),
    card: Color32::from_rgb(0xff, 0xff, 0xff),
    control: Color32::from_rgb(0xe9, 0xec, 0xf0),
    control_hover: Color32::from_rgb(0xdb, 0xe0, 0xe6),
    line: Color32::from_rgb(0xdd, 0xe1, 0xe6),
    text: Color32::from_rgb(0x1b, 0x20, 0x27),
    weak: Color32::from_rgb(0x59, 0x63, 0x70),
    accent: Color32::PLACEHOLDER,
    on_accent: Color32::PLACEHOLDER,
    bad: Color32::from_rgb(0xb3, 0x26, 0x1e),
};

/// (stored value, name, shade for the dark look, shade for the light look)
pub const ACCENTS: &[(&str, &str, Color32, Color32)] = &[
    ("mint", "Mint", rgb(0x4fd1b0), rgb(0x0b7a64)),
    ("blue", "Blue", rgb(0x6cb6ff), rgb(0x1a65b8)),
    ("purple", "Purple", rgb(0xb9a0ff), rgb(0x6b46c9)),
    ("pink", "Pink", rgb(0xff93c4), rgb(0xb52a72)),
    ("red", "Red", rgb(0xff8f85), rgb(0xb83227)),
    ("orange", "Orange", rgb(0xffab5e), rgb(0xa24d06)),
    ("yellow", "Yellow", rgb(0xf2cf4a), rgb(0x7d6000)),
    ("grey", "Grey", rgb(0xc3cbd5), rgb(0x4d5966)),
];
const ON_DARK_ACCENT: Color32 = rgb(0x0a1216);
const ON_LIGHT_ACCENT: Color32 = Color32::WHITE;

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn palette(ui: &Ui) -> Palette {
    let visuals = ui.visuals();
    Palette {
        accent: visuals.selection.bg_fill,
        on_accent: visuals.selection.stroke.color,
        ..if visuals.dark_mode { DARK } else { LIGHT }
    }
}

fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

// Characters in Windows' icon font.
pub const VIDEO: &str = "\u{E714}";
pub const AUDIO: &str = "\u{E8D6}";
pub const DOWNLOAD: &str = "\u{E896}";
pub const SETTINGS: &str = "\u{E713}";

pub fn symbol(character: &str) -> RichText {
    RichText::new(character).family(icons()).size(17.0)
}

pub fn install_fonts(ctx: &egui::Context) {
    // Windows' own interface font; egui's built-in fonts stay as the fallback.
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(bold(), fallback.clone());
    fonts.families.insert(icons(), fallback);
    for (family, file) in [
        (FontFamily::Proportional, "segoeui.ttf"),
        (bold(), "seguisb.ttf"),
        // On Windows 10 and 11.
        (icons(), "segmdl2.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(format!("C:\\Windows\\Fonts\\{file}")) {
            fonts
                .font_data
                .insert(file.into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, file.into());
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply_colours(ctx: &egui::Context, accent: &str) {
    let (_, _, dark, light) = ACCENTS
        .iter()
        .find(|(value, ..)| *value == accent)
        .unwrap_or(&ACCENTS[0]);
    for (theme, p, accent, on_accent) in [
        (Theme::Dark, DARK, *dark, ON_DARK_ACCENT),
        (Theme::Light, LIGHT, *light, ON_LIGHT_ACCENT),
    ] {
        ctx.style_mut_of(theme, |style| {
            style.text_styles.extend([
                (TextStyle::Heading, FontId::new(26.0, bold())),
                (TextStyle::Body, FontId::proportional(15.0)),
                (TextStyle::Button, FontId::proportional(15.0)),
                (TextStyle::Small, FontId::proportional(13.0)),
            ]);
            style.spacing.item_spacing = vec2(8.0, 8.0);
            style.spacing.button_padding = vec2(14.0, 7.0);
            style.spacing.interact_size.y = 32.0;

            let v = &mut style.visuals;
            v.panel_fill = p.background;
            v.window_fill = p.card;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.extreme_bg_color = p.background;
            v.weak_text_color = Some(p.weak);
            v.hyperlink_color = accent;
            v.selection.bg_fill = accent;
            v.selection.stroke = Stroke::new(1.0, on_accent);
            v.interact_cursor = Some(CursorIcon::PointingHand);
            let w = &mut v.widgets;
            for (state, fill, edge) in [
                (&mut w.noninteractive, p.card, p.line),
                (&mut w.inactive, p.control, Color32::TRANSPARENT),
                (&mut w.hovered, p.control_hover, accent),
                (&mut w.active, p.control_hover, accent),
                (&mut w.open, p.control_hover, p.line),
            ] {
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.bg_stroke = Stroke::new(1.0, edge);
                state.fg_stroke = Stroke::new(1.0, p.text);
                state.corner_radius = CornerRadius::same(8);
                state.expansion = 0.0;
            }
        });
    }
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).family(bold())
}

pub fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(ui);
    let inner = Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(12)
        .inner_margin(18)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner;
    ui.add_space(6.0);
    inner
}

/// The one main action on a page.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui);
    ui.add(
        Button::new(strong(text).size(16.0).color(p.on_accent))
            .fill(p.accent)
            .min_size(vec2(150.0, 42.0)),
    )
}

/// A row of buttons where exactly one is chosen. Returns whether the choice changed.
pub fn chips<T, C>(ui: &mut Ui, title: &str, current: &mut T, choices: &[(C, &str)]) -> bool
where
    T: PartialEq<C>,
    C: Copy + Into<T>,
{
    ui.label(strong(title));
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for (value, label) in choices {
            let button = Button::new(*label).selected(current == value);
            if ui.add(button).clicked() && current != value {
                *current = (*value).into();
                changed = true;
            }
        }
    });
    changed
}

/// A row of buttons where any number can be chosen.
pub fn toggles(ui: &mut Ui, title: &str, chosen: &mut Vec<String>, choices: &[(&str, &str)]) {
    ui.label(strong(title));
    ui.horizontal_wrapped(|ui| {
        for (value, label) in choices {
            let position = chosen.iter().position(|c| c == value);
            let button = Button::new(*label).selected(position.is_some());
            if ui.add(button).clicked() {
                match position {
                    Some(position) => drop(chosen.remove(position)),
                    None => chosen.push(value.to_string()),
                }
            }
        }
    });
}

/// A dropdown, for when there are too many choices for `chips`. Returns whether the choice changed.
pub fn dropdown(
    ui: &mut Ui,
    title: &str,
    explanation: &str,
    current: &mut String,
    choices: &[(&str, &str)],
) -> bool {
    let shown = choices
        .iter()
        .find(|(value, _)| current == value)
        .map_or(current.as_str(), |(_, label)| label)
        .to_owned();
    let mut changed = false;
    setting(ui, title, explanation, 210.0, |ui| {
        ComboBox::from_id_salt(title)
            .selected_text(shown)
            .width(210.0)
            .show_ui(ui, |ui| {
                for (value, label) in choices {
                    changed |= ui
                        .selectable_value(current, value.to_string(), *label)
                        .changed();
                }
            })
            .response
            .widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, title));
    });
    changed
}

/// A title and explanation on the left, with its control, `width` wide, on the right.
pub fn setting(
    ui: &mut Ui,
    title: &str,
    explanation: &str,
    width: f32,
    control: impl FnOnce(&mut Ui),
) {
    ui.horizontal_top(|ui| {
        let text_width = (ui.available_width() - width - 25.0).max(120.0);
        let text =
            ui.allocate_ui_with_layout(vec2(text_width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(strong(title));
                ui.add(egui::Label::new(RichText::new(explanation).small().weak()).wrap());
            });
        let size = vec2(ui.available_width(), text.response.rect.height().max(34.0));
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), control);
    });
}

/// A setting whose control is a button. Returns whether it was clicked.
pub fn button_setting(ui: &mut Ui, title: &str, explanation: &str, button: &str) -> bool {
    let mut clicked = false;
    let width = button_width(ui, button);
    setting(ui, title, explanation, width, |ui| {
        clicked = ui.button(button).clicked();
    });
    clicked
}

pub fn button_width(ui: &Ui, text: &str) -> f32 {
    let font = TextStyle::Button.resolve(ui.style());
    let text = ui
        .painter()
        .layout_no_wrap(text.into(), font, Color32::PLACEHOLDER);
    text.size().x + 2.0 * ui.spacing().button_padding.x
}

pub fn switch(ui: &mut Ui, title: &str, explanation: &str, on: &mut bool) {
    setting(ui, title, explanation, 44.0, |ui| {
        let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
        if response.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        response.widget_info(|| WidgetInfo::selected(Role::Switch, true, *on, title));
        let p = palette(ui);
        let position = ui.ctx().animate_bool_responsive(response.id, *on);
        let track = p.control_hover.lerp_to_gamma(p.accent, position);
        let knob = p.text.lerp_to_gamma(p.on_accent, position);
        let edge = if response.has_focus() || response.hovered() {
            Stroke::new(2.0, p.text)
        } else {
            Stroke::NONE
        };
        ui.painter()
            .rect(rect, 12, track, edge, egui::StrokeKind::Outside);
        let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, position);
        ui.painter()
            .circle_filled(pos2(x, rect.center().y), 8.0, knob);
    });
}

/// A thin progress bar. With no known fraction, a block slides along to show it's still working.
pub fn progress(ui: &mut Ui, fraction: Option<f32>) {
    let p = palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    response.widget_info(|| {
        let mut info = WidgetInfo::new(Role::ProgressIndicator);
        info.value = fraction.map(|f| f64::from(f * 100.0));
        info
    });
    let (from, to) = match fraction {
        Some(f) => (0.0, f),
        None => {
            ui.ctx().request_repaint();
            let t = (ui.input(|i| i.time) * 0.7).fract() as f32 * 1.3;
            ((t - 0.3).max(0.0), t.min(1.0))
        }
    };
    let mut bar = rect;
    bar.min.x = rect.left() + rect.width() * from;
    bar.max.x = rect.left() + rect.width() * to;
    ui.painter().rect_filled(rect, 3, p.control);
    ui.painter().rect_filled(bar, 3, p.accent);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The WCAG contrast ratio; 4.5 is the usual minimum for text.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |c: Color32| {
            let [r, g, b, _] = egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (luminance(a), luminance(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_accent_is_readable() {
        for (name, _, dark, light) in ACCENTS {
            for (text, background) in [
                (*dark, DARK.card),
                (ON_DARK_ACCENT, *dark),
                (*light, LIGHT.card),
                (ON_LIGHT_ACCENT, *light),
            ] {
                let ratio = contrast(text, background);
                assert!(ratio >= 4.5, "{name}: {ratio}");
            }
        }
    }
}

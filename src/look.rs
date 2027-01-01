//! Colours, fonts and the handful of widgets egui doesn't already have.

use std::sync::Arc;

use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, CornerRadius, CursorIcon, EventFilter,
    FontData, FontDefinitions, FontFamily, FontId, Frame, Key, Layout, Pos2, Rect, Response,
    RichText, Role, Sense, Stroke, TextStyle, TextureHandle, Theme, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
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
pub const UPDATE: &str = "\u{E895}";

pub fn symbol(character: &str) -> RichText {
    RichText::new(character).family(icons()).size(17.0)
}

/// Draws a symbol on top of something, without taking up any room.
pub fn paint_symbol(ui: &Ui, place: Rect, character: &str, size: f32, colour: Color32) {
    let font = FontId::new(size, icons());
    ui.painter().text(
        place.center(),
        Align2::CENTER_CENTER,
        character,
        font,
        colour,
    );
}

pub fn install_fonts(ctx: &egui::Context) {
    // Windows' own interface font. Every Linux has different ones, so there the app brings its own.
    // egui's built-in fonts stay as the fallback.
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(bold(), fallback.clone());
    fonts.families.insert(icons(), fallback);
    #[cfg(windows)]
    let ours = [
        (FontFamily::Proportional, "segoeui.ttf"),
        (bold(), "seguisb.ttf"),
        // On Windows 10 and 11.
        (icons(), "segmdl2.ttf"),
    ]
    .map(|(family, file)| {
        let font = std::fs::read(format!("C:\\Windows\\Fonts\\{file}"));
        (family, file, font.map(FontData::from_owned).ok())
    });
    #[cfg(not(windows))]
    let ours = [
        (
            FontFamily::Proportional,
            "text",
            include_bytes!("../assets/linux/text.ttf").as_slice(),
        ),
        (
            bold(),
            "strong",
            include_bytes!("../assets/linux/strong.ttf"),
        ),
        (
            icons(),
            "icons",
            include_bytes!("../assets/linux/icons.ttf"),
        ),
    ]
    .map(|(family, name, font)| (family, name, Some(FontData::from_static(font))));
    for (family, file, font) in ours {
        if let Some(font) = font {
            fonts.font_data.insert(file.into(), Arc::new(font));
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

/// The room between two cards, below each other or side by side.
const GAP: f32 = 14.0;
/// From this width on, a page is shown in two columns.
const TWO_COLUMNS: f32 = 1000.0;

pub fn card<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let (inner, _) = card_of_height(ui, 0.0, contents);
    ui.add_space(GAP - ui.spacing().item_spacing.y);
    inner
}

/// A card that is at least `height` high. Also returns how high its contents alone make it.
fn card_of_height<R>(ui: &mut Ui, height: f32, contents: impl FnOnce(&mut Ui) -> R) -> (R, f32) {
    let p = palette(ui);
    let frame = Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(12)
        .inner_margin(if ui.available_width() < 420.0 { 14 } else { 18 });
    let edges = frame.total_margin().sum().y;
    frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let inner = contents(ui);
            let needed = ui.min_rect().height() + edges;
            // `set_min_height` would add this below what's there already.
            let full = Rect::from_min_size(ui.min_rect().min, vec2(0.0, height - edges));
            if height > needed {
                ui.expand_to_include_rect(full);
            }
            (inner, needed)
        })
        .inner
}

/// Leaves `edge` free on the left and right. A frame's margin can't be as wide as a big screen needs.
pub fn with_edges(ui: &mut Ui, edge: f32, contents: impl FnOnce(&mut Ui)) {
    let place = ui.available_rect_before_wrap().shrink2(vec2(edge, 0.0));
    ui.scope_builder(UiBuilder::new().max_rect(place), contents);
}

/// Shows two parts of a page side by side if there's room, and otherwise below each other.
pub fn two_columns<T>(
    ui: &mut Ui,
    state: &mut T,
    left: impl FnOnce(&mut T, &mut Ui),
    right: impl FnOnce(&mut T, &mut Ui),
) {
    if ui.available_width() < TWO_COLUMNS {
        left(state, ui);
        right(state, ui);
        return;
    }
    let [left_place, right_place] = [0, 1].map(|index| cell(ui, 2, index));
    let left = column(ui, left_place, |ui| left(state, ui));
    let right = column(ui, right_place, |ui| right(state, ui));
    ui.allocate_space(vec2(ui.available_width(), left.max(right)));
}

/// Shows something at a place of its own, and returns how high it is.
fn column(ui: &mut Ui, place: Rect, contents: impl FnOnce(&mut Ui)) -> f32 {
    let builder = UiBuilder::new()
        .id_salt(place.left() as i32)
        .max_rect(place);
    let mut ui = ui.new_child(builder);
    contents(&mut ui);
    ui.min_rect().height()
}

/// The place for one of `count` columns.
fn cell(ui: &Ui, count: usize, index: usize) -> Rect {
    let place = ui.available_rect_before_wrap();
    let width = (place.width() - GAP * (count - 1) as f32) / count as f32;
    let left = place.left() + (width + GAP) * index as f32;
    Rect::from_min_size(pos2(left, place.top()), vec2(width, place.height()))
}

/// Shows many cards, in as many columns as fit. Those in one row are equally high. `keys` tell the
/// cards apart, and `contents` gets their position in it and whether they can be seen.
///
/// What's far out of sight isn't drawn, or a long list would make the app slow.
pub fn grid(ui: &mut Ui, keys: &[usize], narrowest: f32, mut contents: impl FnMut(&mut Ui, usize)) {
    let columns = ((ui.available_width() + GAP) / (narrowest + GAP)) as usize;
    let columns = columns.max(1);
    for (row, keys) in keys.chunks(columns).enumerate() {
        let place = ui.available_rect_before_wrap();
        let id = |key: &usize| egui::Id::unique(("height of card", *key));
        // Remembered from the last time each of them was drawn. While the window is being resized
        // that may be a little off, but drawing a long list again and again would be slow.
        let known: Option<Vec<f32>> = keys
            .iter()
            .map(|key| ui.data(|data| data.get_temp(id(key))))
            .collect();
        let highest = |heights: &[f32]| heights.iter().copied().fold(0.0, f32::max);
        let expected = known.map_or(0.0, |heights| highest(&heights));
        let size = |height| vec2(place.width(), height);
        let is_seen =
            expected == 0.0 || ui.is_rect_visible(Rect::from_min_size(place.min, size(expected)));
        let height = if is_seen {
            let mut heights = Vec::new();
            for (index, key) in keys.iter().enumerate() {
                let place = cell(ui, columns, index);
                let mut ui = ui.new_child(UiBuilder::new().id_salt(*key).max_rect(place));
                let least = if columns > 1 { expected } else { 0.0 };
                let ((), height) = card_of_height(&mut ui, least, |ui| {
                    contents(ui, row * columns + index);
                });
                ui.data_mut(|data| data.insert_temp(id(key), height));
                heights.push(height);
            }
            let height = highest(&heights);
            if height != expected && columns > 1 {
                // The others in this row have to become as high.
                ui.ctx().request_repaint();
            }
            height
        } else {
            expected
        };
        ui.allocate_space(size(height));
        ui.add_space(GAP - ui.spacing().item_spacing.y);
    }
}

/// The app's icon, to draw in the app.
pub fn app_icon(ctx: &egui::Context) -> TextureHandle {
    let id = egui::Id::unique("app icon");
    if let Some(icon) = ctx.data(|data| data.get_temp(id)) {
        return icon;
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the icon is a valid PNG");
    let size = [icon.width as usize, icon.height as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
    let icon = ctx.load_texture("icon", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, icon.clone()));
    icon
}

/// A small number in a circle, on top of something.
pub fn badge(ui: &Ui, middle: Pos2, number: usize) {
    let p = palette(ui);
    let text = if number > 99 {
        "99+".to_owned()
    } else {
        number.to_string()
    };
    let font = FontId::new(11.0, bold());
    let text = ui.painter().layout_no_wrap(text, font, p.on_accent);
    // A circle for one digit, and wider for more.
    let size = vec2((text.size().x + 8.0).max(18.0), 18.0);
    let place = Rect::from_center_size(middle, size);
    ui.painter().rect_filled(place, 9, p.accent);
    let corner = Align2::CENTER_CENTER.align_size_within_rect(text.size(), place);
    ui.painter().galley(corner.min, text, p.on_accent);
}

/// Holds the place of something that's on its way, and gently changes its shade meanwhile.
pub fn paint_skeleton(ui: &Ui, place: Rect, corner: u8) {
    if !ui.is_rect_visible(place) {
        return;
    }
    let p = palette(ui);
    // Things further to the right follow a little later, which looks like a wave.
    let wave = ui.input(|i| i.time) * 4.0 - f64::from(place.left()) / 250.0;
    let shade = p
        .control
        .lerp_to_gamma(p.control_hover, wave.sin() as f32 * 0.5 + 0.5);
    ui.painter().rect_filled(place, corner, shade);
    keep_moving(ui);
}

/// Draws the next step of an animation soon. Drawing it as fast as possible would keep the graphics
/// card and the processor busy.
fn keep_moving(ui: &Ui) {
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
}

pub fn skeleton(ui: &mut Ui, size: Vec2, corner: u8) {
    let (place, _) = ui.allocate_exact_size(size, Sense::hover());
    paint_skeleton(ui, place, corner);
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

/// Makes the sidebar smaller or bigger. Its arrows point to where the sidebar's edge goes.
pub fn sidebar_button(ui: &mut Ui, size: Vec2, small: bool, name: &str) -> Response {
    let p = palette(ui);
    // The usual shade can't be seen on the light sidebar.
    let button = Button::new(()).fill(p.control_hover).min_size(size);
    let response = ui.add(button).on_hover_text(name);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let way = if small { 1.0 } else { -1.0 };
    for x in [-3.0, 3.0] {
        let tip = response.rect.center() + vec2(x + way * 2.0, 0.0);
        let arrow = [-4.5, 0.0, 4.5].map(|y: f32| tip + vec2(-way * y.abs(), y));
        ui.painter().line(arrow.to_vec(), Stroke::new(1.5, p.text));
    }
    response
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
    if width > 60.0 && ui.available_width() - width < 200.0 {
        // Too narrow for both. The control goes below, instead of squeezing the text.
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(strong(title));
            ui.label(RichText::new(explanation).small().weak());
            ui.add_space(6.0);
            ui.horizontal(control);
        });
        return;
    }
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

#[derive(Clone, Copy)]
enum Hold {
    Start,
    End,
    /// How far into the part, in seconds.
    Middle(f64),
}

/// How high the bar is.
pub const RANGE_BAR: f32 = 52.0;

/// A bar for choosing a part of something `length` long. The ends can be dragged, and so can the
/// middle, which moves the whole part. `names` are those of the bar, its start and its end.
/// `pictures` from number `tried` on may still be on their way.
pub fn range_bar(
    ui: &mut Ui,
    names: [&str; 3],
    range: &mut (f64, f64),
    length: f64,
    pictures: &[Option<TextureHandle>],
    tried: usize,
    playing: Option<f64>,
) {
    const HANDLE: f32 = 12.0;
    // Tenths of a second would only flicker by on a long video.
    let step = if length <= 600.0 { 0.1 } else { 1.0 };
    let shortest = 0.5_f64.max(step).min(length);
    let round = |time: f64| (time / step).round() * step;

    let size = vec2(ui.available_width(), RANGE_BAR);
    let (rect, bar) = ui.allocate_exact_size(size, Sense::click_and_drag());
    bar.widget_info(|| WidgetInfo::labeled(Role::Group, true, names[0]));
    // The handles are next to the part, not on it, so they never cover each other.
    let track = rect.shrink2(vec2(HANDLE, 0.0));
    let to_x = |time: f64| track.left() + track.width() * (time / length).clamp(0.0, 1.0) as f32;
    let to_time = |x: f32| f64::from((x - track.left()) / track.width()) * length;
    let handles = |range: &(f64, f64)| {
        let (left, right) = (to_x(range.0), to_x(range.1));
        let start = Rect::from_x_y_ranges(left - HANDLE..=left, rect.y_range());
        let end = Rect::from_x_y_ranges(right..=right + HANDLE, rect.y_range());
        [start, end]
    };

    if let Some(pointer) = bar.interact_pointer_pos() {
        let time = to_time(pointer.x);
        // What was taken hold of when the button went down: outside the part it's the nearest
        // end, which comes to the pointer, and inside it's the whole part.
        let hold = if ui.input(|i| i.pointer.primary_pressed()) {
            let hold = match time {
                time if time < range.0 => Hold::Start,
                time if time > range.1 => Hold::End,
                time => Hold::Middle(time - range.0),
            };
            ui.data_mut(|data| data.insert_temp(bar.id, hold));
            Some(hold)
        } else {
            ui.data(|data| data.get_temp(bar.id))
        };
        match hold {
            Some(Hold::Start) => range.0 = round(time).min(range.1 - shortest).max(0.0),
            Some(Hold::End) => range.1 = round(time).max(range.0 + shortest).min(length),
            Some(Hold::Middle(offset)) => {
                let part = range.1 - range.0;
                let start = round((time - offset).clamp(0.0, length - part));
                *range = (start, (start + part).min(length));
            }
            None => {}
        }
    }

    let mut drawn = handles(range);
    for (index, handle) in drawn.iter_mut().enumerate() {
        let id = bar.id.with(index);
        let response = ui
            .interact(handle.expand2(vec2(3.0, 0.0)), id, Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        let mut change = 0.0;
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        if response.has_focus() {
            let arrows = EventFilter {
                horizontal_arrows: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, arrows));
            change += ui.input(|i| {
                i.num_presses(Key::ArrowRight) as f64 - i.num_presses(Key::ArrowLeft) as f64
            });
        }
        let end = if index == 0 {
            &mut range.0
        } else {
            &mut range.1
        };
        let mut time = *end + change;
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let middle = if index == 0 { HANDLE } else { -HANDLE } / 2.0;
            time = round(to_time(pointer.x + middle));
        }
        if time != *end {
            if index == 0 {
                range.0 = time.min(range.1 - shortest).max(0.0);
            } else {
                range.1 = time.max(range.0 + shortest).min(length);
            }
        }
        let value = if index == 0 { range.0 } else { range.1 };
        response.widget_info(|| WidgetInfo::slider(true, value, names[index + 1]));
        if response.has_focus() || response.hovered() || response.dragged() {
            *handle = handle.expand2(vec2(0.0, 3.0));
        }
    }
    let wide = drawn.map(|handle| handle.height() > rect.height());
    drawn = handles(range);
    for (handle, wide) in drawn.iter_mut().zip(wide) {
        if wide {
            *handle = handle.expand2(vec2(0.0, 3.0));
        }
    }

    let p = palette(ui);
    let painter = ui.painter();
    painter.rect_filled(track, 4, p.control);
    let width = track.width() / pictures.len().max(1) as f32;
    for (index, picture) in pictures.iter().enumerate() {
        let left = track.left() + width * index as f32;
        let place = Rect::from_min_size(pos2(left, track.top()), vec2(width, track.height()));
        if picture.is_none() && index >= tried {
            paint_skeleton(ui, place.shrink2(vec2(1.0, 0.0)), 4);
        }
        if let Some(picture) = picture {
            // Cuts off the sides or the top and bottom, instead of squeezing the picture.
            let [w, h] = picture.resolution().map(|side| side as f32);
            let shape = (place.width() / place.height()) / (w / h);
            let shown = vec2(shape.min(1.0), (1.0 / shape).min(1.0));
            let uv = Rect::from_center_size(pos2(0.5, 0.5), shown);
            painter.image(picture.id(), place, uv, Color32::WHITE);
        }
    }
    let [start, end] = drawn;
    let part = Rect::from_x_y_ranges(start.right()..=end.left(), rect.y_range());
    let dim = p.background.gamma_multiply(0.72);
    for outside in [
        track.with_max_x(part.left()),
        track.with_min_x(part.right()),
    ] {
        painter.rect_filled(outside.expand2(vec2(0.5, 0.0)), 0, dim);
    }
    if pictures.iter().all(Option::is_none) {
        painter.rect_filled(part, 0, p.accent.gamma_multiply(0.35));
    }
    painter.hline(part.x_range(), part.top() + 1.0, Stroke::new(2.0, p.accent));
    painter.hline(
        part.x_range(),
        part.bottom() - 1.0,
        Stroke::new(2.0, p.accent),
    );
    for handle in [start, end] {
        painter.rect_filled(handle, 4, p.accent);
        let grip = handle.center().y - 8.0..=handle.center().y + 8.0;
        painter.vline(handle.center().x, grip, Stroke::new(2.0, p.on_accent));
    }
    if let Some(time) = playing {
        let line = Stroke::new(3.0, p.text);
        painter.vline(to_x(time), rect.y_range(), line);
    }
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
            keep_moving(ui);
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

    /// `run` gives up on anything that wants to be drawn again at once, all the time.
    #[test]
    fn a_sliding_bar_does_not_redraw_nonstop() {
        egui_kittest::Harness::new_ui(|ui| progress(ui, None)).run();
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

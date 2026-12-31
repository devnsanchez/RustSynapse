use egui::*;
mod light;
pub use light::{halo, stage};

// The interface accent is independent of the RGB values sent to devices.
pub const BG: Color32 = Color32::from_rgb(17, 20, 25);
pub const RAIL: Color32 = Color32::from_rgb(14, 17, 22);
pub const PANEL: Color32 = Color32::from_rgb(25, 29, 35);
pub const FIELD: Color32 = Color32::from_rgb(36, 42, 50);
pub const LINE: Color32 = Color32::from_rgb(48, 55, 64);
pub const BORDER: Color32 = Color32::from_rgb(72, 83, 96);
pub const FOCUS: Color32 = Color32::from_rgb(200, 229, 255);
pub const TEXT: Color32 = Color32::from_rgb(242, 245, 248);
pub const MUTED: Color32 = Color32::from_rgb(170, 181, 194);
pub const ACCENT: Color32 = Color32::from_rgb(146, 200, 246);
pub const ON_ACCENT: Color32 = Color32::from_rgb(16, 27, 37);
pub const SELECTED: Color32 = Color32::from_rgb(35, 57, 78);
pub const SUCCESS: Color32 = Color32::from_rgb(121, 220, 177);
pub const GOLD: Color32 = Color32::from_rgb(255, 209, 128);
pub const RED: Color32 = Color32::from_rgb(255, 157, 159);

pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("Fonts");
    for (name, file) in [
        ("ui", "segoeui.ttf"),
        ("bold", "seguisb.ttf"),
        ("display", "segoeuib.ttf"),
        ("glyph", "segmdl2.ttf"),
    ] {
        let family = FontFamily::Name(name.into());
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        if let Ok(bytes) = std::fs::read(dir.join(file)) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            fallback.insert(0, name.into());
        }
        fonts.families.insert(
            if name == "ui" {
                FontFamily::Proportional
            } else {
                family
            },
            fallback,
        );
    }
    ctx.set_fonts(fonts);
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_corner_radius = 14.into();
    v.menu_corner_radius = 9.into();
    v.handle_shape = style::HandleShape::Circle;
    v.slider_trailing_fill = true;
    v.faint_bg_color = Color32::from_white_alpha(6);
    for widget in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        widget.corner_radius = 5.into();
        widget.expansion = 0.;
    }
    v.window_stroke = Stroke::new(1_f32, LINE);
    v.extreme_bg_color = BG;
    v.override_text_color = Some(TEXT);
    v.text_cursor.stroke.color = FOCUS;
    v.selection.bg_fill = SELECTED;
    v.selection.stroke = Stroke::new(1_f32, ACCENT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, LINE);
    v.widgets.inactive.weak_bg_fill = FIELD;
    v.widgets.inactive.bg_fill = FIELD;
    v.widgets.inactive.bg_stroke = Stroke::new(1_f32, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.5_f32, ACCENT);
    v.widgets.hovered.weak_bg_fill = LINE;
    v.widgets.hovered.bg_stroke = Stroke::new(1_f32, ACCENT);
    v.widgets.hovered.bg_fill = LINE;
    v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, ACCENT);
    v.widgets.active.weak_bg_fill = SELECTED;
    v.widgets.active.bg_fill = SELECTED;
    v.widgets.active.bg_stroke = Stroke::new(1_f32, ACCENT);
    v.widgets.open.bg_fill = SELECTED;
    v.widgets.open.weak_bg_fill = SELECTED;
    v.widgets.open.bg_stroke = Stroke::new(1_f32, ACCENT);
    v.widgets.open.fg_stroke = Stroke::new(1.5_f32, ACCENT);
    v.hyperlink_color = ACCENT;
    v.widgets.active.fg_stroke = Stroke::new(1.5_f32, ACCENT);
    // Match the native dark title bar even when Windows switches theme.
    ctx.set_theme(Theme::Dark);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(8., 7.);
        s.animation_time = 0.14;
        s.spacing.slider_rail_height = 5.;
        s.spacing.interact_size.y = 28.;
        s.spacing.button_padding = vec2(14., 7.);
        s.spacing.combo_height = 260.;
        s.spacing.text_edit_width = 180.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        s.text_styles.insert(TextStyle::Button, bold(14.));
        s.text_styles.insert(TextStyle::Heading, display(24.));
    });
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}
pub fn glyph(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("glyph".into()))
}
pub fn title(s: impl Into<String>, size: f32) -> RichText {
    if size >= 20. {
        RichText::new(s)
            .font(display(size))
            .extra_letter_spacing(-0.45)
            .color(TEXT)
    } else {
        RichText::new(s).font(bold(size)).color(TEXT)
    }
}
pub fn hint(s: impl Into<String>) -> RichText {
    RichText::new(s).size(14.).color(MUTED)
}
pub fn cap(s: &str) -> RichText {
    RichText::new(s)
        .font(bold(12.))
        .extra_letter_spacing(0.8)
        .color(MUTED)
}
pub fn panel() -> Frame {
    Frame::new()
        .fill(PANEL)
        .corner_radius(14)
        .stroke(Stroke::new(1_f32, Color32::from_rgb(39, 45, 54)))
        .inner_margin(Margin::symmetric(19, 15))
}
pub fn style_slider(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.selection.bg_fill = ACCENT;
    v.widgets.inactive.bg_fill = LINE;
    v.widgets.inactive.fg_stroke = Stroke::new(2_f32, FOCUS);
    v.widgets.hovered.bg_fill = TEXT;
    v.widgets.active.bg_fill = TEXT;
}

pub fn focus_ring(ui: &Ui, response: &Response) {
    focus_ring_on(ui, response, false);
}

fn focus_ring_on(ui: &Ui, response: &Response, bright: bool) {
    if response.has_focus() && !ui.input(|i| i.pointer.any_down()) {
        ui.painter().rect_stroke(
            // Leave the active tab / row marker visible when it also has focus.
            response.rect.shrink(3.),
            6,
            Stroke::new(2_f32, if bright { BG } else { FOCUS }),
            StrokeKind::Inside,
        );
    }
}

pub fn selection(ui: &Ui, response: &Response, active: bool, horizontal: bool) {
    let r = response.rect;
    let heat = hover_amount(response);
    if active || heat > 0. {
        ui.painter().rect_filled(
            r,
            8,
            if active {
                SELECTED.lerp_to_gamma(ACCENT, heat * 0.08)
            } else {
                FIELD.gamma_multiply(heat)
            },
        );
    }
    if active {
        let mark = if horizontal {
            Rect::from_center_size(r.center_bottom() - vec2(0., 1.), vec2(r.width() * 0.42, 2.))
        } else {
            Rect::from_center_size(r.left_center() + vec2(1., 0.), vec2(2., 14.))
        };
        ui.painter().rect_filled(mark, 1, ACCENT);
    }
    focus_ring(ui, response);
}
pub fn hover_amount(response: &Response) -> f32 {
    response
        .ctx
        .animate_bool_responsive(response.id.with("highlight"), response.hovered())
}

pub fn button_finish(ui: &Ui, response: &Response, primary: bool) {
    let heat = hover_amount(response);
    let pressed = response.is_pointer_button_down_on();
    if pressed || heat > 0. {
        let wash = if pressed {
            Color32::from_black_alpha(35)
        } else {
            Color32::from_white_alpha((heat * if primary { 40. } else { 14. }) as u8)
        };
        ui.painter().rect_filled(response.rect, 8, wash);
    }
    focus_ring_on(ui, response, primary);
}
pub fn btn(ui: &mut Ui, label: &str, primary: bool) -> Response {
    let c = if primary { ON_ACCENT } else { TEXT };
    let response = ui.add(
        Button::new(RichText::new(label).font(bold(14.)).color(c))
            .min_size(vec2(0., 36.))
            .fill(if primary { ACCENT } else { FIELD })
            .stroke(Stroke::new(1_f32, if primary { FOCUS } else { LINE }))
            .corner_radius(8),
    );
    button_finish(ui, &response, primary);
    response.on_hover_cursor(CursorIcon::PointingHand)
}
#[cfg(test)]
#[test]
fn window_surfaces_and_focus_follow_the_suite_palette() {
    let ctx = Context::default();
    setup(&ctx);
    assert_eq!(ctx.options(|o| o.theme_preference), ThemePreference::Dark);
    let v = &ctx.global_style().visuals;
    assert_eq!(v.panel_fill, Color32::from_rgb(17, 20, 25));
    assert_eq!(v.window_fill, Color32::from_rgb(25, 29, 35));
    assert_eq!(v.window_stroke.color, LINE);
    assert_eq!(v.widgets.inactive.bg_fill, FIELD);
    assert_eq!(v.widgets.inactive.bg_stroke.color, BORDER);
    assert_eq!(v.text_cursor.stroke.color, FOCUS);
    assert_eq!(v.hyperlink_color, Color32::from_rgb(146, 200, 246));
    assert_eq!(v.selection.bg_fill, SELECTED);
    assert_ne!(ACCENT, SUCCESS);
}

#[cfg(test)]
#[test]
fn navigation_and_primary_button_have_distinct_readable_focus() {
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |color: Color32| {
            let c = Rgba::from(color);
            c.r() * 0.2126 + c.g() * 0.7152 + c.b() * 0.0722
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    for surface in [BG, PANEL, FIELD, LINE, SELECTED] {
        assert!(contrast(FOCUS, surface) >= 3.);
        assert!(contrast(ACCENT, surface) >= 4.5);
        assert!(contrast(MUTED, surface) >= 4.5);
    }
    assert!(contrast(ON_ACCENT, ACCENT) >= 4.5);
    assert_ne!(FOCUS, ACCENT);
}
pub fn choice(ui: &mut Ui, label: &str, selected: bool, width: f32) -> Response {
    let c = if selected { ACCENT } else { TEXT };
    let response = ui.add_sized(
        vec2(width, 36.),
        Button::new(RichText::new(label).color(c).font(bold(14.)))
            .fill(if selected { SELECTED } else { FIELD })
            .corner_radius(8)
            .stroke(Stroke::new(1_f32, if selected { ACCENT } else { LINE })),
    );
    button_finish(ui, &response, false);
    response.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn logo(p: &Painter, r: Rect) {
    let ctx = p.ctx();
    let pixels = (r.width() * ctx.pixels_per_point()).round() as u32;
    let size = [32_u32, 40, 48, 64, 96, 128]
        .into_iter()
        .min_by_key(|s| s.abs_diff(pixels))
        .unwrap();
    let id = Id::new(("rustsynapse-logo", size));
    let texture = ctx
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let icon = crate::icon::data(size);
            let image = ColorImage::from_rgba_unmultiplied([size as usize; 2], &icon.rgba);
            let texture = ctx.load_texture("RustSynapse", image, TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    p.image(texture.id(), r, uv, Color32::WHITE);
}

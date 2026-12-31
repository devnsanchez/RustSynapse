use crate::{Control, Question, preview, theme::*, worker::Scope};
use egui::*;
use rustsynapse::{Device, Effect, Lighting, Reading, Settings};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    #[default]
    Lighting,
    Performance,
    Analog,
    Game,
    SnapTap,
    Advanced,
}

pub fn effect_name(e: Effect) -> &'static str {
    match e {
        Effect::Static => "Fixe",
        Effect::Breathing => "Respiration",
        Effect::Spectrum => "Spectre",
        Effect::Reactive(_) => "Réactif",
        Effect::WaveLeft => "Vague gauche",
        Effect::WaveRight => "Vague droite",
        Effect::Starlight { .. } => "Scintillement",
        Effect::Off => "Éteint",
    }
}

pub fn effect_summary(l: Lighting) -> String {
    let mut name = effect_name(l.effect).to_string();
    if l.effect.uses_color() {
        let [r, g, b] = l.rgb;
        name.push_str(&format!("  #{r:02X}{g:02X}{b:02X}"));
    }
    match l.effect {
        Effect::Starlight {
            secondary: [r, g, b],
            speed,
        } => name.push_str(&format!(" + #{r:02X}{g:02X}{b:02X} · vitesse {speed}/3")),
        Effect::Reactive(speed) => name.push_str(&format!(" · vitesse {speed}/4")),
        _ => {}
    }
    format!("{name} · {} %", l.brightness)
}

pub fn color_controls(ui: &mut Ui, l: &mut Lighting) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 11.;
        for rgb in [
            [69, 232, 103],
            [53, 219, 179],
            [60, 189, 255],
            [117, 127, 255],
            [183, 124, 255],
            [255, 103, 179],
            [255, 97, 86],
            [255, 177, 70],
            [248, 248, 255],
        ] {
            let (r, resp) = ui.allocate_exact_size(vec2(27., 30.), Sense::click());
            let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            let selected = l.rgb == rgb;
            let name = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
            resp.widget_info(|| {
                WidgetInfo::selected(WidgetType::RadioButton, true, selected, name.as_str())
            });
            let heat = hover_amount(&resp);
            ui.painter().circle_filled(r.center(), 10.5 + heat, c);
            if selected || resp.hovered() || resp.has_focus() {
                ui.painter().circle_stroke(
                    r.center(),
                    14.,
                    Stroke::new(
                        1.5_f32,
                        if resp.has_focus() {
                            FOCUS
                        } else if selected {
                            TEXT
                        } else {
                            MUTED
                        },
                    ),
                );
            }
            if selected {
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "\u{E73E}",
                    glyph(12.),
                    ON_ACCENT,
                );
            }
            if resp
                .on_hover_text(name)
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                l.rgb = rgb;
            }
        }
        ui.add_space(4.);
        ui.separator();
        ui.color_edit_button_srgb(&mut l.rgb)
            .on_hover_text("Personnaliser la couleur");
        let [r, g, b] = l.rgb;
        ui.label(
            RichText::new(format!("#{r:02X}{g:02X}{b:02X}"))
                .monospace()
                .size(14.),
        );
    });
}

fn slider(ui: &mut Ui, value: &mut u16, min: u16, max: u16, step: u16, unit: &str) {
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 111.).max(60.);
        ui.spacing_mut().slider_width = w;
        ui.scope(|ui| {
            style_slider(ui);
            ui.add(
                Slider::new(value, min..=max)
                    .step_by(f64::from(step))
                    .show_value(false)
                    .trailing_fill(true),
            );
        });
        ui.add(
            DragValue::new(value)
                .range(min..=max)
                .speed(f32::from(step))
                .suffix(unit),
        );
        *value = ((*value + step / 2) / step * step).clamp(min, max);
    });
}

pub fn effects(ui: &mut Ui, l: &mut Lighting, d: Device, dock: bool) {
    ComboBox::from_id_salt(("effect", d as u8, dock))
        .width(207.)
        .selected_text(effect_name(l.effect))
        .show_ui(ui, |ui| {
            for e in [
                Effect::Static,
                Effect::Breathing,
                Effect::Spectrum,
                Effect::Off,
                Effect::Reactive(2),
                Effect::WaveLeft,
                Effect::WaveRight,
                Effect::Starlight {
                    speed: 2,
                    secondary: [91, 138, 255],
                },
            ] {
                if !e.supported(d) || (dock && !rustsynapse::hardware::dock_effect_supported(e)) {
                    continue;
                }
                let selected = std::mem::discriminant(&l.effect) == std::mem::discriminant(&e);
                if ui.selectable_label(selected, effect_name(e)).clicked() && !selected {
                    l.effect = e;
                }
            }
        });
}

pub fn light_controls(ui: &mut Ui, d: Device, l: &mut Lighting, dock: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.label(cap("EFFET"));
        effects(ui, l, d, dock);
        ui.add_space(9.);
        ui.label(hint(match l.effect {
            Effect::Static => "Une couleur constante.",
            Effect::Breathing => "La couleur apparaît et s’estompe en boucle.",
            Effect::Spectrum => "Les couleurs défilent automatiquement.",
            Effect::Off => "L’éclairage reste éteint.",
            Effect::Starlight { .. } => "Deux couleurs scintillent sur les touches.",
            Effect::Reactive(_) => "Une impulsion à chaque appui.",
            Effect::WaveLeft | Effect::WaveRight => "Une vague de couleurs traverse le clavier.",
        }));
    });
    ui.add_space(7.);
    if l.effect.uses_color() {
        color_controls(ui, l);
    }
    match &mut l.effect {
        Effect::Static | Effect::Breathing => {}
        Effect::Reactive(speed) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(cap("VITESSE"));
                ui.add(Slider::new(speed, 1..=4));
                ui.label(hint(if d == Device::Keyboard {
                    "Réagit à la frappe."
                } else {
                    "Réagit au clic."
                }));
            });
        }
        Effect::Starlight { secondary, speed } => {
            ui.horizontal_wrapped(|ui| {
                ui.label(cap("SECONDE COULEUR"));
                ui.color_edit_button_srgb(secondary);
                let [r, g, b] = *secondary;
                ui.monospace(format!("#{r:02X}{g:02X}{b:02X}"));
                ui.add_space(12.);
                ui.label(cap("VITESSE"));
                ui.add(Slider::new(speed, 1..=3));
            });
        }
        Effect::Spectrum | Effect::WaveLeft | Effect::WaveRight => {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
            let bar = Rect::from_center_size(r.center(), vec2(r.width(), 6.));
            for i in 0..180 {
                let t = i as f32 / 180.;
                let c = Color32::from(epaint::Hsva::new(t, 0.78, 1., 1.));
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        bar.min + vec2(t * bar.width(), 0.),
                        vec2(bar.width() / 180. + 0.7, bar.height()),
                    ),
                    0,
                    c,
                );
            }
        }
        Effect::Off => {
            ui.add_sized(
                vec2(ui.available_width(), 30.),
                Label::new(hint("L’éclairage sera désactivé.")),
            );
        }
    }
    ui.add_space(7.);
    ui.label(cap("LUMINOSITÉ"));
    let mut brightness = u16::from(l.brightness);
    ui.add_enabled_ui(l.effect != Effect::Off, |ui| {
        slider(ui, &mut brightness, 0, 100, 1, " %")
    });
    l.brightness = brightness as u8;
}

fn perf_controls(ui: &mut Ui, s: &mut Settings) {
    ui.horizontal_wrapped(|ui| {
        ui.label(title(
            if s.dpi_y.is_some() {
                "Sensibilité · X"
            } else {
                "Sensibilité"
            },
            16.,
        ));
        let mut separate = s.dpi_y.is_some();
        if ui.checkbox(&mut separate, "Séparer X et Y").changed() {
            s.dpi_y = separate.then_some(s.dpi);
        }
    });
    let gap = ui.spacing().item_spacing.x;
    let w = ((ui.available_width() - 4. * gap) / 5.).floor().max(64.);
    ui.horizontal_wrapped(|ui| {
        for dpi in [400, 800, 1600, 3200, 6400] {
            if choice(ui, &dpi.to_string(), s.dpi == dpi, w).clicked() {
                s.dpi = dpi;
            }
        }
    });
    slider(ui, &mut s.dpi, 100, 20_000, 50, " DPI");
    if let Some(y) = &mut s.dpi_y {
        ui.label(title("Sensibilité · Y", 16.));
        slider(ui, y, 100, 20_000, 50, " DPI");
    }
    ui.add_space(4.);
    ui.label(title("Fréquence d’interrogation", 16.));
    let w = ((ui.available_width() - 2. * gap) / 3.).floor().max(88.);
    ui.horizontal_wrapped(|ui| {
        for hz in [125, 500, 1000] {
            if choice(ui, &format!("{hz} Hz"), s.hz == hz, w).clicked() {
                s.hz = hz;
            }
        }
    });
}

fn performance(dpi: Option<u16>, y: Option<u16>, hz: Option<u16>) -> String {
    let axes = match (dpi, y) {
        (Some(x), Some(y)) if x != y => format!("{x} × {y} DPI"),
        (Some(x), _) => format!("{x} DPI"),
        _ => "DPI non lus".into(),
    };
    match hz {
        Some(rate) => format!("{axes}  ·  {rate} Hz"),
        None => format!("{axes}  ·  fréquence non lue"),
    }
}

// Never infer a successful write from a local edit or an incomplete USB response.
fn comparison(draft: &Settings, read: Option<&Reading>) -> (&'static str, Color32) {
    let Some(read) = read else {
        return ("Souris indisponible", MUTED);
    };
    let (Some(x), Some(y), Some(hz)) = (read.dpi, read.dpi_y, read.hz) else {
        return ("Lecture USB incomplète", GOLD);
    };
    match ((x, y) != (draft.dpi, draft.y()), hz != draft.hz) {
        (true, true) => ("DPI et fréquence différents", GOLD),
        (true, false) => ("DPI différents", GOLD),
        (false, true) => ("Fréquence différente", GOLD),
        (false, false) => ("Brouillon identique à la lecture USB", SUCCESS),
    }
}

impl Control {
    fn mouse_performance(&mut self, ui: &mut Ui) {
        let d = Device::Mouse;
        let wide = ui.available_width() >= 1000.;
        let photo_width = (ui.available_width() * 0.39).min(510.).floor();
        // The viewport is fixed while the cursor moves with the scroll offset.
        // Reserve space for the tabs, summary and actions independently of it.
        let photo_height = (ui.clip_rect().height() - 248.).clamp(185., 425.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = if wide { 32. } else { 16. };
            ui.vertical(|ui| {
                ui.set_width(photo_width);
                ui.label(title(self.device_name(d), if wide { 25. } else { 20. }));
                let mut status = match self.reading(d) {
                    Some(info) if d.wired(info.pid) => "USB filaire".to_owned(),
                    Some(_) => "Sans fil 2,4 GHz".to_owned(),
                    None if self.waiting => "Recherche en cours…".to_owned(),
                    None => "Indisponible · branche ou réveille la souris".to_owned(),
                };
                if let Some(info) = self.reading(d) {
                    if let Some(battery) = info.battery {
                        status.push_str(&format!("  ·  {battery} %"));
                        if info.charging == Some(true) && battery < 100 {
                            status.push_str("  ·  En charge");
                        }
                    }
                    if let Some(level) = info.brightness {
                        status.push_str(&format!("  ·  LED {level} %"));
                    }
                }
                ui.label(hint(status));
                if let Some(pid) = self.photo_pid(Some(d)) {
                    let (r, _) = ui.allocate_exact_size(vec2(photo_width, photo_height), Sense::hover());
                    preview::render(ui, r, pid, self.config.current().settings(d).lighting);
                } else {
                    ui.label(hint("Après connexion, clique sur Actualiser."));
                }
            });
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8., if wide { 8. } else { 4. });
                if !wide {
                    ui.spacing_mut().interact_size.y = 22.;
                }
                perf_controls(ui, &mut self.config.current_mut().devices[d as usize]);
                ui.separator();

                // Profiles can move after a deletion. Never compare with a
                // different device profile just because it has the same index.
                let profile = self.config.current();
                let local = self.saved.profiles.iter()
                    .find(|p| p.name.trim().eq_ignore_ascii_case(profile.name.trim()));
                let values = |s: Settings| performance(Some(s.dpi), s.dpi_y, Some(s.hz));
                let observed = self.reading(d);
                let last = observed
                    .map(|r| performance(r.dpi.filter(|_| r.dpi_y.is_some()), r.dpi_y, r.hz))
                    .unwrap_or_else(|| "Indisponible".to_string());
                let draft = profile.settings(d);
                let rows = [
                    ("Brouillon", values(draft)),
                    ("Profil local", local.map(|p| values(p.settings(d))).unwrap_or_else(|| "Aucun profil de ce nom".into())),
                    ("Dernière lecture USB", last),
                ];
                for (i,(label,value)) in rows.into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        let label = ui.label(hint(label));
                        if i==1 {
                            label.on_hover_text("Profil chargé ou enregistré sur ce PC. À la première utilisation, valeurs initiales du profil.");
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(if i==0 {title(value,14.).color(ACCENT)} else {RichText::new(value)});
                        });
                    });
                }
                let (message, color) = comparison(&draft, observed);
                ui.add_space(if wide { 8. } else { 3. });
                ui.horizontal(|ui| {
                    let (mark, _) = ui.allocate_exact_size(Vec2::splat(15.), Sense::hover());
                    ui.painter().circle_filled(mark.center(), 7., color.gamma_multiply(0.14));
                    ui.painter().circle_filled(mark.center(), 3.5, color);
                    ui.label(title(message, 14.).color(color));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled(!self.waiting, Link::new("Actualiser"))
                            .on_hover_text("Relire les appareils sans modifier le brouillon")
                            .clicked()
                        {
                            self.notice = None;
                            self.waiting = self.send(crate::worker::Job::Scan);
                        }
                    });
                });
            });
        });
    }

    fn summary(&self, ui: &mut Ui, d: Device) {
        let height = (ui.clip_rect().height() - 318.).clamp(124., 195.);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let row = |y: f32| r.top() + y * height / 195.;
        let p = ui.painter();
        p.rect(r, 14, PANEL, Stroke::new(1_f32, LINE), StrokeKind::Inside);
        let right = Rect::from_min_max(
            pos2(
                (r.left() + 318.).max(r.left() + r.width() * 0.49),
                r.top() + 3.,
            ),
            r.max - vec2(8., 3.),
        );
        if let Some(pid) = self.photo_pid(Some(d)) {
            preview::render(ui, right, pid, self.config.current().settings(d).lighting);
        }
        let left = r.left() + 24.;
        let text = |y: f32, txt: &str, font: FontId, color: Color32| {
            p.text(pos2(left, row(y)), Align2::LEFT_CENTER, txt, font, color);
        };
        let reading = self.reading(d);
        let online = reading.is_some();
        let status = match reading {
            Some(info) if d.wired(info.pid) => "USB FILAIRE",
            Some(_) => "SANS FIL  2,4 GHz",
            None if self.waiting => "RECHERCHE…",
            None => "INDISPONIBLE",
        };
        let c = if online { SUCCESS } else { MUTED };
        p.circle_filled(pos2(left + 4., row(31.)), 3.8, c);
        p.text(
            pos2(left + 16., row(31.)),
            Align2::LEFT_CENTER,
            status,
            bold(12.5),
            c,
        );
        text(
            66.,
            self.device_name(d),
            display(if height < 160. { 21. } else { 26. }),
            TEXT,
        );
        if let Some(info) = reading {
            if info.battery.is_some() {
                let battery = info
                    .battery
                    .map(|b| format!("{b} %"))
                    .unwrap_or_else(|| "—".into());
                let charge = if info.charging == Some(true) && info.battery != Some(100) {
                    "   ·   En charge"
                } else {
                    ""
                };
                let br = Rect::from_min_size(pos2(left, row(104.) - 6.), vec2(24., 12.));
                p.rect_stroke(br, 2, Stroke::new(1_f32, MUTED), StrokeKind::Inside);
                p.rect_filled(
                    Rect::from_center_size(br.right_center() + vec2(1., 0.), vec2(2., 5.)),
                    1,
                    MUTED,
                );
                if let Some(b) = info.battery {
                    p.rect_filled(
                        Rect::from_min_size(br.min + vec2(2., 2.), vec2(f32::from(b) * 0.20, 8.)),
                        1,
                        if b < 15 { GOLD } else { SUCCESS },
                    );
                }
                p.text(
                    pos2(left + 36., row(104.)),
                    Align2::LEFT_CENTER,
                    format!("{battery}{charge}"),
                    bold(15.),
                    TEXT,
                );
            } else {
                text(
                    104.,
                    if info.pid == 0x02a6 {
                        "Optique analogique    /    Format complet"
                    } else {
                        "Connexion par câble"
                    },
                    bold(15.),
                    MUTED,
                );
            }
            let mut stats = Vec::new();
            if let Some(dpi) = info.dpi {
                if let Some(y) = info.dpi_y.filter(|&y| y != dpi) {
                    stats.push(format!("{dpi} × {y} DPI"));
                } else {
                    stats.push(format!("{dpi} DPI"));
                }
            }
            if let Some(hz) = info.hz {
                stats.push(format!("{hz} Hz"));
            }
            if let Some(v) = info.brightness
                && info.dpi_y == info.dpi
            {
                stats.push(format!("LED {v} %"));
            }
            if d == Device::Keyboard
                && let Some(e) = info.effect
            {
                stats.push(effect_name(e).into());
            }
            text(151., &stats.join("    /    "), bold(15.), MUTED);
        } else {
            text(
                111.,
                "Branche ou réveille le périphérique,",
                FontId::proportional(15.),
                MUTED,
            );
            text(
                134.,
                "puis clique sur Actualiser.",
                FontId::proportional(15.),
                MUTED,
            );
        }
    }

    pub fn device_page(&mut self, ui: &mut Ui, d: Device) {
        if d == Device::Mouse && self.section == Section::Performance && self.measurement.visible()
        {
            self.measurement_page(ui);
            return;
        }
        let huntsman = self.reading(d).is_some_and(|r| r.pid == 0x02a6);
        use Section::*;
        if (!huntsman && matches!(self.section, Analog | Game | SnapTap))
            || (d != Device::Mouse && self.section == Performance)
        {
            self.section = Lighting;
        }
        if matches!(self.section, Analog | Game | SnapTap) {
            ui.label(title(
                if self.section == Analog {
                    "Huntsman V3 Pro    /    Activation et Rapid Trigger"
                } else if self.section == Game {
                    "Huntsman V3 Pro    /    Commandes de jeu"
                } else {
                    "Huntsman V3 Pro    /    Snap Tap"
                },
                19.,
            ));
        } else if self.section != Performance {
            self.summary(ui, d);
        }
        if let Some(s) = &self.state {
            match &s.devices[d as usize] {
                Err(e) => {
                    ui.colored_label(RED, e);
                }
                Ok(Some(r)) => {
                    for warning in &r.warnings {
                        ui.colored_label(GOLD, warning);
                    }
                }
                Ok(None) => {}
            }
        }
        ui.add_space(4.);
        ui.horizontal(|ui| {
            for (section, name, width) in [
                (Lighting, "Éclairage", 94.),
                (Performance, "Performances", 128.),
                (Analog, "Rapid Trigger", 124.),
                (SnapTap, "Snap Tap", 90.),
                (Game, "Jeu", 52.),
                (Advanced, "Avancé", 78.),
            ] {
                if (d != Device::Mouse && section == Performance)
                    || (!huntsman && matches!(section, Analog | Game | SnapTap))
                {
                    continue;
                }
                let active = self.section == section;
                let (r, resp) = ui.allocate_exact_size(vec2(width, 40.), Sense::click());
                resp.widget_info(|| {
                    WidgetInfo::selected(WidgetType::SelectableLabel, true, active, name)
                });
                selection(ui, &resp, active, true);
                let color = if active || resp.hovered() {
                    TEXT
                } else {
                    MUTED
                };
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    name,
                    if active {
                        bold(14.)
                    } else {
                        FontId::proportional(14.)
                    },
                    color,
                );
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.section = section;
                }
            }
            if ui
                .link(hint("Affectations"))
                .on_hover_text("Configurer les affectations")
                .clicked()
            {
                self.map_ui.select_device(d);
                self.page = crate::Page::Assignments;
            }
            if d == Device::Keyboard && ui.link(hint("Studio")).clicked() {
                self.page = crate::Page::Studio;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !matches!(self.section, Analog | Game | SnapTap)
                    && self.reading(d).is_some()
                    && ui.link(hint("Reprendre les valeurs lues")).clicked()
                    && let Some(reading) = self.reading(d).cloned()
                {
                    let s = &mut self.config.current_mut().devices[d as usize];
                    if self.section == Advanced {
                        s.import_advanced(&reading);
                    } else if self.section == Performance {
                        s.import_performance(&reading);
                    } else {
                        let before = *s;
                        self.config.current_mut().import(d, &reading);
                        let s = &mut self.config.current_mut().devices[d as usize];
                        *s = Settings {
                            lighting: s.lighting,
                            ..before
                        };
                    }
                    self.notice = Some(Ok("Valeurs disponibles reprises dans le profil.".into()));
                }
            });
        });
        ui.add_space(3.);
        if matches!(self.section, Analog | Game) {
            self.analog_page(ui);
            return;
        }
        if self.section == SnapTap {
            self.snaptap_page(ui);
            return;
        }
        let perf = self.section == Performance;
        let advanced = self.section == Advanced;
        let live = self.reading(d).map(|r| r.advanced);
        let sensor = self
            .reading(d)
            .filter(|_| advanced)
            .and_then(|r| r.sensor.clone());
        panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut can_apply = true;
            if perf {
                self.mouse_performance(ui);
            } else {
                let s = &mut self.config.current_mut().devices[d as usize];
                if advanced {
                    can_apply = crate::advanced::controls(ui, d, s, live, sensor.as_deref());
                } else {
                    light_controls(ui, d, &mut s.lighting, false);
                }
            }
            if !perf {
                ui.add_space(7.);
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if d == Device::Mouse && (perf || advanced)
                    && ui.link("Mesurer sur le tapis")
                        .on_hover_text("Mesurer les DPI ou comparer le suivi à plat et sur cales, sans modifier la souris.")
                        .clicked()
                    && let Err(e) = self.start_measurement("x", 100)
                {
                    self.notice = Some(Err(e));
                }
                if !perf
                    && !advanced
                    && ui
                        .add_enabled_ui(
                            self.config
                                .current()
                                .settings(d)
                                .lighting
                                .effect
                                .supported(Device::Mouse),
                            |ui| ui.link(hint("Copier sur clavier et souris")),
                        )
                        .inner
                        .on_disabled_hover_text("Cet effet est réservé au clavier.")
                        .on_hover_text(
                            "Copier l’éclairage dans les deux réglages du profil, sans envoi USB",
                        )
                        .clicked()
                {
                    let l = self.config.current().settings(d).lighting;
                    self.config
                        .current_mut()
                        .devices
                        .iter_mut()
                        .for_each(|s| s.lighting = l);
                    self.notice = Some(Ok("Éclairage copié dans le profil. Clique sur Appliquer \
                        au clavier et à la souris pour l’envoyer."
                        .into()));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(
                        can_apply && !self.waiting && !self.synapse() && self.reading(d).is_some(),
                        |ui| {
                            let label = if perf { "Appliquer à la souris" } else { "Appliquer" };
                            if btn(ui, label, true)
                                .on_disabled_hover_text(if self.synapse() {
                                    "Ferme Razer Synapse avant l’envoi."
                                } else if self.waiting {
                                    "Attends la fin de la lecture USB."
                                } else {
                                    "Vérifie les réglages et la connexion de l’appareil."
                                })
                                .clicked()
                            {
                                self.dialog = Some(Question::Write(if advanced {
                                    Scope::Advanced(d)
                                } else if perf {
                                    Scope::Performance
                                } else {
                                    Scope::Lights(d)
                                }));
                            }
                        },
                    );
                    if perf {
                        if btn(ui, "Enregistrer le profil", false)
                            .on_hover_text("Enregistrer les profils et les macros sur ce PC   Ctrl+S")
                            .clicked()
                        {
                            self.save_local();
                        }
                        if self.config != self.saved {
                            ui.colored_label(GOLD, "Modifications non enregistrées");
                        }
                    }
                    if !perf && !advanced {
                        ui.add_enabled_ui(
                            !self.waiting && Device::ALL.iter().all(|&d| self.reading(d).is_some()),
                            |ui| {
                                if ui
                                    .link(hint("Envoyer aux deux appareils"))
                                    .on_hover_text(
                                        "Envoyer à chaque appareil son éclairage du profil",
                                    )
                                    .clicked()
                                {
                                    self.dialog = Some(Question::Write(Scope::BothLights));
                                }
                            },
                        );
                    }
                });
            });
        });
    }
}

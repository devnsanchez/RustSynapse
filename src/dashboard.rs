//! Device overview and a common lighting preset, isolated from DPI and profile links.
use crate::{Control, Page, Question, devices, profiles::Profile, theme::*, worker::Scope};
use crate::{preview, product};
use egui::*;
use rustsynapse::{Device, Effect, Lighting, Reading, hardware};

pub struct Sync {
    pub selected: [bool; 3],
    pub lighting: Lighting,
}

impl Default for Sync {
    fn default() -> Self {
        Self {
            selected: [true; 3],
            lighting: Lighting {
                effect: Effect::Static,
                rgb: [69, 232, 103],
                brightness: 70,
            },
        }
    }
}

impl Sync {
    pub fn live_preset(&mut self, state: &crate::Snapshot) {
        let mut values = [
            state.get(Device::Mouse),
            state.get(Device::Keyboard),
            state.dock(),
        ]
        .into_iter()
        .flatten();
        if let Some(first) = values.next()
            && let (Some(effect), Some(brightness)) = (first.effect, first.brightness)
            && hardware::dock_effect_supported(effect)
            && effect.supported(Device::Mouse)
            && (!effect.uses_color() || first.rgb.is_some())
            && values.all(|r| {
                r.effect == Some(effect)
                    && r.brightness == Some(brightness)
                    && (!effect.uses_color() || r.rgb == first.rgb)
            })
        {
            self.lighting = Lighting {
                effect,
                brightness,
                rgb: first.rgb.unwrap_or(self.lighting.rgb),
            };
        }
    }

    pub fn copy_to(&self, p: &mut Profile, mask: [bool; 3]) {
        for (s, selected) in p.devices.iter_mut().zip(mask) {
            if selected {
                s.lighting = self.lighting;
            }
        }
        if mask[2] {
            p.dock = self.lighting;
        }
    }
}

fn target(pid: u16) -> Option<Page> {
    match pid {
        0x7c | 0x7d => Some(Page::Device(Device::Mouse)),
        0x290 | 0x292 | 0x2a6 => Some(Page::Device(Device::Keyboard)),
        0x7e => Some(Page::Dock),
        _ => None,
    }
}

fn status(r: &Reading) -> String {
    let mut info = vec![];
    if let Some(x) = r.dpi {
        info.push(match r.dpi_y {
            Some(y) if y != x => format!("{x} × {y} DPI"),
            _ => format!("{x} DPI"),
        });
    }
    if let Some(hz) = r.hz {
        info.push(format!("{hz} Hz"));
    }
    if let Some(e) = r.effect {
        info.push(devices::effect_name(e).to_owned());
    }
    if let Some(b) = r.brightness {
        info.push(format!("{b} %"));
    }
    if info.is_empty() {
        "Valeurs non disponibles".into()
    } else {
        info.join("   ·   ")
    }
}

fn tile_line(p: &Painter, at: Pos2, width: f32, text: &str, font: FontId, color: Color32) {
    let mut job = text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = text::TextWrapping::truncate_at_width(width.max(1.));
    let line = p.layout_job(job);
    p.galley(at - vec2(0., line.size().y / 2.), line, color);
}

fn shortcut(ui: &mut Ui, width: f32, compact: bool, icon: &str, label: &str, note: &str) -> bool {
    let height = if compact { 36. } else { 68. };
    let (r, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let p = ui.painter();
    let heat = hover_amount(&response);
    p.rect_filled(r, 10, PANEL.lerp_to_gamma(FIELD, heat));
    p.rect_stroke(
        r,
        10,
        Stroke::new(1_f32, LINE.lerp_to_gamma(ACCENT, heat)),
        StrokeKind::Inside,
    );
    let icon_pos = r.left_center() + vec2(if compact { 24. } else { 36. }, 0.);
    if !compact {
        p.circle_filled(icon_pos, 18., SELECTED);
    }
    p.text(icon_pos, Align2::CENTER_CENTER, icon, glyph(17.), ACCENT);
    p.text(
        r.left_center()
            + if compact {
                vec2(45., 0.)
            } else {
                vec2(68., -11.)
            },
        Align2::LEFT_CENTER,
        label,
        bold(if compact { 14. } else { 16. }),
        TEXT.lerp_to_gamma(ACCENT, heat),
    );
    if !compact {
        tile_line(
            p,
            r.left_center() + vec2(68., 12.),
            width - 113.,
            note,
            FontId::proportional(14.),
            MUTED,
        );
    }
    p.text(
        r.right_center() - vec2(24., 0.),
        Align2::CENTER_CENTER,
        "\u{E76C}",
        glyph(14.),
        ACCENT,
    );
    focus_ring(ui, &response);
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if compact {
        response.on_hover_text(note)
    } else {
        response
    }
    .clicked()
}

fn observed_light(r: &Reading) -> Option<Lighting> {
    let effect = r.effect?;
    Some(Lighting {
        effect,
        rgb: if effect.uses_color() { r.rgb? } else { [0; 3] },
        brightness: if effect == Effect::Off {
            0
        } else {
            r.brightness?
        },
    })
}

fn tile(ui: &mut Ui, item: &hardware::Detected, reading: Option<&Reading>, width: f32) -> bool {
    let screen = ui.ctx().content_rect().height();
    let height = (screen - 504.).clamp(if screen < 670. { 208. } else { 234. }, 340.);
    let (r, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let heat = if resp.has_focus() {
        1.
    } else {
        hover_amount(&resp)
    };
    let p = ui.painter().with_clip_rect(r);
    let light = reading.and_then(observed_light);
    let tint = light
        .map(|l| preview::led(l).lerp_to_gamma(ACCENT, 0.26))
        .unwrap_or(ACCENT);
    p.rect(
        r,
        15,
        PANEL.lerp_to_gamma(FIELD, 0.35 * heat),
        Stroke::new(1_f32, LINE.lerp_to_gamma(ACCENT, heat)),
        StrokeKind::Inside,
    );
    let visual = Rect::from_min_max(r.min + vec2(1., 32.), r.max - vec2(1., 70.));
    stage(&p, visual, tint, heat);
    let inset_y = if item.pid == 0x7e {
        visual.height() * 0.145
    } else {
        8.
    };
    let product = visual
        .shrink2(vec2(19., inset_y))
        .translate(vec2(0., -3. * heat));
    let image = match light {
        Some(light) => preview::draw_product(&p, product, item.pid, light),
        None => product::photo(&p, product, item.pid),
    };
    if !image.is_positive() {
        p.text(
            visual.center(),
            Align2::CENTER_CENTER,
            format!("1532 · {:04X}", item.pid),
            bold(20.),
            MUTED,
        );
    }
    let live = reading.is_some();
    let sleeping = !live && item.supported && item.pid == 0x007d && item.count == 1;
    let color = if live { SUCCESS } else { GOLD };
    let connection = match (item.pid, live) {
        (0x007d | 0x0290, true) => "HyperSpeed  2,4 GHz",
        (_, false) if sleeping => "Récepteur connecté",
        (_, true) => "USB",
        (_, false) if !item.supported => "Détection seule",
        _ => "Indisponible",
    };
    let dot = r.min + vec2(21., 22.);
    p.circle_filled(dot, 7., color.gamma_multiply(0.12));
    p.circle_filled(dot, 3.4, color);
    let mut label_end = r.right() - 15.;
    let mut description = connection.to_owned();
    if let Some(b) = reading.and_then(|r| r.battery).filter(|b| *b <= 100) {
        let br = Rect::from_min_size(r.right_top() + vec2(-39., 16.), vec2(20., 11.));
        p.rect_stroke(br, 2, Stroke::new(1_f32, MUTED), StrokeKind::Inside);
        p.rect_filled(
            Rect::from_center_size(br.right_center() + vec2(1., 0.), vec2(2., 5.)),
            1,
            MUTED,
        );
        p.rect_filled(
            Rect::from_min_size(br.min + vec2(2., 2.), vec2(b as f32 * 0.16, 7.)),
            1,
            if b < 15 { GOLD } else { SUCCESS },
        );
        let prefix = if reading.and_then(|r| r.charging) == Some(true) {
            "Charge · "
        } else {
            ""
        };
        description.push_str(&format!(" · {prefix}{b} %"));
        let battery = p.text(
            br.left_center() - vec2(7., 0.),
            Align2::RIGHT_CENTER,
            format!("{prefix}{b} %"),
            bold(13.),
            TEXT,
        );
        label_end = battery.left() - 9.;
    }
    let label_width = label_end - r.left() - 32.;
    let short = if label_width < 138. && matches!(item.pid, 0x007d | 0x0290) && live {
        "2,4 GHz"
    } else {
        connection
    };
    if label_width > 30. {
        tile_line(
            &p,
            r.min + vec2(32., 22.),
            label_width,
            short,
            bold(13.),
            MUTED,
        );
    }
    let base = r.left_bottom() + vec2(19., -56.);
    let title = if item.count == 1 {
        item.name.clone()
    } else {
        format!("{} × {}", item.name, item.count)
    };
    // Reserve room for the chevron even with a long model or a large glyph.
    tile_line(
        &p,
        base,
        width - 72.,
        &title,
        display(if width < 330. { 17. } else { 20. }),
        TEXT,
    );
    let detail = reading.map(status).unwrap_or_else(|| {
        if sleeping {
            "Bouge la souris pour la réveiller".into()
        } else {
            format!("PID {:04X}   ·   Voir le diagnostic", item.pid)
        }
    });
    tile_line(
        &p,
        base + vec2(0., 29.),
        width - 38.,
        &detail,
        FontId::proportional(if width < 330. { 12.5 } else { 14. }),
        MUTED,
    );
    let arrow = r.right_bottom() - vec2(33., 55.);
    p.circle_filled(arrow, 15., FIELD.lerp_to_gamma(ACCENT, heat));
    p.text(
        arrow,
        Align2::CENTER_CENTER,
        "\u{E76C}",
        glyph(12.),
        ACCENT.lerp_to_gamma(ON_ACCENT, heat),
    );
    focus_ring(ui, &resp);
    let action = if sleeping {
        "Ouvrir les réglages de la souris"
    } else if live {
        "Configurer cet appareil"
    } else {
        "Afficher le diagnostic"
    };
    resp.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            true,
            format!("{action} · {title} · {description} · {detail}"),
        )
    });
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{title}\n{description}\n{detail}\n{action}"))
        .clicked()
}

#[test]
fn dashboard_lighting_requires_a_complete_reading() {
    let mut reading = Reading {
        brightness: Some(50),
        ..Default::default()
    };
    assert_eq!(observed_light(&reading), None);
    reading.effect = Some(Effect::Static);
    assert_eq!(observed_light(&reading), None);
    reading.rgb = Some([70, 180, 240]);
    assert_eq!(
        observed_light(&reading),
        Some(Lighting {
            effect: Effect::Static,
            brightness: 50,
            rgb: [70, 180, 240],
        })
    );
    reading.brightness = None;
    assert_eq!(observed_light(&reading), None);
    reading.effect = Some(Effect::Off);
    assert_eq!(
        preview::led(observed_light(&reading).unwrap()),
        Color32::BLACK
    );
}

#[test]
fn charging_header_never_overlaps_the_connection_label() {
    let ctx = Context::default();
    setup(&ctx);
    let item = hardware::Detected {
        pid: 0x007d,
        name: "DeathAdder".into(),
        count: 1,
        supported: true,
    };
    let reading = Reading {
        pid: item.pid,
        charging: Some(true),
        battery: Some(100),
        ..Default::default()
    };
    for width in [180., 215., 255., 300., 425.] {
        let frame = ctx.run_ui(RawInput::default(), |ui| {
            tile(ui, &item, Some(&reading), width);
        });
        let mut labels: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(t) if t.visual_bounding_rect().center().y < 48. => {
                    Some(t.visual_bounding_rect())
                }
                _ => None,
            })
            .collect();
        labels.sort_by(|a, b| a.left().total_cmp(&b.left()));
        assert!(
            labels
                .windows(2)
                .all(|pair| pair[0].right() < pair[1].left()),
            "{width}: {labels:?}"
        );
        assert_eq!(labels.len(), if width < 200. { 1 } else { 2 });
    }
}

impl Control {
    fn detected_reading(&self, item: &hardware::Detected) -> Option<&Reading> {
        if !item.supported || item.count != 1 {
            return None;
        }
        let pid = item.pid;
        match target(pid)? {
            Page::Device(d) => self.reading(d),
            Page::Dock => self.dock(),
            _ => None,
        }
        .filter(|r| r.pid == pid)
    }

    pub fn dashboard(&mut self, ui: &mut Ui) {
        let Some(s) = self.state.as_ref() else {
            panel().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Recherche des périphériques Razer sur ce PC…");
                });
            });
            return;
        };
        let mut next = None;
        match &s.inventory {
            Err(why) => {
                ui.colored_label(RED, why);
            }
            Ok(items) if items.is_empty() => {
                panel().inner_margin(28).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        let width = ui.available_width();
                        ui.vertical(|ui| {
                            ui.set_width(width * 0.53);
                            ui.add_space(8.);
                            ui.label(cap("CONNEXION USB").color(ACCENT));
                            ui.label(title("Aucun appareil Razer détecté", 24.));
                            ui.label(hint("Branche un appareil ou son récepteur USB. Tu peux déjà préparer tes profils, affectations et macros."));
                            ui.add_space(10.);
                            ui.horizontal(|ui| {
                                if btn(ui, "Préparer un profil", true).clicked() {
                                    next = Some(Page::Profiles);
                                }
                                if btn(ui, "Voir le diagnostic", false).clicked() {
                                    next = Some(Page::Diagnostics);
                                }
                            });
                        });
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.), Sense::hover());
                        stage(ui.painter(), r, SUCCESS, 0.8);
                        logo(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(88.)));
                    });
                });
            }
            Ok(items) => {
                let mut items: Vec<_> = items.iter().collect();
                items.sort_by_key(|i| match target(i.pid) {
                    Some(Page::Device(Device::Keyboard)) => 0,
                    Some(Page::Device(Device::Mouse)) => 1,
                    Some(Page::Dock) => 2,
                    _ => 3,
                });
                let w = ui.available_width();
                ui.spacing_mut().item_spacing = vec2(14., 12.);
                let cols = items.len().min(3);
                let room = w - 14. * (cols - 1) as f32;
                let width = (room / cols as f32).floor();
                for row in items.chunks(cols) {
                    // Give a full-size keyboard more space than the two upright products.
                    let keyboard_first = cols > 1
                        && matches!(target(row[0].pid), Some(Page::Device(Device::Keyboard)));
                    let narrow = if keyboard_first {
                        (room * if cols == 3 { 0.29 } else { 0.38 })
                            .max(270.)
                            .floor()
                    } else {
                        width
                    };
                    ui.horizontal(|ui| {
                        for (i, item) in row.iter().enumerate() {
                            let width = if i == 0 {
                                room - narrow * (cols - 1) as f32
                            } else {
                                narrow
                            };
                            let reading = self.detected_reading(item);
                            if tile(ui, item, reading, width) {
                                next = if reading.is_some()
                                    || (item.supported && item.pid == 0x007d && item.count == 1)
                                {
                                    target(item.pid)
                                } else {
                                    Some(Page::Diagnostics)
                                };
                            }
                        }
                    });
                }
            }
        }
        if let Some(page) = next {
            self.page = page;
            self.section = Default::default();
        }
        let compact = ui.ctx().content_rect().height() < 710.;
        if compact {
            ui.spacing_mut().item_spacing.y = 7.;
        }
        ui.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
            if shortcut(
                ui,
                width,
                compact,
                "\u{E945}",
                "Créer une macro",
                "Choisis un modèle ou compose ta séquence.",
            ) {
                self.open_macro_gallery(ui.ctx());
            }
            if shortcut(
                ui,
                width,
                compact,
                "\u{E9D9}",
                "Zone de test",
                "Teste tes commandes sans modifier le profil.",
            ) {
                self.open_lab(None);
            }
        });
        let available = [
            self.reading(Device::Mouse).is_some(),
            self.reading(Device::Keyboard).is_some(),
            self.dock().is_some(),
        ];
        if available.contains(&true) {
            self.sync_controls(ui, available);
        } else if self.energy.state.rule.is_some() {
            self.power_controls(ui, [false; 3]);
        }
    }

    fn sync_controls(&mut self, ui: &mut Ui, available: [bool; 3]) {
        panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("\u{E790}").font(glyph(20.)).color(ACCENT));
                ui.label(title("Éclairage synchronisé", 19.));
                let mask = std::array::from_fn(|i| available[i] && self.sync.selected[i]);
                self.power_controls(ui, mask);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (i, name) in [(2, "Dock"), (0, "Souris"), (1, "Clavier")] {
                        if available[i] {
                            let pid = self.photo_pid(Device::ALL.get(i).copied());
                            let tick = ui.checkbox(&mut self.sync.selected[i], name);
                            if let Some(pid) = pid {
                                tick.on_hover_ui(|ui| crate::product::original(ui, pid));
                            }
                        }
                    }
                });
            });
            ui.separator();
            let mask = std::array::from_fn(|i| available[i] && self.sync.selected[i]);
            let can_send = !self.waiting && !self.synapse() && mask.contains(&true);
            let l = &mut self.sync.lighting;
            ui.horizontal(|ui| {
                ui.label(cap("EFFET"));
                devices::effects(ui, l, Device::Mouse, true);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    style_slider(ui);
                    ui.spacing_mut().slider_width = (ui.available_width() - 185.).clamp(115., 355.);
                    ui.add_enabled(
                        l.effect != Effect::Off,
                        Slider::new(&mut l.brightness, 0..=100)
                            .trailing_fill(true)
                            .suffix(" %"),
                    );
                    ui.label(hint("Luminosité"));
                });
            });
            ui.add_space(4.);
            ui.horizontal(|ui| {
                if l.effect.uses_color() {
                    devices::color_controls(ui, l);
                } else {
                    ui.label(hint(if l.effect == Effect::Off {
                        "Extinction des appareils cochés."
                    } else {
                        "Cycle de couleurs intégré à chaque appareil."
                    }));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled_ui(can_send, |ui| btn(ui, "Appliquer la sélection", true))
                        .inner
                        .on_disabled_hover_text("Sélectionne un appareil prêt et ferme Synapse.")
                        .clicked()
                    {
                        self.dialog = Some(Question::Write(Scope::Together(mask)));
                    }
                });
            });
        });
    }

    pub fn dock_page(&mut self, ui: &mut Ui) {
        let live = self.dock().cloned();
        panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (area, _) = ui.allocate_exact_size(vec2(238., 130.), Sense::hover());
                crate::preview::render(ui, area, 0x7e, self.config.current().dock);
                ui.vertical(|ui| {
                    ui.label(cap("STATION DE CHARGE    /    USB"));
                    ui.label(title("Mouse Dock Chroma", 25.));
                    ui.label(hint(
                        live.as_ref()
                            .map(status)
                            .unwrap_or_else(|| "Dock indisponible".into()),
                    ));
                    if let Some(r) = &live
                        && ui.link("Reprendre les valeurs lues").clicked()
                    {
                        self.config.current_mut().import_dock(r);
                    }
                });
            });
        });
        if let Some(r) = &live {
            for message in &r.warnings {
                ui.colored_label(GOLD, message);
            }
        }
        ui.add_space(7.);
        panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let can_send = live.is_some() && !self.waiting && !self.synapse();
            let p = self.config.current_mut();
            devices::light_controls(ui, Device::Mouse, &mut p.dock, true);
            ui.separator();
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut p.include_dock,
                    "Inclure le dock dans les envois de ce profil",
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled_ui(can_send, |ui| btn(ui, "Appliquer", true))
                        .inner
                        .clicked()
                    {
                        self.dialog = Some(Question::Write(Scope::Dock));
                    }
                });
            });
        });
        self.charge_controls(ui);
    }

    pub fn diagnostics(&mut self, ui: &mut Ui) {
        self.recovery_panel(ui);
        ui.collapsing("Mémoire des périphériques",|ui|{
            ui.label(hint("Lit les deux couches, les seuils analogiques et le nombre de macros. Prévois quelques secondes."));
            if ui.add_enabled_ui(!self.waiting,|ui|btn(ui,"Lire les mémoires",false)).inner.clicked()
                && let Err(e)=self.check(crate::checks::Check::Read){ self.notice=Some(Err(e)); }
            for (dev,name) in [("keyboard","Huntsman"),("mouse","DeathAdder")] {
                let v=&self.audit["report"]["Ok"][dev];
                if let Some(ok)=v.get("Ok"){
                    let ids=ok["macro_ids"].as_array().map_or(0,Vec::len);
                    ui.label(format!("{name}  ·  Mémoire {}  ·  {} affectations  ·  {} macro(s)  ·  {} Ko libres",ok["slot"],ok["bindings"],ids,ok["free"].as_u64().unwrap_or(0)/1024));
                    if dev=="keyboard"{
                        ui.label(hint(format!("{} seuils lus, Rapid Trigger actif sur {} touche(s).",ok["thresholds"],ok["rapid"])));
                        if let Some(keys)=ok["keys"].as_array(){
                            ui.collapsing("Touches et seuils du clavier",|ui| memory_table(ui,"keyboard",keys,true));
                        }
                    } else if let Some(banks)=ok["profiles"]["Ok"].as_array(){
                        for bank in banks {
                            let active=if bank["memoire"]==ok["slot"]{"   ·   Active"}else{""};
                            if let Some(rows)=bank["commandes"].as_array(){
                                let name=format!("Souris   /   Mémoire {}{active}",bank["memoire"]);
                                ui.collapsing(&name,|ui|memory_table(ui,&name,rows,false));
                            }
                        }
                    } else if let Some(e)=ok["profiles"]["Err"].as_str(){ui.label(hint(e));}
                }else if let Some(e)=v["Err"].as_str(){ui.label(hint(format!("{name}  ·  {e}")));}
            }
        });
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled_ui(!self.waiting,|ui|btn(ui,"Actualiser",true)).inner.clicked(){
                self.waiting=self.send(crate::Job::Scan);
            }
            ui.label(hint("Détection USB et HID toutes les 3 secondes. Les valeurs sont relues chaque minute."));
        });
        let Some(s) = &self.state else { return };
        if let Ok(items) = &s.inventory {
            for item in items {
                panel().show(ui,|ui|{
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui|{
                        crate::product::thumbnail(ui,Some(item.pid),vec2(80.,44.));
                        ui.label(title(&item.name,18.));
                        ui.label(hint(format!("1532:{:04X}    × {}",item.pid,item.count)));
                    });
                    ui.label(hint(item.compatibility()));
                    if let Some(r)=self.detected_reading(item) {
                        ui.colored_label(SUCCESS,status(r));
                        for why in &r.warnings {ui.colored_label(GOLD,why);}
                    } else if !item.supported || item.count != 1 {
                        ui.colored_label(GOLD,"Aucun envoi autorisé pour cette entrée.");
                    } else {
                        ui.label(hint("Détecté mais non sélectionné. Vérifie le câble, le récepteur et les autres exemplaires."));
                    }
                });
            }
        } else if let Err(e) = &s.inventory {
            ui.colored_label(RED, e);
        }
        for (name, result) in [
            ("Souris", &s.devices[0]),
            ("Clavier", &s.devices[1]),
            ("Dock", &s.dock),
        ] {
            if let Err(e) = result {
                ui.colored_label(GOLD, format!("{name} · {e}"));
            }
        }
        ui.add_space(6.);
        ui.label(title("Compatibilité matérielle", 17.));
        ui.label(hint("DeathAdder V2 Pro, DeathStalker V2 Pro, Huntsman V3 Pro et Mouse Dock Chroma. Un seul appareil piloté par catégorie. Le câble est prioritaire sur le récepteur du même modèle."));
        ui.label(hint("Les affectations Windows s’appliquent à l’ensemble des claviers et souris de la session."));
        if let Ok(path) = crate::Config::path() {
            ui.label(hint(format!(
                "Bibliothèque locale    /    {}",
                path.display()
            )));
        }
    }
}

/// Local snapshots only. Inspecting an inactive profile never activates it.
fn memory_table(ui: &mut Ui, id: &str, rows: &[serde_json::Value], keyboard: bool) {
    let fields = if keyboard {
        ["key", "standard", "hypershift"]
    } else {
        ["commande", "reponse_standard", "reponse_hypershift"]
    };
    ui.push_id(id, |ui| {
        let search_id = ui.id().with("filtre");
        let mut filter = ui.data_mut(|d| d.get_temp::<String>(search_id).unwrap_or_default());
        if keyboard {
            ui.add(
                TextEdit::singleline(&mut filter)
                    .hint_text("Rechercher une touche ou une action…")
                    .desired_width(315.),
            );
            ui.data_mut(|d| d.insert_temp(search_id, filter.clone()));
        }
        let query = filter.trim().to_lowercase();
        ScrollArea::both()
            .max_height(280.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                Grid::new("affectations")
                    .striped(true)
                    .spacing([20., 7.])
                    .show(ui, |ui| {
                        for label in [
                            if keyboard { "TOUCHE" } else { "BOUTON" },
                            "STANDARD",
                            "HYPERSHIFT",
                        ] {
                            ui.label(cap(label));
                        }
                        if keyboard {
                            ui.label(cap("SEUIL"));
                            ui.label(cap("RAPID TRIGGER"));
                        }
                        ui.end_row();
                        for row in rows {
                            let cells = fields.map(|key| row[key].as_str().unwrap_or("—"));
                            if !query.is_empty()
                                && !cells.iter().any(|v| v.to_lowercase().contains(&query))
                            {
                                continue;
                            }
                            for cell in cells {
                                ui.label(cell);
                            }
                            if keyboard {
                                let n = row["press"].as_u64().unwrap_or_default();
                                ui.label(format!("{},{} mm", n / 10, n % 10));
                                if row["rapid"] == true {
                                    ui.colored_label(SUCCESS, "Actif");
                                } else {
                                    ui.label(hint("Inactif"));
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
    });
}

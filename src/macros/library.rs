//! Library and empty workspace. The illustrated examples are inert until copied.
use super::*;

pub(super) fn sequence_count(text: &str) -> usize {
    if text.trim().is_empty() {
        0
    } else {
        shortcuts::split_repeat(text).0.split(',').count()
    }
}

fn rule_row(ui: &mut Ui, index: usize, rule: &Rule, selected: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 57.), Sense::click());
    let p = ui.painter();
    if selected || response.hovered() || response.has_focus() {
        p.rect_filled(r, 4, if selected { SELECTED } else { FIELD });
    }
    if selected {
        p.rect_filled(
            Rect::from_min_size(r.min + vec2(0., 8.), vec2(3., 41.)),
            2,
            ACCENT,
        );
    }
    p.text(
        r.left_center() + vec2(21., 0.),
        Align2::CENTER_CENTER,
        "\u{E945}",
        glyph(16.),
        if selected { ACCENT } else { MUTED },
    );
    let clip = p.with_clip_rect(Rect::from_min_max(
        r.min + vec2(39., 0.),
        r.max - vec2(8., 0.),
    ));
    clip.text(
        r.min + vec2(39., 9.),
        Align2::LEFT_TOP,
        if rule.name.is_empty() {
            "Sans nom"
        } else {
            &rule.name
        },
        bold(15.),
        if selected { ACCENT } else { TEXT },
    );
    let count = sequence_count(&rule.sequence);
    let summary = if rule.draft() {
        "Brouillon".into()
    } else {
        let suffix = if rule.trigger.trim().is_empty() {
            String::new()
        } else {
            format!("   ·   {}", rule.trigger)
        };
        format!("{count} étape{}{suffix}", if count == 1 { "" } else { "s" })
    };
    clip.text(
        r.min + vec2(39., 30.),
        Align2::LEFT_TOP,
        summary,
        FontId::proportional(13.),
        MUTED,
    );
    if selected && ui.data_mut(|d| d.remove_temp::<usize>(Id::new("macro_scroll"))) == Some(index) {
        response.scroll_to_me(Some(Align::Center));
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(&rule.name)
        .clicked()
}

fn keys_illustration(ui: &mut Ui) {
    let width = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(width, 118.), Sense::hover());
    let p = ui.painter();
    let y = r.center().y - 4.;
    let center = r.center().x;
    let offset = (width * 0.34).min(162.);
    stage(p, r, ACCENT, 0.55);
    p.line_segment(
        [pos2(center - offset, y), pos2(center + offset, y)],
        Stroke::new(1.5_f32, LINE),
    );
    for (x, letter) in [(center - offset, "C"), (center + offset, "V")] {
        for (x, w, label) in [(x - 22., 53., "Ctrl"), (x + 26., 36., letter)] {
            let key = Rect::from_center_size(pos2(x, y), vec2(w, 36.));
            p.rect_filled(key.translate(vec2(0., 4.)), 6, SELECTED);
            p.rect_filled(key, 6, FIELD);
            p.rect_stroke(key, 6, Stroke::new(1_f32, BORDER), StrokeKind::Inside);
            p.text(key.center(), Align2::CENTER_CENTER, label, bold(16.), TEXT);
        }
    }
    let clock = pos2(center, y);
    p.circle_filled(clock, 25., SELECTED);
    p.circle_stroke(clock, 15., Stroke::new(1.6_f32, ACCENT));
    p.line_segment([clock - vec2(0., 10.), clock], Stroke::new(1.8_f32, ACCENT));
    p.line_segment([clock, clock + vec2(7., 4.)], Stroke::new(1.8_f32, ACCENT));
    p.text(
        clock + vec2(0., 30.),
        Align2::CENTER_TOP,
        "150 ms",
        bold(13.),
        ACCENT,
    );
    for sign in [-1., 1.] {
        let x = center + sign * offset * 0.48;
        let end = pos2(x + 2., y);
        for dy in [-3.5, 3.5] {
            p.line_segment([end - vec2(4., dy), end], Stroke::new(1.5_f32, ACCENT));
        }
    }
}

fn template_name(rules: &[Rule], base: &str) -> String {
    let mut name = base.to_owned();
    let mut n = 2;
    while rules
        .iter()
        .any(|r| r.name.trim().eq_ignore_ascii_case(&name))
    {
        name = format!("{base} ({n})");
        n += 1;
    }
    name
}

fn starter_row(ui: &mut Ui, title: &str, note: &str, index: usize, height: f32) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let p = ui.painter();
    let hover = response.hovered() || response.has_focus();
    selection(ui, &response, false, false);
    p.line_segment(
        [r.left_bottom() + vec2(48., 0.), r.right_bottom()],
        Stroke::new(1_f32, LINE),
    );
    p.text(
        r.left_center() + vec2(22., 0.),
        Align2::CENTER_CENTER,
        [
            "\u{E8C8}", "\u{E8E3}", "\u{E8D2}", "\u{E7A7}", "\u{E8B3}", "\u{E77F}", "\u{E962}",
            "\u{E768}",
        ][index],
        glyph(18.),
        if hover { ACCENT } else { MUTED },
    );
    p.text(
        r.left_center() + vec2(48., -21.),
        Align2::LEFT_TOP,
        title,
        bold(16.),
        TEXT,
    );
    p.text(
        r.left_center() + vec2(48., 2.),
        Align2::LEFT_TOP,
        note,
        FontId::proportional(14.),
        MUTED,
    );
    p.text(
        r.right_center() - vec2(19., 0.),
        Align2::CENTER_CENTER,
        "\u{E76C}",
        glyph(13.),
        if hover { ACCENT } else { MUTED },
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Ouvrir une copie modifiable sans activer de raccourci")
        .clicked()
}

impl Control {
    pub(crate) fn open_macro_gallery(&mut self, ctx: &Context) {
        self.page = crate::Page::Macros;
        ctx.data_mut(|d| d.insert_temp(Id::new("macro_gallery"), true));
    }

    pub(super) fn macro_gallery(&mut self, ui: &mut Ui, locked: bool) {
        let gallery = Id::new("macro_gallery");
        let selected = Id::new("macro_selected");
        let count = self.config.rules.len();
        let width = ui.available_width();
        let height = (ui.clip_rect().bottom() - ui.cursor().min.y - 8.).clamp(380., 558.);
        let left = (width * 0.47).floor();
        let mut create = None;
        let mut back = false;
        let can_create = !locked && count < MAX_RULES;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(left);
                panel().inner_margin(Margin::symmetric(25, 20)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(height - 42.);
                    if count > 0 {
                        back = ui.link("←   Mes macros").clicked();
                    } else {
                        ui.label(cap("CRÉATION"));
                    }
                    ui.add_space(((height - 378.) * 0.4).max(0.));
                    keys_illustration(ui);
                    ui.label(title(if count == 0 { "Ta première macro" } else { "Nouvelle macro" }, 25.));
                    ui.label(hint("Choisis tes actions ou enregistre tes gestes. Tu pourras ensuite affecter la macro à une touche ou à un bouton."));
                    ui.add_space(9.);
                    if count >= MAX_RULES {
                        ui.colored_label(GOLD, "Bibliothèque pleine · 256 macros");
                    } else {
                        ui.add_enabled_ui(can_create, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if btn(ui, "+  Ajouter une macro", true).clicked() {
                                    create = Some(None);
                                }
                                let import = ui.link("Importer");
                                Popup::menu(&import).show(|ui| self.import_macro_ui(ui));
                            });
                        });
                    }
                });
            });
            ui.vertical(|ui| {
                panel().inner_margin(Margin::symmetric(22, 20)).fill(RAIL).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(height - 42.);
                    ui.horizontal(|ui| {
                        ui.label(title("Modèles", 19.));
                        ui.label(hint("Une copie modifiable, sans raccourci"));
                    });
                    let mut group = ui.data_mut(|d| d.get_temp::<usize>(gallery.with("tab"))).unwrap_or_default();
                    ui.horizontal(|ui| {
                        for (i,label) in ["Essentiels", "Raccourcis et média"].into_iter().enumerate() {
                            ui.selectable_value(&mut group, i, label);
                        }
                    });
                    ui.data_mut(|d| d.insert_temp(gallery.with("tab"), group));
                    ui.add_space(4.);
                    let row_height = ((height - 135.) / 4.).clamp(57., 87.);
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.add_enabled_ui(can_create, |ui| {
                        for (i, (name, note, _)) in STARTERS.iter().copied().enumerate().skip(group*4).take(4) {
                            if starter_row(ui, name, note, i, row_height) {
                                create = Some(Some(i));
                            }
                        }
                    });
                });
            });
        });
        if let Some(template) = create {
            let mut index = count;
            self.new_macro(&mut index, None);
            if let Some(i) = template {
                let (name, _, body) = STARTERS[i];
                let rules = &mut self.config.rules;
                rules[index].name = template_name(&rules[..index], name);
                rules[index].sequence = body.to_owned();
            }
        }
        let added = self.config.rules.len() > count;
        ui.data_mut(|d| {
            if back || added {
                d.remove::<bool>(gallery);
            }
            if added {
                d.insert_temp(selected, count);
                d.remove::<String>(selected.with("filter"));
                d.insert_temp(Id::new("macro_scroll"), count);
            }
        });
    }

    pub(super) fn macro_library(
        &mut self,
        ui: &mut Ui,
        index: &mut usize,
        height: f32,
        locked: bool,
    ) {
        let id = Id::new("macro_selected");
        let mut filter = ui
            .data_mut(|d| d.remove_temp::<String>(id.with("filter")))
            .unwrap_or_default();
        let mut sorted = ui
            .data_mut(|d| d.get_temp::<bool>(id.with("sort")))
            .unwrap_or(true);
        let count = self.config.rules.len();
        let can_add = !locked && count < MAX_RULES;
        ui.horizontal(|ui| {
            ui.label(cap("BIBLIOTHÈQUE"));
            ui.label(hint(count.to_string()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let options = ui
                    .add(Button::new(RichText::new("\u{E712}").font(glyph(16.))).frame(false))
                    .on_hover_text("Importer ou trier la bibliothèque");
                Popup::menu(&options).show(|ui| {
                    self.import_macro_ui(ui);
                    ui.separator();
                    if ui.checkbox(&mut sorted, "Trier par nom").changed() {
                        ui.close();
                    }
                });
            });
        });
        ui.add(
            TextEdit::singleline(&mut filter)
                .hint_text("Rechercher…")
                .char_limit(64)
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(10, 8)),
        )
        .on_hover_text("Filtrer par nom ou par dossier");
        ui.add_space(3.);
        let query = filter.trim().to_lowercase();
        let mut listed = self
            .config
            .rules
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                let folder = self.config.folders.get(&r.name).map_or("", String::as_str);
                (query.is_empty()
                    || r.name.to_lowercase().contains(&query)
                    || folder.to_lowercase().contains(&query))
                .then_some((i, folder, r))
            })
            .collect::<Vec<_>>();
        if sorted {
            listed.sort_by_cached_key(|(_, folder, rule)| {
                (folder.to_lowercase(), rule.name.to_lowercase())
            });
        }
        let list_h = (height - 204.).max(134.);
        ScrollArea::vertical()
            .id_salt("library")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                if listed.is_empty() {
                    ui.label(hint("Aucune macro trouvée."));
                    if ui.link("Effacer la recherche").clicked() {
                        filter.clear();
                    }
                }
                let mut last = None;
                for (i, folder, r) in listed {
                    if sorted && !folder.is_empty() && last != Some(folder) {
                        ui.add_space(7.);
                        ui.add(Label::new(hint(folder)).truncate())
                            .on_hover_text(folder);
                        last = Some(folder);
                    }
                    if rule_row(ui, i, r, i == *index) {
                        *index = i;
                    }
                }
            });
        ui.add_space(6.);
        if ui
            .add_enabled_ui(can_add, |ui| {
                let text = RichText::new("+  Ajouter une macro")
                    .font(bold(14.))
                    .color(ACCENT);
                ui.add_sized(
                    [ui.available_width(), 36.],
                    Button::new(text).fill(SELECTED).corner_radius(4),
                )
            })
            .inner
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            self.new_macro(index, None);
        }
        ui.add_enabled_ui(can_add, |ui| {
            if ui
                .add_sized(
                    [ui.available_width(), 30.],
                    Button::new("Parcourir les modèles").frame(false),
                )
                .clicked()
            {
                self.open_macro_gallery(ui.ctx());
            }
        });
        if self.config.rules.len() != count {
            *index = count;
            filter.clear();
            ui.data_mut(|d| d.insert_temp(Id::new("macro_scroll"), count));
        }
        ui.data_mut(|d| {
            d.insert_temp(id.with("filter"), filter);
            d.insert_temp(id.with("sort"), sorted);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copying_a_template_does_not_replace_an_existing_macro() {
        let rules = [" DOUBLE CLIC ", "Double clic (2)"].map(|name| Rule {
            name: name.into(),
            ..Default::default()
        });
        assert_eq!(template_name(&rules, "Double clic"), "Double clic (3)");
    }
}

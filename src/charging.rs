//! A palette belongs to a profile. Authorization to run the indicator does not.
use crate::{Control, Device, Question, theme::*};
use egui::*;
use rustsynapse::hardware::{DockPalette, dock_effect_supported};

fn strip(ui: &mut Ui, palette: DockPalette, level: Option<u8>) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.), Sense::hover());
    let x = |p: u8| area.left() + area.width() * f32::from(p) / 100.;
    let mut previous = 0;
    for (i, [r, g, b]) in palette.colors.into_iter().enumerate() {
        let upper = palette.thresholds.get(i).copied().unwrap_or(100);
        let band = Rect::from_min_max(
            pos2(x(previous) + 1., area.top() + 4.),
            pos2(x(upper) - 1., area.bottom() - 4.),
        );
        if band.is_positive() {
            ui.painter()
                .rect_filled(band, 3, Color32::from_rgb(r, g, b));
        }
        previous = upper;
    }
    if let Some(level @ 0..=100) = level {
        let marker = pos2(x(level), area.center().y);
        ui.painter()
            .circle(marker, 6., TEXT, Stroke::new(2_f32, BG));
    }
}

fn palette_editor(ui: &mut Ui, palette: &mut DockPalette) {
    ui.columns(4, |columns| {
        for (i, column) in columns.iter_mut().enumerate() {
            column.horizontal(|ui| {
                ui.color_edit_button_srgb(&mut palette.colors[i])
                    .on_hover_text("Choisir la couleur de ce palier");
                let lower = if i == 0 {
                    0
                } else {
                    palette.thresholds[i - 1] + 1
                };
                ui.label(hint(format!("{lower} à")));
                if i < 3 {
                    let upper = palette.thresholds.get(i + 1).copied().unwrap_or(100) - 1;
                    ui.add(
                        DragValue::new(&mut palette.thresholds[i])
                            .range(lower.max(1)..=upper)
                            .suffix(" %"),
                    )
                    .on_hover_text("Fais glisser ou saisis la limite supérieure du palier.");
                } else {
                    ui.label(hint("100 %"));
                }
            });
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut palette.charging_only, "Uniquement en charge")
            .on_hover_text("Hors charge, reprendre l’effet initial. Décoche pour afficher la batterie en permanence pendant cette session.");
        ui.label(hint("Respiration en charge, couleur fixe à 100 % ou sur batterie."));
        if *palette != DockPalette::default() && ui.link("Réinitialiser").clicked() {
            *palette = DockPalette::default();
        }
    });
}

impl Control {
    fn charge_blocker(&self) -> Option<&'static str> {
        if self.indicating {
            return Some("Indicateur actif pour cette session.");
        }
        if self.waiting {
            return Some("Actualisation en cours…");
        }
        if self.synapse() {
            return Some("Ferme Synapse et actualise les appareils.");
        }
        let Some(dock) = self.dock() else {
            return Some("Branche le Mouse Dock Chroma.");
        };
        if dock.pid != 0x007e
            || dock.brightness.is_none()
            || !dock.effect.is_some_and(|e| {
                dock_effect_supported(e) && (!e.uses_color() || dock.rgb.is_some())
            })
        {
            return Some("L’effet initial du dock doit pouvoir être relu et rétabli.");
        }
        if !self.reading(Device::Mouse).is_some_and(|m| {
            matches!(m.pid, 0x007c | 0x007d)
                && matches!(m.battery, Some(0..=100))
                && m.charging.is_some()
        }) {
            return Some(
                "Réveille la souris et actualise pour lire sa batterie et son état de charge.",
            );
        }
        None
    }

    pub(crate) fn charge_available(&self) -> bool {
        self.charge_blocker().is_none()
    }

    pub(crate) fn charge_controls(&mut self, ui: &mut Ui) {
        ui.add_space(7.);
        panel().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let level = self
                .reading(Device::Mouse)
                .and_then(|m| m.battery.zip(m.charging));
            let original = self.config.current().charge_palette.unwrap_or_default();
            let mut palette = original;
            ui.horizontal(|ui| {
                ui.label(title("Indicateur de batterie", 18.));
                if let Some((percent, charging)) = level {
                    let state = if charging {
                        "en charge"
                    } else {
                        "sur batterie"
                    };
                    crate::product::thumbnail(
                        ui,
                        self.photo_pid(Some(Device::Mouse)),
                        egui::vec2(20., 30.),
                    );
                    ui.label(hint(format!("Souris   ·   {percent} %   ·   {state}")));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.indicating {
                        if btn(ui, "Arrêter l’indicateur", false).clicked() {
                            self.stop_indicator();
                        }
                    } else if ui
                        .add_enabled_ui(self.charge_available(), |ui| {
                            btn(ui, "Activer l’indicateur", false)
                        })
                        .inner
                        .on_hover_text(
                            "Suivre la batterie de la souris sur ce dock pendant cette session.",
                        )
                        .clicked()
                    {
                        self.dialog = Some(Question::Indicator);
                    }
                });
            });
            strip(ui, palette, level.map(|v| v.0));
            ui.add_enabled_ui(!self.indicating && self.dialog.is_none(), |ui| {
                palette_editor(ui, &mut palette);
            });
            if palette != original {
                self.config.current_mut().charge_palette =
                    (palette != DockPalette::default()).then_some(palette);
            }
            if let Some(why) = self.charge_blocker() {
                ui.label(hint(why));
            }
        });
    }

    pub(crate) fn charge_confirmation(&self, ui: &mut Ui) {
        let palette = self.config.current().charge_palette.unwrap_or_default();
        let level = self
            .reading(Device::Mouse)
            .and_then(|m| m.battery.zip(m.charging));
        ui.label(
            "Le dock suivra la batterie de la souris toutes les 20 secondes. Le changement automatique de profil sera suspendu.",
        );
        strip(ui, palette, level.map(|v| v.0));
        if let Some((percent, charging)) = level {
            let preview = match palette.sample(percent, charging) {
                Some((effect, [r, g, b])) => format!(
                    "{}   ·   #{r:02X}{g:02X}{b:02X}",
                    crate::devices::effect_name(effect)
                ),
                None => "Effet initial du dock".into(),
            };
            ui.label(title(
                format!("Dernier relevé   ·   {percent} %   ·   {preview}"),
                15.,
            ));
        }
        ui.label(if palette.charging_only {
            "Hors charge, le dock retrouve son effet initial."
        } else {
            "Sur batterie, le dock conserve la couleur du palier en mode fixe."
        });
        ui.label(hint(
            "La luminosité reste inchangée. À l’arrêt, RustSynapse rétablit l’effet initial si aucun autre réglage n’a été détecté. \
             Une déconnexion, une fermeture forcée ou l’ouverture de Synapse peut empêcher la restauration.",
        ));
        if let Some(why) = self.charge_blocker() {
            ui.colored_label(GOLD, why);
        }
    }
}

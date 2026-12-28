//! Firmware-only action picker. Uses assignment data from the HID library.
use crate::theme::*;
use egui::{ComboBox, DragValue, Slider, Ui};
use rustsynapse::{
    Device,
    hardware::onboard::{ACTIONS, Action, Target},
};

pub(super) struct Chooser {
    family: &'static str,
    base: Option<Action>,
    custom: bool,
    modifiers: [bool; 3],
    turbo: bool,
    rate: u8,
    clutch: [u16; 2],
    separate: bool,
    slot: u8,
}

impl Default for Chooser {
    fn default() -> Self {
        Self {
            family: "Général",
            base: None,
            custom: false,
            modifiers: [false; 3],
            turbo: false,
            rate: 7,
            clutch: [800; 2],
            separate: false,
            slot: 1,
        }
    }
}

impl Chooser {
    pub(super) fn draw(&mut self, ui: &mut Ui, target: Target) -> Option<Action> {
        ui.label(cap("NOUVELLE AFFECTATION"));
        ui.horizontal_wrapped(|ui| {
            let last = self.family;
            ComboBox::from_id_salt("firmware-family")
                .width(151.)
                .selected_text(self.family)
                .show_ui(ui, |ui| {
                    for f in [
                        "Général",
                        "Clavier",
                        "Souris",
                        "Raccourcis",
                        "Multimédia",
                        "DPI",
                        "Profils",
                    ] {
                        if f != "DPI" || target.device == Device::Mouse {
                            ui.selectable_value(&mut self.family, f, f);
                        }
                    }
                });
            if self.family != last {
                *self = Self {
                    family: self.family,
                    ..Self::default()
                };
            }
            let extra = match self.family {
                "DPI" if target.can_hold() => Some("DPI temporaires"),
                "Profils" => Some("Mémoire précise"),
                _ => None,
            };
            let old = (self.base, self.custom);
            let name = if self.custom {
                extra.unwrap_or_default()
            } else {
                self.base.map_or("Choisir une action", Action::label)
            };
            ComboBox::from_id_salt(("firmware-action", self.family))
                .width(208.)
                .selected_text(name)
                .show_ui(ui, |ui| {
                    for &(label, a) in ACTIONS {
                        if a.family() == self.family
                            && a.allowed(target)
                            && ui
                                .selectable_label(!self.custom && self.base == Some(a), label)
                                .clicked()
                        {
                            self.base = Some(a);
                            self.custom = false;
                        }
                    }
                    if let Some(label) = extra
                        && ui.selectable_label(self.custom, label).clicked()
                    {
                        self.custom = true;
                        self.base = None;
                    }
                });
            if old != (self.base, self.custom) {
                self.modifiers = [false; 3];
                self.turbo = false;
            }
        });
        if self.family == "Profils" {
            ui.label(hint(
                "Cette commande change de mémoire sur l’appareil, sans changer de profil Windows.",
            ));
        }
        let result = if self.custom && self.family == "DPI" {
            ui.horizontal_wrapped(|ui| {
                ui.label(if self.separate {
                    "Axe X"
                } else {
                    "DPI au maintien"
                });
                dpi(ui, &mut self.clutch[0]);
                ui.checkbox(&mut self.separate, "Séparer X et Y");
                if self.separate {
                    ui.label("Axe Y");
                    dpi(ui, &mut self.clutch[1]);
                }
            });
            let [x, y] = self.clutch;
            Action::dpi_clutch(x, if self.separate { y } else { x })
        } else if self.custom && self.family == "Profils" {
            ui.horizontal_wrapped(|ui| {
                ui.label("Mémoire de destination");
                ui.add(Slider::new(&mut self.slot, 1..=5));
            });
            ui.label(hint(
                "L’écriture exige que l’appareil confirme l’existence de cette mémoire.",
            ));
            Action::profile(self.slot)
        } else {
            let base = self.base?;
            if self.family == "Clavier" {
                ui.add_enabled_ui(!self.turbo, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (flag, label) in self.modifiers.iter_mut().zip(["Ctrl", "Maj", "Alt"]) {
                            ui.checkbox(flag, label);
                        }
                    });
                });
            }
            let [ctrl, shift, alt] = self.modifiers;
            let mask = u8::from(ctrl) | (u8::from(shift) << 1) | (u8::from(alt) << 2);
            if target.can_hold() && base.can_turbo() && mask == 0 {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.turbo, "Turbo au maintien");
                    if self.turbo {
                        ui.add(Slider::new(&mut self.rate, 1..=50).suffix(" / s"));
                    }
                });
            }
            if self.turbo {
                base.turbo(self.rate)
            } else if mask != 0 {
                base.modifiers(mask)
            } else {
                Ok(base)
            }
        };
        match result {
            Ok(a) if a.allowed(target) => Some(a),
            Ok(_) => {
                ui.colored_label(GOLD, "Action incompatible avec cette commande.");
                None
            }
            Err(msg) => {
                ui.colored_label(GOLD, msg);
                None
            }
        }
    }
}

fn dpi(ui: &mut Ui, value: &mut u16) {
    ui.add(
        DragValue::new(value)
            .speed(50.)
            .range(100..=20_000)
            .suffix(" DPI"),
    );
    *value = ((*value + 25) / 50 * 50).clamp(100, 20_000);
}

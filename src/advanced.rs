//! Explicit, device-specific settings. Never part of automatic profile switching.
mod measurement;
pub(crate) use measurement::Measurement;

use crate::theme::*;
use egui::*;
use rustsynapse::{Advanced as A, Device, Settings};

const GROUPS: [&str; 7] = [
    "Paliers DPI embarqués",
    "Veille après inactivité",
    "Seuil de batterie faible",
    "Suivi du capteur",
    "Mode jeu",
    "Veille automatique",
    "Atténuation après inactivité",
];
// Keep the six wire choices used by existing profiles. Distances are shown in
// the same order as the physical movement, lift first, landing second.
const TRACKING: [(u8, u8); 6] = [(1, 1), (2, 2), (3, 3), (2, 1), (3, 1), (3, 2)];

fn distances(tracking: u8) -> (u8, u8) {
    TRACKING[usize::from(tracking.clamp(1, 6) - 1)]
}

fn tracking_label(tracking: u8) -> String {
    if tracking == 0 {
        return "Mode initial · distance non indiquée".into();
    }
    let (lift, landing) = distances(tracking);
    if lift == landing {
        format!("Seuil commun de {lift} mm")
    } else {
        format!("Levée {lift} mm · pose {landing} mm")
    }
}

fn tracking_control(ui: &mut Ui, current: &mut u8) {
    if *current == 0 {
        ui.label(hint("Reprends la valeur lue pour modifier ce réglage."));
        return;
    }
    let (lift, landing) = distances(*current);
    let mut split = lift != landing;
    if ui
        .checkbox(&mut split, "Distinguer la levée de la pose")
        .changed()
    {
        *current = match (split, lift) {
            (true, 3) => 6,
            (true, _) => 4,
            (false, _) => lift,
        };
    }
    if split {
        ComboBox::from_id_salt("smart_cutoff")
            .width(240.)
            .selected_text(tracking_label(*current))
            .show_ui(ui, |ui| {
                for code in 4..=6 {
                    ui.selectable_value(current, code, tracking_label(code));
                }
            });
        ui.label(hint("Le pointeur s’arrête quand tu soulèves la souris et reprend plus près du tapis quand tu la reposes."));
    } else {
        ui.add(
            Slider::new(current, 1..=3)
                .suffix(" mm")
                .text("Distance de suivi"),
        );
        ui.label(hint(
            "Un seuil bas limite les mouvements du pointeur quand tu soulèves la souris.",
        ));
    }
}

pub fn performance_summary(s: &Settings) -> String {
    let dpi = if s.dpi == s.y() {
        format!("{} DPI", s.dpi)
    } else {
        format!("X {} / Y {} DPI", s.dpi, s.y())
    };
    format!("Souris · {dpi} · {} Hz", s.hz)
}

fn groups(d: Device) -> &'static [usize] {
    if d == Device::Mouse {
        &[A::STAGES, A::IDLE, A::LOW, A::SENSOR, A::SLEEP]
    } else {
        &[A::GAME, A::SLEEP, A::DIM]
    }
}

fn on(value: bool) -> &'static str {
    if value { "Activé" } else { "Désactivé" }
}

fn value(group: usize, a: &A, full: bool) -> String {
    match group {
        A::STAGES => {
            let p = a.stages;
            if full {
                let rows =
                    p.xy.iter()
                        .take(p.count as usize)
                        .map(|[x, y]| {
                            if x == y {
                                x.to_string()
                            } else {
                                format!("{x}×{y}")
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                format!("mémoire {} · actif {} · {rows}", p.slot, p.active)
            } else {
                format!("Mémoire {} · actif {} sur {}", p.slot, p.active, p.count)
            }
        }
        A::IDLE => format!("{} s", a.idle_seconds),
        A::LOW => format!("{} %", a.low_battery),
        A::SENSOR => tracking_label(a.tracking),
        A::GAME => on(a.game).into(),
        A::SLEEP => on(a.auto_sleep).into(),
        A::DIM => format!("{} · {} s · {} %", on(a.dim), a.dim_seconds, a.dim_percent),
        _ => String::new(),
    }
}

pub fn summary(d: Device, s: &Settings) -> String {
    let a = &s.advanced;
    groups(d)
        .iter()
        .filter(|&&group| a.selected[group])
        .map(|&group| format!("{} · {}", GROUPS[group], value(group, a, true)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn stages(ui: &mut Ui, a: &mut A) {
    let p = &mut a.stages;
    ui.horizontal_wrapped(|ui| {
        ui.label(hint(format!("Mémoire {}   /   Nombre de paliers", p.slot)));
        for i in 1..=5 {
            if choice(ui, &i.to_string(), p.count == i, 40.).clicked() {
                p.count = i;
                p.active = p.active.min(i);
            }
        }
    });
    Grid::new("onboard_stages")
        .num_columns(4)
        .spacing(vec2(18., 5.))
        .show(ui, |ui| {
            for header in ["ACTIF", "X  /  DPI", "Y  /  DPI", ""] {
                ui.label(cap(header));
            }
            ui.end_row();
            for (i, pair) in p.xy.iter_mut().take(p.count as usize).enumerate() {
                ui.radio_value(&mut p.active, i as u8 + 1, format!("Palier {}", i + 1));
                for axis in pair.iter_mut() {
                    ui.add(DragValue::new(axis).range(100..=20_000).speed(50.));
                    *axis = ((*axis + 25) / 50 * 50).clamp(100, 20_000);
                }
                if ui.link("Y = X").clicked() {
                    pair[1] = pair[0];
                }
                ui.end_row();
            }
        });
    ui.label(hint(
        "Changer le palier actif peut modifier la sensibilité immédiate. L’onglet Performances conserve son propre réglage.",
    ));
}

fn edit(ui: &mut Ui, group: usize, a: &mut A) {
    match group {
        A::STAGES => stages(ui, a),
        A::IDLE => {
            ui.add(Slider::new(&mut a.idle_seconds, 60..=900).suffix(" s"));
        }
        A::LOW => {
            ui.add(
                Slider::new(&mut a.low_battery, 5..=100)
                    .step_by(5.)
                    .suffix(" %"),
            );
            a.low_battery = ((a.low_battery + 2) / 5 * 5).clamp(5, 100);
        }
        A::SENSOR => tracking_control(ui, &mut a.tracking),
        A::GAME => {
            ui.checkbox(&mut a.game, "Activer le mode jeu du clavier");
        }
        A::SLEEP => {
            ui.checkbox(&mut a.auto_sleep, "Autoriser la mise en veille automatique");
        }
        A::DIM => {
            ui.checkbox(&mut a.dim, "Réduire la luminosité après inactivité");
            ui.add_enabled_ui(a.dim, |ui| {
                ui.add(Slider::new(&mut a.dim_seconds, 60..=900).suffix(" s"));
                ui.add(Slider::new(&mut a.dim_percent, 1..=100).suffix(" %"));
            });
        }
        _ => {}
    }
}

pub fn controls(
    ui: &mut Ui,
    d: Device,
    s: &mut Settings,
    live: Option<A>,
    sensor: Option<&str>,
) -> bool {
    let a = &mut s.advanced;
    ui.label(cap("RÉGLAGES DE L’APPAREIL"));
    ui.label(hint(
        "Coche les réglages à envoyer. Ils peuvent rester en mémoire et ne sont pas inclus dans le changement automatique de profil.",
    ));
    let now = live.unwrap_or_default();
    let mut available = true;
    for &group in groups(d) {
        let supported = now.selected[group];
        if !supported && !a.selected[group] && group == A::SLEEP && d == Device::Mouse {
            continue;
        }
        ui.separator();
        ui.push_id(group, |ui| {
            if group == A::SENSOR && !supported {
                ui.label(title(GROUPS[group], 15.));
                ui.label(hint(
                    sensor.unwrap_or("Suivi indisponible sur cette connexion."),
                ));
                if a.selected[group] {
                    ui.checkbox(
                        &mut a.selected[group],
                        "Inclure le suivi du profil · décoche pour envoyer les autres réglages",
                    );
                    available &= !a.selected[group];
                }
                return;
            }
            ui.horizontal_wrapped(|ui| {
                let enabled = supported || a.selected[group];
                ui.add_enabled_ui(enabled, |ui| {
                    let changed = ui
                        .checkbox(&mut a.selected[group], title(GROUPS[group], 15.))
                        .changed();
                    if changed && a.selected[group] && group == A::STAGES && a.stages.slot == 0 {
                        a.stages = now.stages;
                    }
                    if changed && a.selected[group] && group == A::SENSOR {
                        a.tracking = now.tracking;
                    }
                });
                let status = if supported {
                    format!("Lu · {}", value(group, &now, false))
                } else {
                    "Indisponible sur cette connexion".into()
                };
                ui.label(hint(status));
            });
            if a.selected[group] {
                let stale = group == A::STAGES && a.stages.slot != now.stages.slot;
                available &= supported && !stale;
                if stale && supported {
                    ui.colored_label(
                        GOLD,
                        "La mémoire active a changé. Reprends les valeurs lues.",
                    );
                }
                ui.add_enabled_ui(supported && !stale, |ui| edit(ui, group, a));
                if group == A::SENSOR && a.tracking == 0 {
                    available = false;
                }
            }
        });
    }
    available && groups(d).iter().any(|&g| a.selected[g])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracking_choices_and_confirmations_use_lift_before_landing() {
        assert!(!tracking_label(0).contains("mm"));
        assert_eq!(
            (1..=3).map(distances).collect::<Vec<_>>(),
            [(1, 1), (2, 2), (3, 3)]
        );
        assert_eq!(
            (4..=6).map(distances).collect::<Vec<_>>(),
            [(2, 1), (3, 1), (3, 2)]
        );
        let mut settings = Settings::default();
        settings.advanced.selected[A::SENSOR] = true;
        settings.advanced.tracking = 5;
        let text = summary(Device::Mouse, &settings);
        assert!(text.contains("Levée 3 mm · pose 1 mm"));
        assert!(summary(Device::Keyboard, &settings).is_empty());
    }
}

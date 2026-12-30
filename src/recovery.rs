//! Explicit local backups. No command, device write, or selection on import.
use crate::{
    Control,
    profiles::{Config, MAX_PROFILES},
    theme::{GOLD, hint},
    transfer,
};
use egui::Ui;
use rustsynapse::{
    Device, Reading,
    hardware::{
        self,
        recovery::{self, Archive},
    },
};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Default)]
struct Panel {
    groups: Arc<Vec<Archive>>,
    pending: Option<Arc<Archive>>,
    trusted: bool,
}

fn root() -> Result<PathBuf, String> {
    let path = Config::path()?;
    path.parent()
        .map(PathBuf::from)
        .ok_or_else(|| "Dossier des originaux introuvable.".into())
}

fn backup_reading(config: &mut Config, r: &Reading) -> Result<String, String> {
    if config.profiles.len() >= MAX_PROFILES {
        return Err("La bibliothèque est pleine.".into());
    }
    let effect = r.effect.ok_or("Effet inconnu. Relis les réglages.")?;
    if !matches!(r.brightness, Some(0..=100)) || (effect.uses_color() && r.rgb.is_none()) {
        return Err("Éclairage incomplet. Relis les réglages.".into());
    }
    let mut profile = Config::default().profiles.remove(0);
    profile.included = [false; 2];
    let label = match r.pid {
        0x007e => {
            if !hardware::dock_effect_supported(effect) {
                return Err("Effet du dock non reproductible.".into());
            }
            profile.include_dock = true;
            profile.import_dock(r);
            "Dock"
        }
        0x007c | 0x007d | 0x02a6 | 0x0290 | 0x0292 => {
            let d = if matches!(r.pid, 0x007c | 0x007d) {
                Device::Mouse
            } else {
                Device::Keyboard
            };
            profile.included[d as usize] = true;
            profile.import(d, r);
            let captured = profile.settings(d);
            if !captured.valid_for(d) {
                return Err("Valeurs lues incompatibles avec ce modèle.".into());
            }
            if d == Device::Mouse
                && (r.dpi != Some(captured.dpi)
                    || r.dpi_y != Some(captured.y())
                    || r.hz != Some(captured.hz))
            {
                return Err(
                    "DPI ou fréquence incomplets. Réveille la souris et relis les réglages.".into(),
                );
            }
            d.name()
        }
        _ => return Err("Modèle non pris en charge.".into()),
    };
    let name = (1..=MAX_PROFILES)
        .map(|i| format!("Copie {label} {:04X} · {i}", r.pid))
        .find(|name| {
            !config
                .profiles
                .iter()
                .any(|p| p.name.trim().eq_ignore_ascii_case(name))
        })
        .ok_or("Nom de copie indisponible.")?;
    profile.name.clone_from(&name);
    config.profiles.push(profile);
    if let Err(e) = config.validate() {
        config.profiles.pop();
        return Err(e);
    }
    Ok(format!(
        "« {name} » ajouté sans activation. Enregistre la bibliothèque pour conserver la copie."
    ))
}

impl Control {
    pub(super) fn recovery_panel(&mut self, ui: &mut Ui) {
        ui.collapsing("Sauvegarde et restauration par appareil",|ui| {
            let busy=self.waiting || self.auto || self.software_auto || self.indicating || self.streaming
                || self.trial.active() || self.armed || self.bindings.active() || self.bindings.listening()
                || self.shortcuts.active() || crate::macros::recording(ui.ctx());
            if busy {
                ui.colored_label(GOLD,"Attends la fin des opérations et suspends les automatismes, commandes et essais avant la sauvegarde.");
            }
            ui.add_enabled_ui(!busy,|ui|{
                ui.strong("Copier les derniers réglages lus");
                ui.label(hint("Éclairage, DPI et fréquence de la souris. Chaque copie crée un profil local inactif. Pour le réappliquer, vérifie le modèle connecté puis sélectionne la copie dans Profils. Le profil cible une catégorie, sans verrouillage par numéro de série."));
                let readings=[self.reading(Device::Keyboard).cloned(),self.reading(Device::Mouse).cloned(),self.dock().cloned()];
                ui.horizontal_wrapped(|ui|{
                    if readings.iter().all(Option::is_none) {ui.label(hint("Aucun réglage lu. Actualise la détection."));}
                    for r in readings.iter().flatten() {
                        if ui.button(format!("Copier · {} {:04X}",hardware::model_name(r.pid),r.pid)).clicked() {
                            self.notice=Some(backup_reading(&mut self.config,r));
                        }
                    }
                });
                ui.separator();
                ui.strong("Originaux de la mémoire embarquée");
                ui.label(hint("Un fichier privé par appareil. Seulement les seuils analogiques, Snap Tap et affectations d’origine déjà sauvegardés par RustSynapse. Les macros embarquées, journaux de secours et profils logiciels sont exclus."));
                let id=ui.id().with("recovery");
                let mut panel=ui.data_mut(|d|d.get_temp::<Panel>(id)).unwrap_or_default();
                if let Some(archive)=panel.pending.clone() {
                    ui.label(archive.description());
                    ui.colored_label(GOLD,"L’empreinte vérifie l’intégrité du fichier, sans prouver sa provenance. Les originaux existants seront conservés.");
                    ui.checkbox(&mut panel.trusted,"Je reconnais ma propre sauvegarde.");
                    ui.horizontal_wrapped(|ui|{
                        if ui.button("Annuler").clicked(){panel.pending=None; panel.trusted=false;}
                        if ui.add_enabled(panel.trusted,egui::Button::new("Restaurer les fichiers locaux")).clicked() {
                            panel=Panel::default();
                            self.notice=Some(root().and_then(|path|archive.restore(&path)).map(|n|format!("Originaux ajoutés sur ce PC · {n}. Aucun envoi USB. Relis l’appareil avant de restaurer un réglage.")));
                        }
                    });
                } else {
                    ui.horizontal_wrapped(|ui|{
                        if ui.button("Rechercher les originaux locaux").clicked() {
                            panel=Panel::default();
                            self.notice=Some(root().and_then(|path|recovery::collect(&path)).map(|groups|{
                                let count=groups.len();
                                panel.groups=Arc::new(groups);
                                format!("Appareils avec sauvegardes locales · {count}.")
                            }));
                        }
                        if ui.button("Ouvrir une sauvegarde…").clicked() {
                            match transfer::import_recovery() {
                                Ok(Some(archive))=>{panel.pending=Some(Arc::new(archive));panel.trusted=false;},
                                Ok(None)=>{},
                                Err(e)=>self.notice=Some(Err(e)),
                            }
                        }
                    });
                    for archive in panel.groups.iter() {
                        ui.horizontal_wrapped(|ui|{
                            ui.label(archive.description());
                            if ui.button("Exporter…").clicked(){
                                match transfer::export_recovery(archive) {
                                    Ok(true)=>self.notice=Some(Ok("Sauvegarde privée exportée. Conserve-la à l’abri.".into())),
                                    Ok(false)=>{},
                                    Err(e)=>self.notice=Some(Err(e)),
                                }
                            }
                        });
                    }
                }
                ui.label(hint("Après l’import, relis la touche sur l’appareil d’origine, dans la même mémoire. Choisis « Restaurer l’original… » dans l’éditeur concerné et vérifie la confirmation avant l’envoi USB."));
                ui.data_mut(|d|d.insert_temp(id,panel));
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustsynapse::Effect;
    fn reading(pid: u16) -> Reading {
        Reading {
            pid,
            brightness: Some(71),
            effect: Some(Effect::Static),
            rgb: Some([10, 20, 30]),
            dpi: Some(1150),
            dpi_y: Some(1250),
            hz: Some(500),
            ..Default::default()
        }
    }

    #[test]
    fn backups_copy_only_the_selected_category_without_activation() {
        let mut config = Config::default();
        let initial = config.current().clone();
        for (pid, mask, dock) in [
            (0x007d, [true, false], false),
            (0x02a6, [false, true], false),
            (0x007e, [false, false], true),
            (0x007d, [true, false], false),
        ] {
            backup_reading(&mut config, &reading(pid)).unwrap();
            assert_eq!(config.current(), &initial);
            let p = config.profiles.last().unwrap();
            assert_eq!((p.included, p.include_dock), (mask, dock));
            assert!(!p.desktop && p.exe.is_empty() && p.assignments.is_empty());
            if pid == 0x007d {
                let mouse = p.settings(Device::Mouse);
                assert_eq!((mouse.dpi, mouse.y(), mouse.hz), (1150, 1250, 500));
                assert_eq!(mouse.lighting.rgb, [10, 20, 30]);
            }
        }
        assert_eq!(config.profiles.len(), 5);
        config.validate().unwrap();
    }

    #[test]
    fn incomplete_readings_never_substitute_defaults_or_modify_library() {
        let mut config = Config::default();
        let initial = config.clone();
        let r = reading(0x007c);
        for bad in [
            Reading {
                dpi_y: None,
                ..r.clone()
            },
            Reading {
                hz: None,
                ..r.clone()
            },
            Reading {
                dpi: Some(0),
                ..r.clone()
            },
            Reading {
                rgb: None,
                ..r.clone()
            },
            Reading {
                effect: Some(Effect::WaveLeft),
                ..r.clone()
            },
            Reading { pid: 0xFFFF, ..r },
        ] {
            assert!(backup_reading(&mut config, &bad).is_err());
            assert_eq!(config, initial);
        }
    }
}

//! Local opt-in. The exported library never includes authorization. A change
//! to the saved config invalidates consent and no USB job is issued at startup.
use crate::{Config, Control, Question, theme::*};
use egui::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

#[derive(Default, Serialize, Deserialize, PartialEq, Eq, Clone, Copy, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Resume {
    assignments: bool,
    hotkeys: bool,
    #[serde(default)]
    linked: bool,
    fingerprint: [u8; 32],
}

fn fingerprint(cfg: &Config) -> Result<[u8; 32], String> {
    let bytes = serde_json::to_vec(cfg).map_err(|e| e.to_string())?;
    Ok(Sha256::digest(bytes).into())
}

impl Resume {
    pub(crate) fn approved(self, cfg: &Config) -> bool {
        (self.assignments || self.hotkeys)
            && (!self.linked
                || (self.assignments && cfg.profiles.iter().any(|p| p.apps().next().is_some())))
            && cfg.validate().is_ok()
            && fingerprint(cfg) == Ok(self.fingerprint)
    }
    fn read(path: &Path, cfg: &Config) -> Result<Option<Self>, String> {
        let file = path.with_file_name("session.json");
        let bytes = match crate::transfer::read_limited(&file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let resume: Self =
            serde_json::from_slice(&bytes).map_err(|_| "Préférence de session illisible.")?;
        if !resume.approved(cfg) {
            return Err("Bibliothèque modifiée. Les commandes restent en pause.".into());
        }
        Ok(Some(resume))
    }
    fn write(self, path: &Path) -> Result<(), String> {
        Config::replace(
            &path.with_file_name("session.json"),
            &serde_json::to_vec(&self).map_err(|e| e.to_string())?,
        )
    }
}

/// Strip all hardware flags from the worker copy. The editable profiles and
/// their consent fingerprint remain intact, even if a game starts immediately.
fn software_links(cfg: &Config) -> crate::Job {
    let mut profiles = cfg.profiles.clone();
    for p in &mut profiles {
        p.included = [false; 2];
        p.include_dock = false;
        p.use_studio = false;
    }
    crate::Job::Auto(
        profiles,
        Err("Aucun appareil autorisé à l’ouverture.".into()),
    )
}

impl Control {
    pub(crate) fn launch_session(&mut self) {
        if self.import_first || self.load_error.is_some() {
            return;
        }
        let res = Config::path().and_then(|path| Resume::read(&path, &self.config));
        let state = match res {
            Ok(Some(s)) => s,
            Ok(None) => return,
            Err(e) => {
                self.notice = Some(Err(e));
                return;
            }
        };
        if state.hotkeys {
            if let Err(e) = self.shortcuts.configure(&self.config.rules) {
                self.notice = Some(Err(e));
                return;
            }
            self.armed = self.shortcuts.active();
        }
        if state.assignments
            && let Err(e) = self
                .bindings
                .start(&self.config.current().assignments, &self.config.rules)
        {
            let _ = self.shortcuts.configure(&[]);
            self.armed = false;
            self.notice = Some(Err(e));
            return;
        }
        if state.linked {
            self.auto = self.send(software_links(&self.config));
            self.software_auto = self.auto;
            if !self.auto {
                self.bindings.stop();
                let _ = self.shortcuts.configure(&[]);
                self.armed = false;
                return;
            }
        }
        self.resume = Some(state);
        self.notice = Some(Ok(
            "Commandes Windows réactivées. Gère leur reprise dans Profils.".into(),
        ));
    }

    pub(crate) fn cancel_linked_resume(&mut self) {
        if self.resume.is_some_and(|s| s.linked)
            && let Err(reason) = self.forget_session()
        {
            self.notice = Some(Err(reason));
        }
    }

    pub(crate) fn forget_session(&mut self) -> Result<(), String> {
        if self.resume.is_some() {
            let file = Config::path()?.with_file_name("session.json");
            if let Err(e) = fs::remove_file(file)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                return Err(format!(
                    "Impossible d’annuler la reprise des commandes. {e}"
                ));
            }
            self.resume = None;
        }
        Ok(())
    }

    pub(crate) fn remember_session(&mut self) -> Result<String, String> {
        let hotkeys = self.armed;
        let assignments = self.bindings.active();
        if self.config != self.saved || !(hotkeys || assignments) {
            return Err("Enregistre et active les commandes à mémoriser.".into());
        }
        let path = Config::path()?;
        let disk = Config::load(&path)?.ok_or("Enregistre la bibliothèque avant de continuer.")?;
        // A foreground link may have changed the selection in memory only.
        // Approve only the exact persisted library, not the transient selection.
        let mut baseline = self.saved.clone();
        if self.auto {
            baseline.selected = disk.selected;
        }
        if disk != baseline {
            return Err("Les profils sur disque ont changé. Relance RustSynapse.".into());
        }
        let state = Resume {
            assignments,
            hotkeys,
            linked: self.resume_links
                && assignments
                && self
                    .config
                    .profiles
                    .iter()
                    .any(|p| p.apps().next().is_some()),
            fingerprint: fingerprint(&disk)?,
        };
        state.write(&path)?;
        self.resume = Some(state);
        Ok("Ces commandes seront réactivées à la prochaine ouverture.".into())
    }

    pub(crate) fn check_session(&mut self) {
        if self.resume.is_some_and(|s| {
            (s.hotkeys && !self.armed) || (s.assignments && !self.bindings.active())
        }) && let Err(err) = self.forget_session()
        {
            self.notice = Some(Err(err));
        }
    }

    pub(crate) fn session_controls(&mut self, ui: &mut Ui) {
        let mut on = self.resume.is_some();
        let enabled = on || ((self.armed || self.bindings.active()) && self.config == self.saved);
        let response=ui.add_enabled(enabled,Checkbox::new(&mut on,"Réactiver les commandes Windows à l’ouverture"))
            .on_disabled_hover_text("Active d’abord les affectations ou les raccourcis et enregistre la bibliothèque.")
            .on_hover_text("Concerne uniquement les commandes déjà actives. Toute modification enregistrée annule la reprise.");
        if response.changed() {
            if on {
                self.resume_links = self.auto && self.bindings.active();
                self.dialog = Some(Question::Resume);
            } else {
                self.notice = Some(self.forget_session().map(|_| {
                    "Reprise désactivée. Les commandes restent actives pour cette session.".into()
                }));
            }
        }
        if let Some(state) = self.resume {
            ui.label(hint(match (state.assignments, state.hotkeys) {
                _ if state.linked => "Reprise avec profils liés",
                (true, true) => "Affectations et raccourcis mémorisés",
                (true, _) => "Affectations mémorisées",
                _ => "Raccourcis mémorisés",
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_links_cannot_replay_usb_or_studio() {
        let mut cfg = Config::default();
        cfg.current_mut().include_dock = true;
        cfg.current_mut().included = [true; 2];
        cfg.current_mut().use_studio = true;
        cfg.current_mut().exe = "Game.exe".into();
        cfg.duplicate();
        cfg.current_mut().desktop = true;
        let crate::Job::Auto(profiles, Err(_)) = software_links(&cfg) else {
            panic!()
        };
        assert!(profiles.iter().all(|p| !p.sends_usb() && !p.use_studio));
        assert_eq!(profiles[0].apps().next().unwrap(), "game.exe");
        assert!(profiles[1].desktop);
        assert!(cfg.profiles[0].sends_usb() && cfg.profiles[0].use_studio);
        let mut state = Resume {
            linked: true,
            hotkeys: true,
            assignments: false,
            fingerprint: fingerprint(&cfg).unwrap(),
        };
        assert!(!state.approved(&cfg));
        state.assignments = true;
        assert!(state.approved(&cfg));
        cfg.profiles[0].exe = "Other.exe".into();
        assert!(!state.approved(&cfg));
    }

    #[test]
    fn opt_in_is_local_bound_to_the_library_and_never_exported() {
        let mut cfg = Config::default();
        let dir = std::env::temp_dir().join(format!("rsyn-session-check-{}", std::process::id()));
        let path = dir.join("profils.json");
        cfg.save(&path).unwrap();
        assert_eq!(Resume::read(&path, &cfg).unwrap(), None);
        let state = Resume {
            assignments: true,
            hotkeys: false,
            linked: false,
            fingerprint: fingerprint(&cfg).unwrap(),
        };
        state.write(&path).unwrap();
        assert_eq!(Resume::read(&path, &cfg).unwrap(), Some(state));
        assert!(!fs::read_to_string(&path).unwrap().contains("fingerprint"));
        cfg.current_mut().assignments.gaming = true;
        assert!(Resume::read(&path, &cfg).is_err());
        fs::remove_file(dir.join("session.json")).unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

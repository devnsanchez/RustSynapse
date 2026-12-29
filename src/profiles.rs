use std::{
    fs,
    path::{Path, PathBuf},
};

use rustsynapse::{Device, Lighting, Reading, Settings, hardware::DockPalette, studio::Animation};
use serde::{Deserialize, Serialize};

use crate::{
    assignments,
    shortcuts::{self, Rule},
};

pub const MAX_PROFILES: usize = 128;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub exe: String,
    pub devices: [Settings; 2],
    #[serde(default = "dock_default")]
    pub dock: Lighting,
    #[serde(default)]
    pub include_dock: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge_palette: Option<DockPalette>,
    #[serde(default)]
    pub assignments: assignments::Bindings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<crate::live::Preset>,
    #[serde(default)]
    pub scene: rustsynapse::studio::Scene,
    // Omit empty presets to preserve existing library and session fingerprints.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<Animation>,
    #[serde(default)]
    pub use_studio: bool,
    #[serde(default)]
    pub desktop: bool,
    #[serde(default = "all_devices")]
    pub included: [bool; 2],
}

fn all_devices() -> [bool; 2] {
    [true; 2]
}
fn dock_default() -> Lighting {
    Settings::default().lighting
}
impl Profile {
    pub fn sends_usb(&self) -> bool {
        self.included.contains(&true) || self.include_dock
    }

    pub fn import_dock(&mut self, r: &Reading) {
        if let Some(v @ 0..=100) = r.brightness {
            self.dock.brightness = v;
        }
        if let Some(effect) = r
            .effect
            .filter(|e| rustsynapse::hardware::dock_effect_supported(*e))
        {
            self.dock.effect = effect;
        }
        if let Some(rgb) = r.rgb {
            self.dock.rgb = rgb;
        }
    }

    fn app_names(&self) -> impl Iterator<Item = &str> {
        self.exe
            .split([',', ';'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
    pub fn apps(&self) -> impl Iterator<Item = String> + '_ {
        self.app_names().map(str::to_lowercase)
    }
    pub fn settings(&self, device: Device) -> Settings {
        self.devices[device as usize]
    }

    pub fn import(&mut self, device: Device, reading: &Reading) {
        let s = &mut self.devices[device as usize];
        if let Some(v) = reading.brightness.filter(|&v| v <= 100) {
            s.lighting.brightness = v;
        }
        if let Some(v) = reading.effect {
            s.lighting.effect = v;
        }
        if let Some(v) = reading.rgb {
            s.lighting.rgb = v;
        }
        s.import_performance(reading);
        s.import_advanced(reading);
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub profiles: Vec<Profile>,
    pub selected: usize,
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub folders: std::collections::BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            profiles: vec![Profile {
                name: "Bureau".into(),
                exe: String::new(),
                devices: [Settings::default(); 2],
                dock: dock_default(),
                include_dock: false,
                charge_palette: None,
                assignments: Default::default(),
                live: None,
                scene: Default::default(),
                animation: None,
                use_studio: false,
                desktop: false,
                included: all_devices(),
            }],
            selected: 0,
            rules: Vec::new(),
            folders: Default::default(),
        }
    }
}

impl Config {
    pub fn current(&self) -> &Profile {
        &self.profiles[self.selected]
    }
    pub fn current_mut(&mut self) -> &mut Profile {
        &mut self.profiles[self.selected]
    }

    pub fn duplicate(&mut self) {
        if self.profiles.len() >= MAX_PROFILES {
            return;
        }
        let mut p = self.current().clone();
        p.exe.clear();
        p.desktop = false;
        let mut n = self.profiles.len() + 1;
        loop {
            p.name = format!("Profil {n}");
            if !self.profiles.iter().any(|other| other.name == p.name) {
                break;
            }
            n += 1;
        }
        self.selected = self.profiles.len();
        self.profiles.push(p);
    }

    pub fn referenced(&self) -> bool {
        self.profiles.iter().enumerate().any(|(i,p)|i!=self.selected && p.assignments.entries.iter().any(|e|{
            matches!(&e.action,assignments::Action::Command(c) if c.profile()==Some(self.current().name.as_str()))
        }))
    }
    pub fn rename_profile(&mut self, name: String) -> Result<(), String> {
        if self
            .profiles
            .iter()
            .enumerate()
            .any(|(i, p)| i != self.selected && p.name.trim().eq_ignore_ascii_case(name.trim()))
        {
            return Err("Ce nom de profil est déjà utilisé.".into());
        }
        let old = std::mem::replace(&mut self.current_mut().name, name.clone());
        for p in &mut self.profiles {
            for e in &mut p.assignments.entries {
                use crate::commands::Command;
                if let assignments::Action::Command(
                    Command::Profile(target) | Command::Lights(target, _),
                ) = &mut e.action
                    && *target == old
                {
                    target.clone_from(&name);
                }
            }
        }
        Ok(())
    }
    pub fn remove(&mut self) {
        if self.profiles.len() > 1 && !self.referenced() {
            self.profiles.remove(self.selected);
            self.selected = self.selected.min(self.profiles.len() - 1);
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.profiles.len() > MAX_PROFILES || self.selected >= self.profiles.len() {
            return Err("Liste de profils incorrecte.".into());
        }
        let mut apps = std::collections::BTreeSet::new();
        let mut names = std::collections::HashSet::new();
        let mut library = shortcuts::RuleSet::new(&self.rules);
        if self.profiles.iter().filter(|p| p.desktop).count() > 1 {
            return Err("Choisis un seul profil de retour au bureau.".into());
        }
        for (i, p) in self.profiles.iter().enumerate() {
            let name = p.name.trim();
            if p.dock.brightness > 100
                || !rustsynapse::hardware::dock_effect_supported(p.dock.effect)
            {
                return Err(format!("Éclairage du dock invalide pour « {name} »."));
            }
            if let Some(palette) = p.charge_palette {
                palette
                    .validate()
                    .map_err(|why| format!("Indicateur du dock de « {name} » invalide. {why}"))?;
            }
            p.scene.validate()?;
            if let Some(animation) = p.animation {
                animation
                    .validate()
                    .map_err(|e| format!("Animation Studio de « {name} » invalide. {e}"))?;
            }
            p.assignments.compile_with(&mut library)?;
            for e in &p.assignments.entries {
                if let crate::assignments::Action::Command(c) = &e.action
                    && let Some(target) = c.profile()
                    && !self.profiles.iter().any(|a| a.name == target)
                {
                    return Err(format!("Profil cible « {target} » introuvable."));
                }
            }
            if name.is_empty() || name.chars().count() > 32 || name.contains(char::is_control) {
                return Err(format!(
                    "Profil {} : le nom doit contenir 1 à 32 caractères.",
                    i + 1
                ));
            }
            if self.profiles.len() > 1 && !names.insert(name.to_lowercase()) {
                return Err(format!("Le nom « {name} » est déjà utilisé."));
            }
            if let Some(live) = &p.live {
                live.validate()?;
            }
            if p.exe.len() > 8192 || p.app_names().nth(32).is_some() {
                return Err(format!("Trop de programmes pour « {name} »."));
            }
            for exe in p.apps() {
                if !exe.ends_with(".exe")
                    || exe.len() <= 4
                    || exe.len() > 255
                    || exe.contains(['/', '\\', ':', '*', '?', '"', '|', '<', '>'])
                    || exe.contains(char::is_control)
                {
                    return Err(format!(
                        "{name} : indiquez uniquement le nom du fichier .exe."
                    ));
                }
                if let Some(exe) = apps.replace(exe) {
                    return Err(format!("Association en double pour {exe}."));
                }
            }
            if !Device::ALL.into_iter().all(|d| p.settings(d).valid_for(d)) {
                return Err(format!("Valeurs hors limites pour « {name} »."));
            }
        }
        if self.folders.iter().any(|(name, folder)| {
            !self.rules.iter().any(|r| r.name == *name)
                || folder.chars().count() > 64
                || folder.contains(char::is_control)
        }) {
            return Err("Dossier ou référence de macro incorrecte.".into());
        }
        // The selected index check guarantees at least one profile. Its
        // compilation validates every rule, even without any assignments.
        Ok(())
    }

    pub fn path() -> Result<PathBuf, String> {
        let dir = std::env::var_os("RUSTSYNAPSE_HOME")
            .map(PathBuf::from)
            .or_else(|| dirs::data_local_dir().map(|d| d.join("RustSynapse")))
            .ok_or("Dossier local Windows introuvable.")?;
        Ok(dir.join("profils.json"))
    }

    pub fn load_current() -> Result<(Option<Self>, bool), String> {
        let path = Self::path()?;
        let legacy = std::env::var_os("RUSTCONTROL_HOME")
            .map(PathBuf::from)
            .or_else(|| dirs::data_local_dir().map(|d| d.join("RustControl")))
            .map(|d| d.join("profils.json"));
        Self::prefer_current(
            &path,
            legacy
                .as_deref()
                .filter(|_| std::env::var_os("RUSTSYNAPSE_HOME").is_none()),
        )
    }

    fn prefer_current(path: &Path, legacy: Option<&Path>) -> Result<(Option<Self>, bool), String> {
        if let Some(current) = Self::load(path)? {
            return Ok((Some(current), false));
        }
        if let Some(legacy) = legacy
            && let Some(old) = Self::load(legacy)?
        {
            // Keep the old file untouched and defer creation to the user's first save.
            return Ok((Some(old), true));
        }
        Ok((None, false))
    }

    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        let data = match crate::transfer::read_limited(path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let config: Self = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        config.validate()?;
        Ok(Some(config))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if data.len() as u64 > crate::transfer::LIMIT {
            return Err("La bibliothèque dépasse 8 Mio.".into());
        }
        let parent = path.parent().ok_or("Chemin de profil invalide.")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        if let Some(previous) = Self::load(path)? {
            if previous == *self {
                // Re-arming a session must not rotate away the last distinct library.
                return Ok(());
            }
            let bytes = crate::transfer::read_limited(path).map_err(|e| e.to_string())?;
            Self::replace(&path.with_extension("precedent.json"), &bytes)?;
        }
        Self::replace(path, &data)
    }

    pub(crate) fn replace(path: &Path, data: &[u8]) -> Result<(), String> {
        use std::io::Write;
        let next = path.with_extension("json.new");
        let mut out = fs::File::create(&next).map_err(|e| e.to_string())?;
        out.write_all(data)
            .and_then(|_| out.sync_all())
            .map_err(|e| e.to_string())?;
        drop(out);
        fs::rename(&next, path).map_err(|e| e.to_string())
    }

    pub fn previous() -> Result<Self, String> {
        Self::load(&Self::path()?.with_extension("precedent.json"))?
            .ok_or("Aucune sauvegarde précédente. Elle sera créée au prochain enregistrement d’une modification.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustsynapse::studio::{Motion, Movement};

    #[test]
    fn profile_validation_checks_every_mapping_and_discards_parsed_rules() {
        use crate::assignments::{Action, Layer};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_A;

        let mut cfg = Config::default();
        cfg.duplicate();
        cfg.rules.push(Rule {
            name: "Essai".into(),
            trigger: "Ctrl+A".into(),
            sequence: "Ctrl+C".into(),
        });
        cfg.validate().unwrap();
        cfg.current_mut().assignments.layer = Layer::Ctrl;
        cfg.current_mut()
            .assignments
            .set(VK_A, true, Action::Disabled);
        cfg.selected = 0;
        assert_eq!(
            cfg.validate().unwrap_err(),
            "Un raccourci de macro utilise déjà cette affectation."
        );
        cfg.rules[0].trigger.clear();
        cfg.validate().unwrap();
        cfg.rules[0].trigger = "Ctrl+V".into();
        cfg.rules[0].sequence = "Ctrl+A".into();
        assert!(cfg.validate().is_err());
        cfg.rules[0].trigger.clear();
        cfg.validate().unwrap();
    }

    #[test]
    fn profile_validation_checks_unassigned_rules_and_preserves_error_order() {
        use crate::assignments::Action;

        let mut cfg = Config::default();
        cfg.duplicate();
        cfg.rules.push(Rule {
            name: "Essai".into(),
            sequence: "Macro Absente".into(),
            ..Rule::default()
        });
        let err = shortcuts::validate(&cfg.rules).unwrap_err();
        assert_eq!(cfg.validate().unwrap_err(), err);
        cfg.profiles[0]
            .assignments
            .set(5, false, Action::Text(String::new()));
        assert_eq!(
            cfg.validate().unwrap_err(),
            cfg.profiles[0].assignments.validate().unwrap_err()
        );
    }

    #[test]
    fn profile_validation_preserves_unicode_names_and_program_limit() {
        let mut cfg = Config::default();
        cfg.current_mut().name = "École".into();
        cfg.duplicate();
        cfg.current_mut().name = "  école  ".into();
        assert!(cfg.validate().unwrap_err().contains("déjà utilisé"));
        cfg.current_mut().name = "Jeux".into();
        cfg.current_mut().exe = (0..32)
            .map(|i| format!("Jeu{i}.exe"))
            .collect::<Vec<_>>()
            .join(" ;, ");
        cfg.validate().unwrap();
        cfg.current_mut().exe.push_str("; autre.exe");
        assert!(cfg.validate().unwrap_err().contains("Trop de programmes"));
    }

    #[test]
    #[ignore = "Mesure locale en release, sans accès matériel"]
    fn benchmark_profile_validation() {
        use std::{hint::black_box, time::Instant};

        for (profiles, rules, batch) in [(1, 0, 1000), (12, 32, 10), (MAX_PROFILES, 128, 1)] {
            let mut cfg = Config::default();
            for _ in 1..profiles {
                cfg.duplicate();
            }
            for (i, profile) in cfg.profiles.iter_mut().enumerate() {
                profile.exe = format!("App{i}.exe, Jeu{i}.exe");
            }
            cfg.rules = (0..rules)
                .map(|i| Rule {
                    name: format!("Action {i}"),
                    sequence: "Ctrl+C, 150 ms, Ctrl+V".into(),
                    ..Rule::default()
                })
                .collect();
            for _ in 0..5 {
                cfg.validate().unwrap();
            }
            let mut samples = [0; 31];
            for sample in &mut samples {
                let start = Instant::now();
                for _ in 0..batch {
                    black_box(&cfg).validate().unwrap();
                }
                *sample = start.elapsed().as_nanos() / batch;
            }
            samples.sort_unstable();
            println!(
                "{profiles} profils, {rules} macros, ns/validation p50={} p95={} max={}",
                samples[15], samples[29], samples[30]
            );
        }
    }

    #[test]
    fn dock_palette_is_optional_and_never_arms_usb_or_profile_writes() {
        let legacy = serde_json::to_value(Config::default()).unwrap();
        assert!(legacy["profiles"][0].get("charge_palette").is_none());
        let mut cfg: Config = serde_json::from_value(legacy).unwrap();
        cfg.current_mut().included = [false; 2];
        let palette = DockPalette {
            thresholds: [14, 33, 78],
            charging_only: false,
            ..Default::default()
        };
        cfg.current_mut().charge_palette = Some(palette);
        cfg.duplicate();
        cfg.current_mut().charge_palette = None;
        let mut loaded: Config =
            serde_json::from_slice(&serde_json::to_vec(&cfg).unwrap()).unwrap();
        loaded.validate().unwrap();
        assert_eq!(loaded.profiles[0].charge_palette, Some(palette));
        assert_eq!(loaded.current().charge_palette, None);
        assert!(loaded.profiles.iter().all(|p| !p.sends_usb()));
        loaded.profiles[0]
            .charge_palette
            .as_mut()
            .unwrap()
            .thresholds = [15, 15, 90];
        assert!(loaded.validate().is_err());
    }

    #[test]
    fn animation_is_optional_profile_local_and_independent_of_static_lighting() {
        let mut cfg = Config::default();
        let original = serde_json::to_vec(&cfg).unwrap();
        assert!(
            !serde_json::to_value(&cfg).unwrap()["profiles"][0]
                .as_object()
                .unwrap()
                .contains_key("animation")
        );
        let legacy: Config = serde_json::from_slice(&original).unwrap();
        assert_eq!(legacy.current().animation, None);
        let scene = legacy.current().scene.clone();
        let preset = Animation {
            motion: Motion {
                effect: Movement::Ripple,
                period_secs: 17,
                reverse: true,
            },
            stream_seconds: 1800,
        };
        cfg.current_mut().animation = Some(preset);
        cfg.duplicate();
        assert_eq!(cfg.current().animation, Some(preset));
        cfg.current_mut().animation = None;
        cfg.selected = 0;
        let encoded = serde_json::to_vec(&cfg).unwrap();
        let mut loaded: Config = serde_json::from_slice(&encoded).unwrap();
        loaded.validate().unwrap();
        assert_eq!(loaded.current().animation, Some(preset));
        assert_eq!(loaded.profiles[1].animation, None);
        assert_eq!(loaded.current().scene, scene);
        assert!(!loaded.current().use_studio);
        loaded.selected = 1;
        loaded.remove();
        loaded.current_mut().animation = None;
        assert_eq!(serde_json::to_vec(&loaded).unwrap(), original);
    }

    #[test]
    fn invalid_animation_data_is_rejected_even_on_an_unselected_profile() {
        let mut cfg = Config::default();
        cfg.duplicate();
        let mut preset = Animation {
            motion: Motion {
                effect: Movement::Wave,
                ..Motion::default()
            },
            stream_seconds: Animation::DEFAULT_SECONDS,
        };
        cfg.profiles[0].animation = Some(preset);
        cfg.validate().unwrap();
        let mut value = serde_json::to_value(&cfg).unwrap();
        value["profiles"][0]["animation"]["autostart"] = true.into();
        assert!(serde_json::from_value::<Config>(value).is_err());
        for seconds in [1, 299, 1801, u32::MAX] {
            preset.stream_seconds = seconds;
            cfg.profiles[0].animation = Some(preset);
            assert!(cfg.validate().is_err());
        }
        preset.stream_seconds = 0;
        for period in [0, 1, 21, u8::MAX] {
            preset.motion.period_secs = period;
            cfg.profiles[0].animation = Some(preset);
            assert!(cfg.validate().is_err());
        }
        preset.motion = Motion::default();
        cfg.profiles[0].animation = Some(preset);
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn migrates_old_format_without_overwrite_and_prefers_new_library() {
        let dir = std::env::temp_dir().join(format!("rsyn-legacy-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = dir.join("old.json");
        let new = dir.join("new.json");
        let mut value = serde_json::to_value(Config::default()).unwrap();
        value["profiles"][0]
            .as_object_mut()
            .unwrap()
            .retain(|k, _| matches!(k.as_str(), "exe" | "name" | "devices"));
        for device in value["profiles"][0]["devices"].as_array_mut().unwrap() {
            device
                .as_object_mut()
                .unwrap()
                .retain(|k, _| matches!(k.as_str(), "dpi" | "hz" | "lighting"));
        }
        let bytes = serde_json::to_vec(&value).unwrap();
        fs::write(&old, &bytes).unwrap();
        let (cfg, migrated) = Config::prefer_current(&new, Some(&old)).unwrap();
        assert!(migrated && !new.exists());
        let mut cfg = cfg.unwrap();
        cfg.current_mut().name = "Nouveau".into();
        cfg.save(&new).unwrap();
        assert_eq!(
            Config::prefer_current(&new, Some(&old)).unwrap(),
            (Some(cfg), false)
        );
        assert_eq!(fs::read(&old).unwrap(), bytes);
        fs::write(&new, b"invalid").unwrap();
        assert!(Config::prefer_current(&new, Some(&old)).is_err());
        fs::remove_file(old).unwrap();
        fs::remove_file(new).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn multiple_links_must_be_unique() {
        let mut c = Config::default();
        c.current_mut().exe = "One.exe, TWO.exe".into();
        assert!(c.validate().is_ok());
        c.duplicate();
        c.current_mut().exe = "two.EXE".into();
        assert!(c.validate().is_err());
    }
    #[test]
    fn import_keeps_unavailable_values() {
        let mut cfg = Config::default();
        let reading = Reading {
            brightness: Some(33),
            dpi: Some(3200),
            ..Reading::default()
        };
        cfg.current_mut().import(Device::Mouse, &reading);
        let s = cfg.current().settings(Device::Mouse);
        assert_eq!((s.dpi, s.hz, s.lighting.brightness), (3200, 1000, 33));
        assert_eq!(
            cfg.current().settings(Device::Keyboard),
            Settings::default()
        );
    }

    #[test]
    fn invalid_file_cannot_select_an_out_of_bounds_profile() {
        let cfg = Config {
            selected: 1,
            ..Config::default()
        };
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn duplicate_has_no_link_and_ambiguous_names_are_rejected() {
        let mut cfg = Config::default();
        cfg.current_mut().exe = "game.exe".into();
        cfg.duplicate();
        assert_eq!(cfg.current().exe, "");
        cfg.current_mut().exe = "GAME.exe".into();
        assert!(cfg.validate().is_err());
        cfg.remove();
        assert_eq!(cfg.current().name, "Bureau");
    }

    #[test]
    fn linked_profiles_survive_rename_and_cannot_be_removed() {
        use crate::{assignments::Action, commands::Command};
        let mut cfg = Config::default();
        cfg.duplicate();
        let original = cfg.profiles[1].name.clone();
        cfg.profiles[0].assignments.set(
            0x74,
            false,
            Action::Command(Command::Lights(original, Device::Keyboard)),
        );
        assert!(cfg.referenced());
        cfg.remove();
        assert_eq!(cfg.profiles.len(), 2);
        cfg.rename_profile("Jeu".into()).unwrap();
        assert!(cfg.validate().is_ok());
        assert_eq!(
            cfg.profiles[0].assignments.get(0x74, false),
            Action::Command(Command::Lights("Jeu".into(), Device::Keyboard))
        );
    }

    #[test]
    fn invalid_settings_cannot_replace_saved_profile() {
        let path =
            std::env::temp_dir().join(format!("rustsynapse-test-{}.json", std::process::id()));
        let mut cfg = Config::default();
        cfg.save(&path).unwrap();
        cfg.duplicate();
        cfg.save(&path).unwrap();
        let saved = cfg.clone();
        cfg.current_mut().devices[0].hz = 123;
        assert!(cfg.save(&path).is_err());
        let loaded = Config::load(&path).unwrap();
        let backup = path.with_extension("precedent.json");
        saved.save(&path).unwrap();
        assert_eq!(Config::load(&backup).unwrap(), Some(Config::default()));
        fs::remove_file(backup).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(Some(saved), loaded);
    }
}

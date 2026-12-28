//! Huntsman V3 Pro native gamepad report mode. Protocol references from
//! OpenSynapse (AGPL-3.0-only), RazerAnalogJoystickProtocol.cs,
//! RazerHidDeviceService.AnalogJoystick.cs and RazerHidMappingFunctions.
//! The report switch is independent of the mapping table. No 02:39, no
//! binding changes and no automatic write at startup or on profile change.
use super::{groups::Bank, *};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub slot: u8,
    pub enabled: bool,
    pub mapping: Option<u8>,
    pub original: Option<bool>,
    bank: Bank,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    bank: Bank,
    enabled: bool,
}

impl Saved {
    fn load(dir: &Path, bank: Bank) -> Result<Option<bool>, String> {
        let file = match fs::File::open(bank.path(dir).join("manette-v1.json")) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Sauvegarde du mode manette inaccessible. {e}")),
        };
        let saved: Self =
            serde_json::from_reader(file).map_err(|_| "Sauvegarde du mode manette illisible.")?;
        if saved.bank != bank {
            return Err("Le profil ou le clavier ne correspond pas à la sauvegarde.".into());
        }
        Ok(Some(saved.enabled))
    }
    fn save(self, dir: &Path) -> Result<(), String> {
        let folder = self.bank.path(dir);
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let data = serde_json::to_vec_pretty(&self).map_err(|e| e.to_string())?;
        fs::File::create_new(folder.join("manette-v1.json"))
            .and_then(|mut file| {
                file.write_all(&data)?;
                file.sync_all()
            })
            .map_err(|e| format!("Écriture de la sauvegarde du mode manette impossible. {e}"))?;
        if Self::load(dir, self.bank)? != Some(self.enabled) {
            return Err("Sauvegarde du mode manette non confirmée.".into());
        }
        Ok(())
    }
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    fn report_mode(&self) -> Result<bool, String> {
        match self.get(2, 0xb8, 1, &[0], 1)?.as_slice() {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err("Mode manette non reconnu. Aucune modification.".into()),
        }
    }

    fn joystick_state(&self, dir: &Path) -> Result<State, String> {
        let bank = self.analog_bank()?;
        let slot = bank.slot;
        let enabled = self.report_mode()?;
        // Mapping mode is optional on some revisions. Never infer its meaning.
        let mapping = match self.get(2, 0xb9, 2, &[slot, 0], 2) {
            Ok(reply) if reply.len() == 2 && reply[0] == slot => Some(reply[1]),
            Ok(_) => return Err("Mode d’affectation d’une autre mémoire.".into()),
            Err(_) => None,
        };
        if self.report_mode()? != enabled || self.analog_bank()? != bank {
            return Err("Le mode ou le profil du clavier a changé. Relis le mode manette.".into());
        }
        let original = Saved::load(dir, bank)?;
        Ok(State {
            slot,
            enabled,
            mapping,
            original,
            bank,
        })
    }

    // Check both views of system keys before enabling a report that could
    // divert essential controls away from the keyboard. Never rewrite a key.
    fn guard_system_keys(&self, slot: u8) -> Result<(), String> {
        for id in [110, 15, 16, 76, 43, 44, 57, 58, 127, 60, 61, 62, 129, 64] {
            let header = [slot, id, 0];
            let a = self.get(2, 0x9e, 10, &header, 10)?;
            let b = self.get(2, 0x8d, 10, &header, 5)?;
            if a.len() != 10
                || a[..3] != header
                || b.len() > 10
                || b != a[..b.len()]
                || a[4] > 5
                || a[3] == 0x10
            {
                return Err("Une touche système est affectée à la manette ou non confirmée. Activation bloquée.".into());
            }
        }
        Ok(())
    }

    fn change_joystick(
        &self,
        before: State,
        enabled: bool,
        dir: &Path,
        blocked: impl Fn() -> bool,
    ) -> Result<State, String> {
        if enabled == before.enabled {
            return Err("Ce mode est déjà actif.".into());
        }
        if blocked() || self.joystick_state(dir)? != before {
            return Err("Mode manette ou profil modifié. Relis le clavier.".into());
        }
        if enabled {
            self.guard_system_keys(before.slot)?;
        }
        if before.original.is_none() {
            Saved {
                bank: before.bank,
                enabled: before.enabled,
            }
            .save(dir)?;
        }
        let prepared = State {
            original: Some(before.original.unwrap_or(before.enabled)),
            ..before
        };
        if self.joystick_state(dir)? != prepared || blocked() {
            return Err("État ou sauvegarde modifiés avant l’envoi.".into());
        }
        let target = State {
            enabled,
            ..prepared
        };
        let ack = self.set(2, 0x38, &[u8::from(enabled)]);
        let observed = self.joystick_state(dir);
        if ack.is_ok() && observed == Ok(target) {
            return Ok(target);
        }
        let cause = ack
            .err()
            .or_else(|| observed.err())
            .unwrap_or_else(|| "Le clavier n’a pas confirmé le mode demandé.".into());
        let rollback = || -> Result<(), String> {
            let current = self.joystick_state(dir)?;
            if current == prepared {
                return Ok(());
            }
            if current != target || blocked() {
                return Err("Profil, application ou réglages modifiés.".into());
            }
            let ack = self.set(2, 0x38, &[u8::from(before.enabled)]);
            if self.joystick_state(dir)? != prepared {
                return Err(ack
                    .err()
                    .unwrap_or_else(|| "Mode initial non confirmé.".into()));
            }
            Ok(())
        };
        match rollback() {
            Ok(()) => Err(format!("{cause} Mode initial vérifié.")),
            Err(e) => Err(format!(
                "{cause} {e} Relis le mode manette pour restaurer l’original."
            )),
        }
    }
}

/// A read never changes the controller report or any key assignment.
pub fn read(dir: &Path) -> Result<State, String> {
    let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
    session(Device::Keyboard, endpoint).joystick_state(dir)
}

/// Call only after explicit confirmation of the displayed report mode.
pub fn apply(
    before: State,
    enabled: bool,
    dir: &Path,
    blocked: impl Fn() -> bool,
) -> Result<State, String> {
    let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
    session(Device::Keyboard, endpoint).change_joystick(before, enabled, dir, blocked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn report_toggle_is_guarded_reversible_and_never_touches_key_assignments() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "rustsynapse-controller-{}-{nonce}",
            std::process::id()
        ));
        let mode = Cell::new(0);
        let mapping = Cell::new(1);
        let writes = Cell::new(0);
        let fail_ack = Cell::new(false);
        let critical = Cell::new(false);
        let profile = Cell::new(4);
        let io = Session {
            device: Device::Keyboard,
            pid: PID,
            exchange: |p: &Packet| {
                let args = &p[9..9 + usize::from(p[6])];
                Ok(match (p[7], p[8]) {
                    (0, 0x82) => b"MOCK1234".to_vec(),
                    (5, 0x84) => vec![1],
                    (5, 0x88) => {
                        let mut b = vec![1, 0, 0, 0, 64];
                        b.extend([profile.get(); 16]);
                        b
                    }
                    (2, 0xb8) => {
                        assert_eq!(args, [0]);
                        vec![mode.get()]
                    }
                    (2, 0xb9) => {
                        assert_eq!(args, [1, 0]);
                        vec![mapping.get(), 0]
                    }
                    (2, 0x9e | 0x8d) => {
                        let mut b = args[..3].to_vec();
                        assert_eq!((b[0], b[2]), (1, 0));
                        b.extend(if critical.get() && b[1] == 43 {
                            [16, 1, 32, 0, 0, 0, 0]
                        } else {
                            [2, 2, 0, 40, 0, 0, 0]
                        });
                        b
                    }
                    (2, 0x38) => {
                        assert_eq!(args.len(), 1);
                        assert!(args[0] <= 1);
                        writes.set(writes.get() + 1);
                        mode.set(args[0]);
                        if fail_ack.replace(false) {
                            return Err("Erreur d’envoi".into());
                        }
                        vec![]
                    }
                    _ => panic!("unexpected command"),
                })
            },
        };
        let state = io.joystick_state(&base).unwrap();
        assert_eq!(
            (state.enabled, state.original, state.mapping),
            (false, None, Some(0))
        );
        assert!(io.change_joystick(state, true, &base, || true).is_err());
        critical.set(true);
        assert!(io.change_joystick(state, true, &base, || false).is_err());
        critical.set(false);
        profile.set(7);
        assert!(io.change_joystick(state, true, &base, || false).is_err());
        profile.set(4);
        mapping.set(2);
        assert!(io.joystick_state(&base).is_err());
        mapping.set(1);
        mode.set(9);
        assert!(io.joystick_state(&base).is_err());
        mode.set(0);
        assert_eq!(writes.get(), 0);
        assert!(!base.exists());
        let enabled = io.change_joystick(state, true, &base, || false).unwrap();
        assert_eq!((enabled.enabled, enabled.original), (true, Some(false)));
        let restored = io.change_joystick(enabled, false, &base, || false).unwrap();
        assert_eq!((restored.enabled, restored.original), (false, Some(false)));
        fail_ack.set(true);
        assert!(io.change_joystick(restored, true, &base, || false).is_err());
        assert_eq!(io.joystick_state(&base).unwrap(), restored);
        assert_eq!(writes.get(), 4);
        let folder = state.bank.path(&base);
        fs::remove_file(folder.join("manette-v1.json")).unwrap();
        fs::remove_dir(folder).unwrap();
        fs::remove_dir(base).unwrap();
    }
}

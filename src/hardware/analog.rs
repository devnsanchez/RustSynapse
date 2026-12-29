//! Huntsman V3 Pro (02A6) actuation and Rapid Trigger.
//! Wire definitions from A1mAssist/OpenSynapse 11bd494 (AGPL-3.0-only):
//! RazerAnalogKeyProtocol, RazerAnalogActuationCatalog, AnalogKeyViewModels.
//! No blind driver-mode changes, no slot switching, no writes on launch.
use super::{Endpoint, Packet, Session, onboard, session};
use crate::Device;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

pub mod depth;
mod groups;
pub mod joystick;
pub use groups::{Change, Edit, Group, apply_group, read_group};

const PID: u16 = 0x02a6;
const TENTH_MM: u16 = 1638;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub struct Values {
    /// Distances in tenths of a millimeter.
    pub press: u8,
    pub rapid: bool,
    pub up: u8,
    pub down: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    identity: u64,
    slot: u8,
    id: u8,
    release: u16,
    press: u16,
    rapid: bool,
    up: u16,
    down: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub id: u8,
    pub slot: u8,
    pub values: Values,
    current: Record,
    original: Option<Record>,
}

impl Snapshot {
    pub fn original(&self) -> Option<Values> {
        self.original
            .filter(|s| *s != self.current)
            .map(Record::values)
    }
}

// Additional physical switches from AnalogKeyboardLayouts and
// RazerHuntsmanV3ProKeys. Only their travel is edited. This does not expose
// the corresponding protected keys in the OBM remapping table. Fn is firmware-only.
const EXTRA: &[(usize, usize, u8, &str)] = &[
    (0, 1, 110, "Échap"),
    (0, 11, 120, "F9"),
    (0, 12, 121, "F10"),
    (0, 13, 122, "F11"),
    (0, 14, 123, "F12"),
    (0, 17, 126, "Pause"),
    (1, 14, 15, "Retour arrière"),
    (1, 18, 90, "Verr. numérique"),
    (2, 1, 16, "Tab"),
    (2, 15, 76, "Suppr."),
    (3, 1, 30, "Verr. maj."),
    (3, 14, 43, "Entrée"),
    (4, 1, 44, "Maj gauche"),
    (4, 14, 57, "Maj droite"),
    (5, 1, 58, "Ctrl gauche"),
    (5, 2, 127, "Windows"),
    (5, 3, 60, "Alt"),
    (5, 7, 61, "Espace"),
    (5, 11, 62, "AltGr"),
    (5, 13, 129, "Menu"),
    (5, 14, 64, "Ctrl droit"),
];

pub fn keys() -> impl Iterator<Item = (u8, &'static str)> {
    onboard::sources(Device::Keyboard)
        .iter()
        .copied()
        .filter(|(id, _)| *id < 200)
        .chain(EXTRA.iter().map(|&(_, _, id, name)| (id, name)))
}

pub fn keyboard_id(index: usize) -> Option<u8> {
    onboard::keyboard_id(index).or_else(|| {
        EXTRA
            .iter()
            .find(|&&(row, col, _, _)| row * crate::studio::COLS + col == index)
            .map(|key| key.2)
    })
}

fn clean_id(id: u8) -> bool {
    keys().any(|entry| entry.0 == id)
}

fn units(raw: u16) -> u8 {
    ((u32::from(raw) + u32::from(TENTH_MM) / 2) / u32::from(TENTH_MM)) as u8
}

impl Record {
    pub(super) fn recovery_target(
        self,
        profile: Option<[u8; 16]>,
    ) -> Result<(Device, u64, std::path::PathBuf), String> {
        self.validate()?;
        let dir = match profile {
            Some(profile) if profile == [0; 16] || profile == [255; 16] => {
                return Err("Mémoire analogique inconnue.".into());
            }
            Some(profile) => groups::Bank {
                identity: self.identity,
                slot: self.slot,
                profile,
            }
            .path(Path::new("")),
            None => std::path::PathBuf::new(),
        };
        Ok((Device::Keyboard, self.identity, self.backup_path(&dir)))
    }

    fn validate(self) -> Result<Self, String> {
        if self.identity == 0
            || !clean_id(self.id)
            || !(1..=5).contains(&self.slot)
            || self.press < TENTH_MM
            || self.release > self.press
            || self.up < TENTH_MM
            || self.down < TENTH_MM
        {
            return Err("Mesures analogiques non reconnues. Écriture bloquée.".into());
        }
        Ok(self)
    }

    fn values(self) -> Values {
        Values {
            press: units(self.press),
            rapid: self.rapid,
            up: units(self.up),
            down: units(self.down),
        }
    }

    fn edited(self, next: Values) -> Result<Self, String> {
        if [next.press, next.up, next.down]
            .iter()
            .any(|n| !(1..=40).contains(n))
        {
            return Err("Les distances doivent rester entre 0,1 et 4,0 mm.".into());
        }
        // Retain original raw values (e.g. 0xffff) for unchanged controls.
        let mut result = self;
        if next.press != units(self.press) {
            result.press = u16::from(next.press) * TENTH_MM;
            result.release = (result.press - TENTH_MM).max(256);
        }
        result.rapid = next.rapid;
        if next.up != units(self.up) {
            result.up = u16::from(next.up) * TENTH_MM;
        }
        if next.down != units(self.down) {
            result.down = u16::from(next.down) * TENTH_MM;
        }
        result.validate()
    }

    fn backup_path(self, dir: &Path) -> std::path::PathBuf {
        dir.join(format!(
            "Huntsman-{:016x}-{}-{}.json",
            self.identity, self.slot, self.id
        ))
    }

    fn load(self, dir: &Path) -> Result<Option<Self>, String> {
        let file = match fs::File::open(self.backup_path(dir)) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Sauvegarde inaccessible. {e}")),
        };
        let saved: Self =
            serde_json::from_reader(file).map_err(|_| "Sauvegarde analogique illisible.")?;
        if (saved.identity, saved.slot, saved.id) != (self.identity, self.slot, self.id) {
            return Err("Sauvegarde d’une autre touche, mémoire ou unité.".into());
        }
        saved.validate().map(Some)
    }

    fn preserve(self, dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let data = serde_json::to_vec_pretty(&self).map_err(|e| e.to_string())?;
        fs::File::create_new(self.backup_path(dir))
            .and_then(|mut file| {
                file.write_all(&data)?;
                file.sync_all()
            })
            .map_err(|e| format!("Écriture de la sauvegarde impossible. {e}"))?;
        if self.load(dir)? != Some(self) {
            return Err("Sauvegarde non confirmée.".into());
        }
        Ok(())
    }
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    fn read_key(&self, id: u8) -> Result<Record, String> {
        if self.device != Device::Keyboard || self.pid != PID || !clean_id(id) {
            return Err("Choisis une touche analogique compatible du Huntsman V3 Pro.".into());
        }
        let slot = self.mapping_slot()?;
        let identity = self
            .mapping_identity()
            .ok_or("Identification du clavier impossible.")?;
        let header = [0, slot, id];
        let band = self.get(2, 0x99, 7, &header, 7)?;
        let rapid = self.get(2, 0x9a, 8, &header, 8)?;
        if band.len() != 7
            || rapid.len() != 8
            || band[..3] != header
            || rapid[..3] != header
            || rapid[3] > 1
            || self.mapping_slot()? != slot
        {
            return Err("La touche ou la mémoire ne correspond pas à la demande.".into());
        }
        Record {
            id,
            slot,
            identity,
            release: u16::from_be_bytes([band[3], band[4]]),
            press: u16::from_be_bytes([band[5], band[6]]),
            rapid: rapid[3] == 1,
            up: u16::from_be_bytes([rapid[4], rapid[5]]),
            down: u16::from_be_bytes([rapid[6], rapid[7]]),
        }
        .validate()
    }

    fn read_analog(&self, id: u8, dir: &Path) -> Result<Snapshot, String> {
        let current = self.read_key(id)?;
        Ok(Snapshot {
            id,
            slot: current.slot,
            values: current.values(),
            current,
            original: current.load(dir)?,
        })
    }

    fn change_analog(
        &self,
        before: Snapshot,
        edit: Option<Values>,
        dir: &Path,
        blocked: impl Fn() -> bool,
    ) -> Result<Snapshot, String> {
        let next = match edit {
            Some(values) => before.current.edited(values)?,
            None => before.original.ok_or("Aucune sauvegarde d’origine.")?,
        };
        if before.current == next {
            return Err("Réglages déjà actifs.".into());
        }
        if blocked() || self.read_analog(before.id, dir)? != before {
            return Err("Synapse actif ou réglages modifiés. Relis la touche.".into());
        }
        if before.original.is_none() {
            before.current.preserve(dir)?;
        }
        let original = before.original.unwrap_or(before.current);
        let mut expected = before.current;
        let mut checked_write = |cmd, args: &[u8], desired: Record| -> Result<(), String> {
            if self.read_key(before.id)? != expected
                || expected.load(dir)? != Some(original)
                || blocked()
            {
                return Err("État ou sauvegarde modifiés. Relis la touche.".into());
            }
            self.set(2, cmd, args)?;
            if self.read_key(before.id)? != desired {
                return Err("Le clavier n’a pas confirmé les valeurs demandées.".into());
            }
            expected = desired;
            Ok(())
        };
        let warn = |why: String| {
            format!("{why} Modification partielle possible. Relis la touche avant de réessayer.")
        };
        if (before.current.press, before.current.release) != (next.press, next.release) {
            let [rh, rl] = next.release.to_be_bytes();
            let [ph, pl] = next.press.to_be_bytes();
            checked_write(
                0x19,
                &[0, next.slot, next.id, rh, rl, ph, pl],
                Record {
                    press: next.press,
                    release: next.release,
                    ..before.current
                },
            )
            .map_err(warn)?;
        }
        if (before.current.rapid, before.current.up, before.current.down)
            != (next.rapid, next.up, next.down)
        {
            let [uh, ul] = next.up.to_be_bytes();
            let [dh, dl] = next.down.to_be_bytes();
            checked_write(
                0x1a,
                &[0, next.slot, next.id, next.rapid as u8, uh, ul, dh, dl],
                next,
            )
            .map_err(warn)?;
        }
        Ok(Snapshot {
            current: expected,
            values: expected.values(),
            original: Some(original),
            ..before
        })
    }
}

pub fn read(id: u8, dir: &Path) -> Result<Snapshot, String> {
    let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
    session(Device::Keyboard, endpoint).read_analog(id, dir)
}

/// An absent edit explicitly requests the verified original from disk.
pub fn apply(
    before: Snapshot,
    edit: Option<Values>,
    dir: &Path,
    blocked: impl Fn() -> bool,
) -> Result<Snapshot, String> {
    let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
    session(Device::Keyboard, endpoint).change_analog(before, edit, dir, blocked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn live_threshold_bytes_decode_and_roundtrip_without_cross_field_changes() {
        let record = Record {
            identity: 1,
            id: 17,
            slot: 1,
            press: 32760,
            release: 31122,
            rapid: false,
            up: 1638,
            down: 1638,
        };
        assert_eq!(
            record.values(),
            Values {
                press: 20,
                rapid: false,
                up: 1,
                down: 1
            }
        );
        for press in 1..=40 {
            let next = record
                .edited(Values {
                    press,
                    ..record.values()
                })
                .unwrap();
            assert_eq!(next.values().press, press);
            assert_eq!(next.release, (next.press - 1638).max(256));
            assert_eq!((next.up, next.down), (1638, 1638));
        }
        let raw = Record {
            press: 65535,
            ..record
        };
        assert_eq!(raw.edited(raw.values()).unwrap(), raw);
        for bad in [0, 41, 255] {
            assert!(
                record
                    .edited(Values {
                        down: bad,
                        ..record.values()
                    })
                    .is_err()
            );
        }
    }

    #[test]
    fn reject_other_key_or_other_pid_without_writing() {
        for pid in [0x0292, PID] {
            let keyboard = Session {
                device: Device::Keyboard,
                pid,
                exchange: |p: &Packet| {
                    assert_eq!(pid, PID);
                    Ok(match (p[7], p[8]) {
                        (0, 0x82) => b"MOCK1234".to_vec(),
                        (5, 0x84) => vec![1],
                        (2, 0x99) => vec![0, 1, 18, 121, 146, 127, 248],
                        (2, 0x9a) => vec![0, 1, 17, 0, 6, 102, 6, 102],
                        _ => panic!("unexpected exchange"),
                    })
                },
            };
            assert!(keyboard.read_key(17).is_err());
            assert!(keyboard.read_key(200).is_err());
        }
    }

    #[test]
    fn analog_write_has_stable_target_backup_readback_and_exact_restore() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("rustsynapse-analog-{}-{nonce}", std::process::id()));
        let band = Cell::new([0, 1, 17, 121, 146, 127, 248]);
        let trigger = Cell::new([0, 1, 17, 0, 6, 102, 6, 102]);
        let slot = Cell::new(1);
        let writes = Cell::new(0);
        let skip = Cell::new(false);
        let keyboard = Session {
            device: Device::Keyboard,
            pid: PID,
            exchange: |p: &Packet| {
                match (p[7], p[8]) {
                    (0, 0x82) => return Ok(b"MOCK1234".to_vec()),
                    (5, 0x84) => return Ok(vec![slot.get()]),
                    (2, 0x99) => return Ok(band.get().to_vec()),
                    (2, 0x9a) => return Ok(trigger.get().to_vec()),
                    (2, 0x19) => {
                        assert_eq!(p[6], 7);
                        if !skip.get() {
                            band.set(p[9..16].try_into().unwrap());
                        }
                    }
                    (2, 0x1a) => {
                        assert_eq!(p[6], 8);
                        trigger.set(p[9..17].try_into().unwrap());
                    }
                    _ => panic!("unexpected command"),
                }
                assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
                assert_eq!(p[9..12], [0, 1, 17]);
                writes.set(writes.get() + 1);
                Ok(vec![])
            },
        };
        let initial = keyboard.read_analog(17, &dir).unwrap();
        let wanted = Values {
            press: 1,
            rapid: true,
            up: 2,
            down: 3,
        };
        assert!(
            keyboard
                .change_analog(initial, Some(wanted), &dir, || true)
                .is_err()
        );
        slot.set(2);
        assert!(
            keyboard
                .change_analog(initial, Some(wanted), &dir, || false)
                .is_err()
        );
        assert_eq!(writes.get(), 0);
        assert!(!dir.exists());
        slot.set(1);
        let result = keyboard
            .change_analog(initial, Some(wanted), &dir, || false)
            .unwrap();
        assert_eq!(band.get(), [0, 1, 17, 1, 0, 6, 102]);
        assert_eq!(trigger.get(), [0, 1, 17, 1, 12, 204, 19, 50]);
        assert_eq!(result.values, wanted);
        assert_eq!(result.original(), Some(initial.values));
        let restored = keyboard
            .change_analog(result, None, &dir, || false)
            .unwrap();
        assert_eq!(restored.current, initial.current);
        assert_eq!(writes.get(), 4);
        skip.set(true);
        assert!(
            keyboard
                .change_analog(restored, Some(wanted), &dir, || false)
                .is_err()
        );
        assert_eq!(writes.get(), 5);
        let backup = initial.current.backup_path(&dir);
        fs::write(&backup, b"{}").unwrap();
        assert!(
            keyboard
                .change_analog(restored, Some(wanted), &dir, || false)
                .is_err()
        );
        assert_eq!(writes.get(), 5);
        fs::remove_file(backup).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

//! Huntsman V3 Pro (02A6), legacy single pair Snap Tap.
//! Based on A1mAssist/OpenSynapse 11bd494 (AGPL-3.0-only):
//! RazerAnalogKeyProtocol, RazerHidDeviceService.SnapTap, AnalogKeyboardLayouts.
//! Never switches mode, changes profile, or guesses an alternative SET command.
use super::{Endpoint, Packet, Session, analog, session};
use crate::Device;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
};

const PID: u16 = 0x02a6;

/// Intersection of the supported French analog selectors and the 02A6
/// Snap Tap catalog. The two ISO-only switches are absent in the latter.
pub fn supported(id: u8) -> bool {
    !matches!(id, 42 | 45 | 127 | 129) && analog::keys().any(|entry| entry.0 == id)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Values {
    pub enabled: bool,
    pub pair: [u8; 2],
}

impl Values {
    pub fn valid(self) -> bool {
        let [a, b] = self.pair;
        (!self.enabled && [a, b] == [0, 0]) || (a != b && supported(a) && supported(b))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    identity: u64,
    slot: u8,
    values: Values,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Snapshot {
    current: Record,
    saved: Option<Record>,
}

impl Snapshot {
    pub fn values(self) -> Values {
        self.current.values
    }
    pub fn slot(self) -> u8 {
        self.current.slot
    }
    pub fn original(self) -> Option<Values> {
        self.saved.filter(|s| *s != self.current).map(|s| s.values)
    }
}

impl Record {
    pub(super) fn recovery_target(self) -> Result<(Device, u64, std::path::PathBuf), String> {
        if self.identity == 0 || !(1..=5).contains(&self.slot) || !self.values.valid() {
            return Err("Sauvegarde Snap Tap invalide.".into());
        }
        Ok((Device::Keyboard, self.identity, self.path(Path::new(""))))
    }

    fn path(self, dir: &Path) -> std::path::PathBuf {
        dir.join(format!(
            "SnapTap-02A6-{:016x}-{}.json",
            self.identity, self.slot
        ))
    }
    fn load(self, dir: &Path) -> Result<Option<Self>, String> {
        let file = match fs::File::open(self.path(dir)) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("Sauvegarde Snap Tap inaccessible. {error}")),
        };
        let saved: Self =
            serde_json::from_reader(file).map_err(|_| "Sauvegarde Snap Tap illisible.")?;
        if saved.slot != self.slot || saved.identity != self.identity || !saved.values.valid() {
            return Err("Sauvegarde Snap Tap invalide ou destinée à une autre mémoire.".into());
        }
        Ok(Some(saved))
    }
    fn preserve(self, dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(&self).map_err(|e| e.to_string())?;
        fs::File::create_new(self.path(dir))
            .and_then(|mut file| {
                file.write_all(&bytes)?;
                file.sync_all()
            })
            .map_err(|e| format!("Sauvegarde Snap Tap impossible. {e}"))?;
        if self.load(dir)? != Some(self) {
            return Err("Sauvegarde Snap Tap non confirmée.".into());
        }
        Ok(())
    }
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    fn snap_pair(&self) -> Result<Record, String> {
        if self.device != Device::Keyboard || self.pid != PID {
            return Err("Snap Tap nécessite le Huntsman V3 Pro 02A6.".into());
        }
        let slot = self.mapping_slot()?;
        let identity = self
            .mapping_identity()
            .filter(|v| *v != 0)
            .ok_or("Identification du clavier impossible.")?;
        let reply = self.get(2, 0xa1, 4, &[slot], 4)?;
        if reply.len() != 4 || reply[0] != slot || reply[1] > 1 || self.mapping_slot()? != slot {
            return Err("Réponse Snap Tap non reconnue.".into());
        }
        let values = Values {
            enabled: reply[1] == 1,
            pair: [reply[2], reply[3]],
        };
        if !values.valid() {
            return Err("Paire Snap Tap non reconnue. Écriture bloquée.".into());
        }
        Ok(Record {
            slot,
            identity,
            values,
        })
    }

    fn read_snap(&self, dir: &Path) -> Result<Snapshot, String> {
        let current = self.snap_pair()?;
        Ok(Snapshot {
            current,
            saved: current.load(dir)?,
        })
    }

    fn write_snap(
        &self,
        before: Snapshot,
        edit: Option<Values>,
        dir: &Path,
        blocked: impl Fn() -> bool,
    ) -> Result<Snapshot, String> {
        let next = edit
            .or(before.original())
            .ok_or("Aucune sauvegarde Snap Tap à restaurer.")?;
        if !next.valid() || next == before.values() || (edit.is_some() && next.pair == [0, 0]) {
            return Err("Choisis deux touches différentes et un réglage à modifier.".into());
        }
        if blocked() || self.read_snap(dir)? != before {
            return Err("Synapse actif ou réglages modifiés. Relis la paire.".into());
        }
        if before.saved.is_none() {
            before.current.preserve(dir)?;
        }
        let original = before.saved.unwrap_or(before.current);
        let expected = Snapshot {
            saved: Some(original),
            ..before
        };
        if self.read_snap(dir)? != expected || blocked() {
            return Err("Le clavier, la mémoire ou la sauvegarde a changé. Relis la paire.".into());
        }
        let [a, b] = next.pair;
        let after = self
            .set(2, 0x21, &[before.slot(), u8::from(next.enabled), a, b])
            .and_then(|()| self.read_snap(dir))
            .map_err(|e| format!("{e} État incertain. Relis Snap Tap avant de réessayer."))?;
        if after.saved != expected.saved
            || after.current
                != (Record {
                    values: next,
                    ..before.current
                })
        {
            return Err(
                "La relecture diffère du réglage demandé. Relis Snap Tap avant de réessayer."
                    .into(),
            );
        }
        Ok(after)
    }
}

pub fn read(dir: &Path) -> Result<Snapshot, String> {
    let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
    session(Device::Keyboard, endpoint).read_snap(dir)
}

/// None restores the verified backup for this exact unit and active slot.
pub fn apply(
    before: Snapshot,
    edit: Option<Values>,
    dir: &Path,
    blocked: impl Fn() -> bool,
) -> Result<Snapshot, String> {
    let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
    session(Device::Keyboard, endpoint).write_snap(before, edit, dir, blocked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn reject_other_models_or_ambiguous_pairs() {
        for data in [
            vec![2, 0, 31, 33],
            vec![1, 2, 31, 33],
            vec![1, 1, 31],
            vec![1, 1, 31, 33, 1],
            vec![1, 0, 0, 31],
            vec![1, 1, 31, 31],
            vec![1, 1, 0, 0],
            vec![1, 0, 127, 33],
        ] {
            let keyboard = Session {
                device: Device::Keyboard,
                pid: PID,
                exchange: |p: &Packet| {
                    Ok(match (p[7], p[8]) {
                        (5, 0x84) => vec![1],
                        (0, 0x82) => b"MOCK1234".to_vec(),
                        (2, 0xa1) => data.clone(),
                        _ => panic!("Unexpected command"),
                    })
                },
            };
            assert!(keyboard.snap_pair().is_err());
        }
        let other = Session {
            device: Device::Keyboard,
            pid: 0x0292,
            exchange: |_: &Packet| -> Result<Vec<u8>, String> { panic!("Wrong model") },
        };
        assert!(other.snap_pair().is_err());
    }

    #[test]
    fn pair_requires_unchanged_target_synapse_clear_backup_and_exact_readback() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("rustsynapse-snap-{}-{nonce}", std::process::id()));
        let data = Cell::new([1, 0, 31, 33]);
        let serial = Cell::new("MOCK1234");
        let writes = Cell::new(0);
        let ignore = Cell::new(false);
        let keyboard = Session {
            device: Device::Keyboard,
            pid: PID,
            exchange: |p: &Packet| {
                Ok(match (p[7], p[8]) {
                    (5, 0x84) => vec![data.get()[0]],
                    (0, 0x82) => serial.get().as_bytes().to_vec(),
                    (2, 0xa1) => {
                        assert_eq!(p[6], 4);
                        assert_eq!(p[9..13], [data.get()[0], 0, 0, 0]);
                        data.get().to_vec()
                    }
                    (2, 0x21) => {
                        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
                        assert_eq!(p[6], 4);
                        writes.set(writes.get() + 1);
                        if !ignore.get() {
                            data.set(p[9..13].try_into().unwrap());
                        }
                        vec![]
                    }
                    _ => panic!("unexpected command"),
                })
            },
        };
        let before = keyboard.read_snap(&dir).unwrap();
        let edit = Some(Values {
            pair: [18, 32],
            enabled: true,
        });
        assert!(keyboard.write_snap(before, edit, &dir, || true).is_err());
        for changed in [[2, 0, 31, 33], [1, 1, 31, 33], [1, 0, 79, 89]] {
            data.set(changed);
            assert!(keyboard.write_snap(before, edit, &dir, || false).is_err());
        }
        data.set([1, 0, 31, 33]);
        serial.set("OTHER123");
        assert!(keyboard.write_snap(before, edit, &dir, || false).is_err());
        serial.set("MOCK1234");
        assert_eq!(writes.get(), 0);
        assert!(!dir.exists());
        let after = keyboard.write_snap(before, edit, &dir, || false).unwrap();
        assert_eq!(data.get(), [1, 1, 18, 32]);
        assert_eq!(after.original(), Some(before.values()));
        let restored = keyboard.write_snap(after, None, &dir, || false).unwrap();
        assert_eq!(data.get(), [1, 0, 31, 33]);
        assert_eq!(writes.get(), 2);
        ignore.set(true);
        assert!(keyboard.write_snap(restored, edit, &dir, || false).is_err());
        let path = before.current.path(&dir);
        fs::write(&path, b"{}").unwrap();
        assert!(keyboard.write_snap(restored, edit, &dir, || false).is_err());
        assert_eq!(writes.get(), 3);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

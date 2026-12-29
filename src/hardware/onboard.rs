//! Physical bindings for DeathAdder V2 Pro, DeathStalker V2 Pro and Huntsman V3 Pro.
//! Adapted from A1mAssist/OpenSynapse (AGPL-3.0-only), RazerHidMappingProtocol,
//! RazerHidDeviceService.Mapping and RazerOnboardProfileProtocol. Unlike the
//! reference we never pin a profile by sending SET, change device mode, guess
//! an active slot or use the radio’s last-write field as the layer selector.
use super::{Endpoint, Packet, Session, report, session, transaction};
use crate::Device;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
};

mod catalog;
pub mod firmware;
pub mod mouse_map;
pub use catalog::{ACTIONS, keyboard_id, sources};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Target {
    pub device: Device,
    pub id: u8,
    pub shifted: bool,
}

impl Target {
    fn header(self, slot: u8) -> [u8; 3] {
        [slot, self.id, self.shifted as u8]
    }

    fn command(self) -> u8 {
        match self.device {
            Device::Mouse => 0x0c,
            Device::Keyboard => 0x0d,
        }
    }

    fn validate(self, slot: u8) -> Result<(), String> {
        self.check()?;
        if !(1..=5).contains(&slot) {
            return Err("Mémoire active non identifiée.".into());
        }
        Ok(())
    }
}

/// Pure request encoder, also used by the offline Rust Anything adapter.
pub fn request_read(t: Target, slot: u8, tx: u8) -> Result<[u8; 91], String> {
    t.validate(slot)?;
    report(tx, 10, 2, t.command() | 0x80, &t.header(slot))
}

/// Only encodes a request. The transport requires a confirmed snapshot and
/// durable backups of both layers before handing anything to the HID driver.
pub fn request_write(t: Target, slot: u8, tx: u8, action: Action) -> Result<[u8; 91], String> {
    t.validate(slot)?;
    if !action.allowed(t) {
        return Err("Action protégée ou incompatible.".into());
    }
    let mut args = [0u8; 10];
    args[..3].copy_from_slice(&t.header(slot));
    args[3..].copy_from_slice(&action.0);
    report(tx, 10, 2, t.command(), &args)
}

/// Function id, payload length and up to five data bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<u8>", into = "Vec<u8>")]
pub struct Action([u8; 7]);

// Continue reading and writing the v0.2 four-byte backup format for simple
// actions. Longer data has a separate seven-byte representation.
impl TryFrom<Vec<u8>> for Action {
    type Error = String;
    fn try_from(raw: Vec<u8>) -> Result<Self, String> {
        if !matches!(raw.len(), 4 | 7)
            || usize::from(raw[1]) + 2 > raw.len()
            || raw[2 + usize::from(raw[1])..].iter().any(|b| *b != 0)
        {
            return Err("Données de sauvegarde invalides.".into());
        }
        let mut bytes = [0; 7];
        bytes[..raw.len()].copy_from_slice(&raw);
        Ok(Self(bytes))
    }
}
impl From<Action> for Vec<u8> {
    fn from(a: Action) -> Self {
        if a.0[1] <= 2 {
            a.0[..4].to_vec()
        } else {
            a.0.to_vec()
        }
    }
}

impl Action {
    fn parse(data: &[u8], header: [u8; 3]) -> Result<Self, String> {
        if !(5..=10).contains(&data.len()) || data[..3] != header || data[4] > 5 {
            return Err("Réponse incorrecte pour la touche, la couche ou la mémoire.".into());
        }
        // Some firmwares report size 1 for the fixed-width actions. Decode
        // their full fields as in RazerHidMappingProtocol.ParseAssignment.
        let mut len = data[4];
        if len == 1 {
            len = match data[3] {
                2 => 2,
                3 if data.get(5) == Some(&0) && data.get(7) == Some(&1) => 3,
                13 => 4,
                14 => 3,
                6 if data.get(5) == Some(&5) => 5,
                _ => 1,
            };
        }
        let bytes = data
            .get(5..5 + usize::from(len))
            .ok_or("Affectation tronquée.")?;
        if data[3] == 0 {
            if data[5..].iter().any(|v| *v != 0) {
                return Err("Affectation désactivée ambiguë.".into());
            }
            return Ok(Self([0; 7]));
        }
        if data[5 + bytes.len()..].iter().any(|b| *b != 0) {
            return Err("Des octets supplémentaires empêchent une restauration fidèle.".into());
        }
        let mut raw = [0; 7];
        raw[0] = data[3];
        raw[1] = len;
        raw[2..2 + bytes.len()].copy_from_slice(bytes);
        Ok(Self(raw))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Record {
    target: Target,
    identity: u64,
    slot: u8,
    action: Action,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    record: Record,
    pid: u16,
    original: Option<Action>,
    sibling: Action,
    layers_verified: bool,
    ids_verified: bool,
}

impl Snapshot {
    /// Local recovery token tied to the active unit and bank. Never exported.
    pub fn same_bank(self, other: Self) -> bool {
        self.pid == other.pid
            && self.record.identity != 0
            && self.record.identity == other.record.identity
            && self.slot() == other.slot()
            && self.target().device == other.target().device
    }
    pub fn recovery_path(self, dir: &Path) -> Result<std::path::PathBuf, String> {
        if self.record.identity == 0 {
            return Err("Identité du périphérique inconnue.".into());
        }
        Ok(dir.join(format!("essai-{}", self.record.filename())))
    }
    pub fn pid(self) -> u16 {
        self.pid
    }

    pub fn target(self) -> Target {
        self.record.target
    }
    pub fn slot(self) -> u8 {
        self.record.slot
    }
    pub fn action(self) -> Action {
        self.record.action
    }
    pub fn original(self) -> Option<Action> {
        self.original
    }

    pub fn sibling(self) -> Action {
        self.sibling
    }
    pub fn layers_verified(self) -> bool {
        self.layers_verified
    }
    pub fn writable(self) -> bool {
        self.blocked_reason().is_none()
    }
    pub fn blocked_reason(self) -> Option<&'static str> {
        if self.pid == 0x02a6 && !self.layers_verified {
            Some("Les tables du Huntsman ne confirment pas la même affectation. Lecture seule.")
        } else if !self.layers_verified {
            Some(
                "Ce micrologiciel ou ce mode ne confirme pas les couches. Utilise les affectations Windows ou le câble USB.",
            )
        } else if !self.ids_verified {
            Some("Le clavier n’a pas confirmé ses identifiants de touches. Essaie le câble USB.")
        } else if self.record.identity == 0 {
            Some("Identité de l’appareil non confirmée.")
        } else if self.action().macro_id().is_some() {
            Some("Une macro embarquée est affectée. Utilise sa restauration dédiée.")
        } else if !self.action().allowed(self.target()) {
            Some("Action actuelle non prise en charge. Sa restauration ne peut pas être garantie.")
        } else if !self.sibling.allowed(self.opposite().target) {
            Some("L’autre couche contient une action que RustSynapse ne sait pas restaurer.")
        } else {
            None
        }
    }

    fn opposite(self) -> Record {
        Record {
            target: Target {
                shifted: !self.target().shifted,
                ..self.target()
            },
            action: self.sibling,
            ..self.record
        }
    }
}
impl Record {
    pub(super) fn recovery_target(self) -> Result<(Device, u64, std::path::PathBuf), String> {
        self.target.validate(self.slot)?;
        if self.identity == 0 || !self.action.allowed(self.target) {
            return Err("Affectation incompatible avec cette touche.".into());
        }
        Ok((self.target.device, self.identity, self.filename().into()))
    }

    fn filename(self) -> String {
        let r = self;
        format!(
            "{:?}-{:016x}-{}-{}-{}.json",
            r.target.device, r.identity, r.slot, r.target.id, r.target.shifted as u8
        )
    }
}

fn original(path: &Path, current: Record) -> Result<Option<Action>, String> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Sauvegarde inaccessible. {e}")),
    };
    let saved: Record = serde_json::from_reader(file)
        .map_err(|_| "Sauvegarde locale illisible. Écriture bloquée.")?;
    if saved
        != (Record {
            action: saved.action,
            ..current
        })
        || !saved.action.allowed(current.target)
    {
        return Err("Sauvegarde incompatible. Écriture bloquée.".into());
    }
    Ok(Some(saved.action))
}

fn save(path: &Path, r: Record) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(&r).map_err(|e| e.to_string())?;
    fs::File::create_new(path)
        .and_then(|mut f| {
            f.write_all(&data)?;
            f.sync_all()
        })
        .map_err(|e| format!("Création de la sauvegarde impossible. {e}"))?;
    if original(path, r)? != Some(r.action) {
        return Err("Sauvegarde non vérifiée.".into());
    }
    Ok(())
}

// Save both layers before a write, including the previous action if it is
// different from the first original. Never replace a file or trust its name.
fn preserve(dir: &Path, r: Record) -> Result<Action, String> {
    let path = dir.join(r.filename());
    let initial = if let Some(action) = original(&path, r)? {
        action
    } else {
        save(&path, r)?;
        r.action
    };
    let bytes: Vec<u8> = r.action.into();
    let mut fingerprint = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        write!(&mut fingerprint, "{b:02x}").expect("writing to a String");
    }
    let path = dir.join(format!("{fingerprint}-{}", r.filename()));
    match original(&path, r)? {
        None => save(&path, r)?,
        Some(a) if a == r.action => {}
        Some(_) => return Err("Sauvegarde intermédiaire incompatible.".into()),
    }
    Ok(initial)
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    pub(super) fn mapping_slot(&self) -> Result<u8, String> {
        let id = self.get(5, 0x84, 1, &[], 1)?[0];
        if !(1..=5).contains(&id) {
            return Err("Mémoire active non identifiée.".into());
        }
        Ok(id)
    }

    pub(super) fn mapping_identity(&self) -> Option<u64> {
        let serial = self.get(0, 0x82, 22, &[], 1).ok()?;
        let serial = serial.split(|b| *b == 0).next()?;
        if serial.len() < 5
            || !serial.iter().all(u8::is_ascii_graphic)
            || serial.iter().all(|v| *v == serial[0])
        {
            return None;
        }
        // Stable local file key, independent of wired/wireless PID. No raw serial on disk.
        Some(serial.iter().fold(0xcbf29ce484222325u64, |h, &v| {
            (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
        }))
    }

    // DeathAdder V2 Pro 007D, firmware 2.04, normal mode. On this receiver
    // both reads echo the LAST WRITTEN layer, even when their actions differ.
    // The request selects the actual layer. Confirmed in both directions on
    // hardware, 2026-12-27. See docs/essais-0.7.md.
    pub(super) fn wireless_protocol(&self) -> bool {
        self.device == Device::Mouse
            && self.pid == 0x007d
            && self.get(0, 0x81, 2, &[], 2).is_ok_and(|d| d == [2, 4])
            && self.get(0, 0x84, 2, &[], 2).is_ok_and(|d| d == [0, 0])
    }

    fn radio_layers(&self, slot: u8, id: u8) -> Result<[[u8; 10]; 2], String> {
        let read = |layer| -> Result<[u8; 10], String> {
            let bytes = self.get(2, 0x8c, 10, &[slot, id, layer], 10)?;
            if bytes.len() != 10 || bytes[..2] != [slot, id] || bytes[2] > 1 {
                return Err("Réponse du récepteur incohérente. Aucune commande confirmée.".into());
            }
            Ok(bytes.try_into().unwrap())
        };
        let a = read(0)?;
        let b = read(1)?;
        if b != read(1)? || a != read(0)? || a[2] > b[2] {
            return Err(
                "Affectation instable entre les lectures. Réveille la souris et recommence.".into(),
            );
        }
        Ok([a, b])
    }

    fn read_binding(&self, t: Target, slot: u8) -> Result<(Action, bool), String> {
        // 02A6 reads its OBM key table via 02:9E, writes single entries via
        // 02:0D (OpenSynapse RazerHidDeviceService.Mapping.cs). Require both
        // the multi-key and the single-key view to agree before any change.
        if self.pid == 0x02a6 {
            let header = t.header(slot);
            let data = self.get(2, 0x9e, 10, &header, 10)?;
            let action = Action::parse(&data, header)?;
            let single = self.get(2, 0x8d, 10, &header, 5);
            let agrees = single.is_ok_and(|d| Action::parse(&d, header) == Ok(action));
            return Ok((action, agrees));
        }
        let packet = request_read(t, slot, transaction(self.pid))?;
        let data = (self.exchange)(&packet)?;
        let mut header = t.header(slot);
        // A different 007D firmware stays read-only whenever the selectors
        // disagree. Its raw values can still be displayed by the editor.
        let ambiguous = self.pid == 0x007d
            && t.device == Device::Mouse
            && data.get(2).is_some_and(|&n| n <= 1 && n != header[2]);
        if ambiguous {
            header[2] = data[2];
        }
        Ok((Action::parse(&data, header)?, !ambiguous))
    }

    fn keyboard_ids_verified(&self, slot: u8) -> bool {
        if !matches!(self.pid, 0x0290 | 0x02a6) {
            return true;
        }
        // Distinguish firmware key IDs from HID usages. An independent anchor
        // lets a previously remapped F-key still be restored.
        [(112, 58), (119, 65), (17, 20), (18, 26)].into_iter().any(|(id, usage)| {
            let t = Target { device: Device::Keyboard, id, shifted: false };
            matches!(self.read_binding(t, slot), Ok((Action([2, 2, 0, key, 0, 0, 0]), true)) if key == usage)
        })
    }

    fn inspect(&self, t: Target, dir: &Path) -> Result<Snapshot, String> {
        t.check()?;
        if self.pid == 0x02a6 && t.id >= 200 {
            return Err(
                "La molette et la touche multimédia du Huntsman V3 Pro utilisent une autre table."
                    .into(),
            );
        }
        if self.device != t.device {
            return Err("Appareil différent.".into());
        }
        let slot = self.mapping_slot()?;
        let (normal, shift, layers_verified) = if self.wireless_protocol() {
            let [a, b] = self.radio_layers(slot, t.id)?;
            let decode = |d: &[u8; 10]| Action::parse(d, [slot, t.id, d[2]]);
            (decode(&a)?, decode(&b)?, true)
        } else {
            let (normal, normal_ok) = self.read_binding(
                Target {
                    shifted: false,
                    ..t
                },
                slot,
            )?;
            let (shift, shift_ok) = self.read_binding(Target { shifted: true, ..t }, slot)?;
            (normal, shift, normal_ok && shift_ok)
        };
        let (action, sibling) = if t.shifted {
            (shift, normal)
        } else {
            (normal, shift)
        };
        let ids_verified = self.keyboard_ids_verified(slot);
        let identity = self.mapping_identity().unwrap_or(0);
        if self.mapping_slot()? != slot {
            return Err("La mémoire active a changé. Relis la commande.".into());
        }
        let record = Record {
            target: t,
            slot,
            action,
            identity,
        };
        let original = if identity == 0 {
            None
        } else {
            original(&dir.join(record.filename()), record)?
        };
        Ok(Snapshot {
            pid: self.pid,
            record,
            original,
            sibling,
            layers_verified,
            ids_verified,
        })
    }

    // RazerOnboardProfileProtocol.GetProfileIds: count followed by live slot IDs.
    // Bind only to an existing slot. Do not create or activate a profile here.
    fn verify_destination(&self, slot: u8, desired: u8) -> Result<(), String> {
        let data = self.get(5, 0x81, 80, &[], 2)?;
        let n = if self.pid == 0x007d {
            // 007D returns capacity, followed only by the active IDs.
            let active = self.get(5, 0x80, 1, &[], 1)?;
            let capacity = self.get(5, 0x8a, 1, &[], 1)?;
            if data[0] != capacity[0] || !(1..=5).contains(&capacity[0]) || active[0] > capacity[0]
            {
                return Err("Capacité de profils incohérente.".into());
            }
            usize::from(active[0])
        } else {
            usize::from(data[0])
        };
        if !(1..=5).contains(&n) || data.len() <= n {
            return Err("Liste des mémoires non confirmée.".into());
        }
        let ids = &data[1..=n];
        if !ids.contains(&slot)
            || !ids.contains(&desired)
            || ids
                .iter()
                .enumerate()
                .any(|(i, id)| !(1..=5).contains(id) || ids[..i].contains(id))
        {
            return Err("La mémoire demandée n’a pas été trouvée sur cet appareil.".into());
        }
        Ok(())
    }

    fn change(
        &self,
        before: Snapshot,
        next: Action,
        dir: &Path,
        blocked: impl Fn() -> bool,
    ) -> Result<Snapshot, String> {
        let target = before.target();
        target.check()?;
        if self.pid != before.pid {
            return Err("Connexion modifiée. Relis le périphérique.".into());
        }
        if let Some(reason) = before.blocked_reason() {
            return Err(reason.into());
        }
        if !next.allowed(target) || next == before.action() {
            return Err("Action incompatible ou déjà active.".into());
        }
        if blocked() {
            return Err("Ferme Razer Synapse avant l’écriture.".into());
        }
        if self.inspect(target, dir)? != before {
            return Err(
                "L’appareil, la mémoire ou une des deux couches a changé. Relis la commande."
                    .into(),
            );
        }
        if let Some(dst) = next.destination() {
            self.verify_destination(before.slot(), dst)?;
        }
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let original = preserve(dir, before.record)?;
        if original != before.original.unwrap_or(before.action()) {
            return Err("L’original sur disque a changé. Relis la commande.".into());
        }
        preserve(dir, before.opposite())?;
        let expected = Snapshot {
            original: Some(original),
            ..before
        };
        if self.inspect(target, dir)? != expected || blocked() {
            return Err("État modifié ou Synapse lancé. Aucune écriture.".into());
        }
        let packet = request_write(target, before.slot(), transaction(self.pid), next)?;
        let ack = (self.exchange)(&packet);
        // Always inspect both layers, even after an uncertain ACK. Never
        // re-send a SET here, as the active profile could already have changed.
        let verified = self.inspect(target, dir);
        if let Ok(actual) = verified.as_ref() {
            if actual.sibling != before.sibling {
                return Err("L’autre couche a changé. Vérifie les deux lectures et restaure les originaux sauvegardés.".into());
            }
            if *actual
                == (Snapshot {
                    record: Record {
                        action: next,
                        ..before.record
                    },
                    ..expected
                })
                && ack.is_ok()
            {
                return verified;
            }
        }
        let reason = ack
            .err()
            .or_else(|| verified.err())
            .unwrap_or_else(|| "Valeur relue différente.".into());
        Err(format!(
            "Écriture non confirmée. {reason} Relis les deux couches avant toute restauration."
        ))
    }
}

pub fn read(target: Target, dir: &Path) -> Result<Snapshot, String> {
    target.check()?;
    let endpoint = Endpoint::find(target.device)?.ok_or("Appareil non connecté.")?;
    session(target.device, endpoint).inspect(target, dir)
}

pub fn write(
    before: Snapshot,
    next: Action,
    dir: &Path,
    blocked: impl Fn() -> bool,
) -> Result<Snapshot, String> {
    let d = before.target().device;
    let endpoint = Endpoint::find(d)?.ok_or("Appareil non connecté.")?;
    session(d, endpoint).change(before, next, dir, blocked)
}

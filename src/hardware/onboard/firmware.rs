//! One-shot hardware macros on the Huntsman V3 Pro (02A6) and
//! DeathAdder V2 Pro receiver (007D, firmware 2.4).
//!
//! Wire format from OpenSynapse 52220e76 (AGPL-3.0-only), in particular
//! RazerOnboardMacroProtocol, RazerOnboardMacroService and RazerHidMappingActions.
//! There is no public "overwrite slot" or "delete id" operation. A new macro
//! owns only the previously empty slot in the saved transaction. Normal mapping
//! writes remain locked for macro targets, including third-party macros.
use super::*;
use std::path::PathBuf;

mod codec;
mod keyboard;
mod mouse;
#[cfg(test)]
mod mouse_tests;
mod release;
mod storage;
#[cfg(test)]
mod tests;

pub use codec::{Step, encode, encode_for};
use mouse::Profile;
pub use storage::Storage;
use storage::header;

fn endpoint(device: Device) -> Result<Endpoint, String> {
    Endpoint::find(device)?.ok_or_else(|| "Appareil non connecté.".into())
}

/// Read the same bank inventory used to protect cross-profile macro references.
/// This is intentionally a GET-only function. It never switches profiles.
pub fn mouse_slots() -> Result<(u8, Vec<u8>), String> {
    let io = session(Device::Mouse, endpoint(Device::Mouse)?);
    let active = io.mapping_slot()?;
    let Profile::Mouse { slots, .. } = io.macro_profile(active)? else {
        return Err("Mémoire de souris attendue.".into());
    };
    Ok((active, slots))
}

/// Physical free space and the complete list of occupied slots.
pub fn read(dir: &Path) -> Result<Storage, String> {
    read_for(Device::Keyboard, dir)
}

pub fn read_for(device: Device, _dir: &Path) -> Result<Storage, String> {
    session(device, endpoint(device)?).macro_storage()
}

pub fn install(
    before: Snapshot,
    steps: &[Step],
    dir: &Path,
    blocked: impl Fn() -> bool,
) -> Result<Snapshot, String> {
    let device = before.target().device;
    session(device, endpoint(device)?).install_macro(before, steps, dir, &blocked)
}

/// Restore a verified assignment first, then release the associated macro slot.
/// May also be called after an interrupted install, even if the key still
/// reports its original action.
pub fn restore(
    before: Snapshot,
    dir: &Path,
    blocked: impl Fn() -> bool,
) -> Result<Snapshot, String> {
    let device = before.target().device;
    session(device, endpoint(device)?).restore_macro(before, dir, &blocked)
}

/// Diagnose a pending F7 test. Never export arbitrary user macro data.
pub fn inspect_keyboard_trial(key: Snapshot, dir: &Path) -> Result<serde_json::Value, String> {
    if key.pid() != 0x02a6 || key.target().id != 118 || key.slot() != 1 {
        return Err("Essai de clavier incompatible.".into());
    }
    let io = session(Device::Keyboard, endpoint(Device::Keyboard)?);
    let saved = Journal::load(dir, key.record)?;
    if !saved.storage.ids.is_empty() || io.confirm_key(&saved, dir)? != key {
        return Err("Le clavier ou la touche a changé.".into());
    }
    let state = io.macro_storage()?;
    let mut samples = Vec::new();
    if state.ids == [1] {
        for _ in 0..3 {
            let data = io.macro_bytes(1, 6)?;
            samples.push(match data.as_slice() {
                [255, 255, 255, 255, 255, 255] => "erased",
                [1, 63, 17, 30, 2, 63] => "F6-30",
                [1, 114, 17, 80, 2, 114] => "F23-80",
                [0, 0, 0, 0, 0, 0] => "zero",
                _ => "unknown",
            });
        }
    }
    if io.confirm_key(&saved, dir)? != key || io.macro_storage()? != state {
        return Err("La mémoire a changé pendant le contrôle.".into());
    }
    Ok(
        serde_json::json!({"hypershift":key.target().shifted,"original_key":key.action()==saved.record.action,"samples":samples,
        "free_before":saved.storage.free,"secondary_before":saved.storage.recyclable,"secondary_now":state.recyclable}),
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    record: Record,
    sibling: Action,
    profile: Profile,
    storage: Storage,
    steps: Vec<Step>,
    #[serde(default)]
    guarded: bool,
}

fn path(dir: &Path, record: Record) -> PathBuf {
    dir.join(format!("macro-{}", record.filename()))
}

/// An interrupted transaction needs a recovery option even if the key has
/// already been unbound. This only tests for a file. Restore revalidates it.
pub fn has_backup(before: Snapshot, dir: &Path) -> bool {
    matches!(before.pid, 0x02a6 | 0x007d) && path(dir, before.record).is_file()
}

fn allow_write(blocked: &impl Fn() -> bool) -> Result<(), String> {
    if blocked() {
        return Err("Ferme Razer Synapse avant l’écriture de la macro.".into());
    }
    Ok(())
}

impl Journal {
    // On the 02A6, allocation can re-expose the exact bytes of a deleted
    // test, including after a disconnect. Never treat arbitrary data as blank.
    // The F7 trial starts with zero ids and an exact 512+16 byte charge.
    // macro_bytes has already checked every byte of the unused tail.
    fn known_trial_residue(&self, dir: &Path, state: &Storage, data: &[u8]) -> bool {
        dir.file_name().is_some_and(|n| n == "test-huntsman")
            && self.record.identity != 0
            && self.record.target.device == Device::Keyboard
            && self.record.target.id == 118
            && self.record.slot == 1
            && self.record.action == Action([2, 2, 0, 64, 0, 0, 0])
            && self.sibling == self.record.action
            && self.profile.supports(Device::Keyboard)
            && self.steps == [Step::Key(114, true), Step::Delay(80), Step::Key(114, false)]
            && self.storage.ids.is_empty()
            && state.ids == [1]
            && self.storage.max_id == u16::MAX
            && state.max_id == self.storage.max_id
            && self.storage.total == state.total
            && self.storage.free == state.free
            && state.recyclable.checked_add(528) == Some(self.storage.recyclable)
            && matches!(data, [1, 63, 17, 30, 2, 63] | [1, 114, 17, 80, 2, 114])
    }

    fn load(dir: &Path, record: Record) -> Result<Self, String> {
        let file = fs::File::open(path(dir, record))
            .map_err(|e| format!("Sauvegarde de la macro introuvable. {e}"))?;
        let journal: Self = serde_json::from_reader(file)
            .map_err(|_| "Sauvegarde de macro illisible. Aucune suppression.")?;
        if journal.record
            != (Record {
                action: journal.record.action,
                ..record
            })
            || record.identity == 0
            || !journal.profile.supports(record.target.device)
            || !journal.record.action.allowed(record.target)
            || !journal.sibling.allowed(Target {
                shifted: !record.target.shifted,
                ..record.target
            })
        {
            return Err("Sauvegarde de macro incompatible.".into());
        }
        Ok(journal)
    }

    fn save(&self, dir: &Path) -> Result<(), String> {
        if self.record.target.device == Device::Mouse
            && self
                .release_path(dir)
                .try_exists()
                .map_err(|e| e.to_string())?
        {
            return Err("Un retrait de macro est encore en attente sur ce bouton.".into());
        }
        if self.guarded
            && self
                .upload_path(dir)
                .try_exists()
                .map_err(|e| e.to_string())?
        {
            return Err("Un transfert de macro est encore en attente sur cette touche.".into());
        }
        // A crash between deleting a slot and confirming the final counters
        // can leave an outstanding journal even though the id is free again.
        // Never allow two local recovery paths to own that same id.
        let prefix = format!(
            "macro-{:?}-{:016x}-",
            self.record.target.device, self.record.identity
        );
        for item in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = item.map_err(|e| e.to_string())?;
            if !entry.file_name().to_string_lossy().starts_with(&prefix) {
                continue;
            }
            let pending: Self =
                serde_json::from_reader(fs::File::open(entry.path()).map_err(|e| e.to_string())?)
                    .map_err(|_| "Une sauvegarde de macro en attente est illisible.")?;
            if pending.storage.available_id()? == self.storage.available_id()? {
                return Err(format!(
                    "Termine la restauration de la macro sur {} avant de réutiliser son emplacement.",
                    pending.record.target.label()
                ));
            }
        }
        let mut file = fs::File::create_new(path(dir, self.record)).map_err(|e| {
            format!("Restaure d’abord toute macro déjà enregistrée sur cette touche. {e}")
        })?;
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        file.write_all(&data)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        if Self::load(dir, self.record)? != *self {
            return Err("Sauvegarde de macro non vérifiée.".into());
        }
        Ok(())
    }

    fn finish(&self, dir: &Path) -> Result<(), String> {
        if Self::load(dir, self.record)? != *self {
            return Err("Sauvegarde de macro modifiée depuis la lecture.".into());
        }
        // The separate originals and intermediate binding backups remain.
        if self.record.target.device == Device::Mouse
            && self
                .release_path(dir)
                .try_exists()
                .map_err(|e| e.to_string())?
        {
            fs::remove_file(self.release_path(dir)).map_err(|e| e.to_string())?;
        }
        if self.guarded
            && self
                .upload_path(dir)
                .try_exists()
                .map_err(|e| e.to_string())?
        {
            fs::remove_file(self.upload_path(dir)).map_err(|e| e.to_string())?;
        }
        fs::remove_file(path(dir, self.record))
            .map_err(|e| format!("Restauration confirmée, journal local encore présent. {e}"))
    }

    fn action(&self) -> Result<Action, String> {
        Ok(Action([3, 3, 0, self.storage.available_id()?, 1, 0, 0]))
    }

    fn added_ids(&self) -> Result<Vec<u16>, String> {
        let mut ids = self.storage.ids.clone();
        ids.push(u16::from(self.storage.available_id()?));
        ids.sort_unstable();
        Ok(ids)
    }
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    fn confirm_key(&self, saved: &Journal, dir: &Path) -> Result<Snapshot, String> {
        let current = self.inspect(saved.record.target, dir)?;
        if current.record
            != (Record {
                action: current.action(),
                ..saved.record
            })
            || !current.layers_verified
            || !current.ids_verified
            || current.sibling != saved.sibling
            || (current.action() != saved.record.action && current.action() != saved.action()?)
            || self.macro_profile(current.slot())? != saved.profile
        {
            return Err(
                "Profil, appareil ou affectation modifiés. Restauration automatique bloquée."
                    .into(),
            );
        }
        Ok(current)
    }

    fn set_macro_binding(
        &self,
        saved: &Journal,
        dir: &Path,
        bind: bool,
        blocked: &impl Fn() -> bool,
    ) -> Result<Snapshot, String> {
        let current = self.confirm_key(saved, dir)?;
        let desired = if bind {
            saved.action()?
        } else {
            saved.record.action
        };
        if desired == current.action() {
            return Ok(current);
        }
        let mut arguments = [0; 10];
        arguments[..3].copy_from_slice(&saved.record.target.header(saved.record.slot));
        arguments[3..].copy_from_slice(&desired.0);
        allow_write(blocked)?;
        let ack = self.set(2, saved.record.target.command(), &arguments);
        let verified = self.confirm_key(saved, dir)?;
        if verified.action() != desired {
            return Err("Affectation de la touche non confirmée.".into());
        }
        // Do not continue an installation after a lost ACK. A verified
        // restoration is final even when the ACK itself was lost.
        if bind {
            ack?;
        }
        Ok(verified)
    }

    fn install_macro(
        &self,
        before: Snapshot,
        steps: &[Step],
        dir: &Path,
        blocked: &impl Fn() -> bool,
    ) -> Result<Snapshot, String> {
        self.ensure_macro_device()?;
        allow_write(blocked)?;
        let payload = encode_for(self.device, steps)?;
        if let Some(reason) = before.blocked_reason() {
            return Err(reason.into());
        }
        if before.pid != self.pid
            || before.target().device != self.device
            || self.inspect(before.target(), dir)? != before
        {
            return Err("Relis la touche avant d’installer la macro.".into());
        }
        let storage = self.macro_storage()?;
        let id = storage.available_id()?;
        if self.device == Device::Mouse && storage.ids.len() >= 32 {
            return Err("La page des 32 identifiants de macros de la souris est pleine.".into());
        }
        let reserved = self.macro_allocation(payload.len());
        let needed = match self.device {
            Device::Mouse if !storage.mouse_capacity_valid() => {
                return Err("Compteurs de mémoire de la souris incohérents.".into());
            }
            Device::Mouse => release::pages(reserved),
            Device::Keyboard => reserved + 16,
        };
        if needed > storage.free {
            return Err(format!("La macro nécessite {needed} octets libres."));
        }
        let saved = Journal {
            record: before.record,
            sibling: before.sibling,
            profile: self.macro_profile(before.slot())?,
            storage,
            steps: steps.to_vec(),
            guarded: self.device == Device::Keyboard,
        };
        self.ensure_unreferenced(&saved, id)?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let original = preserve(dir, before.record)?;
        preserve(dir, before.opposite())?;
        if original != before.original.unwrap_or(before.action()) {
            return Err("La sauvegarde d’origine a changé.".into());
        }
        saved.save(dir)?;
        let prepared = Snapshot {
            original: Some(original),
            ..before
        };
        let check = || -> Result<(), String> {
            let checked = self.macro_storage()?;
            if self.confirm_key(&saved, dir)? != prepared
                || checked != saved.storage
                || checked.recyclable != saved.storage.recyclable
            {
                return Err("La mémoire ou la touche a changé avant l’allocation.".into());
            }
            allow_write(blocked)
        };
        if let Err(reason) = check() {
            saved.finish(dir)?;
            return Err(reason);
        }

        let upload = || -> Result<Snapshot, String> {
            let [a, b, c, d] = reserved.to_be_bytes();
            self.set(6, 8, &[0, id, a, b, c, d])
                .map_err(|e| format!("Allocation. {e}"))?;
            let allocated = self.macro_storage()?;
            if allocated.ids != saved.added_ids()?
                || !allocated.charged(&saved.storage, reserved, self.device)
            {
                return Err("Nouvel emplacement de macro non confirmé.".into());
            }
            let mut wire = payload.clone();
            if self.device == Device::Keyboard {
                self.keyboard_upload(dir, &saved, prepared, id, &allocated, &mut wire)?;
            } else if !self
                .macro_bytes(id, payload.len())?
                .iter()
                .all(|&b| b == 255)
            {
                return Err("Nouvel emplacement de macro non confirmé vierge.".into());
            }
            let block = self.macro_chunk();
            for (i, chunk) in wire.chunks(block).enumerate() {
                let mut args = header(id, i * block, chunk.len()).to_vec();
                args.extend_from_slice(chunk);
                allow_write(blocked)?;
                self.set(6, 9, &args)
                    .map_err(|e| format!("Envoi du bloc {}. {e}", i + 1))?;
            }
            if !self.macro_storage()?.unchanged(&allocated, self.device)
                || self.macro_bytes(id, payload.len())? != payload
            {
                return Err(format!("Contenu de la macro {id} non confirmé."));
            }
            self.set_macro_binding(&saved, dir, true, blocked)
        };
        match upload() {
            Ok(verified) => Ok(verified),
            Err(error) => match self.recover_macro(&saved, dir, blocked) {
                Ok(_) => Err(format!(
                    "{error} Touche et mémoire restaurées et vérifiées."
                )),
                Err(reason) => Err(format!(
                    "{error} Restauration de la macro {id} à vérifier. {reason}"
                )),
            },
        }
    }

    fn restore_macro(
        &self,
        before: Snapshot,
        dir: &Path,
        blocked: &impl Fn() -> bool,
    ) -> Result<Snapshot, String> {
        self.ensure_macro_device()?;
        if before.pid != self.pid || before.target().device != self.device {
            return Err("La sauvegarde appartient à un autre appareil.".into());
        }
        let saved = Journal::load(dir, before.record)?;
        if self.confirm_key(&saved, dir)? != before {
            return Err("La touche a changé. Relis-la avant la restauration.".into());
        }
        self.recover_macro(&saved, dir, blocked)
    }

    fn recover_macro(
        &self,
        saved: &Journal,
        dir: &Path,
        blocked: &impl Fn() -> bool,
    ) -> Result<Snapshot, String> {
        let payload = encode_for(self.device, &saved.steps)?;
        let id = saved.storage.available_id()?;
        let mut current = self.macro_storage()?;
        let key = self.confirm_key(saved, dir)?;
        if current.ids.contains(&u16::from(id)) {
            let data = self.macro_block(id, payload.len())?;
            let owned = if self.device == Device::Keyboard {
                saved.verify_recovery(
                    dir,
                    &current,
                    &data,
                    &payload,
                    key.action() != saved.record.action,
                )?
            } else {
                // A failed 06:09 can leave a zero length or a prefix of complete
                // chunks. Only accept that when the original key, id list AND
                // precise allocation all agree with this interrupted install.
                let prefix = payload
                    .chunks(self.macro_chunk())
                    .zip(data.chunks(self.macro_chunk()))
                    .take_while(|(expected, found)| expected == found)
                    .map(|(expected, _)| expected.len())
                    .sum::<usize>();
                let interrupted = key.action() == saved.record.action
                    && current.ids == saved.added_ids()?
                    && current.charged(
                        &saved.storage,
                        self.macro_allocation(payload.len()),
                        self.device,
                    )
                    && data[prefix..].iter().all(|&v| v == 255);
                data == payload || interrupted
            };
            if !owned {
                return Err("Le contenu de la macro a changé. Suppression refusée.".into());
            }
            self.set_macro_binding(saved, dir, false, blocked)?;
            self.ensure_unreferenced(saved, id)?;
            let checked = self.macro_storage()?;
            if checked != current
                || checked.recyclable != current.recyclable
                || self.macro_block(id, payload.len())? != data
                || self.confirm_key(saved, dir)?.action() != saved.record.action
            {
                return Err("État modifié avant la libération de la mémoire.".into());
            }
            if self.device == Device::Mouse {
                saved.prepare_release(dir, &current, payload.len() as u32)?;
            }
            allow_write(blocked)?;
            let ack = self.set(6, 3, &[0, id]);
            let after = self.macro_storage()?;
            current.ids.retain(|v| *v != u16::from(id));
            if current.ids != after.ids {
                return Err(ack
                    .err()
                    .unwrap_or_else(|| "Suppression non confirmée.".into()));
            }
            // Other macros might have been installed since. In that case
            // verify just this slot's exact allocation against the latest list.
            if self.device == Device::Mouse {
                if !saved.released(dir, &after, payload.len() as u32)? {
                    return Err(
                        "Bouton restauré, recyclage des pages de la macro non confirmé.".into(),
                    );
                }
            } else if current.ids != saved.storage.ids {
                if !current.charged(&after, self.macro_allocation(payload.len()), self.device) {
                    return Err("Touche restaurée, place libérée non confirmée.".into());
                }
            } else if after != saved.storage {
                return Err(
                    "Touche restaurée, compteurs de mémoire différents de l’origine.".into(),
                );
            }
            if self.device == Device::Keyboard {
                saved.remember_release(dir, &data)?;
            }
        } else {
            let restored = match self.device {
                Device::Mouse => saved.released(dir, &current, payload.len() as u32)?,
                Device::Keyboard => current == saved.storage,
            };
            if !restored || key.action() != saved.record.action {
                return Err("Identifiant absent et état d’origine non confirmé.".into());
            }
            self.ensure_unreferenced(saved, id)?;
        }
        let restored = self.confirm_key(saved, dir)?;
        if restored.action() != saved.record.action {
            return Err("Restauration de la touche non confirmée.".into());
        }
        saved.finish(dir)?;
        Ok(restored)
    }
}

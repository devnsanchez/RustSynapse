//! The 007D does not make flash pages immediately reusable on deletion.
//! 06:8E for a six-byte macro: (free,recyclable) (377856,7168) ->
//! (377600,7168) -> (377600,7424). Never issue a global erase or compact.
//! See razerqdhid 4363a883 docs/basic-en.md, flash management.
use super::*;

pub(super) fn pages(bytes: u32) -> u32 {
    bytes.div_ceil(256) * 256
}

impl Storage {
    pub(super) fn unchanged(&self, before: &Self, device: Device) -> bool {
        self == before && (device == Device::Keyboard || self.recyclable == before.recyclable)
    }

    pub(super) fn mouse_capacity_valid(&self) -> bool {
        self.max_id == 100
            && self.total == 0x5e000
            && self.free.is_multiple_of(256)
            && self.recyclable.is_multiple_of(256)
            && self
                .free
                .checked_add(self.recyclable)
                .is_some_and(|sum| sum <= self.total)
    }

    pub(super) fn mouse_charge(&self, original: &Self, bytes: u32) -> bool {
        self.mouse_capacity_valid()
            && original.mouse_capacity_valid()
            && self.free.checked_add(pages(bytes)) == Some(original.free)
            && self.recyclable == original.recyclable
    }

    fn confirms_delete(&self, before: &Self, id: u16, bytes: u32) -> bool {
        self.mouse_capacity_valid()
            && before.mouse_capacity_valid()
            && before.ids.contains(&id)
            && !self.ids.contains(&id)
            && self
                .ids
                .iter()
                .copied()
                .eq(before.ids.iter().copied().filter(|&v| v != id))
            && self.free == before.free
            && before.recyclable.checked_add(pages(bytes)) == Some(self.recyclable)
    }
}

/// Persist the state immediately before deletion, since other macros can
/// be added or removed independently between this install and its undo.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    record: Record,
    profile: Profile,
    id: u16,
    bytes: u32,
    before: Storage,
}

impl Journal {
    pub(super) fn release_path(&self, dir: &Path) -> PathBuf {
        dir.join(format!("retrait-{}", self.record.filename()))
    }

    fn pending_release(&self, dir: &Path, bytes: u32) -> Result<Option<Storage>, String> {
        let file = match fs::File::open(self.release_path(dir)) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let pending: Pending =
            serde_json::from_reader(file).map_err(|_| "Journal de retrait illisible.")?;
        if pending.record != self.record
            || pending.profile != self.profile
            || pending.id != u16::from(self.storage.available_id()?)
            || pending.bytes != bytes
            || !pending.before.mouse_capacity_valid()
            || !pending.before.ids.contains(&pending.id)
        {
            return Err("Le journal de retrait ne correspond pas à cette macro.".into());
        }
        Ok(Some(pending.before))
    }

    pub(super) fn prepare_release(
        &self,
        dir: &Path,
        current: &Storage,
        bytes: u32,
    ) -> Result<(), String> {
        let id = u16::from(self.storage.available_id()?);
        if !current.mouse_capacity_valid()
            || !current.ids.contains(&id)
            || current
                .free
                .checked_add(pages(bytes))
                .is_none_or(|v| v > self.storage.free)
            || current.recyclable < self.storage.recyclable
            || current.total - current.free - current.recyclable < pages(bytes)
        {
            return Err("Réservation de la macro non confirmée. Emplacement conservé.".into());
        }
        if self.pending_release(dir, bytes)?.is_none() {
            let item = Pending {
                record: self.record,
                profile: self.profile.clone(),
                id,
                bytes,
                before: current.clone(),
            };
            let data = serde_json::to_vec_pretty(&item).map_err(|e| e.to_string())?;
            fs::File::create_new(self.release_path(dir))
                .and_then(|mut file| {
                    file.write_all(&data)?;
                    file.sync_all()
                })
                .map_err(|e| format!("Journal de retrait inaccessible. {e}"))?;
        }
        if !self
            .pending_release(dir, bytes)?
            .is_some_and(|prior| current.unchanged(&prior, Device::Mouse))
        {
            return Err("État différent du journal de retrait. Aucune suppression.".into());
        }
        Ok(())
    }

    pub(super) fn released(
        &self,
        dir: &Path,
        current: &Storage,
        bytes: u32,
    ) -> Result<bool, String> {
        let id = u16::from(self.storage.available_id()?);
        if let Some(prior) = self.pending_release(dir, bytes)? {
            return Ok(current.confirms_delete(&prior, id, bytes));
        }
        // Older journals had no delete marker. Require the exact original
        // list and a single compensating transfer from free to recycled.
        Ok(current.unchanged(&self.storage, Device::Mouse)
            || (current.mouse_capacity_valid()
                && self.storage.mouse_capacity_valid()
                && current.ids == self.storage.ids
                && current.free.checked_add(pages(bytes)) == Some(self.storage.free)
                && self.storage.recyclable.checked_add(pages(bytes)) == Some(current.recyclable)))
    }
}

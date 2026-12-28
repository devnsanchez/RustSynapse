//! The 02A6 can return data from a *deleted* macro on the next 06:08.
//! No sequence may be written just because an id happened to be free.
//! After a verified deletion, retain a digest for that keyboard/profile/id.
//! Before upload, record each existing chunk's digest so interruption after
//! any whole 06:09 can be recovered without accepting unrelated trailing data.
use super::*;
use sha2::{Digest, Sha256};
use storage::{CHUNK, allocation};

type Hash = [u8; 32];

fn used(block: &[u8]) -> usize {
    block.iter().rposition(|&b| b != 255).map_or(0, |i| i + 1)
}

fn digest<T: Serialize>(value: &T) -> Result<Hash, String> {
    Ok(Sha256::digest(serde_json::to_vec(value).map_err(|e| e.to_string())?).into())
}

fn write_new<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    fs::File::create_new(path)
        .and_then(|mut f| {
            f.write_all(&bytes)?;
            f.sync_all()
        })
        .map_err(|e| format!("Journal de mémoire du clavier inaccessible. {e}"))?;
    if fs::read(path).map_err(|e| e.to_string())? != bytes {
        return Err("Journal de mémoire du clavier non vérifié.".into());
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Upload {
    journal: Hash,
    original: Vec<Hash>,
}

impl Upload {
    fn new(saved: &Journal, block: &[u8]) -> Result<Self, String> {
        Ok(Self {
            journal: digest(saved)?,
            original: block
                .chunks(CHUNK)
                .map(|p| Sha256::digest(p).into())
                .collect(),
        })
    }
    fn matches(&self, saved: &Journal, block: &[u8], payload: &[u8]) -> Result<bool, String> {
        if self.journal != digest(saved)?
            || self.original.len() != block.len().div_ceil(CHUNK)
            || payload.len() > block.len()
        {
            return Ok(false);
        }
        let mut tail = false;
        for (i, (part, old)) in block.chunks(CHUNK).zip(&self.original).enumerate() {
            let start = i * CHUNK;
            let n = part.len().min(payload.len().saturating_sub(start));
            let exact = (n == 0 || part[..n] == payload[start..start + n])
                && part[n..].iter().all(|&b| b == 255);
            if !tail && exact {
                continue;
            }
            if Hash::from(Sha256::digest(part)) != *old {
                return Ok(false);
            }
            tail = true;
        }
        Ok(true)
    }
}

// The trial uses a separate mapping journal, but the same physical macro pool.
fn shared(dir: &Path) -> PathBuf {
    if dir
        .file_name()
        .is_some_and(|s| s == "test-huntsman" || s == "test-copie")
    {
        dir.with_file_name("affectations")
    } else {
        dir.to_path_buf()
    }
}

impl Journal {
    pub(super) fn upload_path(&self, dir: &Path) -> PathBuf {
        dir.join(format!("envoi-{}", self.record.filename()))
    }
    fn receipt_path(&self, dir: &Path) -> Result<PathBuf, String> {
        Ok(shared(dir).join(format!(
            "bloc-02a6-{:016x}-{}.json",
            self.record.identity,
            self.storage.available_id()?
        )))
    }
    fn signature(&self, data: &[u8]) -> Result<Hash, String> {
        digest(&(
            "02a6-v1",
            self.record.identity,
            self.record.slot,
            &self.profile,
            self.storage.available_id()?,
            &data[..used(data)],
        ))
    }
    pub(super) fn remember_release(&self, dir: &Path, data: &[u8]) -> Result<(), String> {
        let file = self.receipt_path(dir)?;
        fs::create_dir_all(shared(dir)).map_err(|e| e.to_string())?;
        let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
        write_new(&tmp, &self.signature(data)?)?;
        fs::rename(&tmp, &file)
            .map_err(|e| format!("Retrait vérifié. Preuve de retrait non enregistrée. {e}"))
    }

    // Migrate only the documented F23/80ms trial from 0.7. Its two originals
    // and both intermediate records must belong to this keyboard and bank.
    fn legacy_trial(&self, dir: &Path, data: &[u8]) -> Result<bool, String> {
        if !shared(dir).file_name().is_some_and(|n| n == "affectations")
            || data != [1, 114, 17, 80, 2, 114]
            || !self.storage.ids.is_empty()
            || self.record.slot != 1
            || self.storage.max_id != u16::MAX
        {
            return Ok(false);
        }
        let trial = dir.with_file_name("test-huntsman");
        let f7 = Action([2, 2, 0, 64, 0, 0, 0]);
        for shifted in [false, true] {
            let record = Record {
                target: Target {
                    device: Device::Keyboard,
                    id: 118,
                    shifted,
                },
                action: f7,
                ..self.record
            };
            if path(&trial, record)
                .try_exists()
                .map_err(|e| e.to_string())?
                || original(&trial.join(record.filename()), record)? != Some(f7)
                || original(
                    &trial.join(format!("02020040-{}", record.filename())),
                    record,
                )? != Some(f7)
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn recognized(&self, dir: &Path, state: &Storage, block: &[u8]) -> Result<bool, String> {
        let data = &block[..used(block)];
        if data.is_empty() {
            return Ok(true);
        }
        let receipt = self.receipt_path(dir)?;
        match fs::File::open(&receipt) {
            Ok(f) => {
                let saved: Hash = serde_json::from_reader(f)
                    .map_err(|_| "Preuve locale de retrait illisible.")?;
                Ok(saved == self.signature(data)?)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                Ok(self.known_trial_residue(dir, state, data) || self.legacy_trial(dir, data)?)
            }
            Err(e) => Err(e.to_string()),
        }
    }

    pub(super) fn fresh_block(
        &self,
        state: &Storage,
        block: &[u8],
        n: usize,
    ) -> Result<bool, String> {
        let reserved = allocation(n);
        Ok(self.record.identity != 0
            && self.record.target.device == Device::Keyboard
            && self.profile.supports(Device::Keyboard)
            && state.ids == self.added_ids()?
            && self.storage.free == state.free
            && self.storage.total == state.total
            && self.storage.max_id == state.max_id
            && state.recyclable.checked_add(reserved + 16) == Some(self.storage.recyclable)
            && block.len() == reserved as usize - 4)
    }

    pub(super) fn verify_recovery(
        &self,
        dir: &Path,
        state: &Storage,
        block: &[u8],
        payload: &[u8],
        bound: bool,
    ) -> Result<bool, String> {
        let complete = block.starts_with(payload) && used(block) <= payload.len();
        if bound {
            return Ok(complete);
        }
        let fresh = self.fresh_block(state, block, payload.len())?;
        match fs::File::open(self.upload_path(dir)) {
            Ok(f) => {
                let upload: Upload = serde_json::from_reader(f)
                    .map_err(|_| "Journal de transfert du clavier illisible.")?;
                Ok((complete || fresh) && upload.matches(self, block, payload)?)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                // Pre-transfer stop or lost allocation ACK. Earlier versions
                // have no upload proof, retain their complete/prefix check.
                if !self.guarded {
                    if complete {
                        return Ok(true);
                    }
                    let matched = payload
                        .chunks(CHUNK)
                        .zip(block.chunks(CHUNK))
                        .take_while(|(a, b)| b.starts_with(a))
                        .map(|(a, _)| a.len())
                        .sum::<usize>();
                    if fresh && used(block) <= matched {
                        return Ok(true);
                    }
                }
                Ok(fresh && self.recognized(dir, state, block)?)
            }
            Err(e) => Err(e.to_string()),
        }
    }
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    // Check both layers of every addressable mapping in the active bank.
    // Unknown action codes and disagreement between firmware tables fail closed.
    pub(super) fn check_keyboard_references(&self, saved: &Journal, id: u8) -> Result<(), String> {
        let slot = saved.record.slot;
        for &(key, name) in sources(Device::Keyboard) {
            if key >= 200 {
                continue;
            }
            for shifted in [false, true] {
                let (action, ok) = self.read_binding(
                    Target {
                        device: Device::Keyboard,
                        id: key,
                        shifted,
                    },
                    slot,
                )?;
                if !ok {
                    return Err(format!("Affectation de {name} non confirmée."));
                }
                match action.0 {
                    [3..=5 | 15, 2..=5, a, b, ..] if [a, b] != [0, 0] => {
                        if [a, b] == [0, id] {
                            return Err(format!(
                                "{name} utilise la macro {id}. Emplacement conservé."
                            ));
                        }
                    }
                    [0..=2 | 6..=14 | 17, ..] => (),
                    _ => return Err(format!("Référence de macro indéterminée sur {name}.")),
                }
            }
        }
        if self.mapping_slot()? != slot
            || self.macro_profile(slot)? != saved.profile
            || self.mapping_identity() != Some(saved.record.identity)
        {
            return Err("Le clavier ou sa mémoire active a changé.".into());
        }
        Ok(())
    }

    pub(super) fn keyboard_upload(
        &self,
        dir: &Path,
        saved: &Journal,
        prepared: Snapshot,
        id: u8,
        allocated: &Storage,
        payload: &mut Vec<u8>,
    ) -> Result<(), String> {
        let block = self.macro_block(id, payload.len())?;
        if !saved.fresh_block(allocated, &block, payload.len())?
            || !saved.recognized(dir, allocated, &block)?
        {
            return Err("Bloc de mémoire du clavier inconnu. Écriture refusée.".into());
        }
        let previous = used(&block);
        if previous > 0 {
            self.check_keyboard_references(saved, id)?;
        }
        let current = self.macro_storage()?;
        if current != *allocated
            || current.recyclable != allocated.recyclable
            || self.macro_block(id, payload.len())? != block
            || self.confirm_key(saved, dir)? != prepared
        {
            return Err("Le contenu de la mémoire a changé avant l’envoi.".into());
        }
        write_new(&saved.upload_path(dir), &Upload::new(saved, &block)?)?;
        // Never let an old suffix execute after a shorter replacement.
        payload.resize(payload.len().max(previous), 255);
        Ok(())
    }
}

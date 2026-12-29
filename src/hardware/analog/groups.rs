//! Group operations share a profile-scoped journal. A durable progress byte
//! precedes each SET, so recovery only considers commands we tried to send.
//! All values saved for undo retain the raw press and release thresholds.
use super::*;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    /// Distances in tenths of a millimeter. None preserves each individual value.
    Set {
        press: Option<u8>,
        rapid: Option<bool>,
        down: Option<u8>,
        up: Option<u8>,
    },
    Restore,
    Recover,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Change {
    pub id: u8,
    pub before: Values,
    pub after: Values,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    keys: Vec<Snapshot>,
    bank: Bank,
    pending: Option<Progress>,
}
impl Group {
    // A round trip involves two independent transactions. Their individual
    // journals do not cover a crash between a completed edit and the undo.
    fn trial_path(&self, base: &Path) -> PathBuf {
        self.bank.path(base).join("essai-f6-f7.json")
    }
    fn trial_plan(&self, base: &Path) -> Result<Plan, String> {
        let file = fs::File::open(self.trial_path(base))
            .map_err(|_| "Aucun essai F6/F7 en attente pour ce profil.")?;
        let plan: Plan = serde_json::from_reader(file).map_err(|_| "Journal de test illisible.")?;
        if plan.bank != self.bank || plan.rows.len() != 2 || self.keys.len() != 2 || self.pending()
        {
            return Err("Le profil ou le groupe a changé.".into());
        }
        for ((key, row), id) in self.keys.iter().zip(&plan.rows).zip([117, 118]) {
            if key.id != id
                || row.before.id != id
                || row.before != row.original
                || (key.current != row.before && key.current != row.after)
                || key.original.unwrap_or(key.current) != row.original
            {
                return Err("Réglage modifié hors essai. Restauration bloquée.".into());
            }
        }
        Ok(plan)
    }
    pub fn begin_trial(&self, base: &Path, edit: Edit) -> Result<(), String> {
        let plan = self.plan(edit)?;
        if !matches!(
            edit,
            Edit::Set {
                press: Some(_),
                rapid: None,
                up: None,
                down: None
            }
        ) || plan.rows.len() != 2
            || !plan.rows.iter().map(|r| r.before.id).eq([117, 118])
        {
            return Err("Seuls les points d’activation F6 et F7 sont admis.".into());
        }
        fs::create_dir_all(self.bank.path(base)).map_err(|e| e.to_string())?;
        let mut f = fs::File::create_new(self.trial_path(base))
            .map_err(|_| "Vérifie le dernier essai de groupe.")?;
        let data = serde_json::to_vec(&plan).map_err(|e| e.to_string())?;
        f.write_all(&data)
            .and_then(|_| f.sync_all())
            .map_err(|e| e.to_string())?;
        if self.trial_plan(base)? != plan {
            return Err("Journal de groupe non confirmé.".into());
        }
        Ok(())
    }
    pub fn trial_needs_restore(&self, base: &Path) -> Result<bool, String> {
        let plan = self.trial_plan(base)?;
        Ok(self
            .keys
            .iter()
            .zip(plan.rows)
            .any(|(k, r)| k.current != r.before))
    }
    pub fn finish_trial(&self, base: &Path) -> Result<(), String> {
        if self.trial_needs_restore(base)? {
            return Err("Seuils de l’essai non restaurés.".into());
        }
        fs::remove_file(self.trial_path(base)).map_err(|e| e.to_string())
    }
    /// Compare exact raw values, physical profile and key order, ignoring only the local history.
    pub fn same_settings(&self, other: &Self) -> bool {
        self.bank == other.bank
            && self
                .keys
                .iter()
                .map(|k| k.current)
                .eq(other.keys.iter().map(|k| k.current))
    }
    pub fn keys(&self) -> &[Snapshot] {
        &self.keys
    }
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn changes(&self, edit: Edit) -> Result<Vec<Change>, String> {
        let rows = if let Some(progress) = &self.pending {
            if edit != Edit::Recover {
                return Err("Termine la restauration interrompue.".into());
            }
            let mut rows = Vec::new();
            for (key, row) in self.keys.iter().zip(&progress.plan.rows) {
                if !progress.owns(*row, key.current) {
                    return Err(format!(
                        "La touche {} a changé depuis l’envoi. Restauration bloquée.",
                        key_name(row.before.id)
                    ));
                }
                if row.before != key.current {
                    rows.push(Row {
                        before: key.current,
                        after: row.before,
                        original: row.original,
                    });
                }
            }
            rows
        } else {
            self.plan(edit)?.rows
        };
        Ok(rows
            .into_iter()
            .map(|r| Change {
                id: r.before.id,
                before: r.before.values(),
                after: r.after.values(),
            })
            .collect())
    }

    fn plan(&self, edit: Edit) -> Result<Plan, String> {
        if self.pending() || edit == Edit::Recover {
            return Err("Vérifie le journal de restauration.".into());
        }
        let mut rows = Vec::new();
        for key in &self.keys {
            let original = key.original.unwrap_or(key.current);
            let after = match edit {
                Edit::Restore => original,
                Edit::Set {
                    press,
                    rapid,
                    down,
                    up,
                } => key.current.edited(Values {
                    press: press.unwrap_or(key.values.press),
                    rapid: rapid.unwrap_or(key.values.rapid),
                    down: down.unwrap_or(key.values.down),
                    up: up.unwrap_or(key.values.up),
                })?,
                Edit::Recover => unreachable!(),
            };
            if after != key.current {
                rows.push(Row {
                    before: key.current,
                    after,
                    original,
                });
            }
        }
        Ok(Plan {
            bank: self.bank,
            rows,
        })
    }
}

fn key_name(id: u8) -> &'static str {
    keys()
        .find(|&(key, _)| key == id)
        .map_or("inconnue", |(_, name)| name)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bank {
    pub(super) identity: u64,
    pub(super) slot: u8,
    pub(super) profile: [u8; 16],
}
impl Bank {
    pub(super) fn path(self, dir: &Path) -> PathBuf {
        dir.join(format!(
            "touches-{:016x}-{}-{:032x}",
            self.identity,
            self.slot,
            u128::from_be_bytes(self.profile)
        ))
    }
    fn check(self, key: Record) -> Result<(), String> {
        if key.identity != self.identity || key.slot != self.slot {
            return Err("Clavier ou mémoire différents.".into());
        }
        key.validate().map(|_| ())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    before: Record,
    after: Record,
    original: Record,
}

impl Row {
    /// For mixed edits the actuation is sent first and restored last.
    fn middle(self) -> Record {
        Record {
            press: self.after.press,
            release: self.after.release,
            ..self.before
        }
    }
    fn steps(self) -> impl Iterator<Item = (Record, Record)> {
        let middle = self.middle();
        [(self.before, middle), (middle, self.after)]
            .into_iter()
            .filter(|(a, b)| a != b)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    bank: Bank,
    rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Progress {
    plan: Plan,
    attempts: Vec<u8>,
}

const PENDING: &str = "en-cours-v1.jsonl";

fn validate_ids(ids: &[u8]) -> Result<(), String> {
    let mut seen = [false; 256];
    if ids.is_empty()
        || ids
            .iter()
            .any(|&id| !clean_id(id) || std::mem::replace(&mut seen[id as usize], true))
    {
        return Err("Choisis des touches analogiques distinctes, hors Fn.".into());
    }
    Ok(())
}

impl Progress {
    fn load(dir: &Path, bank: Bank) -> Result<Option<Self>, String> {
        let data = match fs::read(dir.join(PENDING)) {
            Ok(data) => data,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Journal inaccessible. {e}")),
        };
        let invalid = "Journal de restauration incomplet ou modifié.";
        let mut lines = data.split(|&v| v == b'\n');
        let plan: Plan =
            serde_json::from_slice(lines.next().ok_or(invalid)?).map_err(|_| invalid)?;
        let attempts = lines
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_slice::<u8>(line).map_err(|_| invalid))
            .collect::<Result<Vec<_>, _>>()?;
        if plan.bank != bank {
            return Err(invalid.into());
        }
        validate_ids(&plan.rows.iter().map(|r| r.before.id).collect::<Vec<_>>())?;
        for row in &plan.rows {
            for rec in [row.before, row.original, row.after] {
                bank.check(rec)?;
                if rec.id != row.before.id {
                    return Err(invalid.into());
                }
            }
            if row.before == row.after || row.before.load(dir)? != Some(row.original) {
                return Err(invalid.into());
            }
        }
        let expected = plan
            .rows
            .iter()
            .flat_map(|row| row.steps().map(|(r, _)| r.id));
        if !expected.take(attempts.len()).eq(attempts.iter().copied()) {
            return Err(invalid.into());
        }
        Ok(Some(Self { plan, attempts }))
    }

    fn begin(dir: &Path, plan: Plan) -> Result<Self, String> {
        let bytes = serde_json::to_vec(&plan).map_err(|e| e.to_string())?;
        fs::File::create_new(dir.join(PENDING))
            .and_then(|mut file| {
                file.write_all(&bytes)?;
                file.write_all(b"\n")?;
                file.sync_all()
            })
            .map_err(|e| format!("Journal indisponible. {e}"))?;
        let progress = Self {
            plan,
            attempts: vec![],
        };
        progress.confirm(dir)?;
        Ok(progress)
    }

    fn confirm(&self, dir: &Path) -> Result<(), String> {
        if Self::load(dir, self.plan.bank)?.as_ref() != Some(self) {
            return Err("Le journal de restauration a changé.".into());
        }
        Ok(())
    }

    fn mark(&mut self, dir: &Path, id: u8) -> Result<(), String> {
        fs::OpenOptions::new()
            .append(true)
            .open(dir.join(PENDING))
            .and_then(|mut file| {
                writeln!(file, "{id}")?;
                file.sync_all()
            })
            .map_err(|e| format!("Journal de restauration inaccessible. {e}"))?;
        self.attempts.push(id);
        Ok(())
    }

    fn owns(&self, row: Row, live: Record) -> bool {
        let attempts = self
            .attempts
            .iter()
            .filter(|&&id| id == row.before.id)
            .count();
        live == row.before || row.steps().take(attempts).any(|(_, after)| live == after)
    }

    fn finish(&self, dir: &Path) -> Result<(), String> {
        self.confirm(dir)?;
        fs::remove_file(dir.join(PENDING))
            .map_err(|e| format!("Journal de restauration conservé. {e}"))
    }
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    pub(super) fn analog_bank(&self) -> Result<Bank, String> {
        if self.device != Device::Keyboard || self.pid != PID {
            return Err("Huntsman V3 Pro requis.".into());
        }
        let slot = self.mapping_slot()?;
        let identity = self
            .mapping_identity()
            .ok_or("Identification du clavier impossible.")?;
        // Slot 1 is the live copy. Also compare the physical preset GUID (05:88).
        let response = self.get(5, 0x88, 69, &[slot, 0, 0, 0, 0], 21)?;
        let profile: [u8; 16] = response[5..21].try_into().unwrap();
        if response[..3] != [slot, 0, 0]
            || profile == [0; 16]
            || profile == [255; 16]
            || slot != self.mapping_slot()?
        {
            return Err("Profil du clavier non confirmé.".into());
        }
        Ok(Bank {
            identity,
            slot,
            profile,
        })
    }

    fn read_analog_group(&self, ids: &[u8], base: &Path) -> Result<Group, String> {
        validate_ids(ids)?;
        let bank = self.analog_bank()?;
        let dir = bank.path(base);
        let pending = Progress::load(&dir, bank)?;
        let ids = pending.as_ref().map_or_else(
            || ids.to_vec(),
            |p| p.plan.rows.iter().map(|r| r.before.id).collect(),
        );
        let keys = self.group_snapshots(&ids, bank, &dir)?;
        Ok(Group {
            keys,
            bank,
            pending,
        })
    }

    fn group_snapshots(&self, ids: &[u8], bank: Bank, dir: &Path) -> Result<Vec<Snapshot>, String> {
        let mut keys = Vec::new();
        for &id in ids {
            let key = self.read_analog(id, dir)?;
            bank.check(key.current)?;
            keys.push(key);
        }
        if self.analog_bank()? != bank {
            return Err("Le profil du clavier a changé. Relis la sélection.".into());
        }
        Ok(keys)
    }

    fn write_step(&self, old: Record, next: Record) -> Result<(), String> {
        if (old.press, old.release) != (next.press, next.release) {
            let [rh, rl] = next.release.to_be_bytes();
            let [ph, pl] = next.press.to_be_bytes();
            self.set(2, 0x19, &[0, next.slot, next.id, rh, rl, ph, pl])?;
        } else {
            let [uh, ul] = next.up.to_be_bytes();
            let [dh, dl] = next.down.to_be_bytes();
            self.set(
                2,
                0x1a,
                &[0, next.slot, next.id, next.rapid as u8, uh, ul, dh, dl],
            )?;
        }
        if self.read_key(next.id)? != next {
            return Err(format!("Valeurs de {} non confirmées.", key_name(next.id)));
        }
        Ok(())
    }

    fn analog_guard(
        &self,
        bank: Bank,
        dir: &Path,
        expected: Record,
        original: Record,
        blocked: &impl Fn() -> bool,
    ) -> Result<(), String> {
        if expected.load(dir)? != Some(original)
            || self.read_key(expected.id)? != expected
            || self.analog_bank()? != bank
            || blocked()
        {
            return Err(format!(
                "Clavier occupé ou état de {} modifié.",
                key_name(expected.id)
            ));
        }
        Ok(())
    }

    fn rollback_group(
        &self,
        p: &Progress,
        dir: &Path,
        blocked: &impl Fn() -> bool,
    ) -> Result<(), String> {
        p.confirm(dir)?;
        let mut failed = None;
        for &row in p.plan.rows.iter().rev() {
            if !p.attempts.contains(&row.before.id) {
                continue;
            }
            let undo = || -> Result<(), String> {
                let mut live = self.read_key(row.before.id)?;
                if !p.owns(row, live) {
                    return Err(format!(
                        "{} a changé entre-temps. Valeurs préservées.",
                        key_name(row.before.id)
                    ));
                }
                for (prior, expected) in [(row.middle(), row.after), (row.before, row.middle())] {
                    if live != expected || prior == expected {
                        continue;
                    }
                    self.analog_guard(p.plan.bank, dir, live, row.original, blocked)?;
                    self.write_step(live, prior)?;
                    live = prior;
                }
                if live != row.before {
                    return Err("Restauration à vérifier.".into());
                }
                Ok(())
            };
            if let Err(e) = undo() {
                failed = Some(e);
            }
        }
        if let Some(err) = failed {
            return Err(err);
        }
        if self.analog_bank()? != p.plan.bank {
            return Err("Vérifie le profil avant la reprise.".into());
        }
        p.finish(dir)
    }

    fn apply_analog_group(
        &self,
        group: &Group,
        edit: Edit,
        base: &Path,
        blocked: impl Fn() -> bool,
    ) -> Result<Group, String> {
        let ids = group.keys.iter().map(|s| s.id).collect::<Vec<_>>();
        let bank = group.bank;
        let dir = bank.path(base);
        if blocked() || &self.read_analog_group(&ids, base)? != group {
            return Err("Synapse actif ou réglages modifiés. Relis la sélection.".into());
        }
        if edit == Edit::Recover {
            let progress = group
                .pending
                .as_ref()
                .ok_or("Aucune restauration en attente.")?;
            group.changes(edit)?;
            self.rollback_group(progress, &dir, &blocked)?;
            return self.read_analog_group(&ids, base);
        }
        let plan = group.plan(edit)?;
        if plan.rows.is_empty() {
            return Err("Réglages déjà actifs.".into());
        }
        for row in &plan.rows {
            if row.before.load(&dir)?.is_none() {
                if row.before != row.original {
                    return Err("Sauvegarde introuvable.".into());
                }
                row.before.preserve(&dir)?;
            }
        }
        let mut progress = Progress::begin(&dir, plan)?;
        let mut apply = || -> Result<Vec<Snapshot>, String> {
            for i in 0..progress.plan.rows.len() {
                let row = progress.plan.rows[i];
                for (before, after) in row.steps() {
                    self.analog_guard(bank, &dir, before, row.original, &blocked)?;
                    progress.mark(&dir, before.id)?;
                    self.write_step(before, after)?;
                }
            }
            let keys = self.group_snapshots(&ids, bank, &dir)?;
            for (key, before) in keys.iter().zip(&group.keys) {
                let expected = progress
                    .plan
                    .rows
                    .iter()
                    .find(|r| r.before.id == key.id)
                    .map_or(before.current, |r| r.after);
                if key.current != expected {
                    return Err("Les seuils ont changé pendant la vérification.".into());
                }
            }
            Ok(keys)
        };
        match apply() {
            Ok(keys) => {
                progress.finish(&dir)?;
                Ok(Group {
                    bank,
                    keys,
                    pending: None,
                })
            }
            Err(error) => match self.rollback_group(&progress, &dir, &blocked) {
                Ok(()) => Err(format!(
                    "{error} Envoi annulé, retour aux valeurs précédentes vérifié."
                )),
                Err(reason) => Err(format!(
                    "{error} {reason} Relis les touches pour reprendre la restauration."
                )),
            },
        }
    }
}

/// Read a selection. An interrupted write on this exact profile takes precedence.
pub fn read_group(ids: &[u8], dir: &Path) -> Result<Group, String> {
    validate_ids(ids)?;
    let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
    session(Device::Keyboard, endpoint).read_analog_group(ids, dir)
}

/// The immutable group must originate from a fresh read of this keyboard and profile.
pub fn apply_group(
    before: &Group,
    edit: Edit,
    dir: &Path,
    blocked: impl Fn() -> bool,
) -> Result<Group, String> {
    let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
    session(Device::Keyboard, endpoint).apply_analog_group(before, edit, dir, blocked)
}

#[cfg(test)]
mod tests;

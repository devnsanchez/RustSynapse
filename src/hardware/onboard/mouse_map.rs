//! Read-only DeathAdder V2 Pro inventory of physical assignments.
//!
//! OpenSynapse RazerHidMappingProtocol (02:84, 02:8C) and observations on
//! 007D. Unlike the writable target catalog, this includes both primary clicks.
//! Replies are recorded by request. The 007D 2.04 uses repeated, request-selected
//! reads. Reports never authorize a write, even on a confirmed layer.
use super::*;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod tests;

const IDS: [u8; 10] = [1, 2, 3, 4, 5, 9, 10, 11, 12, 14];

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: u8,
    pub label: String,
    /// Descriptions of the two GET replies. See layers_verified before
    /// attributing either action to a specific layer.
    pub standard: String,
    pub shifted: String,
    pub layers_verified: bool,
    pub changed: bool,
    pub previous: Option<String>,
}

#[derive(Clone)]
pub struct Report {
    pub pid: u16,
    pub slot: u8,
    pub entries: Vec<Entry>,
    pub summary: String,
    pub has_reference: bool,
    pub changed: usize,
    pub ambiguous: usize,
    sample: Sample,
    reference: Option<u64>,
}

// Do not put hardware fingerprints or raw assignments in diagnostic logs.
impl std::fmt::Debug for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Report")
            .field("pid", &self.pid)
            .field("slot", &self.slot)
            .field("summary", &self.summary)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    identity: u64,
    pid: u16,
    slot: u8,
    rows: [Row; IDS.len()],
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    id: u8,
    layers: [Reply; 2],
    #[serde(default)]
    request_selected: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    echo: u8,
    bytes: [u8; 7],
}

impl Reply {
    fn action(self) -> Option<Action> {
        // The real slot and button were already validated before accepting
        // this record. Decode only the fixed-width action fields.
        let mut bytes = [0; 10];
        bytes[3..].copy_from_slice(&self.bytes);
        Action::parse(&bytes, [0; 3]).ok()
    }

    fn label(self) -> String {
        self.action()
            .map_or_else(|| "Action non reconnue".into(), Action::description)
    }

    fn matches(self, other: Self) -> bool {
        // The wired and wireless firmwares may encode a supported action
        // with different length markers. Compare its effective value. Keep
        // unknown records byte-exact and report layer ambiguity separately.
        match (self.action(), other.action()) {
            (Some(a), Some(b)) => a == b,
            _ => self.bytes == other.bytes,
        }
    }
}

impl Row {
    fn confirmed(self) -> bool {
        self.request_selected || (self.layers[0].echo == 0 && self.layers[1].echo == 1)
    }

    fn label(self) -> &'static str {
        match self.id {
            1 => "Clic gauche",
            2 => "Clic droit",
            id => Target {
                device: Device::Mouse,
                id,
                shifted: false,
            }
            .label(),
        }
    }

    fn entry(self, old: Option<Self>) -> Entry {
        let [a, b] = self.layers;
        let previous = old
            .filter(|row| !row.layers[0].matches(a) || !row.layers[1].matches(b))
            .map(|row| {
                let [first, second] = row.layers;
                if row.confirmed() {
                    format!("Standard {} · Hypershift {}", first.label(), second.label())
                } else {
                    format!(
                        "Couches incertaines · {} / {}",
                        first.label(),
                        second.label()
                    )
                }
            });
        Entry {
            id: self.id,
            label: self.label().into(),
            standard: a.label(),
            shifted: b.label(),
            layers_verified: self.confirmed(),
            changed: previous.is_some(),
            previous,
        }
    }
}

impl Sample {
    fn folder(&self, dir: &Path) -> PathBuf {
        // Deliberately use the same local-only key across cable and receiver.
        dir.join("mouse-map-v1")
            .join(format!("{:016x}", self.identity))
            .join(self.slot.to_string())
    }

    fn reference(&self, dir: &Path) -> Result<Option<(u64, Self)>, String> {
        let folder = self.folder(dir);
        let files = match fs::read_dir(&folder) {
            Ok(files) => files,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Références locales inaccessibles. {e}")),
        };
        let mut newest = None;
        for file in files {
            let item = file.map_err(|e| e.to_string())?;
            let name = item.file_name();
            if let Some(ts) = name
                .to_str()
                .and_then(|s| s.strip_suffix(".json"))
                .and_then(|s| s.parse::<u64>().ok())
            {
                newest = Some(newest.map_or(ts, |existing: u64| existing.max(ts)));
            }
        }
        let Some(timestamp) = newest else {
            return Ok(None);
        };
        let file = fs::File::open(folder.join(format!("{timestamp}.json")))
            .map_err(|e| format!("Référence locale inaccessible. {e}"))?;
        let saved: Self =
            serde_json::from_reader(file).map_err(|_| "Référence locale illisible.")?;
        if saved.identity != self.identity
            || saved.slot != self.slot
            || !matches!(saved.pid, 0x007c | 0x007d)
            || saved
                .rows
                .iter()
                .zip(IDS)
                .any(|(row, id)| row.id != id || row.layers.iter().any(|reply| reply.echo > 1))
        {
            return Err(
                "La référence locale ne correspond pas à cette souris et à cette mémoire.".into(),
            );
        }
        Ok(Some((timestamp, saved)))
    }

    fn compare(self, reference: Option<(u64, Self)>) -> Report {
        let entries = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| row.entry(reference.as_ref().map(|(_, old)| old.rows[i])))
            .collect::<Vec<_>>();
        let changed = entries.iter().filter(|row| row.changed).count();
        let ambiguous = entries.iter().filter(|row| !row.layers_verified).count();
        let mut summary = match (reference.is_some(), changed) {
            (false, _) => {
                "10 commandes lues. Enregistre une référence pour suivre les changements.".into()
            }
            (true, 0) => "Les 10 commandes correspondent à la référence.".into(),
            (true, 1) => "Une commande diffère de la référence.".into(),
            _ => format!("{changed} commandes diffèrent de la référence."),
        };
        if ambiguous > 0 {
            summary.push_str(&format!(" Couches incertaines pour {ambiguous}/10. Les colonnes indiquent les réponses aux demandes Standard et Hypershift."));
        }
        Report {
            pid: self.pid,
            slot: self.slot,
            entries,
            summary,
            has_reference: reference.is_some(),
            changed,
            ambiguous,
            sample: self,
            reference: reference.map(|(timestamp, _)| timestamp),
        }
    }
}

impl Report {
    /// Share only model, connection, slot and display labels. No local id,
    /// timestamp, path, raw action bytes, historical values or macro content.
    pub fn export_json(&self) -> Result<String, String> {
        let controls = self
            .sample
            .rows
            .iter()
            .map(|row| {
                let [a, b] = row.layers;
                serde_json::json!({
                    "id":row.id,
                    "commande":row.label(),
                    "reponse_standard":a.label(),
                    "reponse_hypershift":b.label(),
                    "couches_confirmees":row.confirmed()
                })
            })
            .collect::<Vec<_>>();
        serde_json::to_string_pretty(&serde_json::json!({
            "modele":"DeathAdder V2 Pro",
            "liaison":if self.sample.pid == 0x007d {"Récepteur"} else {"Câble"},
            "memoire":self.sample.slot,
            "commandes":controls
        }))
        .map_err(|e| e.to_string())
    }
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    fn mouse_map_sample(&self) -> Result<Sample, String> {
        self.sample_slot(None)
    }
    fn sample_slot(&self, bank: Option<u8>) -> Result<Sample, String> {
        if self.device != Device::Mouse || !matches!(self.pid, 0x007c | 0x007d) {
            return Err("La lecture des boutons nécessite une DeathAdder V2 Pro.".into());
        }
        let identity = self
            .mapping_identity()
            .filter(|id| *id != 0)
            .ok_or("Identité de la souris non confirmée. Réveille-la ou branche le câble USB.")?;
        let current = self.mapping_slot()?;
        let slot = bank.unwrap_or(current);
        if bank.is_some() && (!self.wireless_protocol() || !(1..=5).contains(&slot)) {
            return Err("Mémoire de récepteur incompatible.".into());
        }
        let list = self.get(2, 0x84, 80, &[], IDS.len() + 1)?;
        let mut ids = list[1..=IDS.len()].to_vec();
        ids.sort_unstable();
        if usize::from(list[0]) != IDS.len() || ids != IDS {
            return Err("Les dix commandes de la DeathAdder n’ont pas été confirmées.".into());
        }
        let request_selected = self.wireless_protocol();
        let mut rows = Vec::with_capacity(IDS.len());
        for id in IDS {
            let layer = |mode: u8| -> Result<Reply, String> {
                let data = self.get(2, 0x8c, 10, &[slot, id, mode], 5)?;
                if data.len() > 10 || data[..2] != [slot, id] || data[2] > 1 {
                    return Err(format!(
                        "Réponse incohérente pour la commande {id}. Relis la souris."
                    ));
                }
                let mut bytes = [0; 7];
                bytes[..data.len() - 3].copy_from_slice(&data[3..]);
                Ok(Reply {
                    echo: data[2],
                    bytes,
                })
            };
            let layers = if request_selected {
                self.radio_layers(slot, id)?.map(|data| Reply {
                    echo: data[2],
                    bytes: data[3..].try_into().unwrap(),
                })
            } else {
                [layer(0)?, layer(1)?]
            };
            rows.push(Row {
                id,
                layers,
                request_selected,
            });
            if self.mapping_slot()? != current {
                return Err("La mémoire active a changé pendant la lecture. Recommence.".into());
            }
        }
        if self.mapping_identity() != Some(identity) {
            return Err("La souris a changé pendant la lecture. Recommence.".into());
        }
        Ok(Sample {
            identity,
            pid: self.pid,
            slot,
            rows: rows.try_into().map_err(|_| "Lecture incomplète.")?,
        })
    }
}

/// Read the active bank without changing device mode or the local reference.
pub fn read(dir: &Path) -> Result<Report, String> {
    let endpoint = Endpoint::find(Device::Mouse)?.ok_or("Souris non connectée.")?;
    let sample = session(Device::Mouse, endpoint).mouse_map_sample()?;
    let prior = sample.reference(dir)?;
    Ok(sample.compare(prior))
}

/// Enumerate bindings for every populated 007D profile without selecting it.
/// Return labels only. The writable editor always re-reads the active bank.
pub fn stored_maps(active: &Report) -> Result<Vec<serde_json::Value>, String> {
    let (slot, slots) = firmware::mouse_slots()?;
    if slot != active.slot || active.pid != 0x007d {
        return Err("Mémoire active modifiée.".into());
    }
    let endpoint = Endpoint::find(Device::Mouse)?.ok_or("Souris indisponible.")?;
    let io = session(Device::Mouse, endpoint);
    let mut result = Vec::new();
    for &bank in &slots {
        let text = if bank == slot {
            active.export_json()?
        } else {
            let sample = io.sample_slot(Some(bank))?;
            if sample.identity != active.sample.identity {
                return Err("La souris a changé.".into());
            }
            sample.compare(None).export_json()?
        };
        result.push(serde_json::from_str(&text).map_err(|e| e.to_string())?);
    }
    if io.mapping_identity() != Some(active.sample.identity)
        || (slot, slots) != firmware::mouse_slots()?
    {
        return Err("La souris ou les mémoires ont changé.".into());
    }
    Ok(result)
}

/// Save the exact on-screen reading locally. Old references are immutable.
/// Neither this nor export_json needs a device connection.
pub fn save(report: &Report, dir: &Path) -> Result<Report, String> {
    let sample = &report.sample;
    let prior = sample.reference(dir)?;
    if prior.as_ref().map(|(ts, _)| *ts) != report.reference {
        return Err("La référence a changé. Relis la souris avant d’enregistrer.".into());
    }
    if prior.as_ref().is_some_and(|(_, old)| old == sample) {
        return Ok(report.clone());
    }
    let folder = sample.folder(dir);
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?;
    let timestamp = (now.as_millis() as u64).max(report.reference.unwrap_or(0).saturating_add(1));
    let bytes = serde_json::to_vec_pretty(sample).map_err(|e| e.to_string())?;
    // Keep an incomplete write out of the list of readable references.
    let staging = folder.join(format!("{timestamp}.pending"));
    let destination = folder.join(format!("{timestamp}.json"));
    fs::File::create_new(&staging)
        .and_then(|mut file| {
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .map_err(|e| format!("Enregistrement de la référence impossible. {e}"))?;
    if destination.try_exists().map_err(|e| e.to_string())? {
        return Err("La référence existe déjà. Relis la souris avant d’enregistrer.".into());
    }
    fs::rename(staging, destination)
        .map_err(|e| format!("Finalisation de la référence impossible. {e}"))?;
    let verified = sample.reference(dir)?;
    if !verified
        .as_ref()
        .is_some_and(|(ts, old)| *ts == timestamp && old == sample)
    {
        return Err("La nouvelle référence n’a pas pu être vérifiée.".into());
    }
    Ok(sample.clone().compare(verified))
}

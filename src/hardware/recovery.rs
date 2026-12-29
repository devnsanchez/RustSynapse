//! Local, per-unit recovery records. No HID calls or profile activation here.
use super::{Device, analog, onboard, snaptap};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{ErrorKind, Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

const LIMIT: usize = 8 * 1024 * 1024;
const MAX_RECORDS: usize = 4096;
const FORMAT: &str = "rustsynapse.recovery/1";
const ANALOG: &str = "analogique";
const MAPPING: &str = "affectations";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "record", deny_unknown_fields)]
enum Item {
    Analog(analog::Record, Option<[u8; 16]>),
    SnapTap(snaptap::Record),
    Mapping(onboard::Record),
}

impl Item {
    fn target(self) -> Result<(Device, u64, PathBuf), String> {
        let (device, id, name) = match self {
            Self::Analog(r, profile) => r.recovery_target(profile),
            Self::SnapTap(r) => r.recovery_target(),
            Self::Mapping(r) => r.recovery_target(),
        }?;
        let dir = if matches!(self, Self::Mapping(_)) {
            MAPPING
        } else {
            ANALOG
        };
        Ok((device, id, Path::new(dir).join(name)))
    }

    fn bytes(self) -> Result<Vec<u8>, String> {
        match self {
            Self::Analog(r, _) => serde_json::to_vec_pretty(&r),
            Self::SnapTap(r) => serde_json::to_vec_pretty(&r),
            Self::Mapping(r) => serde_json::to_vec_pretty(&r),
        }
        .map_err(|e| e.to_string())
    }

    fn read(path: &Path) -> Result<Option<Self>, String> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let kind = name.split('-').next().unwrap_or_default();
        if !name.ends_with(".json")
            || !matches!(kind, "Mouse" | "Keyboard" | "SnapTap" | "Huntsman")
        {
            return Ok(None);
        }
        let Some(meta) = regular(path, false)? else {
            return Ok(None);
        };
        if meta.len() > 4096 {
            return Err("Original trop volumineux.".into());
        }
        let file = fs::File::open(path).map_err(|e| e.to_string())?.take(4097);
        let item = match kind {
            "Mouse" | "Keyboard" => serde_json::from_reader(file).map(Self::Mapping),
            "SnapTap" => serde_json::from_reader(file).map(Self::SnapTap),
            _ => {
                let profile = path
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|s| s.to_str())
                    .filter(|s| s.starts_with("touches-"))
                    .and_then(|s| s.rsplit('-').next())
                    .and_then(|s| u128::from_str_radix(s, 16).ok())
                    .map(u128::to_be_bytes);
                serde_json::from_reader(file).map(|r| Self::Analog(r, profile))
            }
        }
        .map_err(|_| "Original illisible. Aucun remplacement autorisé.")?;
        if !path.ends_with(item.target()?.2) {
            return Err("L’original ne correspond pas à son emplacement.".into());
        }
        Ok(Some(item))
    }
}

fn regular(path: &Path, directory: bool) -> Result<Option<fs::Metadata>, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if meta.file_attributes() & 0x400 != 0
        || (if directory {
            !meta.is_dir()
        } else {
            !meta.is_file()
        })
    {
        return Err("Lien ou emplacement de sauvegarde non autorisé.".into());
    }
    Ok(Some(meta))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Archive {
    format: String,
    items: Vec<Item>,
    sha256: String,
}

impl Archive {
    fn digest(items: &[Item]) -> Result<String, String> {
        let data = serde_json::to_vec(items).map_err(|e| e.to_string())?;
        Ok(format!("{:x}", Sha256::digest(data)))
    }

    fn validated(&self) -> Result<(Device, u64), String> {
        if self.format != FORMAT || !(1..=MAX_RECORDS).contains(&self.items.len()) {
            return Err("Format ou taille d’archive incompatible.".into());
        }
        if Self::digest(&self.items)? != self.sha256 {
            return Err("Archive altérée ou incomplète.".into());
        }
        let (device, id, _) = self.items[0].target()?;
        let mut names = BTreeSet::new();
        for item in &self.items {
            let (d, i, path) = item.target()?;
            if (d, i) != (device, id) || !names.insert(path) {
                return Err("Doublon ou mélange de plusieurs appareils.".into());
            }
        }
        Ok((device, id))
    }

    pub fn description(&self) -> String {
        let Some((device, id, _)) = self.items.first().and_then(|item| item.target().ok()) else {
            return "Archive invalide".into();
        };
        let mut counts = [0; 3];
        for entry in &self.items {
            counts[match entry {
                Item::Analog(..) => 0,
                Item::SnapTap(_) => 1,
                Item::Mapping(_) => 2,
            }] += 1;
        }
        format!(
            "{} · repère {:08X} · seuils {} · Snap Tap {} · affectations {}",
            device.name(),
            id as u32,
            counts[0],
            counts[1],
            counts[2]
        )
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        self.validated()?;
        serde_json::to_vec(self).map_err(|e| e.to_string())
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > LIMIT {
            return Err("Archive trop volumineuse.".into());
        }
        let archive: Self =
            serde_json::from_slice(bytes).map_err(|_| "Archive de secours invalide.")?;
        archive.validated()?;
        Ok(archive)
    }

    /// Check every conflict before creating anything. Install only missing records.
    /// On I/O failure, a retry skips already restored records.
    pub fn restore(&self, root: &Path) -> Result<usize, String> {
        self.validated()?;
        let mut missing = Vec::new();
        regular(root, true)?;
        for item in &self.items {
            let path = root.join(item.target()?.2);
            check_parents(root, path.parent().unwrap())?;
            match Item::read(&path)? {
                Some(other) if other != *item => {
                    return Err("Un original différent existe déjà. Restauration refusée.".into());
                }
                Some(_) => {}
                None => missing.push((path, item.bytes()?)),
            }
        }
        for (index, (path, bytes)) in missing.iter().enumerate() {
            if let Err(e) = create_original(root, path, bytes) {
                return Err(format!(
                    "{index} original(aux) ajouté(s) avant interruption. Réessaie après vérification. {e}"
                ));
            }
        }
        Ok(missing.len())
    }
}

fn check_parents(root: &Path, dir: &Path) -> Result<(), String> {
    let relative = dir
        .strip_prefix(root)
        .map_err(|_| "Emplacement de sauvegarde incorrect.")?;
    let mut path = root.to_path_buf();
    regular(&path, true)?;
    for part in relative {
        path.push(part);
        regular(&path, true)?;
    }
    Ok(())
}

// Create and sync a private sibling, then link it into place atomically. Unlike
// rename, hard_link cannot replace an existing destination, even during a race.
fn create_original(root: &Path, path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().unwrap();
    check_parents(root, dir)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    check_parents(root, dir)?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = fs::File::create_new(&temp).map_err(|e| e.to_string())?;
    let result = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    let result = result.and_then(|_| fs::hard_link(&temp, path));
    let _ = fs::remove_file(temp);
    result.map_err(|e| e.to_string())
}

pub fn collect(root: &Path) -> Result<Vec<Archive>, String> {
    let mut groups = BTreeMap::<(u8, u64), Vec<Item>>::new();
    regular(root, true)?;
    let mut count = 0;
    let mut dirs = vec![root.join(MAPPING), root.join(ANALOG)];
    while let Some(dir) = dirs.pop() {
        let scan_banks = dir == root.join(ANALOG);
        if regular(&dir, true)?.is_none() {
            continue;
        }
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            count += 1;
            if count > 32768 {
                return Err("Trop d’originaux à analyser.".into());
            }
            if scan_banks
                && path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.starts_with("touches-"))
            {
                dirs.push(path);
                continue;
            }
            let Some(item) = Item::read(&path)? else {
                continue;
            };
            let (d, id, _) = item.target()?;
            groups.entry((d as u8, id)).or_default().push(item);
        }
    }
    groups
        .into_values()
        .map(|items| {
            let archive = Archive {
                format: FORMAT.into(),
                sha256: Archive::digest(&items)?,
                items,
            };
            archive.validated()?;
            Ok(archive)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let time = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "rustsynapse-rescue-{}-{time}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            assert_eq!(self.0.parent(), Some(std::env::temp_dir().as_path()));
            assert!(
                self.0
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("rustsynapse-rescue-")
            );
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn snap(id: u64, slot: u8) -> Item {
        Item::SnapTap(serde_json::from_value(serde_json::json!({"identity":id,"slot":slot,"values":{"enabled":false,"pair":[0,0]}})).unwrap())
    }
    fn analog(press: u16) -> Item {
        Item::Analog(serde_json::from_value(serde_json::json!({"identity":1,"id":17,"slot":1,"press":press,"release":31122,"rapid":false,"up":1638,"down":1638})).unwrap(),None)
    }
    fn mouse() -> Item {
        Item::Mapping(serde_json::from_value(serde_json::json!({"target":{"device":"Mouse","id":4,"shifted":false},"identity":2,"slot":1,"action":[1,1,4,0]})).unwrap())
    }
    fn archive(items: Vec<Item>) -> Archive {
        Archive {
            format: FORMAT.into(),
            sha256: Archive::digest(&items).unwrap(),
            items,
        }
    }

    #[test]
    fn separate_devices_round_trip_and_skip_unrelated_files() {
        let source = Temp::new();
        let other = Temp::new();
        assert_eq!(
            archive(vec![snap(1, 1), analog(32760)])
                .restore(&source.0)
                .unwrap(),
            2
        );
        assert_eq!(archive(vec![mouse()]).restore(&source.0).unwrap(), 1);
        fs::write(source.0.join(ANALOG).join("journal.json"), "private").unwrap();
        let groups = collect(&source.0).unwrap();
        assert_eq!(groups.len(), 2);
        for group in groups {
            let bytes = group.encode().unwrap();
            assert!(!String::from_utf8_lossy(&bytes).contains("private"));
            let copy = Archive::decode(&bytes).unwrap();
            assert_eq!(copy.restore(&other.0).unwrap(), copy.items.len());
            assert_eq!(copy.restore(&other.0).unwrap(), 0);
            assert!(copy.description().contains("repère"));
        }
        assert_eq!(collect(&other.0).unwrap().len(), 2);
    }

    #[test]
    fn bank_paths_come_from_validated_identity_slot_and_profile() {
        let root = Temp::new();
        let Item::Analog(record, _) = analog(32760) else {
            unreachable!()
        };
        let item = Item::Analog(record, Some([3; 16]));
        assert!(
            archive(vec![Item::Analog(record, Some([0; 16]))])
                .encode()
                .is_err()
        );
        assert_eq!(archive(vec![item]).restore(&root.0).unwrap(), 1);
        let path = root
            .0
            .join(ANALOG)
            .join("touches-0000000000000001-1-03030303030303030303030303030303");
        assert!(path.join("Huntsman-0000000000000001-1-17.json").is_file());
        assert!(collect(&root.0).unwrap()[0].items == [item]);
    }

    #[test]
    fn conflicting_original_prevents_even_an_earlier_new_file() {
        let root = Temp::new();
        archive(vec![analog(32760)]).restore(&root.0).unwrap();
        assert!(
            archive(vec![snap(1, 1), analog(33000)])
                .restore(&root.0)
                .is_err()
        );
        let only = collect(&root.0).unwrap().pop().unwrap();
        assert!(only.items == [analog(32760)]);
    }

    #[test]
    fn invalid_or_mixed_records_cannot_be_installed_even_if_digest_matches() {
        let root = Temp::new();
        for items in [
            vec![],
            vec![snap(1, 1), snap(2, 2)],
            vec![mouse(), snap(2, 1)],
            vec![snap(1, 2); 2],
            vec![snap(0, 2)],
            vec![snap(1, 0)],
            vec![analog(10)],
        ] {
            let invalid = archive(items);
            assert!(Archive::decode(&serde_json::to_vec(&invalid).unwrap()).is_err());
            assert!(invalid.restore(&root.0).is_err());
        }
        assert!(fs::read_dir(&root.0).unwrap().next().is_none());
    }

    #[test]
    fn envelope_corruption_unknown_fields_and_false_filenames_fail_closed() {
        let mut a = archive(vec![snap(1, 1)]);
        let mut data = serde_json::to_value(&a).unwrap();
        data["path"] = "../other".into();
        assert!(Archive::decode(&serde_json::to_vec(&data).unwrap()).is_err());
        a.format = "other".into();
        assert!(a.encode().is_err());
        a.format = FORMAT.into();
        a.items[0] = snap(1, 2);
        assert!(Archive::decode(&serde_json::to_vec(&a).unwrap()).is_err());
        let root = Temp::new();
        let dir = root.0.join(ANALOG);
        fs::create_dir(&dir).unwrap();
        let wrong = dir.join("Huntsman-other.json");
        fs::write(&wrong, analog(32760).bytes().unwrap()).unwrap();
        assert!(collect(&root.0).is_err());
        fs::write(&wrong, vec![0; 4097]).unwrap();
        assert!(collect(&root.0).is_err());
    }
}

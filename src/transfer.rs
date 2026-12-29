//! Native file choosers for local data only. Picking a game never launches it.
use crate::profiles::Config;
use rustsynapse::studio::{Layer, Scene};
use std::{
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::GetActiveWindow};

pub(crate) const LIMIT: u64 = 8 * 1024 * 1024;
pub fn read_limited(path: &Path) -> io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Fichier supérieur à 8 Mio.",
        ));
    }
    Ok(buf)
}

fn dialog(
    title: &str,
    filter: &str,
    extension: &str,
    suggestion: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let title = wide(title);
    let extension = wide(extension);
    let filter = wide(filter);
    let mut file = vec![0u16; 32768];
    let save = suggestion.is_some();
    if let Some(name) = suggestion {
        let suggested = wide(name);
        file[..suggested.len()].copy_from_slice(&suggested);
    }
    // SAFETY: all buffers live through the synchronous call. The filter is a
    // double-NUL-terminated list, and nMaxFile is expressed in UTF-16 units.
    unsafe {
        let mut ofn = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: GetActiveWindow(),
            lpstrFile: file.as_mut_ptr(),
            nMaxFile: file.len() as u32,
            lpstrFilter: filter.as_ptr(),
            lpstrDefExt: extension.as_ptr(),
            lpstrTitle: title.as_ptr(),
            nFilterIndex: 1,
            Flags: OFN_EXPLORER
                | OFN_NOCHANGEDIR
                | OFN_HIDEREADONLY
                | OFN_PATHMUSTEXIST
                | if save {
                    OFN_OVERWRITEPROMPT
                } else {
                    OFN_FILEMUSTEXIST
                },
            ..Default::default()
        };
        let ok = if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        };
        if ok == 0 {
            let code = CommDlgExtendedError();
            return if code == 0 {
                Ok(None)
            } else {
                Err(format!("Sélecteur de fichiers indisponible ({code})."))
            };
        }
    }
    let len = file
        .iter()
        .position(|c| *c == 0)
        .ok_or("Chemin invalide.")?;
    Ok(Some(PathBuf::from(OsString::from_wide(&file[..len]))))
}
const XML_FILTER: &str = "Macro Synapse (*.xml)\0*.xml\0";

pub fn pick_xml() -> Result<Option<PathBuf>, String> {
    dialog("Importer une macro Synapse", XML_FILTER, "xml", None)
}

pub fn save_xml(xml: &str) -> Result<bool, String> {
    let Some(path) = dialog(
        "Exporter la macro pour Synapse 4",
        XML_FILTER,
        "xml",
        Some("RustSynapse-macro.xml"),
    )?
    else {
        return Ok(false);
    };
    save_bytes(&path, "xml", xml.as_bytes())
}

pub fn application() -> Result<Option<String>, String> {
    let Some(path) = dialog(
        "Choisir une application Windows",
        "Programme Windows (*.exe)\0*.exe\0",
        "exe",
        None,
    )?
    else {
        return Ok(None);
    };
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        || !path.is_file()
    {
        return Err("Choisis un fichier .exe existant avec un chemin absolu.".into());
    }
    let path = path
        .into_os_string()
        .into_string()
        .map_err(|_| "Chemin Windows invalide.")?;
    if path.chars().any(char::is_control) {
        return Err("Chemin Windows invalide.".into());
    }
    Ok(Some(path))
}

pub fn game_exe() -> Result<Option<String>, String> {
    let Some(path) = dialog(
        "Lier un jeu ou une application",
        "Programme Windows (*.exe)\0*.exe\0",
        "exe",
        None,
    )?
    else {
        return Ok(None);
    };
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Nom de programme invalide.")?;
    if !name.to_lowercase().ends_with(".exe") || name.contains([',', ';']) {
        return Err("Choisis un programme .exe sans virgule ni point-virgule.".into());
    }
    Ok(Some(name.to_string()))
}
const RECOVERY_FILTER: &str = "Originaux RustSynapse (*.rsbackup)\0*.rsbackup\0";

pub fn import_recovery() -> Result<Option<rustsynapse::hardware::recovery::Archive>, String> {
    let Some(path) = dialog("Vérifier une sauvegarde", RECOVERY_FILTER, "rsbackup", None)? else {
        return Ok(None);
    };
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("rsbackup"))
    {
        return Err("Choisis un fichier .rsbackup.".into());
    }
    let bytes = read_limited(&path).map_err(|e| e.to_string())?;
    rustsynapse::hardware::recovery::Archive::decode(&bytes).map(Some)
}

pub fn export_recovery(archive: &rustsynapse::hardware::recovery::Archive) -> Result<bool, String> {
    let Some(path) = dialog(
        "Exporter les originaux de cet appareil",
        RECOVERY_FILTER,
        "rsbackup",
        Some("RustSynapse-originaux.rsbackup"),
    )?
    else {
        return Ok(false);
    };
    save_bytes(&path, "rsbackup", &archive.encode()?)
}

const JSON: &str = "Bibliothèque RustSynapse (*.json)\0*.json\0";
pub fn import_library() -> Result<Option<Config>, String> {
    let Some(path) = dialog("Ouvrir une bibliothèque", JSON, "json", None)? else {
        return Ok(None);
    };
    Config::load(&path)
}
pub fn export_library(c: &Config) -> Result<bool, String> {
    c.validate()?;
    let Some(path) = dialog(
        "Exporter la bibliothèque",
        JSON,
        "json",
        Some("RustSynapse-profils.json"),
    )?
    else {
        return Ok(false);
    };
    save_json(&path, c)
}

const SCENE_FILTER: &str = "Scène Chroma Studio (*.json)\0*.json\0";
const SCENE_FORMAT: &str = "rustsynapse.studio.scene";
const SCENE_VERSION: u32 = 1;

/// Carries the three layers, including their optional motion. The receiving
/// profile keeps its own global animation preset and device settings.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneFile {
    format: String,
    version: u32,
    layers: [Layer; 3],
}

impl SceneFile {
    fn new(scene: &Scene) -> Result<Self, String> {
        scene.validate()?;
        Ok(Self {
            format: SCENE_FORMAT.into(),
            version: SCENE_VERSION,
            layers: scene.layers.clone(),
        })
    }

    fn decode(bytes: &[u8]) -> Result<Scene, String> {
        let file: Self = serde_json::from_slice(bytes).map_err(|e| {
            format!(
                "Fichier de scène invalide à la ligne {}, colonne {}.",
                e.line(),
                e.column()
            )
        })?;
        if file.format != SCENE_FORMAT {
            return Err("Choisis une scène Chroma Studio exportée par RustSynapse.".into());
        }
        if file.version != SCENE_VERSION {
            return Err(format!(
                "Version de scène non prise en charge ({}).",
                file.version
            ));
        }
        let scene = Scene {
            layers: file.layers,
        };
        scene.validate()?;
        Ok(scene)
    }
}

fn load_scene(path: &Path) -> Result<Scene, String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err("Choisis un fichier .json.".into());
    }
    let bytes = read_limited(path).map_err(|e| e.to_string())?;
    SceneFile::decode(&bytes)
}

pub fn import_scene() -> Result<Option<Scene>, String> {
    dialog(
        "Importer une scène Chroma Studio",
        SCENE_FILTER,
        "json",
        None,
    )?
    .as_deref()
    .map(load_scene)
    .transpose()
}

pub fn export_scene(scene: &Scene) -> Result<bool, String> {
    let file = SceneFile::new(scene)?;
    let Some(path) = dialog(
        "Exporter la scène Chroma Studio",
        SCENE_FILTER,
        "json",
        Some("RustSynapse-scene.json"),
    )?
    else {
        return Ok(false);
    };
    save_json(&path, &file)
}

const MACRO_FILTER: &str = "Macro RustSynapse (*.json)\0*.json\0";
pub fn pick_macro() -> Result<Option<PathBuf>, String> {
    dialog("Ouvrir une macro RustSynapse", MACRO_FILTER, "json", None)
}

use crate::shortcuts::Rule;

/// Never export a global trigger or leave a reference into the local library.
pub fn portable_macro(rule: &Rule, rules: &[Rule]) -> Result<Rule, String> {
    let mut portable = rule.clone();
    portable.trigger.clear();
    if rule
        .sequence
        .split(',')
        .any(|step| step.trim_start().starts_with("Macro "))
    {
        portable.sequence = crate::program::expand(&rule.sequence, rules)?;
    }
    crate::shortcuts::validate(std::slice::from_ref(&portable))?;
    Ok(portable)
}

pub fn export_macro(rule: &Rule, rules: &[Rule]) -> Result<bool, String> {
    let portable = portable_macro(rule, rules)?;
    let Some(path) = dialog(
        "Exporter la macro sans raccourci",
        MACRO_FILTER,
        "json",
        Some("RustSynapse-macro.json"),
    )?
    else {
        return Ok(false);
    };
    save_json(&path, &portable)
}

fn save_json(path: &Path, c: &impl serde::Serialize) -> Result<bool, String> {
    let bytes = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
    save_bytes(path, "json", &bytes)
}

fn save_bytes(path: &Path, extension: &str, bytes: &[u8]) -> Result<bool, String> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(extension))
    {
        return Err(format!("Choisis un fichier .{extension}."));
    }
    if bytes.len() as u64 > LIMIT {
        return Err("Fichier trop volumineux.".into());
    }
    let temp = path.with_extension(format!("{extension}.{}.tmp", std::process::id()));
    let mut f = fs::File::create_new(&temp).map_err(|e| e.to_string())?;
    let result = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    if let Err(e) = result.and_then(|_| fs::rename(&temp, path)) {
        let _ = fs::remove_file(temp);
        return Err(e.to_string());
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scene_round_trip_preserves_only_layers_and_limits_file_size() {
        let mut scene = Scene::default();
        scene.layers[1].visible = false;
        scene.layers[2].opacity = 52;
        scene.layers[0].motion = Some(rustsynapse::studio::Motion {
            effect: rustsynapse::studio::Movement::Radar,
            ..Default::default()
        });
        let file = SceneFile::new(&scene).unwrap();
        let fields = serde_json::to_value(&file).unwrap();
        assert_eq!(fields.as_object().unwrap().len(), 3);
        assert_eq!(fields["format"], "rustsynapse.studio.scene");
        assert_eq!(fields["version"], 1);
        assert_eq!(fields["layers"], json!(&scene.layers));

        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("rsyn-scene-{}-{nonce}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("Studio.JSON");
        assert!(save_json(&path, &file).unwrap());
        assert_eq!(load_scene(&path).unwrap(), scene);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(LIMIT + 1)
            .unwrap();
        assert!(load_scene(&path).unwrap_err().contains("8 Mio"));
        fs::remove_file(&path).unwrap();
        assert!(load_scene(&path).is_err());
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn malformed_or_unrelated_scene_data_is_rejected_without_a_dialog() {
        let mut scene = Scene::default();
        let valid = serde_json::to_value(SceneFile::new(&scene).unwrap()).unwrap();
        let reject =
            |value| assert!(SceneFile::decode(&serde_json::to_vec(&value).unwrap()).is_err());
        for (field, bad) in [
            ("format", json!("rustsynapse.library")),
            ("version", json!(2)),
            ("layers", json!([])),
            ("animation", json!({})),
            ("profile", json!("Bureau")),
        ] {
            let mut data = valid.clone();
            data[field] = bad;
            reject(data);
        }
        let mut data = valid.clone();
        data["layers"][1]["pixels"] = json!([null]);
        reject(data);
        let mut data = valid;
        data["layers"][0]["opacity"] = json!(101);
        reject(data);
        scene.layers[2].opacity = 101;
        assert!(SceneFile::new(&scene).is_err());
        assert!(SceneFile::decode(b"{").is_err());
        assert!(
            load_scene(Path::new("Studio.xml"))
                .unwrap_err()
                .contains(".json")
        );
    }
}

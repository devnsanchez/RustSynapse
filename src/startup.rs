//! Visible, optional per-user startup. Never imported with a profile.
//! https://learn.microsoft.com/windows/win32/setupapi/run-and-runonce-registry-keys
use std::{path::Path, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
    },
    w,
};

const KEY: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: *const u16 = w!("RustSynapse");

fn command(path: &Path) -> Result<Vec<u16>, String> {
    let path = path
        .to_str()
        .filter(|s| {
            path.is_absolute()
                && !s.starts_with(r"\\")
                && !s.contains(['"', '\0'])
                && s.to_ascii_lowercase().ends_with(".exe")
        })
        .ok_or("Choisis un emplacement local pour RustSynapse.")?;
    let text: Vec<_> = format!("\"{path}\"").encode_utf16().chain([0]).collect();
    if text.len() > 261 {
        return Err("Le chemin est trop long pour le démarrage Windows.".into());
    }
    Ok(text)
}

fn owned(value: &[u16], expected: &[u16]) -> Result<bool, String> {
    if value == expected {
        Ok(true)
    } else {
        Err("Une autre entrée RustSynapse existe au démarrage. Vérifie les applications de démarrage de Windows.".into())
    }
}

fn status(expected: &[u16]) -> Result<bool, String> {
    let mut buffer = [0u16; 262];
    let mut bytes = size_of_val(&buffer) as u32;
    // SAFETY: static, terminated names and a writable buffer sized in bytes.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match code {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_SUCCESS if bytes.is_multiple_of(2) && bytes as usize <= size_of_val(&buffer) => {
            owned(&buffer[..bytes as usize / 2], expected)
        }
        _ => Err(format!("Démarrage Windows inaccessible ({code}).")),
    }
}

fn update(expected: &[u16], enable: bool) -> Result<String, String> {
    if status(expected)? != enable {
        // SAFETY: current user only. The command is solely the quoted current
        // executable path with its terminator. No arguments or child shell.
        let code = unsafe {
            if enable {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    KEY,
                    NAME,
                    REG_SZ,
                    expected.as_ptr().cast(),
                    size_of_val(expected) as u32,
                )
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, NAME)
            }
        };
        if code != ERROR_SUCCESS || status(expected)? != enable {
            return Err(format!(
                "Impossible de vérifier le démarrage Windows ({code})."
            ));
        }
    }
    Ok(if enable {
        "Ouverture de RustSynapse à la connexion enregistrée pour ce compte."
    } else {
        "Ouverture automatique de RustSynapse désactivée."
    }
    .into())
}

pub(crate) fn control(ui: &mut egui::Ui) -> Option<Result<String, String>> {
    let label = "Ouvrir RustSynapse avec Windows";
    let startup = (|| {
        if std::env::var_os("RUSTSYNAPSE_HOME").is_some() || cfg!(test) {
            return Err("Indisponible en session de test.".to_owned());
        }
        let cmd = command(&std::env::current_exe().map_err(|e| e.to_string())?)?;
        let on = status(&cmd)?;
        Ok((cmd, on))
    })();
    match startup{
        Ok((cmd,mut on))=>ui.checkbox(&mut on,label).on_hover_text("Ouvrir cette copie à la connexion de ton compte. Les commandes et les profils liés nécessitent leur propre autorisation.").changed().then(||update(&cmd,on)),
        Err(reason)=>{ui.add_enabled(false,egui::Checkbox::new(&mut false,label)).on_disabled_hover_text(reason);None}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_quoted_local_executable_owned_by_this_copy_is_eligible() {
        let cmd = command(Path::new(r"C:\Mes outils\RustSynapse.exe")).unwrap();
        assert_eq!(
            String::from_utf16(&cmd).unwrap(),
            "\"C:\\Mes outils\\RustSynapse.exe\"\0"
        );
        assert!(owned(&cmd, &cmd).unwrap());
        assert!(owned(&cmd, &command(Path::new(r"D:\RustSynapse.exe")).unwrap()).is_err());
        for path in [
            "test.exe",
            r"\\server\app.exe",
            r"C:\app.cmd",
            "C:\\a.exe\" --flag \"test.exe",
            &format!("C:\\{}.exe", "x".repeat(256)),
        ] {
            assert!(command(Path::new(path)).is_err());
        }
    }
}

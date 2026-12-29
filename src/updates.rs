//! Automatic and manual checks use the same local RustPilot assistant.
use egui::Ui;
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const INTERVAL: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);
const RELEASES: &str = "https://github.com/devnsanchez/RustSynapse/releases";
const UNAVAILABLE: &str =
    "Assistant indisponible. Consulte les versions sur GitHub dans le menu Mises à jour.";

fn opened(success: bool, stdout: &[u8]) -> bool {
    success
        && serde_json::from_slice::<serde_json::Value>(stdout).is_ok_and(|v| v["opened"] == true)
}

fn pilot(local: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    [
        local.map(|p| p.join(r"Programs\RustApps\RustPilot\rustpilot.exe")),
        home.map(|p| p.join(r".cargo\bin\rustpilot.exe")),
    ]
    .into_iter()
    .flatten()
    .find(|path| path.is_absolute() && path.is_file())
}

fn assistant(startup: bool, path: PathBuf) -> Command {
    let mut command = Command::new(path);
    command
        .args(["update", "rustsynapse"])
        .env_remove("RUSTPILOT_BATCH_V1")
        .env_remove("RUSTPILOT_CLOSED_ONLY")
        .creation_flags(CREATE_NO_WINDOW);
    if startup {
        command
            .env("RUSTPILOT_UPDATE_STARTUP", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    } else {
        command.env_remove("RUSTPILOT_UPDATE_STARTUP");
    }
    command
}

fn installed(startup: bool) -> Option<Command> {
    let dir = |key| std::env::var_os(key).map(PathBuf::from);
    Some(assistant(
        startup,
        pilot(dir("LOCALAPPDATA"), dir("USERPROFILE"))?,
    ))
}

#[cfg(not(test))]
pub fn start_checks() {
    // Stay independent of redraws while the main window is in the tray.
    let _ = std::thread::Builder::new()
        .name("rustsynapse-updates".into())
        .spawn(|| {
            loop {
                if let Some(mut command) = installed(true) {
                    let _ = command.status();
                }
                std::thread::sleep(INTERVAL);
            }
        });
}

fn start() -> bool {
    installed(false)
        .and_then(|mut command| command.output().ok())
        .is_some_and(|result| opened(result.status.success(), &result.stdout))
}

#[derive(Default)]
pub struct Assistant {
    pending: Option<Receiver<bool>>,
}

impl Assistant {
    pub fn button(&mut self, ui: &mut Ui, notice: &mut Option<Result<String, String>>) {
        if ui
            .add_enabled(self.pending.is_none(), egui::Button::new("Mettre à jour"))
            .on_hover_text("Après confirmation, RustSynapse redémarrera dès que tes réglages seront enregistrés et les appareils libres.")
            .clicked()
        {
            if egui::containers::menu::is_in_menu(ui) {
                ui.close();
            }
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            if std::thread::Builder::new()
                .spawn(move || {
                    let _ = tx.send(start());
                    ctx.request_repaint();
                })
                .is_ok()
            {
                self.pending = Some(rx);
                *notice = Some(Ok("Recherche de mise à jour…".into()));
            } else {
                *notice = Some(Err(UNAVAILABLE.into()));
            }
        }
    }

    pub fn poll(&mut self, notice: &mut Option<Result<String, String>>) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => (),
                result => {
                    self.pending = None;
                    *notice = Some(if matches!(result, Ok(true)) {
                        Ok("Assistant de mise à jour ouvert.".into())
                    } else {
                        Err(UNAVAILABLE.into())
                    });
                }
            }
        }
    }

    pub fn menu(&mut self, ui: &mut Ui, notice: &mut Option<Result<String, String>>) {
        ui.menu_button(
            concat!("v", env!("CARGO_PKG_VERSION"), " · Mises à jour"),
            |ui| {
                self.button(ui, notice);
                if ui.button("Versions sur GitHub").clicked() {
                    ui.close();
                    if let Err(error) = crate::commands::open_site(RELEASES) {
                        *notice = Some(Err(error));
                    }
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_automatic_check_sets_the_child_startup_flag() {
        use std::ffi::OsStr;
        assert_eq!(INTERVAL.as_secs(), 21_600);
        let flag = OsStr::new("RUSTPILOT_UPDATE_STARTUP");
        for startup in [false, true] {
            let command = assistant(
                startup,
                PathBuf::from(r"C:\Program Files\RustApps\RustPilot\rustpilot.exe"),
            );
            assert!(std::path::Path::new(command.get_program()).is_absolute());
            assert!(command.get_args().eq(["update", "rustsynapse"]));
            let value = command.get_envs().find(|(k, _)| *k == flag).unwrap().1;
            assert_eq!(value, startup.then_some(OsStr::new("1")));
            for key in ["RUSTPILOT_BATCH_V1", "RUSTPILOT_CLOSED_ONLY"] {
                assert!(command.get_envs().any(|(k, v)| k == key && v.is_none()));
            }
        }
    }

    #[test]
    fn suite_installation_wins_without_searching_path() {
        let tmp = std::env::temp_dir().join(format!("rustsynapse-path-{}", std::process::id()));
        std::fs::create_dir(&tmp).unwrap();
        let old = tmp.join(r".cargo\bin\rustpilot.exe");
        let bundled = tmp.join(r"Programs\RustApps\RustPilot\rustpilot.exe");
        let find = || pilot(Some(tmp.clone()), Some(tmp.clone()));
        assert_eq!(find(), None);
        for path in [&old, &bundled] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"fixture").unwrap();
            assert_eq!(find().as_ref(), Some(path));
        }
        assert_eq!(pilot(Some(tmp.clone()), None), Some(bundled));
        std::fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn assistant_requires_success_and_an_explicit_opened_flag() {
        let valid = br#"{"opened":true}"#;
        assert!(opened(true, valid));
        assert!(!opened(false, valid));
        for invalid in [r#"{"opened":false}"#, r#"{"opened":"true"}"#, "{}", "bad"] {
            assert!(!opened(true, invalid.as_bytes()));
        }
    }
}

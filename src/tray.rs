use egui::{self, ViewportCommand, ViewportId};
use std::{
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::Path,
};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{
            FindWindowW, IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow,
            ShowWindowAsync,
        },
    },
    w,
};

const TOOLTIP: &str = "RustSynapse";

// tray-icon can return a handle while Explorer has not yet registered the
// icon. A tooltip update also works for icons in the notification overflow.
pub(crate) fn available(icon: &TrayIcon) -> bool {
    icon.set_tooltip(Some(TOOLTIP)).is_ok() || icon.rect().is_some()
}

/// Keep the returned handle until the event loop exits. Windows frees the named object
/// when its last handle closes, including after an unexpected application exit.
pub fn single_instance(preview: bool) -> Option<OwnedHandle> {
    let name = if preview {
        w!(r"Local\RustSynapse.Preview.Azerty")
    } else {
        w!(r"Local\RustSynapse.RustChroma")
    };
    // SAFETY: null security attributes, static, nul-terminated UTF-16 name.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name) };
    if !handle.is_null() {
        let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        // SAFETY: CreateMutexW gave us our own handle even when it already existed.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        if !exists {
            return Some(handle);
        }
    }
    if preview {
        return None;
    }
    // Matching winit's class avoids activating an Explorer folder of the same name.
    unsafe {
        let hwnd = FindWindowW(w!("Window Class"), w!("RustSynapse"));
        if !hwnd.is_null() {
            if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }
    None
}

pub fn minimize(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(true));
}

fn restore(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
}

// Keep this independent from profile exports and session.json, which authorizes
// hotkeys and bindings only for an exact, previously saved library.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Preferences {
    close_to_tray: bool,
}

impl Preferences {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        match crate::transfer::read_limited(&path.with_file_name("fenetre.json")) {
            Ok(data) => serde_json::from_slice(&data)
                .map_err(|_| "Préférence de fermeture illisible.".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn save(&mut self, path: &Path, close_to_tray: bool) -> Result<String, String> {
        let next = Self { close_to_tray };
        let bytes = serde_json::to_vec(&next).map_err(|e| e.to_string())?;
        let dir = path.parent().ok_or("Dossier local introuvable.")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        crate::Config::replace(&dir.join("fenetre.json"), &bytes)?;
        *self = next;
        Ok(if close_to_tray {
            "La croix masquera la fenêtre. Pour quitter, utilise le menu de l’icône."
        } else {
            "La croix quittera RustSynapse."
        }
        .into())
    }

    pub(crate) fn hide_on_close(&self, icon_available: bool) -> bool {
        self.close_to_tray && icon_available
    }

    pub(crate) fn control(
        &mut self,
        ui: &mut egui::Ui,
        icon_available: bool,
    ) -> Option<Result<String, String>> {
        let mut enabled = self.close_to_tray;
        ui.add_enabled(
            icon_available || enabled,
            egui::Checkbox::new(&mut enabled, "Fermer dans la zone de notification"),
        )
        .on_disabled_hover_text("Icône de notification indisponible.")
        .on_hover_text("La croix masque la fenêtre et garde les commandes actives. Clic droit sur l’icône pour quitter.")
        .changed()
        .then(|| crate::Config::path().and_then(|path| self.save(&path, enabled)))
    }
}

/// Called once on the Windows event-loop thread. Both callbacks wake egui
/// directly, so an idle or minimized app never has to poll the tray.
pub fn create(ctx: &egui::Context, icon: &egui::IconData) -> Result<TrayIcon, String> {
    let image = Icon::from_rgba(icon.rgba.clone(), icon.width, icon.height)
        .map_err(|e| format!("Icône invalide ({e})."))?;
    let show = MenuItem::new("Afficher RustSynapse", true, None);
    let quit = MenuItem::new("Quitter", true, None);
    let menu =
        Menu::with_items(&[&show, &quit]).map_err(|e| format!("Menu indisponible ({e})."))?;
    let show_id = show.id().clone();
    let quit_id = quit.id().clone();
    let app = ctx.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if event.id == show_id || event.id == quit_id {
            // A cancelled close (e.g. unsaved changes) must remain visible.
            restore(&app);
            if event.id == quit_id {
                app.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
        }
    }));

    let tray = TrayIconBuilder::new()
        .with_icon(image)
        .with_tooltip(TOOLTIP)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false);
    let id = tray.id().clone();
    let app = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if event.id() == &id
            && matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            )
        {
            restore(&app);
        }
    }));
    tray.build()
        .map_err(|e| format!("Icône de notification indisponible ({e})."))
}

#[cfg(test)]
mod tests {
    use super::Preferences;

    #[test]
    fn close_is_opt_in_and_requires_an_icon_even_after_restart() {
        let dir = std::env::temp_dir().join(format!("rsyn-tray-{}", std::process::id()));
        let path = dir.join("profils.json");
        let mut prefs = Preferences::load(&path).unwrap();
        assert!(!prefs.hide_on_close(true));
        prefs.save(&path, true).unwrap();
        let mut restored = Preferences::load(&path).unwrap();
        assert!(restored.hide_on_close(true));
        assert!(!restored.hide_on_close(false));
        assert!(!path.exists() && !dir.join("session.json").exists());
        assert!(
            restored
                .save(&dir.join("fenetre.json").join("bad"), false)
                .is_err()
        );
        assert!(restored.hide_on_close(true));
        restored.save(&path, false).unwrap();
        assert!(!Preferences::load(&path).unwrap().hide_on_close(true));
        std::fs::remove_file(dir.join("fenetre.json")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

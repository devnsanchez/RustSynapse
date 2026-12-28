//! Read-only hardware diagnostic. No raw device path or serial number is emitted.
use rustsynapse::{Device, hardware};

fn main() -> std::process::ExitCode {
    let inventory = hardware::inventory();
    println!("Inventaire  {}", serde_json::json!(inventory));
    let mut ok = inventory.is_ok();
    for device in Device::ALL {
        let reading = hardware::read(device);
        if reading.is_err() {
            ok = false;
        }
        let name = match &reading {
            Ok(Some(data)) => hardware::model_name(data.pid),
            _ => device.name(),
        };
        println!("{}  {}", name, serde_json::json!(reading));
    }
    let dock = hardware::read_dock();
    println!("Mouse Dock Chroma  {}", serde_json::json!(dock));
    ok &= dock.is_ok();
    if std::env::args().any(|s| s == "--mouse-map") {
        let dir = std::env::temp_dir().join("RustSynapse-probe-no-write");
        match hardware::onboard::mouse_map::read(&dir).and_then(|r| r.export_json()) {
            Ok(json) => println!("{json}"),
            Err(e) => {
                eprintln!("Lecture des boutons indisponible. {e}");
                ok = false;
            }
        }
    }
    let all_keys = std::env::args().any(|s| s == "--all-keys");
    if all_keys || std::env::args().any(|s| s == "--keyboard") {
        let dir = std::env::temp_dir().join("RustSynapse-probe-no-write");
        let mut counts = [0usize; 4];
        for &(id, _) in hardware::onboard::sources(Device::Keyboard) {
            if id >= 200 || (!all_keys && ![17, 18, 31, 46, 112, 119].contains(&id)) {
                continue;
            }
            let target = hardware::onboard::Target {
                device: Device::Keyboard,
                id,
                shifted: false,
            };
            let info = hardware::onboard::read(target, &dir).map(|s| {
                (
                    s.slot(),
                    s.action().description(),
                    s.sibling().description(),
                    s.blocked_reason(),
                )
            });
            counts[0] += 1;
            counts[1] += usize::from(info.is_ok());
            counts[2] += usize::from(info.as_ref().is_ok_and(|s| s.3.is_none()));
            if !all_keys || info.is_err() {
                println!("{} {:?}", target.label(), info);
            }
            let analog = hardware::analog::read(id, &dir).map(|s| (s.slot, s.values));
            counts[3] += usize::from(analog.is_ok());
            if !all_keys || analog.is_err() {
                println!("{} · activation {:?}", target.label(), analog);
            }
        }
        if all_keys {
            for (id, name) in hardware::analog::keys() {
                if hardware::onboard::sources(Device::Keyboard)
                    .iter()
                    .any(|key| key.0 == id)
                {
                    continue;
                }
                match hardware::analog::read(id, &dir) {
                    Ok(_) => counts[3] += 1,
                    Err(error) => println!("{name} · activation {error}"),
                }
            }
        }
        let [total, bindings, writable, analog] = counts;
        let switches = if all_keys {
            hardware::analog::keys().count()
        } else {
            total
        };
        println!(
            "{bindings}/{total} affectations lues · {writable} modifiables selon les précontrôles · {analog}/{switches} seuils analogiques lus. Aucune écriture."
        );
        ok &= bindings == total && analog == switches;
    }
    if ok {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

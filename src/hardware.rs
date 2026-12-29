//! RustChroma HID protocol. Only explicitly supported products receive commands.
//! Based on OpenSynapse (A1mAssist, AGPL-3.0-only), in particular RazerFeatureReport,
//! RazerHidMouseProtocol, RazerHidLightingProtocol and RazerFeatureTransport.Transactions.
use crate::{Device, Effect, Reading, Settings};
use std::sync::atomic::{AtomicU8, Ordering};

mod advanced;
mod sensitivity;
pub use advanced::{apply_advanced, inspect_mouse_tracking};
pub use sensitivity::{DpiChange, LiveDpi};
mod studio;
pub use studio::{StudioStream, apply_studio};
pub mod analog;
pub mod energy;
mod inventory;
pub mod onboard;
pub mod recovery;
pub mod snaptap;
mod windows;
pub use inventory::{Detected, inventory, model_name};
mod dock;
pub use dock::{DockIndicator, DockPalette, apply_dock, dock_effect_supported, read_dock};
use windows::Endpoint;
type Packet = [u8; 91];

fn checksum(packet: &Packet) -> u8 {
    packet[3..89].iter().fold(0, |acc, byte| acc ^ byte)
}

/// Windows HID includes a report ID at offset zero. GET commands can have
/// fewer selector bytes than their declared response capacity.
pub fn report(tx: u8, size: u8, class: u8, cmd: u8, args: &[u8]) -> Result<[u8; 91], String> {
    if size > 80 || args.len() > usize::from(size) {
        return Err("Taille de commande HID incorrecte.".into());
    }
    let mut packet = [0; 91];
    packet[2] = tx;
    packet[6..9].copy_from_slice(&[size, class, cmd]);
    packet[9..9 + args.len()].copy_from_slice(args);
    packet[89] = checksum(&packet);
    Ok(packet)
}

fn response_payload<'a>(request: &Packet, reply: &'a Packet) -> Result<Option<&'a [u8]>, String> {
    if reply[0] != 0 || reply[2..6] != request[2..6] || reply[7..9] != request[7..9] {
        return Err("Réponse inattendue. Réveille l’appareil ou ferme Synapse.".into());
    }
    if reply[6] > 80 || reply[89] != checksum(reply) {
        return Err("Réponse HID invalide (taille ou somme de contrôle).".into());
    }
    match reply[1] {
        1 => Ok(None),
        2 => Ok(Some(&reply[9..9 + usize::from(reply[6])])),
        3 => Err("Commande refusée par l’appareil.".into()),
        4 => Err("Délai dépassé. Réveille l’appareil et réessaie.".into()),
        5 => Err("Commande non prise en charge par ce micrologiciel.".into()),
        status => Err(format!("État HID inconnu ({status:02X}).")),
    }
}

pub fn battery_percent(level: u8) -> u8 {
    (u16::from(level) * 100 / 255) as u8
}

pub fn encode_dpi(dpi: u16) -> Result<[u8; 7], String> {
    encode_xy(dpi, dpi)
}

pub fn encode_xy(dpi: u16, y: u16) -> Result<[u8; 7], String> {
    if !(100..=20_000).contains(&dpi) || !(100..=20_000).contains(&y) {
        return Err("Choisis une valeur entre 100 et 20 000 DPI.".into());
    }
    let [hi, lo] = dpi.to_be_bytes();
    let [hy, ly] = y.to_be_bytes();
    Ok([0, hi, lo, hy, ly, 0, 0]) // live DPI, leave onboard stages intact
}

pub fn encode_polling(hz: u16) -> Result<u8, String> {
    match hz {
        125 => Ok(8),
        500 => Ok(2),
        1000 => Ok(1),
        _ => Err("Fréquence autorisée de 125, 500 ou 1 000 Hz.".into()),
    }
}

fn zone(device: Device) -> u8 {
    match device {
        Device::Mouse => 4, // logo; the mouse rejects the backlight selector
        Device::Keyboard => 5,
    }
}

// OpenSynapse WaveWireDirection: 0292 declares LeftRight. The wireless
// manifest (0290) has an unknown axis and keeps the UI direction byte.
fn wave_right(pid: u16) -> u8 {
    if matches!(pid, 0x0292 | 0x02a6) { 2 } else { 1 }
}

/// Compatibility adapter for the original offline fixtures. Uses the wired
/// manifest and returns no payload for an incompatible effect. The hardware
/// transport always uses effect_args_for_pid with the actual connected PID.
pub fn effect_args(device: Device, effect: Effect, rgb: [u8; 3]) -> Vec<u8> {
    let pid = match device {
        Device::Mouse => 0x007c,
        Device::Keyboard => 0x0292,
    };
    effect_args_for_pid(pid, effect, rgb).unwrap_or_default()
}

pub fn effect_args_for_pid(
    pid: u16,
    effect: Effect,
    [r, g, b]: [u8; 3],
) -> Result<Vec<u8>, String> {
    let device = match pid {
        0x007c | 0x007d => Device::Mouse,
        0x0290 | 0x0292 | 0x02a6 => Device::Keyboard,
        0x007e if dock_effect_supported(effect) => return dock::effect_args(effect, [r, g, b]),
        _ => return Err("Modèle non pris en charge.".into()),
    };
    if !effect.supported(device) {
        return Err("Effet ou vitesse incompatible avec cet appareil.".into());
    }
    let z = zone(device);
    Ok(match effect {
        Effect::Off => vec![1, z, 0, 0, 0, 0],
        Effect::Static => vec![1, z, 1, 0, 0, 1, r, g, b],
        Effect::Breathing => vec![1, z, 2, 1, 0, 1, r, g, b],
        Effect::Spectrum => vec![1, z, 3, 0, 0, 0],
        Effect::Reactive(speed) => vec![1, z, 5, 0, speed, 1, r, g, b],
        Effect::WaveRight => vec![1, z, 4, wave_right(pid), 0x28, 0],
        Effect::WaveLeft => vec![1, z, 4, 3 - wave_right(pid), 0x28, 0],
        Effect::Starlight {
            secondary: [r2, g2, b2],
            speed,
        } => vec![1, z, 7, 2, speed, 2, r, g, b, r2, g2, b2],
    })
}

fn transaction(pid: u16) -> u8 {
    static MOUSE: AtomicU8 = AtomicU8::new(0);
    static KEYBOARD: AtomicU8 = AtomicU8::new(0);
    let seq = if matches!(pid, 0x007c | 0x007d) {
        &MOUSE
    } else {
        &KEYBOARD
    };
    // The dual-link keyboard receiver uses the high bank. Both counters
    // roll over before transaction 0x1f, which is reserved by the firmware.
    let n = seq.update(Ordering::Relaxed, Ordering::Relaxed, |n| (n + 1) % 31);
    if pid == 0x0290 { n | 0x80 } else { n }
}

struct Session<F> {
    device: Device,
    pid: u16,
    exchange: F,
}

type EffectState = (Option<Effect>, Option<[u8; 3]>);

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    fn get(
        &self,
        class: u8,
        cmd: u8,
        size: u8,
        args: &[u8],
        minimum: usize,
    ) -> Result<Vec<u8>, String> {
        if cmd < 0x80 {
            return Err("Seules les lectures HID sont autorisées ici.".into());
        }
        let payload = (self.exchange)(&report(transaction(self.pid), size, class, cmd, args)?)?;
        if payload.len() < minimum {
            return Err("Réponse HID incomplète.".into());
        }
        Ok(payload)
    }

    fn set(&self, class: u8, cmd: u8, args: &[u8]) -> Result<(), String> {
        let packet = report(transaction(self.pid), args.len() as u8, class, cmd, args)?;
        (self.exchange)(&packet)?;
        Ok(())
    }

    fn dpi(&self) -> Result<(u16, u16), String> {
        let data = self.get(4, 0x85, 7, &[0], 5)?;
        let x = u16::from_be_bytes([data[1], data[2]]);
        let y = u16::from_be_bytes([data[3], data[4]]);
        if !(100..=20000).contains(&x) || !(100..=20000).contains(&y) {
            return Err("Valeurs DPI hors plage.".into());
        }
        Ok((x, y))
    }

    fn hz(&self) -> Result<u16, String> {
        match self.get(0, 0x85, 1, &[], 1)?[0] {
            1 => Ok(1000),
            2 => Ok(500),
            8 => Ok(125),
            _ => Err("Fréquence inconnue.".into()),
        }
    }

    fn led(&self, cmd: u8, size: u8, minimum: usize) -> Result<Vec<u8>, String> {
        let z = zone(self.device);
        let data = self.get(15, cmd, size, &[1, z], minimum)?;
        if data[1] != z {
            return Err("La réponse concerne une autre zone LED.".into());
        }
        Ok(data)
    }

    fn brightness(&self) -> Result<u8, String> {
        let raw = self.led(0x84, 3, 3)?[2];
        Ok(((u16::from(raw) * 100 + 127) / 255) as u8)
    }

    fn effect(&self) -> Result<EffectState, String> {
        self.decode_effect(&self.led(0x82, 80, 6)?)
    }

    fn decode_effect(&self, data: &[u8]) -> Result<EffectState, String> {
        if data.len() < 6 {
            return Err("Effet incomplet.".into());
        }
        let effect = match data[2] {
            0 => Effect::Off,
            1 => Effect::Static,
            2 if data[5] == 1 => Effect::Breathing,
            3 => Effect::Spectrum,
            4 if data[5] == 0 && (1..=2).contains(&data[3]) => {
                if data[3] == wave_right(self.pid) {
                    Effect::WaveRight
                } else {
                    Effect::WaveLeft
                }
            }
            5 if data[5] == 1 => Effect::Reactive(data[4]),
            7 if data[3] == 2 && data[5] == 2 => {
                if data.len() < 12 {
                    return Err("Seconde couleur du scintillement absente.".into());
                }
                Effect::Starlight {
                    secondary: [data[9], data[10], data[11]],
                    speed: data[4],
                }
            }
            _ => return Ok((None, None)), // custom frame or multi-colour animation
        };
        if !effect.supported(self.device) {
            return Ok((None, None));
        }
        let color = if effect.uses_color() {
            if data.len() < 9 {
                return Err("Couleur RGB incomplète.".into());
            }
            Some([data[6], data[7], data[8]])
        } else {
            None
        };
        Ok((Some(effect), color))
    }

    fn read(&self) -> Reading {
        let mut reading = Reading {
            pid: self.pid,
            ..Reading::default()
        };
        let warnings = &mut reading.warnings;
        if self.pid != 0x02a6 {
            reading.battery = optional(warnings, "Batterie", self.get(7, 0x80, 2, &[], 2))
                .map(|data| battery_percent(data[1]));
            reading.charging =
                optional(warnings, "Charge", self.get(7, 0x84, 2, &[], 2)).map(|data| data[1] != 0);
        }
        reading.brightness = optional(warnings, "Luminosité", self.brightness());
        if let Some((effect, rgb)) = optional(warnings, "Effet", self.effect()) {
            reading.effect = effect;
            reading.rgb = rgb;
        }
        if self.device == Device::Mouse {
            if let Some((x, y)) = optional(warnings, "DPI", self.dpi()) {
                reading.dpi = Some(x);
                reading.dpi_y = Some(y);
            }
            reading.hz = optional(warnings, "Fréquence", self.hz());
        }
        reading.advanced = self.read_advanced_status(&mut reading.sensor);
        reading
    }

    fn apply(&self, settings: &Settings, lighting: bool, performance: bool) -> Result<(), String> {
        // Validate and read every selected field before sending the first SET.
        // Skip values that match, including rounded brightness values. Only
        // lighting uses the devices' 01 store, which can survive a power cycle.
        let led = settings.lighting;
        if lighting && !led.effect.supported(self.device) {
            return Err("Effet ou vitesse incompatible avec cet appareil.".into());
        }
        let mut changes = Vec::new();
        if performance {
            if self.device != Device::Mouse {
                return Err("Les réglages DPI et fréquence concernent la souris.".into());
            }
            if !settings.dpi.is_multiple_of(50) || !settings.y().is_multiple_of(50) {
                return Err("Choisis un multiple de 50 DPI.".into());
            }
            let dpi = encode_xy(settings.dpi, settings.y())?;
            let rate = encode_polling(settings.hz)?;
            if self.dpi()? != (settings.dpi, settings.y()) {
                changes.push((4, 5, dpi.to_vec()));
            }
            if self.hz()? != settings.hz {
                changes.push((0, 5, vec![rate]));
            }
        }
        let rgb = led.effect.uses_color().then_some(led.rgb);
        if lighting {
            if led.brightness > 100 {
                return Err("La luminosité doit rester entre 0 et 100 %.".into());
            }
            if self.effect()? != (Some(led.effect), rgb) {
                changes.push((15, 2, effect_args_for_pid(self.pid, led.effect, led.rgb)?));
            }
            if self.brightness()? != led.brightness {
                let raw = ((u16::from(led.brightness) * 255 + 50) / 100) as u8;
                changes.push((15, 4, vec![1, zone(self.device), raw]));
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        for (class, cmd, data) in changes {
            self.set(class, cmd, &data)
                .map_err(|e| format!("{e} Vérifie les réglages déjà envoyés."))?;
        }
        if performance && (self.dpi()? != (settings.dpi, settings.y()) || self.hz()? != settings.hz)
            || lighting
                && (self.brightness()? != led.brightness
                    || self.effect()? != (Some(led.effect), rgb))
        {
            return Err("Valeurs différentes après relecture. Ferme Synapse et réessaie.".into());
        }
        Ok(())
    }
}

fn optional<T>(warnings: &mut Vec<String>, name: &str, result: Result<T, String>) -> Option<T> {
    result
        .map_err(|err| warnings.push(format!("{name} · {err}")))
        .ok()
}

fn session(
    device: Device,
    endpoint: Endpoint,
) -> Session<impl Fn(&Packet) -> Result<Vec<u8>, String>> {
    Session {
        device,
        pid: endpoint.pid,
        exchange: move |request: &Packet| endpoint.exchange(request),
    }
}

pub fn read(device: Device) -> Result<Option<Reading>, String> {
    let Some(endpoint) = Endpoint::find(device)? else {
        return Ok(None);
    };
    let reading = session(device, endpoint).read();
    // Windows keeps the receiver present even when the peripheral is off.
    // A visible collection alone is not evidence that the device answered.
    if reading.battery.is_none()
        && reading.charging.is_none()
        && reading.brightness.is_none()
        && reading.effect.is_none()
        && reading.dpi.is_none()
        && reading.hz.is_none()
        && !reading.advanced.selected.contains(&true)
    {
        return Err("Aucune donnée reçue. Réveille l’appareil ou ferme Synapse.".into());
    }
    Ok(Some(reading))
}

pub fn apply(
    device: Device,
    settings: &Settings,
    lighting: bool,
    performance: bool,
) -> Result<(), String> {
    let endpoint =
        Endpoint::find(device)?.ok_or_else(|| format!("{} déconnecté.", device.name()))?;
    session(device, endpoint).apply(settings, lighting, performance)
}

#[cfg(test)]
mod tests;

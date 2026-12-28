//! Razer Mouse Dock Chroma 1532:007E. One independent RGB zone, no mouse
//! performance commands. OpenRazer razeraccessory_driver.c selects LED 0,
//! extended matrix, transaction 3F. Reads use the actual backlight zone 05
//! observed on Windows. The broadcast selector 00 is rejected on brightness
//! reads. This is not the Mouse Dock Pro (00A4).
use super::{Endpoint, Packet, optional, report};
use crate::{Effect, Lighting, Reading};

#[path = "charging.rs"]
mod charging;
pub use charging::{DockIndicator, DockPalette};

const DOCK: u16 = 0x007e;
const TX: u8 = 0x3f;

pub fn dock_effect_supported(effect: Effect) -> bool {
    matches!(
        effect,
        Effect::Off | Effect::Static | Effect::Breathing | Effect::Spectrum
    )
}

pub(super) fn effect_args(effect: Effect, [r, g, b]: [u8; 3]) -> Result<Vec<u8>, String> {
    Ok(match effect {
        Effect::Off => vec![1, 0, 0, 0, 0, 0],
        Effect::Static => vec![1, 0, 1, 0, 0, 1, r, g, b],
        Effect::Breathing => vec![1, 0, 2, 1, 0, 1, r, g, b],
        Effect::Spectrum => vec![1, 0, 3, 0, 0, 0],
        _ => return Err("Effet incompatible avec le Mouse Dock Chroma.".into()),
    })
}

fn zone_read(
    exchange: &impl Fn(&Packet) -> Result<Vec<u8>, String>,
    command: u8,
    size: u8,
    minimum: usize,
) -> Result<Vec<u8>, String> {
    let data = exchange(&report(TX, size, 0x0f, command, &[1, 5])?)?;
    if data.len() < minimum || data[1] != 5 {
        return Err("Zone du socle non confirmée.".to_owned());
    }
    Ok(data)
}

fn decode_effect(data: &[u8]) -> Option<Effect> {
    match data[2] {
        0 => Some(Effect::Off),
        1 if data.len() >= 9 && data[5] == 1 => Some(Effect::Static),
        2 if data.len() >= 9 && data[5] == 1 => Some(Effect::Breathing),
        3 => Some(Effect::Spectrum),
        _ => None,
    }
}

fn observe(exchange: &impl Fn(&Packet) -> Result<Vec<u8>, String>) -> Reading {
    let mut reading = Reading {
        pid: DOCK,
        ..Default::default()
    };
    if let Some(data) = optional(
        &mut reading.warnings,
        "Luminosité",
        zone_read(exchange, 0x84, 3, 3),
    ) {
        reading.brightness = Some(((u16::from(data[2]) * 100 + 127) / 255) as u8);
    }
    if let Some(data) = optional(
        &mut reading.warnings,
        "Effet",
        zone_read(exchange, 0x82, 80, 6),
    ) {
        reading.effect = decode_effect(&data);
        if reading.effect.is_some_and(Effect::uses_color) {
            reading.rgb = Some([data[6], data[7], data[8]]);
        }
    }
    reading
}

pub fn read_dock() -> Result<Option<Reading>, String> {
    Ok(Endpoint::find_dock()?.map(|endpoint| observe(&|packet| endpoint.exchange(packet))))
}

fn transmit(
    lighting: &Lighting,
    exchange: &impl Fn(&Packet) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let effect = effect_args(lighting.effect, lighting.rgb)?;
    if lighting.brightness > 100 {
        return Err("Luminosité du socle hors plage.".into());
    }
    let before = observe(exchange);
    if before.brightness.is_none() || !before.warnings.is_empty() {
        return Err("Lecture du socle impossible. Aucun réglage envoyé.".into());
    }
    let rgb = lighting.effect.uses_color().then_some(lighting.rgb);
    if before.effect != Some(lighting.effect) || before.rgb != rgb {
        exchange(&report(TX, effect.len() as u8, 15, 2, &effect)?)?;
    }
    if before.brightness != Some(lighting.brightness) {
        let raw = ((u16::from(lighting.brightness) * 255 + 50) / 100) as u8;
        exchange(&report(TX, 3, 15, 4, &[1, 0, raw])?)
            .map_err(|why| format!("Luminosité non confirmée. L’effet a pu changer. {why}"))?;
    }
    let after = observe(exchange);
    if after.brightness != Some(lighting.brightness)
        || after.effect != Some(lighting.effect)
        || after.rgb != rgb
    {
        return Err("Réglages du socle différents après relecture.".into());
    }
    Ok(())
}

pub fn apply_dock(lighting: &Lighting) -> Result<(), String> {
    let endpoint = Endpoint::find_dock()?.ok_or("Socle déconnecté.")?;
    transmit(lighting, &|packet| endpoint.exchange(packet))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn dock_reads_zone_five_and_writes_only_the_documented_selector() {
        let brightness = Cell::new(255);
        let effect = RefCell::new(vec![0, 5, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let writes = Cell::new(0);
        let transport = |packet: &Packet| {
            assert_eq!(packet[2], TX);
            assert_eq!(packet[7], 15);
            assert_eq!(&packet[9..11], &[1, if packet[8] >= 128 { 5 } else { 0 }]);
            match packet[8] {
                0x84 => return Ok(vec![1, 5, brightness.get()]),
                0x82 => return Ok(effect.borrow().clone()),
                4 => brightness.set(packet[11]),
                2 => {
                    let mut data = packet[9..9 + usize::from(packet[6])].to_vec();
                    data[1] = 5;
                    effect.replace(data);
                }
                _ => panic!("unexpected command"),
            };
            writes.set(writes.get() + 1);
            Ok(vec![])
        };
        assert_eq!(observe(&transport).brightness, Some(100));
        assert_eq!(observe(&transport).effect, Some(Effect::Spectrum));
        for effect in [
            Effect::Static,
            Effect::Breathing,
            Effect::Off,
            Effect::Spectrum,
        ] {
            let settings = Lighting {
                effect,
                rgb: [23, 44, 55],
                brightness: 35,
            };
            transmit(&settings, &transport).unwrap();
            transmit(&settings, &transport).unwrap();
        }
        assert_eq!(writes.get(), 5);
    }

    #[test]
    fn dock_blocks_unknown_zones_and_never_accepts_an_ack_as_proof() {
        let mut settings = Lighting {
            effect: Effect::Reactive(1),
            rgb: [7, 8, 9],
            brightness: 100,
        };
        assert!(transmit(&settings, &|_| panic!("no exchange expected")).is_err());
        settings.effect = Effect::Static;
        let writes = Cell::new(0);
        for zone in [0, 5] {
            assert!(
                transmit(&settings, &|packet| {
                    Ok(match packet[8] {
                        0x84 => vec![1, zone, 255],
                        0x82 => vec![0, zone, 3, 0, 0, 0],
                        2 => {
                            writes.set(writes.get() + 1);
                            vec![]
                        }
                        _ => panic!("unexpected command"),
                    })
                })
                .is_err()
            );
            assert_eq!(writes.get(), usize::from(zone == 5));
        }
    }
}

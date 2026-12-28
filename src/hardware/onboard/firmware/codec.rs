//! Protocol 25 key make/break, mouse-mask, wheel and millisecond delay stream.
//! See RazerOnboardMacroCodec and RazerHidUsageMapping (OpenSynapse).
use crate::Device;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Step {
    /// USB keyboard usage, true for press and false for release.
    Key(u8, bool),
    /// Buttons numbered from 1 through 5, true for press.
    Mouse(u8, bool),
    /// One vertical notch up (+1) or down (-1).
    Wheel(i8),
    Delay(u32),
}

/// DeathAdder Revival 3272a812, AdderCore/Macro.swift: the mouse
/// supports two-byte delays at most and limits a stream to 2 KiB.
pub fn encode_for(device: Device, steps: &[Step]) -> Result<Vec<u8>, String> {
    let bytes = encode(steps)?;
    if device == Device::Mouse {
        if bytes.len() > 2048 {
            return Err("Une macro de la souris est limitée à 2 048 octets.".into());
        }
        if steps
            .iter()
            .any(|s| matches!(s,Step::Delay(ms) if *ms>65535))
        {
            return Err("Chaque pause sur la souris est limitée à 65 535 ms.".into());
        }
    }
    Ok(bytes)
}

pub fn encode(steps: &[Step]) -> Result<Vec<u8>, String> {
    if steps.len() > 16384 {
        return Err("La macro dépasse 16 384 événements matériels.".into());
    }
    let mut keys = [false; 256];
    let mut buttons = 0u8;
    let mut active = false;
    let mut duration = 0u64;
    let mut bytes = Vec::with_capacity(steps.len() * 2);
    for &step in steps {
        match step {
            Step::Key(usage @ (4..=101 | 103..=115 | 224..=231), down) => {
                let key = usize::from(usage);
                if keys[key] == down {
                    return Err(
                        "Les appuis et relâchements d’une touche ne correspondent pas.".into(),
                    );
                }
                keys[key] = down;
                if (keys[226] || keys[230]) && (keys[61] || ((keys[224] || keys[228]) && keys[76]))
                {
                    return Err("Combinaison système protégée.".into());
                }
                bytes.extend([if down { 1 } else { 2 }, usage]);
                active = true;
            }
            Step::Mouse(button @ 1..=5, down) => {
                let mask = 1 << (button - 1);
                if (buttons & mask != 0) == down {
                    return Err("Appui ou relâchement de souris incohérent.".into());
                }
                buttons ^= mask;
                bytes.extend([8, buttons]);
                active = true;
            }
            Step::Wheel(direction @ (-1 | 1)) => {
                bytes.extend([10, direction as u8]);
                active = true;
            }
            Step::Delay(ms) => {
                duration += u64::from(ms);
                if duration > 600_000 {
                    return Err("Une macro embarquée est limitée à 10 minutes.".into());
                }
                let n = if ms < 256 {
                    1
                } else if ms < 65536 {
                    2
                } else {
                    3
                };
                bytes.push(16 + n as u8);
                bytes.extend(&ms.to_be_bytes()[4 - n..]);
            }
            _ => return Err("Événement incompatible avec la mémoire de l’appareil.".into()),
        }
    }
    if !active || keys.iter().any(|&v| v) || buttons != 0 {
        return Err("Prévois au moins une action et relâche chaque touche et bouton.".into());
    }
    Ok(bytes)
}

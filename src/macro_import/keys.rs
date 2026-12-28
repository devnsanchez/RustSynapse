// PC scan set 1, French ISO layout. Never query keyboard state or send input.
use crate::shortcuts::azerty::{BROWSER, PUNCTUATION, browser_key, punctuation};

pub(super) fn azerty(scan: u16) -> Result<u16, String> {
    let vk = match scan {
        1 => 27,
        2..=10 => 47 + scan,
        11 => 48,
        14 => 8,
        15 => 9,
        16..=25 => u16::from(b"AZERTYUIOP"[(scan - 16) as usize]),
        28 => 13,
        29 => 17,
        30..=39 => u16::from(b"QSDFGHJKLM"[(scan - 30) as usize]),
        42 | 54 => 16,
        44..=49 => u16::from(b"WXCVBN"[(scan - 44) as usize]),
        55 => 106,
        56 => 18,
        57 => 32,
        59..=68 => 112 + scan - 59,
        87 => 122,
        88 => 123,
        71..=83 => {
            [103, 104, 105, 109, 100, 101, 102, 107, 97, 98, 99, 96, 110][(scan - 71) as usize]
        }
        _ if let Some((_, vk, _, _)) = PUNCTUATION.iter().find(|p| p.0 == scan) => *vk,
        _ => {
            return Err(format!(
                "Code physique {scan} incompatible avec l’import AZERTY."
            ));
        }
    };
    Ok(vk)
}

pub(super) fn key(vk: u16) -> Result<String, String> {
    Ok(match vk {
        8 => "Retour",
        9 => "Tab",
        13 => "Entrée",
        16 => "Maj",
        17 => "Ctrl",
        18 => "Alt",
        27 => "Échap",
        32 => "Espace",
        33 => "PgUp",
        34 => "PgDn",
        35 => "Fin",
        36 => "Début",
        37 => "Gauche",
        38 => "Haut",
        39 => "Droite",
        40 => "Bas",
        45 => "Inser",
        46 => "Suppr",
        48..=57 | 65..=90 => return Ok(char::from(vk as u8).to_string()),
        96..=105 => return Ok(format!("Num{}", vk - 96)),
        106 => "Num*",
        107 => "NumPlus",
        109 => "Num-",
        110 => "Num.",
        111 => "Num/",
        112..=135 => return Ok(format!("F{}", vk - 111)),
        173 => "Muet",
        174 => "Volume bas",
        175 => "Volume haut",
        176 => "Piste suivante",
        177 => "Piste précédente",
        178 => "Arrêter",
        179 => "Lecture / pause",
        _ => punctuation(vk)
            .or_else(|| browser_key(vk))
            .ok_or_else(|| format!("Code de touche Windows {vk} non pris en charge."))?,
    }
    .into())
}

// Virtual keys whose Win32 scan code uses the E0 prefix.
pub(super) fn extended(vk: u16) -> bool {
    matches!(vk, 33..=40 | 45 | 46 | 111 | 166..=179)
}

pub(super) fn scan(vk: u16) -> Option<u16> {
    Some(match vk {
        33 => 73,
        34 => 81,
        35 => 79,
        36 => 71,
        37 => 75,
        38 => 72,
        39 => 77,
        40 => 80,
        45 => 82,
        46 => 83,
        111 => 53,
        166..=172 => BROWSER.iter().find(|k| k.0 == vk)?.2,
        173 => 32,
        174 => 46,
        175 => 48,
        176 => 25,
        177 => 16,
        178 => 36,
        179 => 34,
        124..=134 => 100 + vk - 124,
        135 => 118,
        _ => (1..=88).find(|s| azerty(*s) == Ok(vk))?,
    })
}

pub(super) fn matches_scan(vk: u16, physical: u16) -> bool {
    // Synapse 4 writes both physical and virtual codes. Accept either an
    // AZERTY or US position for alphabetic virtual keys without swapping the VK.
    if scan(vk) == Some(physical) || (vk == 16 && physical == 54) {
        return true;
    }
    match physical {
        16..=25 => u16::from(b"QWERTYUIOP"[(physical - 16) as usize]) == vk,
        30..=38 => u16::from(b"ASDFGHJKL"[(physical - 30) as usize]) == vk,
        44..=50 => u16::from(b"ZXCVBNM"[(physical - 44) as usize]) == vk,
        _ => false,
    }
}

// Button IDs follow the native playback events: horizontal wheel is 6/7.
pub(super) const MOUSE: [&str; 10] = [
    "Clic gauche",
    "Clic droit",
    "Clic molette",
    "Bouton 4",
    "Bouton 5",
    "Double clic",
    "Molette gauche",
    "Molette droite",
    "Molette haut",
    "Molette bas",
];

//! Adapted from A1mAssist/OpenSynapse (AGPL-3.0-only), in particular
//! Devices/RazerHid/mapping-defaults.json (007C, 0292), RazerHuntsmanV3ProKeys,
//! RazerHidMappingActions and RazerHidMappingActions.WindowsShortcuts.
//! 007D and 0290 are the receiver aliases. Device responses, not the label
//! or the local defaults table, are authoritative for backup and restoration.
use super::{Action, Target};
use crate::Device;

pub const MOUSE_BUTTONS: &[(u8, &str)] = &[
    (4, "Bouton 4"),
    (5, "Bouton 5"),
    (3, "Clic molette"),
    (9, "Molette haut"),
    (10, "Molette bas"),
    (11, "DPI +"),
    (12, "DPI −"),
    (14, "Bouton de profil"),
];

// Keep one source of truth for the visual ISO position, physical selector and
// emitted HID usage. In particular AZERTY A is position 17 emitting usage 20.
// Excludes Fn, OS modifiers, Escape, Tab, main Enter, Space, Backspace, Delete,
// lock keys and keys with built-in Fn actions (F9–12, Pause and Menu).
macro_rules! layout {
    ($(($row:literal,$col:literal,$id:literal,$name:literal,$usage:literal),)*) => {
        pub const KEYBOARD_KEYS:&[(u8,&str)]=&[
            $(($id,$name),)*
            (200,"Clic du rouleau"),(205,"Bouton média"),
        ];
        pub fn keyboard_id(index:usize)->Option<u8>{
            match (index/22,index%22) {
                $(($row,$col)=>Some($id),)*
                _=>None,
            }
        }
        pub const ACTIONS:&[(&str,Action)]=&[
            ("Hypershift",one(12,1)),
            ("Désactivé", Action([0;7])),
            ("Clic gauche",one(1,1)),("Clic droit",one(1,2)),("Clic molette",one(1,3)),
            ("Précédent (souris)",one(1,4)),("Suivant (souris)",one(1,5)),
            ("Double clic",one(11,1)),("Molette haut",one(1,9)),("Molette bas",one(1,10)),
            ("Défilement gauche",one(1,52)),("Défilement droite",one(1,53)),
            ("Palier DPI +",one(6,1)),("Palier DPI −",one(6,2)),
            ("Cycle DPI +",one(6,6)),("Cycle DPI −",one(6,7)),
            ("Profil suivant",one(7,1)),("Profil précédent",one(7,2)),
            ("Cycle profil +",one(7,4)),("Cycle profil −",one(7,5)),
            ("Lecture / pause",two(10,0,205)),("Piste précédente",two(10,0,182)),
            ("Piste suivante",two(10,0,181)),("Arrêter",two(10,0,183)),
            ("Muet",two(10,0,226)),("Volume −",two(10,0,234)),("Volume +",two(10,0,233)),
            ("Luminosité +",two(10,0,111)),("Luminosité −",two(10,0,112)),
            ("Ctrl+C",two(2,1,6)),("Ctrl+X",two(2,1,27)),("Ctrl+V",two(2,1,25)),
            ("Alt+Tab",two(2,4,43)),("Gestionnaire des tâches",two(2,3,41)),
            $(($name,two(2,0,$usage)),)*
            ("F9",two(2,0,66)),("F10",two(2,0,67)),("F11",two(2,0,68)),("F12",two(2,0,69)),
            ("F13",two(2,0,104)),("F14",two(2,0,105)),("F15",two(2,0,106)),("F16",two(2,0,107)),
            ("F17",two(2,0,108)),("F18",two(2,0,109)),("F19",two(2,0,110)),("F20",two(2,0,111)),
            ("F21",two(2,0,112)),("F22",two(2,0,113)),("F23",two(2,0,114)),("F24",two(2,0,115)),
            ("Espace",two(2,0,44)),("Entrée",two(2,0,40)),("Échap",two(2,0,41)),
            ("Tab",two(2,0,43)),("Retour arrière",two(2,0,42)),("Suppr.",two(2,0,76)),
        ];
    };
}

// (lighting matrix row, column, firmware key id, French label, USB output usage)
layout! {
    (0, 3, 112, "F1", 58),
    (0, 4, 113, "F2", 59),
    (0, 5, 114, "F3", 60),
    (0, 6, 115, "F4", 61),
    (0, 7, 116, "F5", 62),
    (0, 8, 117, "F6", 63),
    (0, 9, 118, "F7", 64),
    (0, 10, 119, "F8", 65),
    (0, 15, 124, "Impr. écran", 70),
    (0, 16, 125, "Arrêt défil.", 71),
    (1, 1, 1, "²", 53),
    (1, 2, 2, "1 / &", 30),
    (1, 3, 3, "2 / é", 31),
    (1, 4, 4, "3 / \"", 32),
    (1, 5, 5, "4 / '", 33),
    (1, 6, 6, "5 / (", 34),
    (1, 7, 7, "6 / -", 35),
    (1, 8, 8, "7 / è", 36),
    (1, 9, 9, "8 / _", 37),
    (1, 10, 10, "9 / ç", 38),
    (1, 11, 11, "0 / à", 39),
    (1, 12, 12, ")", 45),
    (1, 13, 13, "=", 46),
    (2, 2, 17, "A", 20),
    (2, 3, 18, "Z", 26),
    (2, 4, 19, "E", 8),
    (2, 5, 20, "R", 21),
    (2, 6, 21, "T", 23),
    (2, 7, 22, "Y", 28),
    (2, 8, 23, "U", 24),
    (2, 9, 24, "I", 12),
    (2, 10, 25, "O", 18),
    (2, 11, 26, "P", 19),
    (2, 12, 27, "^", 47),
    (2, 13, 28, "$", 48),
    (3, 2, 31, "Q", 4),
    (3, 3, 32, "S", 22),
    (3, 4, 33, "D", 7),
    (3, 5, 34, "F", 9),
    (3, 6, 35, "G", 10),
    (3, 7, 36, "H", 11),
    (3, 8, 37, "J", 13),
    (3, 9, 38, "K", 14),
    (3, 10, 39, "L", 15),
    (3, 11, 40, "M", 51),
    (3, 12, 41, "ù", 52),
    (3, 13, 42, "*", 50),
    (4, 2, 45, "<", 100),
    (4, 3, 46, "W", 29),
    (4, 4, 47, "X", 27),
    (4, 5, 48, "C", 6),
    (4, 6, 49, "V", 25),
    (4, 7, 50, "B", 5),
    (4, 8, 51, "N", 17),
    (4, 9, 52, ",", 16),
    (4, 10, 53, ";", 54),
    (4, 11, 54, ":", 55),
    (4, 12, 55, "!", 56),
    (1, 15, 75, "Insertion", 73),
    (1, 16, 80, "Début", 74),
    (1, 17, 85, "Page précédente", 75),
    (2, 16, 81, "Fin", 77),
    (2, 17, 86, "Page suivante", 78),
    (4, 16, 83, "Flèche haut", 82),
    (5, 15, 79, "Flèche gauche", 80),
    (5, 16, 84, "Flèche bas", 81),
    (5, 17, 89, "Flèche droite", 79),
    (1, 19, 95, "Pavé /", 84),
    (1, 20, 100, "Pavé ×", 85),
    (1, 21, 105, "Pavé −", 86),
    (2, 18, 91, "Pavé 7", 95),
    (2, 19, 96, "Pavé 8", 96),
    (2, 20, 101, "Pavé 9", 97),
    (2, 21, 106, "Pavé +", 87),
    (3, 18, 92, "Pavé 4", 92),
    (3, 19, 97, "Pavé 5", 93),
    (3, 20, 102, "Pavé 6", 94),
    (4, 18, 93, "Pavé 1", 89),
    (4, 19, 98, "Pavé 2", 90),
    (4, 20, 103, "Pavé 3", 91),
    (4, 21, 108, "Pavé Entrée", 88),
    (5, 19, 99, "Pavé 0", 98),
    (5, 20, 104, "Pavé .", 99),
}

const fn one(function: u8, a: u8) -> Action {
    Action([function, 1, a, 0, 0, 0, 0])
}
const fn two(function: u8, a: u8, b: u8) -> Action {
    Action([function, 2, a, b, 0, 0, 0])
}

pub fn sources(device: Device) -> &'static [(u8, &'static str)] {
    match device {
        Device::Mouse => MOUSE_BUTTONS,
        Device::Keyboard => KEYBOARD_KEYS,
    }
}

impl Target {
    pub fn label(self) -> &'static str {
        sources(self.device)
            .iter()
            .find(|row| row.0 == self.id)
            .map_or("Commande protégée", |row| row.1)
    }

    pub(super) fn check(self) -> Result<(), String> {
        if !sources(self.device).iter().any(|row| row.0 == self.id) {
            return Err("Commande physique protégée.".into());
        }
        Ok(())
    }

    pub fn can_hold(self) -> bool {
        !matches!(
            (self.device, self.id),
            (Device::Mouse, 9 | 10) | (Device::Keyboard, 200 | 205)
        )
    }
}

impl Action {
    /// One-shot, 8-bit slot id (type I). Other playback modes stay protected.
    pub fn macro_id(self) -> Option<u8> {
        match self.0 {
            [3, 3, 0, id @ 1..=255, 1, 0, 0] => Some(id),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        if let Some((name, _)) = ACTIONS.iter().find(|(_, a)| *a == self) {
            return name;
        }
        match self.0 {
            [3, ..] if self.macro_id().is_some() => "Macro embarquée",
            [6, 5, 5, ..] => "DPI temporaires",
            [7, 2, 3, ..] => "Mémoire précise",
            [13 | 14, ..] => "Turbo",
            [2, 2, ..] => "Combinaison",
            _ => "Action protégée",
        }
    }

    pub fn description(self) -> String {
        let [kind, len, a, b, c, d, e] = self.0;
        match (kind, len, a) {
            (3, 3, 0) if self.macro_id().is_some() => format!("Macro embarquée {b} · une fois"),
            (6, 5, 5) => format!(
                "DPI temporaires · X {} / Y {}",
                u16::from_be_bytes([b, c]),
                u16::from_be_bytes([d, e])
            ),
            (7, 2, 3) => format!("Mémoire {b}"),
            (13, 4, _) => format!(
                "Turbo · {} · {} ms",
                two(2, a, b).description(),
                u16::from_be_bytes([c, d])
            ),
            (14, 3, _) => format!(
                "Turbo · {} · {} ms",
                one(1, a).label(),
                u16::from_be_bytes([b, c])
            ),
            (2, 2, 1..=7) if self.label() == "Combinaison" => {
                let mut out = String::new();
                for (mask, label) in [(1, "Ctrl+"), (2, "Maj+"), (4, "Alt+")] {
                    if a & mask != 0 {
                        out.push_str(label);
                    }
                }
                out.push_str(two(2, 0, b).label());
                out
            }
            _ => self.label().into(),
        }
    }

    pub fn family(self) -> &'static str {
        match self.0 {
            [1 | 11, ..] => "Souris",
            [2, 2, 0, ..] => "Clavier",
            [2, ..] => "Raccourcis",
            [6, ..] => "DPI",
            [7, ..] => "Profils",
            [10, ..] => "Multimédia",
            _ => "Général",
        }
    }

    pub fn dpi_clutch(x: u16, y: u16) -> Result<Self, String> {
        if ![x, y]
            .into_iter()
            .all(|dpi| (100..=20_000).contains(&dpi) && dpi.is_multiple_of(50))
        {
            return Err("Les DPI doivent être des multiples de 50 entre 100 et 20 000.".into());
        }
        let [a, b] = x.to_be_bytes();
        let [c, d] = y.to_be_bytes();
        Ok(Self([6, 5, 5, a, b, c, d]))
    }

    pub fn profile(slot: u8) -> Result<Self, String> {
        if !(1..=5).contains(&slot) {
            return Err("Mémoire inexistante.".into());
        }
        Ok(two(7, 3, slot))
    }

    pub(super) fn destination(self) -> Option<u8> {
        if let [7, 2, 3, id, ..] = self.0 {
            Some(id)
        } else {
            None
        }
    }

    // Only the three left modifier bits are exposed. Avoid Windows chords
    // (OpenSynapse FirmwareShortcut), standalone modifiers and system exits.
    pub fn modifiers(self, mask: u8) -> Result<Self, String> {
        if let [2, 2, 0, hid, ..] = self.0
            && valid_chord(mask, hid)
        {
            return Ok(two(2, mask, hid));
        }
        Err("Combinaison protégée.".into())
    }

    pub fn can_turbo(self) -> bool {
        matches!(self.0,[2,2,0,4..=39|44|58..=69|79..=82|89..=99|104..=115,..] | [1,1,1..=5|9|10,..])
    }

    pub fn turbo(self, rate: u8) -> Result<Self, String> {
        if !(1..=50).contains(&rate) || !self.can_turbo() {
            return Err("Turbo indisponible pour cette action ou cette vitesse.".into());
        }
        let [high, low] = (1000 / u16::from(rate)).to_be_bytes();
        Ok(if self.0[0] == 2 {
            Self([13, 4, 0, self.0[3], high, low, 0])
        } else {
            Self([14, 3, self.0[2], high, low, 0, 0])
        })
    }

    pub fn allowed(self, t: Target) -> bool {
        if t.check().is_err() {
            return false;
        }
        if !t.can_hold() && matches!(self.0, [12..=14, ..] | [6, 5, ..]) {
            return false;
        }
        if t.shifted && self.0[0] == 12 || t.device != Device::Mouse && self.0[0] == 6 {
            return false;
        }
        match self.0 {
            [6, 5, 5, a, b, c, d] => {
                Self::dpi_clutch(u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d])).is_ok()
            }
            [7, 2, 3, id, 0, 0, 0] => Self::profile(id).is_ok(),
            [13, 4, 0, key, h, l, 0] => valid_interval(h, l) && two(2, 0, key).can_turbo(),
            [14, 3, key, h, l, 0, 0] => valid_interval(h, l) && one(1, key).can_turbo(),
            [2, 2, mask, key, 0, 0, 0] => valid_chord(mask, key),
            _ => ACTIONS.iter().any(|(_, a)| *a == self),
        }
    }
}

fn valid_interval(high: u8, low: u8) -> bool {
    let interval = u16::from_be_bytes([high, low]);
    (1..=50).any(|n| 1000 / n == interval)
}

fn valid_chord(mask: u8, key: u8) -> bool {
    mask <= 7
        && !(mask & 4 != 0 && key == 61 || mask & 5 == 5 && key == 76)
        && ACTIONS.iter().any(|(_, a)| *a == two(2, 0, key))
}

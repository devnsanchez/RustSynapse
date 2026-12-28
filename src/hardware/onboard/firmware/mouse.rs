//! 007D protocol 2.4. References: DeathAdder Revival 3272a812,
//! Sources/AdderCore/{Macro,MouseLink,ButtonAction}.swift; observed 007D
//! 05:80 = [1], 05:81 = [5,1], 05:84 = [1], 05:8A = [5]. The first
//! list byte is capacity, the number of enabled banks comes from 05:80.
use super::*;

const CONTROLS: [u8; 10] = [1, 2, 3, 4, 5, 9, 10, 11, 12, 14];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Profile {
    // Preserve the original journal shape for keyboard users.
    Keyboard([u8; 16]),
    Mouse {
        pid: u16,
        firmware: [u8; 2],
        slots: Vec<u8>,
    },
}

impl Profile {
    pub(super) fn supports(&self, device: Device) -> bool {
        matches!(
            (self, device),
            (Self::Keyboard(_), Device::Keyboard)
                | (
                    Self::Mouse {
                        pid: 0x007d,
                        firmware: [2, 4],
                        ..
                    },
                    Device::Mouse
                )
        )
    }
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    pub(super) fn macro_profile(&self, slot: u8) -> Result<Profile, String> {
        if self.device == Device::Keyboard {
            return self.keyboard_profile(slot).map(Profile::Keyboard);
        }
        if !self.wireless_protocol() || self.mapping_slot()? != slot {
            return Err("Vérifie le profil actif et le récepteur DeathAdder V2 Pro 2.4.".into());
        }
        let count = self.get(5, 0x80, 1, &[], 1)?;
        let capacity = self.get(5, 0x8a, 1, &[], 1)?;
        let list = self.get(5, 0x81, 80, &[], 2)?;
        if count.len() != 1
            || !(1..=5).contains(&count[0])
            || capacity != [5]
            || list[0] != 5
            || list.len() != usize::from(count[0]) + 1
        {
            return Err("Nombre de mémoires de la souris indéterminé.".into());
        }
        let mut slots = list[1..].to_vec();
        slots.sort_unstable();
        if !slots.contains(&slot)
            || slots.iter().any(|id| !(1..=5).contains(id))
            || slots.windows(2).any(|p| p[0] == p[1])
        {
            return Err("Mémoires de la souris incohérentes.".into());
        }
        Ok(Profile::Mouse {
            pid: self.pid,
            firmware: [2, 4],
            slots,
        })
    }

    /// A slot is device-wide. Never make a dangling assignment live by
    /// allocating its id, nor delete a macro that another button still uses.
    /// Include protected clicks, both layers, and every enabled bank.
    pub(super) fn ensure_unreferenced(&self, saved: &Journal, id: u8) -> Result<(), String> {
        if self.device == Device::Keyboard {
            return self.check_keyboard_references(saved, id);
        }
        let Profile::Mouse { slots, .. } = &saved.profile else {
            return Err("Sauvegarde de souris invalide.".into());
        };
        let buttons = self.get(2, 0x84, 80, &[], 11)?;
        let mut ids = buttons[1..11].to_vec();
        ids.sort_unstable();
        if buttons[0] != 10 || ids != CONTROLS {
            return Err("La souris n’a pas confirmé ses dix commandes.".into());
        }
        for &slot in slots {
            for button in CONTROLS {
                for row in self.radio_layers(slot, button)? {
                    if row[4] > 5 {
                        return Err("Une affectation de la souris n’a pas été confirmée.".into());
                    }
                    match row[3] {
                        // Repeat, while-held, toggle, and sequence all
                        // carry the same 16-bit big-endian macro reference.
                        3..=5 | 15 => {
                            if row[4] < 2 || row[5..7] == [0, 0] {
                                return Err("Référence de macro indéterminée sur la souris.".into());
                            }
                            if row[5..7] == [0, id] {
                                return Err(format!(
                                    "La commande {button} de la mémoire {slot} utilise encore la macro {id}. Emplacement conservé."
                                ));
                            }
                        }
                        0..=2 | 6 | 7 | 10..=14 => (),
                        _ => {
                            return Err(format!(
                                "Commande {button} de la mémoire {slot} inconnue. Vérification des macros impossible."
                            ));
                        }
                    }
                }
            }
        }
        if self.macro_profile(saved.record.slot)? != saved.profile
            || self.mapping_identity() != Some(saved.record.identity)
        {
            return Err("La souris ou ses mémoires ont changé pendant la vérification.".into());
        }
        Ok(())
    }

    /// One page holds up to 32 big-endian ids, which need not be consecutive.
    /// Never treat a partial list as proof that an id is free.
    pub(super) fn mouse_macro_ids(&self, count: usize) -> Result<Vec<u16>, String> {
        if count > 32 {
            return Err("Plus de 32 macros sur la souris. Liste complète indisponible.".into());
        }
        let page = self.get(6, 0x8b, 68, &[0, 0], 4 + 2 * count)?;
        if ![4 + 2 * count, 68].contains(&page.len())
            || page[..4] != [0, 0, 0, count as u8]
            || page[4 + 2 * count..].iter().any(|&v| v != 0)
        {
            return Err("Liste des macros de la souris incohérente.".into());
        }
        let mut ids = Vec::with_capacity(count);
        for &pair in page[4..4 + 2 * count].as_chunks::<2>().0 {
            let id = u16::from_be_bytes(pair);
            if !(1..0x8000).contains(&id) || ids.contains(&id) {
                return Err("Identifiant de macro de souris invalide ou dupliqué.".into());
            }
            ids.push(id);
        }
        Ok(ids)
    }
}

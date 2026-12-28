//! Class 06 (onboard macros). Sizes, ids and offsets are all big endian.
use super::*;

pub(super) const CHUNK: usize = 72;

#[derive(Clone, Debug, Eq, Serialize, Deserialize)]
pub struct Storage {
    pub free: u32,
    pub total: u32,
    /// Advisory firmware counter. Can exceed total after a deletion, and
    /// varies without changing the usable capacity or occupied ids.
    pub recyclable: u32,
    pub ids: Vec<u16>,
    pub(super) max_id: u16,
}

impl PartialEq for Storage {
    fn eq(&self, other: &Self) -> bool {
        self.free == other.free
            && self.total == other.total
            && self.ids == other.ids
            && self.max_id == other.max_id
    }
}

impl Storage {
    /// The 02A6 reserves another 16 bytes per new entry in addition to
    /// the size passed to 06:08. A newly allocated, unwritten entry can
    /// reduce only the last counter (observed 167672 -> 167144).
    pub(super) fn charged(&self, before: &Self, reserved: u32, device: Device) -> bool {
        if device == Device::Mouse {
            return self.mouse_charge(before, reserved);
        }
        self.total == before.total
            && self.max_id == before.max_id
            && (self.free == before.free
                || [reserved, reserved + 16]
                    .into_iter()
                    .any(|charge| self.free.checked_add(charge) == Some(before.free)))
    }

    pub(super) fn available_id(&self) -> Result<u8, String> {
        (1..=self.max_id.min(255) as u8)
            .find(|id| !self.ids.contains(&u16::from(*id)))
            .ok_or_else(|| "Aucun emplacement libre dans la mémoire des macros.".into())
    }
}

pub(super) fn allocation(bytes: usize) -> u32 {
    (bytes.div_ceil(256) as u32 + 1) * 256
}

pub(super) fn header(id: u8, offset: usize, n: usize) -> [u8; 7] {
    let [a, b, c, d] = (offset as u32).to_be_bytes();
    [0, id, a, b, c, d, n as u8]
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    pub(super) fn ensure_macro_device(&self) -> Result<(), String> {
        match (self.device, self.pid) {
            (Device::Keyboard, 0x02a6) => Ok(()),
            (Device::Mouse, 0x007d) if self.wireless_protocol() => Ok(()),
            _ => Err(
                "Utilise un Huntsman V3 Pro (02A6) ou une DeathAdder V2 Pro (007D, micrologiciel 2.04).".into()
            ),
        }
    }

    pub(super) fn macro_chunk(&self) -> usize {
        if self.device == Device::Mouse {
            64
        } else {
            CHUNK
        }
    }

    pub(super) fn macro_allocation(&self, n: usize) -> u32 {
        if self.device == Device::Mouse {
            n as u32
        } else {
            allocation(n)
        }
    }

    fn macro_count(&self) -> Result<usize, String> {
        let count = self.get(6, 0x80, 2, &[], 2)?;
        if count.len() != 2 || count[0] != 0 {
            return Err(
                "Nombre de macros incompatible avec les 255 emplacements disponibles.".into(),
            );
        }
        Ok(usize::from(count[1]))
    }

    pub(super) fn macro_storage(&self) -> Result<Storage, String> {
        self.ensure_macro_device()?;
        // The first GET immediately after a flash operation can still
        // report invalid counters. Only GET is repeated, never a SET.
        let mut result = self.read_macro_storage();
        for ms in [50, 100, 200] {
            if result.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(ms));
            result = self.read_macro_storage();
        }
        result
    }

    fn read_macro_storage(&self) -> Result<Storage, String> {
        let data = self.get(6, 0x8e, 14, &[], 14)?;
        let max_id = u16::from_be_bytes([data[0], data[1]]);
        let dword = |i: usize| u32::from_be_bytes(data[i..i + 4].try_into().unwrap());
        let (total, free, recyclable) = (dword(2), dword(6), dword(10));
        if data.len() != 14 || max_id == 0 || total == 0 || free > total {
            return Err("Capacité de la mémoire des macros incohérente.".into());
        }
        let count = self.macro_count()?;
        let mut ids = if self.device == Device::Mouse {
            if max_id != 100 || total != 0x5e000 {
                return Err("Capacité de la DeathAdder V2 Pro non confirmée.".into());
            }
            self.mouse_macro_ids(count)?
        } else {
            Vec::with_capacity(count)
        };
        while ids.len() < count {
            let n = (count - ids.len()).min(32);
            let len = 4 + 2 * n;
            let position = (ids.len() as u16).to_be_bytes();
            let page = self.get(6, 0x8b, len as u8, &position, len)?;
            if page.len() != len || page[..2] != position {
                return Err("Page d’identifiants de macros inattendue.".into());
            }
            for &[high, id] in page[4..].as_chunks::<2>().0 {
                let id = u16::from(id);
                if high != 0 || id == 0 || id > max_id || ids.contains(&id) {
                    return Err("Identifiant de macro invalide ou dupliqué.".into());
                }
                ids.push(id);
            }
        }
        if count != self.macro_count()? {
            return Err("Le nombre de macros a changé pendant la lecture.".into());
        }
        ids.sort_unstable();
        Ok(Storage {
            free,
            total,
            recyclable,
            ids,
            max_id,
        })
    }

    // Only read a slot that has been identified in a complete id list.
    pub(super) fn macro_bytes(&self, id: u8, limit: usize) -> Result<Vec<u8>, String> {
        let mut bytes = self.macro_block(id, limit)?;
        if bytes.iter().skip(limit).any(|&v| v != 255) {
            return Err(
                "Données supplémentaires dans le bloc de macro. Suppression refusée.".into(),
            );
        }
        bytes.truncate(limit);
        Ok(bytes)
    }

    /// The erased/recycled tail is part of the proof for Huntsman allocations.
    pub(super) fn macro_block(&self, id: u8, limit: usize) -> Result<Vec<u8>, String> {
        let reply = self.get(6, 0x88, 6, &[0, id], 6)?;
        let size = u32::from_be_bytes(reply[2..6].try_into().unwrap()) as usize;
        // 06:88 on a physical Huntsman reports the whole allocation
        // including the four bytes excluded from the 06:89 address space.
        // The last response at offset 504 contains four erased bytes.
        let allocated = self.device == Device::Keyboard && size == allocation(limit) as usize;
        if reply.len() != 6 || reply[..2] != [0, id] || (!allocated && size != limit) {
            return Err(format!(
                "Taille ou identifiant inattendu pour la macro {id}."
            ));
        }
        let size = if allocated { size - 4 } else { size };
        let mut bytes = Vec::with_capacity(size);
        while bytes.len() < size {
            let n = (size - bytes.len()).min(self.macro_chunk());
            // MouseLink.swift asks for 64 even on the last block. Some
            // firmwares reduce the reported size to the remaining bytes.
            let window = if self.device == Device::Mouse { 64 } else { n };
            let request = header(id, bytes.len(), window);
            let part = self.get(6, 0x89, (7 + window) as u8, &request, 7 + n)?;
            if ![7 + n, 7 + window].contains(&part.len())
                || part[..6] != request[..6]
                || ![n as u8, window as u8].contains(&part[6])
            {
                return Err(format!(
                    "Position ou longueur incorrecte dans la macro {id}."
                ));
            }
            bytes.extend_from_slice(&part[7..7 + n]);
        }
        Ok(bytes)
    }

    // 05:84 alone is insufficient on this model. Slot 1 is the live copy
    // and may represent different presets during the same USB connection.
    pub(super) fn keyboard_profile(&self, slot: u8) -> Result<[u8; 16], String> {
        let data = self.get(5, 0x88, 69, &[slot, 0, 0, 0, 0], 21)?;
        let guid: [u8; 16] = data[5..21].try_into().unwrap();
        if data[..3] != [slot, 0, 0] || guid == [0; 16] || guid == [255; 16] {
            return Err("L’identité du profil actif n’a pas été confirmée.".into());
        }
        Ok(guid)
    }
}

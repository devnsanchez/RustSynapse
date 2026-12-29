//! Windows Plug and Play inventory. One USB parent represents all collections
//! of a composite peripheral. Device instance paths and serials stay local.
use std::collections::BTreeMap;
use windows_sys::Win32::Devices::{
    DeviceAndDriverInstallation::{
        CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW,
        CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW, CM_LOCATE_DEVNODE_NORMAL,
        CM_Locate_DevNodeW, CR_BUFFER_SMALL, CR_SUCCESS,
    },
    Properties::{
        DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_FriendlyName, DEVPROP_TYPE_STRING,
    },
};

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub struct Detected {
    pub pid: u16,
    pub name: String,
    pub count: usize,
    /// Protocol support, not a claim that the peripheral behind a receiver is awake.
    pub supported: bool,
}

impl Detected {
    pub fn compatibility(&self) -> &'static str {
        match (self.supported, self.pid) {
            (false, _) => {
                "Détection seule. Les connexions Bluetooth et modèles inconnus restent en lecture seule."
            }
            _ if self.count != 1 => {
                "Plusieurs exemplaires du même modèle. Débranche les autres avant tout réglage."
            }
            (_, 0x007d) => {
                "Récepteur HyperSpeed. Mémoire embarquée sous conditions avec le micrologiciel 2.04. Relis le bouton avant chaque modification."
            }
            (_, 0x007c) => {
                "Câble USB. Copie de macro embarquée indisponible. Validation matérielle partielle."
            }
            (_, 0x02a6) => {
                "Huntsman en USB. Éclairage et affectations pris en charge. La mémoire active est vérifiée avant modification."
            }
            (_, 0x007e) => "Dock USB. Éclairage et indicateur de batterie disponibles.",
            (_, 0x0290 | 0x0292) => {
                "DeathStalker. Protocole intégré, validation sur appareil réel à compléter."
            }
            _ => "Modèle inconnu. Détection seule.",
        }
    }
}

const UNKNOWN: &str = "Périphérique Razer";
pub fn model_name(pid: u16) -> &'static str {
    match pid {
        0x007c | 0x007d => "DeathAdder V2 Pro",
        0x0290 | 0x0292 => "DeathStalker V2 Pro",
        0x02a6 => "Huntsman V3 Pro",
        0x007e => "Mouse Dock Chroma",
        _ => UNKNOWN,
    }
}

fn present(enumerator: &[u16]) -> Result<Vec<u16>, String> {
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    if enumerator.last() != Some(&0) {
        return Err("Nom de bus incorrect.".into());
    }
    for _ in 0..3 {
        let mut size = 0u32;
        // SAFETY: NUL-terminated static enumerator, OS-provided size in UTF-16 units.
        let result = unsafe { CM_Get_Device_ID_List_SizeW(&mut size, enumerator.as_ptr(), flags) };
        if result != CR_SUCCESS || !(1..=4_194_304).contains(&size) {
            return Err(format!("Inventaire Windows indisponible ({result})."));
        }
        let mut ids = vec![0u16; size as usize];
        // SAFETY: ids is writable for exactly size UTF-16 units.
        match unsafe { CM_Get_Device_ID_ListW(enumerator.as_ptr(), ids.as_mut_ptr(), size, flags) }
        {
            CR_SUCCESS => return Ok(ids),
            CR_BUFFER_SMALL => continue,
            result => return Err(format!("Inventaire Windows interrompu ({result}).")),
        }
    }
    Err("Périphériques en cours de connexion.".into())
}

fn description(id: &[u16]) -> Option<String> {
    let mut node = 0;
    // SAFETY: only complete NUL-terminated entries are passed to Config Manager.
    if id.last() != Some(&0)
        || unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) }
            != CR_SUCCESS
    {
        return None;
    }
    for key in [
        DEVPKEY_Device_BusReportedDeviceDesc,
        DEVPKEY_Device_FriendlyName,
    ] {
        let mut data = [0u16; 256];
        let mut bytes = size_of_val(&data) as u32;
        let mut ty = 0;
        // SAFETY: bytes is the capacity in bytes, all outputs remain valid for the call.
        let result = unsafe {
            CM_Get_DevNode_PropertyW(node, &key, &mut ty, data.as_mut_ptr().cast(), &mut bytes, 0)
        };
        if result == CR_SUCCESS && ty == DEVPROP_TYPE_STRING {
            let text = String::from_utf16_lossy(data.split(|&v| v == 0).next()?);
            let name = text.trim().strip_prefix("Razer ").unwrap_or(text.trim());
            if !name.is_empty() && !name.chars().any(char::is_control) {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn usb_product(id: &str) -> Option<u16> {
    let hex = id.strip_prefix(r"usb\vid_1532&pid_")?.split_once('\\')?.0;
    // Reject the virtual, composite child (&MI_XX), and collection nodes.
    product_code(hex)
}

fn product_code(hex: &str) -> Option<u16> {
    if hex.len() != 4 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(hex, 16).ok()
}

pub(super) fn hid_product(path: &str) -> Option<u16> {
    let hex = path.strip_prefix(r"\\?\hid#vid_1532&pid_")?;
    if !matches!(hex.as_bytes().get(4), Some(b'&' | b'#')) {
        return None;
    }
    product_code(hex.get(..4)?)
}

// Some HID collections use a Bluetooth-style hardware ID with a USB-IF
// vendor source (02). Only consider the hardware ID, never the instance
// string. These entries are display-only and never enter Endpoint::open.
fn wireless_product(path: &str) -> Option<u16> {
    let (hw, _) = path.strip_prefix(r"\\?\hid#")?.split_once('#')?;
    let (_, vid_pid) = hw.split_once("_vid&")?;
    let (vendor, product) = vid_pid.split_once("_pid&")?;
    if !matches!(vendor, "00021532" | "021532") {
        return None;
    }
    product_code(product.split(['&', '_']).next()?)
}

fn devices(usb: &[u16], hid: &[u16], describe: impl Fn(&[u16]) -> Option<String>) -> Vec<Detected> {
    let mut products = BTreeMap::new();
    let mut describe_product = |pid, id: Option<&[u16]>| {
        let known = model_name(pid) != UNKNOWN;
        let record = products.entry(pid).or_insert_with(|| Detected {
            pid,
            count: 0,
            supported: known,
            name: if known {
                model_name(pid).to_owned()
            } else {
                id.and_then(&describe)
                    .unwrap_or_else(|| format!("{UNKNOWN} {pid:04X}"))
            },
        });
        if id.is_some() {
            record.count += 1;
        } else {
            // Collections are not physical devices. In the absence of a USB
            // parent, list one OS presence per PID, never one per collection.
            record.count = record.count.max(1);
        }
    };
    for id in usb.split_inclusive(|&c| c == 0) {
        if let Some(pid) = usb_product(&String::from_utf16_lossy(id).to_ascii_lowercase()) {
            describe_product(pid, Some(id));
        }
    }
    let mut wireless = std::collections::BTreeSet::new();
    for path in hid.split(|&c| c == 0) {
        let path = String::from_utf16_lossy(path).to_ascii_lowercase();
        if let Some(pid) = hid_product(&path) {
            describe_product(pid, None);
        } else if let Some(pid) = wireless_product(&path) {
            wireless.insert(pid);
        }
    }
    let mut found: Vec<_> = products.into_values().collect();
    // A Bluetooth presence can share a product ID with a USB endpoint.
    // Keep it visible, but never let it inherit the USB capabilities.
    for pid in wireless {
        found.push(Detected {
            pid,
            count: 1,
            supported: false,
            name: format!("{} · Bluetooth {pid:04X}", model_name(pid)),
        });
    }
    found
}

/// Does not open a HID handle or send any command, even for known products.
pub fn inventory() -> Result<Vec<Detected>, String> {
    with_paths(&super::windows::paths()?)
}

pub(super) fn with_paths(paths: &[u16]) -> Result<Vec<Detected>, String> {
    let usb = present(&[b'U' as u16, b'S' as u16, b'B' as u16, 0])?;
    Ok(devices(&usb, paths, description))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wireless_devices_are_detected_but_never_used_as_usb_endpoints() {
        let bt = r"\\?\hid#{00001812-0000}_dev_vid&021532_pid&007d_rev&0001&col01#private";
        assert_eq!(wireless_product(bt), Some(0x007d));
        assert_eq!(hid_product(bt), None);
        assert_eq!(
            wireless_product(&bt.replace("021532", "00021532")),
            Some(0x007d)
        );
        for invalid in ["011532", "00011532", "00021533", "0215320"] {
            assert_eq!(wireless_product(&bt.replace("021532", invalid)), None);
        }
        assert_eq!(wireless_product(&bt.replace("007d", "007d0")), None);
        assert_eq!(wireless_product(&bt.replace("007d", "+07d")), None);
        assert_eq!(wireless_product(&bt.replace("}_dev", "}#dev")), None);
        let paths: Vec<u16> = format!("{bt}\0{bt}\0\0").encode_utf16().collect();
        let found = devices(&[], &paths, |_| None);
        assert_eq!(found.len(), 1);
        assert!(!found[0].supported);
        assert!(!found[0].name.contains("private"));
        let usb: Vec<u16> = "USB\\VID_1532&PID_007D\\A\0\0".encode_utf16().collect();
        let found = devices(&usb, &paths, |_| None);
        assert_eq!(found.len(), 2);
        assert!(found[0].supported);
        assert!(!found[1].supported);
        assert_eq!(found[0].pid, found[1].pid);
        assert!(found[0].compatibility().contains("2.04"));
        assert!(found[1].compatibility().contains("Détection seule"));
        assert_eq!(found[0].count, 1);
    }
    #[test]
    fn composites_duplicates_and_unknown_devices() {
        let usb = "USB\\VID_1532&PID_02A6\\A\0USB\\VID_1532&PID_02A6&MI_01\\A\0USB\\VID_1532&PID_02A6\\B\0USB\\VID_1532&PID_BEEF\\C\0USB\\VID_FFFF&PID_02A6\\D\0\0";
        let hid = "\\\\?\\hid#vid_1532&pid_02a6&mi_01#...\0\\\\?\\hid#vid_1532&pid_007d&mi_00#...\0\\\\?\\hid#vid_1532&pid_007d&mi_01#...\0\0";
        let found = devices(
            &usb.encode_utf16().collect::<Vec<_>>(),
            &hid.encode_utf16().collect::<Vec<_>>(),
            |_| Some("Modèle inconnu".into()),
        );
        assert_eq!(found.len(), 3);
        assert_eq!((found[0].pid, found[0].count), (0x007d, 1));
        assert_eq!((found[1].pid, found[1].count), (0x02a6, 2));
        assert!(found[1].compatibility().contains("Plusieurs"));
        assert_eq!(found[2].name, "Modèle inconnu");
        assert!(!found[2].supported);
        assert!(usb_product(r"rzcontrol\vid_1532&pid_02a6\A").is_none());
        assert!(hid_product(r"\\?\hid#vid_1532&pid_02a60&mi_01").is_none());
    }
}

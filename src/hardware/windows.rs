//! Native Windows feature reports. No driver installation or access to input events.
use super::{Device, Packet, response_payload};
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::Win32::{
    Devices::{
        DeviceAndDriverInstallation::{
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
            CM_Get_Device_Interface_ListW, CR_BUFFER_SMALL, CR_SUCCESS,
        },
        HumanInterfaceDevice::{
            HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData,
            HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid, HidD_GetPreparsedData,
            HidD_SetFeature, HidP_GetCaps,
        },
    },
    Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
};
use windows_sys::core::GUID;

pub(super) struct Endpoint {
    handle: OwnedHandle,
    pub pid: u16,
    // Hold the lock through GET/SET retries, verification and stream restoration.
    // Close the device first. Metadata-only discovery never takes this lock.
    _access: Access,
}

// Shared with RustCore Chroma. One lock per physical role, including both
// transports of a mouse. A raw HANDLE keeps its owner on the acquiring thread.
struct Access(HANDLE);

fn channel(pid: u16) -> Result<&'static str, String> {
    match pid {
        0x007c | 0x007d => Ok("mouse"),
        0x0290 | 0x0292 | 0x02a6 => Ok("keyboard"),
        0x007e => Ok("dock"),
        _ => Err("Périphérique Razer non pris en charge.".into()),
    }
}

impl Access {
    fn acquire(name: &str, wait_ms: u32) -> Result<Self, String> {
        let name: Vec<_> = name.encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated constant or local test name. No inheritance.
        // An abandoned mutex is owned by this thread, but the operation that
        // preceded it may be incomplete. Release and fail without a HID write.
        unsafe {
            let raw = CreateMutexW(null(), 0, name.as_ptr());
            if raw.is_null() {
                return Err("Verrou USB Razer indisponible.".into());
            }
            match WaitForSingleObject(raw, wait_ms) {
                WAIT_OBJECT_0 => Ok(Self(raw)),
                WAIT_ABANDONED => {
                    drop(Self(raw));
                    Err("Opération USB interrompue. Vérifie le périphérique Razer.".into())
                }
                _ => {
                    windows_sys::Win32::Foundation::CloseHandle(raw);
                    Err("Périphérique Razer occupé. Réessaie après l’opération.".into())
                }
            }
        }
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        // SAFETY: exactly one ownership depth per successful acquisition.
        unsafe {
            ReleaseMutex(self.0);
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

pub(super) fn paths() -> Result<Vec<u16>, String> {
    let mut guid = GUID::default();
    // SAFETY: the OS writes to an initialized GUID. CM returns a MULTI_SZ size
    // measured in UTF-16 units. The allocation stays alive for the entire call.
    unsafe { HidD_GetHidGuid(&mut guid) };
    let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    for _ in 0..3 {
        let mut size = 0;
        let status = unsafe { CM_Get_Device_Interface_List_SizeW(&mut size, &guid, null(), flags) };
        if status != CR_SUCCESS || !(1..=4_194_304).contains(&size) {
            return Err(format!("Inventaire HID indisponible ({status})."));
        }
        let mut list = vec![0; size as usize];
        let status =
            unsafe { CM_Get_Device_Interface_ListW(&guid, null(), list.as_mut_ptr(), size, flags) };
        match status {
            CR_BUFFER_SMALL => continue, // A device connected between the two calls.
            CR_SUCCESS => return Ok(list),
            _ => return Err(format!("Énumération HID impossible ({status}).")),
        }
    }
    Err("Périphériques en cours de connexion, actualise la liste.".into())
}

impl Endpoint {
    fn open(path: &[u16], pid: u16) -> Option<OwnedHandle> {
        // SAFETY: pass a NUL-terminated path, request metadata access only.
        // The returned handle and preparsed data each have a single owner.
        if path.last() != Some(&0) {
            return None;
        }
        unsafe {
            let raw = CreateFileW(
                path.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            );
            if raw == INVALID_HANDLE_VALUE {
                return None;
            }
            let handle = OwnedHandle::from_raw_handle(raw);
            let mut attrs = HIDD_ATTRIBUTES {
                Size: size_of::<HIDD_ATTRIBUTES>() as u32,
                ..Default::default()
            };
            if !HidD_GetAttributes(raw, &mut attrs)
                || attrs.VendorID != 0x1532
                || attrs.ProductID != pid
            {
                return None;
            }
            let mut data = 0;
            if !HidD_GetPreparsedData(raw, &mut data) {
                return None;
            }
            let mut caps = HIDP_CAPS::default();
            let status = HidP_GetCaps(data, &mut caps);
            HidD_FreePreparsedData(data);
            (status == HIDP_STATUS_SUCCESS
                && usize::from(caps.FeatureReportByteLength) == size_of::<Packet>())
            .then_some(handle)
        }
    }

    pub fn find(device: Device) -> Result<Option<Self>, String> {
        Self::find_model(match device {
            Device::Mouse => &[0x007c, 0x007d],
            Device::Keyboard => &[0x0292, 0x0290, 0x02a6],
        })
    }

    pub(super) fn find_dock() -> Result<Option<Self>, String> {
        Self::find_model(&[0x007e])
    }

    fn find_model(pids: &[u16]) -> Result<Option<Self>, String> {
        let list = paths()?;
        let Some(pid) = select_model(pids, &super::inventory::with_paths(&list)?)? else {
            return Ok(None);
        };
        let mut found = None;
        for path in list.split_inclusive(|&c| c == 0) {
            let id = String::from_utf16_lossy(path).to_ascii_lowercase();
            if super::inventory::hid_product(&id) == Some(pid)
                && let Some(endpoint) = Self::open(path, pid)
                && found.replace(endpoint).is_some()
            {
                return Err("Plusieurs canaux HID compatibles. Aucun envoi.".into());
            }
        }
        let handle =
            found.ok_or("Appareil détecté, canal HID indisponible. Ferme Synapse et réessaie.")?;
        let name = format!(r"Local\RustCoreChroma.Razer.{}", channel(pid)?);
        Ok(Some(Self {
            handle,
            pid,
            _access: Access::acquire(&name, 2200)?,
        }))
    }

    pub fn exchange(&self, request: &Packet) -> Result<Vec<u8>, String> {
        let raw = self.handle.as_raw_handle();
        let len = size_of::<Packet>() as u32;
        // SAFETY: the handle is borrowed for both synchronous calls. All HID
        // requests, including GETs, first transmit a 91-byte command envelope.
        if !unsafe { HidD_SetFeature(raw, request.as_ptr().cast(), len) } {
            return Err(format!(
                "Envoi HID impossible ({})",
                io::Error::last_os_error()
            ));
        }
        let delay = match self.pid {
            0x007c | 0x007d => 60,
            0x007e => 35,
            0x0290 => 10,
            _ => 5,
        };
        // Flash allocation/deletion takes substantially longer than a key
        // assignment. A 02A6 can still be erasing after three 5 ms polls.
        // Wait for this specific transaction without ever resending a SET.
        let (first, interval, attempts) = match (self.pid, request[7], request[8]) {
            (0x007d, 6, 3 | 8) => (200, 60, 16),
            (0x007d, 6, _) => (70, 60, 10),
            (0x02a6, 6, 3 | 8) => (150, 25, 30),
            (0x02a6, 6, 9) => (30, 20, 20),
            (0x02a6, 6, _) => (delay, 15, 12),
            _ => (delay, delay, 3),
        };
        for i in 0..attempts {
            std::thread::sleep(Duration::from_millis(if i == 0 { first } else { interval }));
            let mut reply: Packet = [0; 91];
            // SAFETY: the mutable output buffer holds exactly len bytes.
            if !unsafe { HidD_GetFeature(raw, reply.as_mut_ptr().cast(), len) } {
                return Err(format!(
                    "Lecture HID impossible ({})",
                    io::Error::last_os_error()
                ));
            }
            if let Some(payload) = response_payload(request, &reply)? {
                return Ok(payload.to_vec());
            }
            // Busy: read again without resending the command, especially a SET.
        }
        Err("Appareil occupé. Ferme les autres logiciels de contrôle et réessaie.".into())
    }
}

fn select_model(pids: &[u16], present: &[super::Detected]) -> Result<Option<u16>, String> {
    // Cable and receiver for one model can coexist. Only address its cable.
    // Different models or duplicate units must never compete for one slot.
    let mut selected = None;
    for &pid in pids {
        if let Some(item) = present
            .iter()
            .find(|item| item.pid == pid && item.supported)
        {
            if item.count != 1
                || selected.is_some_and(|first| super::model_name(first) != super::model_name(pid))
            {
                return Err(
                    "Plusieurs périphériques compatibles. Branche un seul modèle à la fois.".into(),
                );
            }
            selected.get_or_insert(pid);
        }
    }
    Ok(selected)
}

#[test]
fn shared_hid_channels_and_exclusive_access() {
    assert_eq!(channel(0x007c), channel(0x007d));
    assert_eq!(channel(0x007c).unwrap(), "mouse");
    for pid in [0x0290, 0x0292, 0x02a6] {
        assert_eq!(channel(pid).unwrap(), "keyboard");
    }
    assert_eq!(channel(0x007e).unwrap(), "dock");
    assert!(channel(0x00a4).is_err());
    // Private test object, never a real device or an application lock.
    let name = format!(r"Local\RustSynapse.Test.HID.{}", std::process::id());
    let held = Access::acquire(&name, 0).unwrap();
    let nested = Access::acquire(&name, 0).unwrap();
    drop(nested);
    let other = || {
        std::thread::scope(|s| {
            s.spawn(|| Access::acquire(&name, 0).is_ok())
                .join()
                .unwrap()
        })
    };
    assert!(!other());
    drop(held);
    assert!(other());
}

#[test]
fn cable_priority_and_ambiguous_products() {
    let item = |pid, count| super::Detected {
        pid,
        name: String::new(),
        count,
        supported: true,
    };
    let kb = &[0x0292, 0x0290, 0x02a6];
    let mut wireless_only = item(0x02a6, 1);
    wireless_only.supported = false;
    assert_eq!(select_model(kb, &[wireless_only]), Ok(None));
    assert_eq!(
        select_model(kb, &[item(0x0290, 1), item(0x0292, 1)]),
        Ok(Some(0x0292))
    );
    assert!(select_model(kb, &[item(0x0292, 1), item(0x02a6, 1)]).is_err());
    assert!(select_model(kb, &[item(0x02a6, 2)]).is_err());
    assert_eq!(select_model(kb, &[item(0x007e, 1)]), Ok(None));
}

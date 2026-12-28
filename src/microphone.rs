//! Separate controls for microphone mute and playback level metering.
//! Neither operation creates an audio stream, reads samples or adjusts
//! playback volume. The meter opens only the render endpoint.
//!
//! The Win32 metadata crate in this project exposes COM but not the typed
//! Core Audio interfaces. These are the required vtable prefixes from the
//! Windows SDK mmdeviceapi.h and endpointvolume.h (10.0.26100.0).
use std::{
    ffi::c_void,
    ptr::{NonNull, null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance,
            CoInitializeEx, CoUninitialize,
        },
    },
    core::{GUID, HRESULT},
};

const MM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const I_MM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
const I_AUDIO_ENDPOINT_VOLUME: GUID = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);
const I_AUDIO_METER_INFORMATION: GUID = GUID::from_u128(0xc02216f6_8c67_4b5b_9d00_d008e73e0064);
const E_RENDER: i32 = 0;
const E_CAPTURE: i32 = 1;
const E_CONSOLE: i32 = 0;

type Raw = *mut c_void;
type Out = *mut Raw;

#[repr(C)]
struct Vtable<T> {
    // All interfaces derive directly from IUnknown.
    query_interface_and_add_ref: [*const c_void; 2],
    release: unsafe extern "system" fn(Raw) -> u32,
    methods: T,
}

#[repr(C)]
struct Enumerator {
    enum_audio_endpoints: *const c_void,
    default_endpoint: unsafe extern "system" fn(Raw, i32, i32, Out) -> HRESULT,
}

#[repr(C)]
struct Device {
    activate: unsafe extern "system" fn(Raw, *const GUID, u32, Raw, Out) -> HRESULT,
}

#[repr(C)]
struct AudioMeter {
    get_peak_value: unsafe extern "system" fn(Raw, *mut f32) -> HRESULT,
}

#[repr(C)]
struct EndpointVolume {
    // RegisterControlChangeNotify through GetChannelVolumeLevelScalar.
    preceding_methods: [*const c_void; 11],
    set_mute: unsafe extern "system" fn(Raw, i32, *const GUID) -> HRESULT,
    get_mute: unsafe extern "system" fn(Raw, *mut i32) -> HRESULT,
}

struct Interface<T>(NonNull<*const Vtable<T>>);

impl<T> Interface<T> {
    // SAFETY: the caller must use an API that returns one owned COM reference
    // whose IID matches T. All interfaces remain on the initialized thread.
    unsafe fn acquire(label: &str, create: impl FnOnce(Out) -> HRESULT) -> Result<Self, String> {
        let mut raw = null_mut();
        check(create(&mut raw), label)?;
        NonNull::new(raw.cast())
            .map(Self)
            .ok_or_else(|| format!("{label} Windows n’a renvoyé aucune interface."))
    }
    fn raw(&self) -> Raw {
        self.0.as_ptr().cast()
    }
    fn table(&self) -> &Vtable<T> {
        // SAFETY: acquire established the vtable type. We keep its owning
        // COM reference alive for the entire borrow.
        unsafe { &**self.0.as_ptr() }
    }
}
impl<T> Drop for Interface<T> {
    fn drop(&mut self) {
        // SAFETY: exactly one Release for this non-cloneable reference.
        unsafe {
            (self.table().release)(self.raw());
        }
    }
}

struct Apartment;
impl Apartment {
    fn enter() -> Result<Self, String> {
        // SAFETY: the reserved parameter is null. Respect an existing MTA
        // when invoked from a worker, or use an STA on an uninitialized thread.
        let mut hr = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
        if hr == RPC_E_CHANGED_MODE {
            // SAFETY: the first call failed and did not add an initialization count.
            hr = unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) };
        }
        check(hr, "Initialisation audio impossible.")?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: balance both S_OK and S_FALSE after releasing the interfaces.
        unsafe {
            CoUninitialize();
        }
    }
}

fn check(hr: HRESULT, operation: &str) -> Result<(), String> {
    match hr as u32 {
        0x80070490 => Err(format!(
            "{operation} Aucun périphérique audio par défaut dans Windows."
        )),
        0x80070005 => Err(format!(
            "{operation} Windows refuse l’accès au périphérique audio."
        )),
        _ if hr < 0 => Err(format!("{operation} Erreur Windows 0x{hr:08X}.")),
        _ => Ok(()),
    }
}

fn toggle_verified(
    mut read: impl FnMut() -> Result<bool, String>,
    write: impl FnOnce(bool) -> Result<(), String>,
) -> Result<String, String> {
    let was_muted = read()?;
    write(!was_muted)?;
    let muted =
        read().map_err(|e| format!("État du microphone non confirmé après modification. {e}"))?;
    if muted == was_muted {
        return Err("Windows n’a pas confirmé le changement du microphone.".into());
    }
    Ok(if muted {
        "Microphone par défaut coupé."
    } else {
        "Microphone par défaut réactivé."
    }
    .into())
}

fn default_endpoint(flow: i32, label: &str) -> Result<Interface<Device>, String> {
    // SAFETY: IID_IMMDeviceEnumerator is paired with its declared prefix.
    let enumerator = unsafe {
        Interface::<Enumerator>::acquire("Service audio inaccessible.", |out| {
            CoCreateInstance(
                &MM_DEVICE_ENUMERATOR,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &I_MM_DEVICE_ENUMERATOR,
                out,
            )
        })
    }?;
    // SAFETY: GetDefaultAudioEndpoint returns an owned IMMDevice reference.
    unsafe {
        Interface::<Device>::acquire(label, |out| {
            (enumerator.table().methods.default_endpoint)(enumerator.raw(), flow, E_CONSOLE, out)
        })
    }
}

/// Created and dropped on the animation worker. Field order releases the
/// interface before the COM apartment. No capture endpoint is queried.
pub(crate) struct OutputMeter {
    meter: Interface<AudioMeter>,
    _apartment: Apartment,
}

impl OutputMeter {
    pub(crate) fn open() -> Result<Self, String> {
        let apartment = Apartment::enter()?;
        let device = default_endpoint(E_RENDER, "Sortie audio par défaut inaccessible.")?;
        // SAFETY: IID_IAudioMeterInformation is paired with its SDK prefix.
        // This read-only interface exposes the peak, never a sample stream.
        let meter = unsafe {
            Interface::<AudioMeter>::acquire("VU-mètre indisponible sur cette sortie.", |out| {
                (device.table().methods.activate)(
                    device.raw(),
                    &I_AUDIO_METER_INFORMATION,
                    CLSCTX_INPROC_SERVER,
                    null_mut(),
                    out,
                )
            })
        }?;
        Ok(Self {
            meter,
            _apartment: apartment,
        })
    }

    pub(crate) fn peak(&self) -> Result<f32, String> {
        let mut value = f32::NAN;
        // SAFETY: GetPeakValue writes a single FLOAT into the local variable.
        check(
            unsafe { (self.meter.table().methods.get_peak_value)(self.meter.raw(), &mut value) },
            "Niveau de la sortie audio indisponible.",
        )?;
        if !value.is_finite() {
            return Err("Niveau de la sortie audio invalide.".into());
        }
        Ok(value.clamp(0., 1.))
    }
}

/// Toggle exactly once, then verify the same capture endpoint. The caller
/// handles user consent. This operation affects all apps using that endpoint.
pub fn toggle() -> Result<String, String> {
    let _apartment = Apartment::enter()?;
    let device = default_endpoint(E_CAPTURE, "Microphone par défaut inaccessible.")?;
    // SAFETY: IMMDevice::Activate uses null activation parameters with this IID.
    let volume = unsafe {
        Interface::<EndpointVolume>::acquire("Commande du microphone indisponible.", |out| {
            (device.table().methods.activate)(
                device.raw(),
                &I_AUDIO_ENDPOINT_VOLUME,
                CLSCTX_INPROC_SERVER,
                null_mut(),
                out,
            )
        })
    }?;
    let methods = &volume.table().methods;
    toggle_verified(
        || {
            let mut muted = 0;
            // SAFETY: GetMute writes a Win32 BOOL into the live local variable.
            check(
                unsafe { (methods.get_mute)(volume.raw(), &mut muted) },
                "Lecture du microphone impossible.",
            )?;
            Ok(muted != 0)
        },
        |muted| {
            // SAFETY: SetMute accepts a BOOL and an optional event-context GUID.
            check(
                unsafe { (methods.set_mute)(volume.raw(), i32::from(muted), null()) },
                "Modification du microphone impossible.",
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        mem::{offset_of, size_of},
    };

    #[test]
    fn sdk_method_slots_are_stable() {
        let word = size_of::<Raw>();
        assert_eq!(
            offset_of!(Vtable<Enumerator>, methods.default_endpoint),
            4 * word
        );
        assert_eq!(offset_of!(Vtable<Device>, methods.activate), 3 * word);
        assert_eq!(
            offset_of!(Vtable<AudioMeter>, methods.get_peak_value),
            3 * word
        );
        assert_eq!(E_RENDER, 0);
        assert_ne!(E_RENDER, E_CAPTURE);
        assert_eq!(
            offset_of!(Vtable<EndpointVolume>, methods.set_mute),
            14 * word
        );
        assert_eq!(
            offset_of!(Vtable<EndpointVolume>, methods.get_mute),
            15 * word
        );
    }

    #[test]
    fn simulated_toggle_reads_before_and_after_without_retries() {
        for before in [false, true] {
            let state = Cell::new(before);
            let mut reads = 0;
            let result = toggle_verified(
                || {
                    reads += 1;
                    Ok(state.get())
                },
                |muted| {
                    assert_ne!(before, muted);
                    state.set(muted);
                    Ok(())
                },
            );
            assert!(result.is_ok());
            assert_eq!(reads, 2);
            assert_ne!(state.get(), before);
        }
        assert!(toggle_verified(|| Err("indisponible".into()), |_| panic!("no write")).is_err());
        assert!(toggle_verified(|| Ok(true), |_| Ok(())).is_err());
        let mut reads = [Ok(false), Err("débranché".to_owned())].into_iter();
        assert!(toggle_verified(|| reads.next().unwrap(), |_| Ok(())).is_err());
    }
}

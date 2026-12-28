//! Rust Anything adapter for offline requests. This binary never opens a device.
use rustsynapse::hardware::onboard::{ACTIONS, Action, Target, request_read, request_write};
use rustsynapse::hardware::{
    battery_percent, effect_args_for_pid, encode_dpi, encode_polling, report,
};
use rustsynapse::{Device, Effect};
use std::fmt::Write;

fn bytes(s: &str) -> Vec<u8> {
    assert!(
        s.is_ascii() && s.len().is_multiple_of(2),
        "invalid hex input"
    );
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("invalid byte"))
        .collect()
}

// Mapping cases provide an action name for the Rust constructor, and a
// separate wire fixture used exclusively by the original C# packet builder.
// OpenSynapse declares mapping transaction 0x1f before transport rewriting.
fn binding(args: &[String]) -> Result<[u8; 91], String> {
    let slot = args[1].parse().expect("slot");
    let device = match args[2].as_str() {
        "mouse" => Device::Mouse,
        "keyboard" => Device::Keyboard,
        _ => panic!("invalid target"),
    };
    let t = Target {
        device,
        id: args[3].parse().expect("id"),
        shifted: args[4] == "1",
    };
    let name = |label: &str| {
        ACTIONS
            .iter()
            .find(|row| row.0 == label)
            .expect("missing action")
            .1
    };
    let action = match args[5].as_str() {
        "read" => return request_read(t, slot, 0x1f),
        "hs" => name("Hypershift"),
        "off" => name("Désactivé"),
        "back" => name("Précédent (souris)"),
        "next" => name("Suivant (souris)"),
        "left" => name("Défilement gauche"),
        "double" => name("Double clic"),
        "dpi" => name("Palier DPI +"),
        "cycle" => name("Cycle DPI −"),
        "clutch" => Action::dpi_clutch(800, 1250)?,
        "profile" => name("Cycle profil +"),
        "slot5" => Action::profile(5)?,
        "copy" => name("Ctrl+C"),
        "shift-a" => name("A").modifiers(2)?,
        "turbo-key" => name("Z").turbo(7)?,
        "turbo-button" => name("Clic molette").turbo(3)?,
        "mute" => name("Muet"),
        "play" => name("Lecture / pause"),
        key => name(key),
    };
    request_write(t, slot, 0x1f, action)
}

fn evaluate(args: &[String]) -> Result<Vec<u8>, String> {
    let packet = match args[0].as_str() {
        "map" => binding(args)?,
        "report" => {
            let raw = bytes(&args[1]);
            report(raw[0], raw[1], raw[2], raw[3], &raw[4..])?
        }
        "battery" => return Ok((0..=255).map(battery_percent).collect()),
        "dpi" => {
            let data = encode_dpi(args[2].parse().expect("DPI"))?;
            report(args[1].parse().expect("tx"), 7, 4, 5, &data)?
        }
        "poll" => {
            let rate = encode_polling(args[2].parse().expect("Hz"))?;
            report(args[1].parse().expect("tx"), 1, 0, 5, &[rate])?
        }
        "effect" => {
            let pid = match args[2].as_str() {
                "mouse" => 0x007c,
                "keyboard" => 0x0292,
                "wireless" => 0x0290,
                _ => panic!("invalid device"),
            };
            let effect = match args[3].as_str() {
                "Static" => Effect::Static,
                "Off" => Effect::Off,
                "Spectrum" => Effect::Spectrum,
                "BreathingSingle" => Effect::Breathing,
                "Reactive" => Effect::Reactive(args[5].parse().expect("speed")),
                "Wave" if args[6] == "1" => Effect::WaveRight,
                "Wave" if args[6] == "2" => Effect::WaveLeft,
                "StarlightDual" => Effect::Starlight {
                    speed: args[5].parse().expect("speed"),
                    secondary: bytes(&args[7]).try_into().expect("secondary RGB"),
                },
                _ => panic!("invalid effect"),
            };
            let rgb = bytes(&args[4]).try_into().expect("RGB");
            let data = effect_args_for_pid(pid, effect, rgb)?;
            report(args[1].parse().expect("tx"), data.len() as u8, 15, 2, &data)?
        }
        _ => panic!("unknown test operation"),
    };
    Ok(packet.to_vec())
}

fn main() {
    match evaluate(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(bytes) => {
            let mut hex = String::with_capacity(bytes.len() * 2);
            for byte in bytes {
                write!(hex, "{byte:02X}").unwrap();
            }
            println!("{hex}");
        }
        Err(_) => println!("REJECT"),
    }
}

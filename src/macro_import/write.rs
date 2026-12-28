//! Write a single portable Synapse 4 macro, with no global trigger.
use super::{Rule, keys};
use crate::{program, shortcuts, transfer};
use windows_sys::{Win32::System::Com::CoCreateGuid, core::GUID};

fn new_guid() -> Result<String, String> {
    let mut id = GUID::default();
    // SAFETY: the OS writes one GUID to the supplied initialized buffer.
    if unsafe { CoCreateGuid(&mut id) } < 0 {
        return Err("Création du GUID impossible.".into());
    }
    let d = id.data4;
    Ok(format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        id.data1, id.data2, id.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
    ))
}

pub fn export_xml(rule: &Rule, rules: &[Rule]) -> Result<bool, String> {
    let rule = transfer::portable_macro(rule, rules)?;
    let xml = render(&rule, &new_guid()?)?;
    // Check the completed document before offering a save path.
    let parsed = super::parse(xml.as_bytes())?;
    shortcuts::validate(&[parsed])?;
    transfer::save_xml(&xml)
}

fn escaped(s: &str) -> Result<String, String> {
    if s.chars()
        .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
    {
        return Err("Caractère non représentable en XML.".into());
    }
    Ok(s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;"))
}
fn seconds(ms: u32) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

#[derive(Default)]
struct Writer {
    data: String,
    index: u32,
    loops: Vec<(u32, u8)>,
    relative: bool,
}

impl Writer {
    fn id(&mut self) -> u32 {
        self.index += 1;
        self.index
    }
    fn event(&mut self, typ: u8, data: String) {
        self.data.push_str(&format!(
            "<MacroEvent><Type>{typ}</Type>{data}<selected>false</selected></MacroEvent>\n"
        ));
    }
    fn wait(&mut self, ms: u32) {
        self.event(0, format!("<Number>{}</Number>", seconds(ms)));
    }
    fn loop_event(&mut self, count: Option<u8>) -> Result<(), String> {
        let (id, times, state) = if let Some(times) = count {
            let id = self.id();
            self.loops.push((id, times));
            (id, times, 0)
        } else {
            let (id, times) = self.loops.pop().ok_or("Fin de boucle isolée.")?;
            (id, times, 1)
        };
        self.event(6,format!("<Id>{id}</Id><Number>{times}</Number><LoopEvent><State>{state}</State></LoopEvent><flag>{state}</flag><isPairing>false</isPairing>"));
        Ok(())
    }
    fn key(&mut self, id: u32, vk: u16, up: bool) -> Result<(), String> {
        keys::key(vk)?;
        let scan = keys::scan(vk)
            .ok_or_else(|| format!("Code physique indisponible pour la touche {vk}."))?;
        let extended = u8::from(keys::extended(vk));
        let state = 2 * extended + u8::from(up);
        let flag = extended + 128 * u8::from(up);
        self.event(1,format!("<Id>{id}</Id><KeyEvent><Makecode>{vk}</Makecode><State>{state}</State></KeyEvent><flag>{flag}</flag><isPairing>false</isPairing><ScanCode>{scan}</ScanCode>"));
        Ok(())
    }
    fn mouse(&mut self, id: u32, button: usize, state: u8) {
        self.event(2,format!("<Id>{id}</Id><MouseEvent><MouseButton>{button}</MouseButton><State>{state}</State></MouseEvent><isPairing>false</isPairing>"));
    }
    fn term(&mut self, s: &str) -> Result<(), String> {
        if let Some(count) = s.strip_prefix("Boucle ") {
            return self.loop_event(Some(
                count.parse().map_err(|_| "Nombre de passages incorrect.")?,
            ));
        }
        if s == "Fin boucle" {
            return self.loop_event(None);
        }
        if let Some(ms) = shortcuts::delay(s) {
            self.wait(ms);
            return Ok(());
        }
        if let Some(value) = s.strip_prefix("Texte ") {
            self.event(
                4,
                format!("<Text>{}</Text>", escaped(&program::decode(value)?)?),
            );
            return Ok(());
        }
        if let Some(motion) = s.strip_prefix("Déplacer ") {
            let mut values = motion.split_whitespace();
            let x = values
                .next()
                .and_then(|v| v.parse::<i32>().ok())
                .ok_or("Abscisse relative invalide.")?;
            let y = values
                .next()
                .and_then(|v| v.parse::<i32>().ok())
                .ok_or("Ordonnée relative invalide.")?;
            if values.next().is_some() {
                return Err("Déplacement XML invalide.".into());
            }
            let id = self.id();
            self.relative = true;
            self.event(3,format!("<Id>{id}</Id><Number>0</Number><MouseEvent><Buffer><x>{x}</x><y>{y}</y><time>0</time></Buffer></MouseEvent>"));
            return Ok(());
        }
        if s.starts_with("Aléatoire ") {
            // Synapse 4.0.896 can produce min/max but reimports Number as
            // a scalar. Refuse rather than convert a random delay to zero.
            return Err("Synapse 4 réimporte uniquement les délais fixes. Utilise le format JSON pour les délais aléatoires.".into());
        }
        let (hold, action) = if let Some(pair) = s.strip_prefix("Maintien ") {
            let (ms, name) = pair.split_once(' ').ok_or("Maintien incomplet.")?;
            (
                Some(ms.parse::<u32>().map_err(|_| "Durée incorrecte.")?),
                name.trim(),
            )
        } else {
            (None, s)
        };
        if let Some(mouse) = keys::MOUSE
            .iter()
            .position(|name| name.eq_ignore_ascii_case(action))
        {
            let id = self.id();
            self.mouse(id, mouse, 0);
            if let Some(ms) = hold {
                if mouse >= 5 {
                    return Err("Impossible de maintenir un défilement ou un double clic.".into());
                }
                self.wait(ms);
            }
            if mouse < 5 {
                self.mouse(id, mouse, 1);
            }
            return Ok(());
        }
        let chord = shortcuts::chord_codes(action)
            .map_err(|_| "Cette action ne peut pas être exportée en XML Synapse.".to_owned())?;
        let mut pressed = Vec::new();
        for vk in chord {
            let id = self.id();
            self.key(id, vk, false)?;
            pressed.push((id, vk));
        }
        if let Some(ms) = hold {
            self.wait(ms);
        }
        for (id, vk) in pressed.into_iter().rev() {
            self.key(id, vk, true)?;
        }
        Ok(())
    }
}

pub(super) fn render(rule: &Rule, guid: &str) -> Result<String, String> {
    let (body, repeats) = shortcuts::split_repeat(&rule.sequence);
    let mut writer = Writer::default();
    if repeats > 1 {
        writer.loop_event(Some(repeats))?;
    }
    for (i, s) in body.split(',').map(str::trim).enumerate() {
        writer
            .term(s)
            .map_err(|e| format!("Étape {} · {e}", i + 1))?;
    }
    if repeats > 1 {
        writer.loop_event(None)?;
    }
    if !writer.loops.is_empty() {
        return Err("Boucle incomplète.".into());
    }
    let (mode, profile) = if writer.relative {
        ("relative", 3)
    } else {
        ("none", 0)
    };
    let name = escaped(&rule.name)?;
    let events = writer.data;
    Ok(format!(
        "<Macro>\n<Name>{name}</Name>\n<MacroEvents>\n<MacroEvent><Type>actionBar</Type><recordProfile><mmtSetting>{profile}</mmtSetting></recordProfile><selected>false</selected></MacroEvent>\n{events}</MacroEvents>\n<DelaySetting>0</DelaySetting><Guid>{guid}</Guid><Version>4</Version><MouseMoveType>{mode}</MouseMoveType>\n</Macro>"
    ))
}

//! Parse inert XML data. No path, URL, command, device change or executable is
//! interpreted. Only complete actions are emitted into a temporary sequence.
use super::{Rule, keys};
use crate::{program, shortcuts::MAX_STEPS};
use roxmltree::{Document, Node, ParsingOptions};

type Result<T> = std::result::Result<T, String>;

fn child<'a, 'b>(node: Node<'a, 'b>, name: &str) -> Result<Node<'a, 'b>> {
    node.children()
        .find(|c| c.has_tag_name(name))
        .ok_or_else(|| format!("{name} absent."))
}
fn value<'a>(node: Node<'a, '_>, field: &str) -> Option<&'a str> {
    child(node, field)
        .ok()
        .map(|n| n.text().unwrap_or("").trim())
}
fn required<'a>(node: Node<'a, '_>, field: &str) -> Result<&'a str> {
    value(node, field).ok_or_else(|| format!("{field} absent."))
}

// Each supported event has its own allowlist. Reject ambiguous duplicate fields
// and nested data in fields that should be scalar, including ignored metadata.
fn fields(node: Node<'_, '_>, names: &[&str], nested: &[&str]) -> Result<()> {
    let mut seen = Vec::new();
    for element in node.children().filter(Node::is_element) {
        let name = element.tag_name().name();
        if (!names.contains(&name) && !nested.contains(&name)) || seen.contains(&name) {
            let short: String = name.chars().take(36).collect();
            return Err(format!("Champ XML inconnu ou répété « {short} »."));
        }
        seen.push(name);
        if (!nested.contains(&name) && element.first_element_child().is_some())
            || (element.first_element_child().is_none()
                && element.children().filter(Node::is_text).count() > 1)
        {
            return Err("Champ XML complexe incompatible.".into());
        }
    }
    Ok(())
}
fn decimal(s: &str) -> Result<u16> {
    if !s.bytes().all(|c| c.is_ascii_digit()) {
        return Err("Entier décimal attendu.".into());
    }
    s.parse()
        .map_err(|_| "Nombre manquant ou hors limites.".into())
}
fn seconds(s: &str) -> Result<u16> {
    let (whole, digits) = s.split_once('.').unwrap_or((s, ""));
    let whole = if whole.is_empty() && !digits.is_empty() {
        0
    } else {
        decimal(whole)?
    };
    let digits = digits.trim_end_matches('0');
    if digits.len() > 3 {
        return Err("Précision inférieure à une milliseconde.".into());
    }
    let fraction = if digits.is_empty() {
        0
    } else {
        decimal(digits)? * 10_u16.pow(3 - digits.len() as u32)
    };
    whole
        .checked_mul(1000)
        .and_then(|ms| ms.checked_add(fraction))
        .filter(|&ms| ms <= 60000)
        .ok_or_else(|| "Délai supérieur à 60 secondes.".into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Input {
    Key(u16),
    Mouse(u16),
}
#[derive(Default)]
struct Sequence {
    modifiers: Vec<(u16, bool)>,
    pressed: Option<(Input, String, u16)>,
    pulse: Option<u16>,
    loops: Vec<(u16, usize)>,
    steps: Vec<String>,
    relative: bool,
}

impl Sequence {
    fn append(&mut self, step: String) -> Result<()> {
        if self.steps.len() >= MAX_STEPS + 2 {
            return Err("Séquence trop longue.".into());
        }
        self.steps.push(step);
        Ok(())
    }
    fn idle(&self) -> Result<()> {
        if self.pressed.is_some() || !self.modifiers.is_empty() {
            return Err("Actions simultanées non représentables.".into());
        }
        Ok(())
    }
    fn wait(&mut self, ms: u16) -> Result<()> {
        if !(1..=60000).contains(&ms) {
            return Err("Délai attendu de 1 à 60 000 ms.".into());
        }
        if let Some((_, _, held)) = &mut self.pressed {
            *held = held
                .checked_add(ms)
                .filter(|v| *v <= 60000)
                .ok_or("Maintien supérieur à 60 secondes.")?;
            Ok(())
        } else {
            self.append(format!("{ms} ms"))
        }
    }
    fn duration(&mut self, e: Node<'_, '_>, modern: bool) -> Result<()> {
        if let Ok(number) = child(e, "Number") {
            if child(e, "Delay").is_ok() {
                return Err("Deux durées pour un seul délai.".into());
            }
            if number.first_element_child().is_some() {
                self.idle()?;
                fields(number, &["min", "max"], &[])?;
                let low = seconds(required(number, "min")?)?;
                let high = seconds(required(number, "max")?)?;
                if low == 0 || low > high {
                    return Err("Plage aléatoire incorrecte.".into());
                }
                return self.append(format!("Aléatoire {low} {high}"));
            }
            return self.wait(seconds(required(e, "Number")?)?);
        }
        let delay = child(e, "Delay")?;
        if delay.first_element_child().is_some() {
            fields(delay, &["delay"], &[])?;
            self.wait(seconds(required(delay, "delay")?)?)
        } else if !modern {
            self.wait(decimal(required(e, "Delay")?)?)
        } else {
            Err("Délai Synapse 4 sans Number.".into())
        }
    }
    fn button(&mut self, input: Input, state: Option<bool>) -> Result<()> {
        if state == Some(true) {
            let (pending, name, ms) = self.pressed.take().ok_or("Relâchement sans appui.")?;
            if pending != input {
                return Err("Ordre de relâchement incompatible.".into());
            }
            return self.append(if ms > 0 {
                format!("Maintien {ms} {name}")
            } else {
                name
            });
        }
        if self.pressed.is_some() {
            return Err("Plusieurs actions enfoncées simultanément.".into());
        }
        let mut name = String::new();
        match input {
            Input::Mouse(button) => {
                self.idle()?;
                name.push_str(keys::MOUSE[usize::from(button)]);
            }
            Input::Key(vk) => {
                for (modifier, used) in &mut self.modifiers {
                    *used = true;
                    name.push_str(&keys::key(*modifier)?);
                    name.push('+');
                }
                name.push_str(&keys::key(vk)?);
            }
        }
        if state.is_none() {
            self.append(name)
        } else {
            self.pressed = Some((input, name, 0));
            Ok(())
        }
    }
    fn keyboard(&mut self, e: Node<'_, '_>, modern: bool) -> Result<()> {
        let k = child(e, "KeyEvent")?;
        fields(k, &["Makecode", "State", "Type", "IsExtended"], &[])?;
        if !matches!(
            value(k, "Type"),
            None | Some("Alphanumeric" | "Modifiers" | "Navigation" | "Numpad" | "Function")
        ) {
            return Err("Type de touche inconnu.".into());
        }
        let code = decimal(required(k, "Makecode")?)?;
        let extended = match value(k, "IsExtended") {
            None | Some("false" | "0") => false,
            Some("true" | "1") => true,
            _ => return Err("IsExtended invalide.".into()),
        };
        let vk = if modern {
            code
        } else if extended {
            match code {
                28 => 13,
                29 => 17,
                53 => 111,
                56 => 18,
                71 => 36,
                72 => 38,
                73 => 33,
                75 => 37,
                77 => 39,
                79 => 35,
                80 => 40,
                81 => 34,
                82 => 45,
                83 => 46,
                _ if let Some((vk, _, _)) = crate::shortcuts::azerty::BROWSER
                    .iter()
                    .find(|b| b.2 == code) =>
                {
                    *vk
                }
                _ => return Err("Touche étendue non reconnue.".into()),
            }
        } else {
            keys::azerty(code)?
        };
        if let Some(scan) = value(e, "ScanCode").filter(|s| !s.is_empty())
            && !keys::matches_scan(vk, decimal(scan)?)
        {
            return Err("ScanCode et Makecode contradictoires.".into());
        }
        let state = match value(k, "State") {
            Some("0") => Some(false),
            Some("1") => Some(true),
            Some("2") if keys::extended(vk) => Some(false),
            Some("3") if keys::extended(vk) => Some(true),
            None | Some("") if !modern => Some(false),
            Some("") => None,
            _ => return Err("État de touche inconnu ou manquant.".into()),
        };
        // Raw Win32 flags or the compact state flag used in older exports.
        if let Some(flag) = value(e, "flag").filter(|s| !s.is_empty()) {
            let flag = decimal(flag)?;
            let valid = match state {
                Some(false) => {
                    matches!(flag, 0 | 32) || (keys::extended(vk) && matches!(flag, 1 | 2 | 33))
                }
                Some(true) => {
                    matches!(flag, 1 | 128 | 160)
                        || (keys::extended(vk) && matches!(flag, 3 | 129 | 161))
                }
                None => flag == 0,
            };
            if !valid {
                return Err("Indicateur de touche incohérent.".into());
            }
        }
        if (16..=18).contains(&vk) {
            if self.pressed.is_some() {
                return Err("Modificateur modifié pendant une frappe.".into());
            }
            match state {
                Some(false) if !self.modifiers.iter().any(|(key, _)| *key == vk) => {
                    self.modifiers.push((vk, false))
                }
                Some(true) if self.modifiers.pop() == Some((vk, true)) => {}
                _ => return Err("Modificateur isolé ou mal relâché.".into()),
            }
            return Ok(());
        }
        self.button(Input::Key(vk), state)
    }
    fn mouse(&mut self, e: Node<'_, '_>, modern: bool) -> Result<()> {
        let node = child(e, "MouseEvent")?;
        fields(node, &["MouseButton", "State"], &[])?;
        let button = decimal(required(node, "MouseButton")?)?;
        let button = if modern && button <= 9 {
            button
        } else if !modern {
            match button {
                1..=5 => button - 1,
                6 => 8,
                7 => 9,
                8 => 6,
                9 => 7,
                _ => return Err("Bouton Synapse 3 inconnu.".into()),
            }
        } else {
            return Err("Bouton Synapse 4 inconnu.".into());
        };
        let state = match value(node, "State") {
            Some("0") => Some(false),
            Some("1") => Some(true),
            None | Some("") if !modern && button < 5 => Some(false),
            None | Some("") => None,
            _ => return Err("État souris invalide.".into()),
        };
        if button < 5 {
            return self.button(Input::Mouse(button), state);
        }
        self.idle()?;
        // Wheel ticks and double clicks are single actions. Some exporters
        // additionally emit a matching key-up marker that does not repeat it.
        if state == Some(true) {
            if self.pulse.take() != Some(button) {
                return Err("Relâchement souris isolé.".into());
            }
            return Ok(());
        }
        self.pulse = Some(button);
        self.append(keys::MOUSE[usize::from(button)].to_owned())
    }
    fn movement(&mut self, e: Node<'_, '_>, modern: bool) -> Result<()> {
        self.idle()?;
        let (outer, field, x, y, t) = if modern {
            ("MouseEvent", "Buffer", "x", "y", "time")
        } else {
            ("MouseMovement", "MouseMovementEvent", "X", "Y", "Delay")
        };
        let group = child(e, outer)?;
        let mut elapsed = 0u32;
        let mut any = false;
        for point in group.children().filter(Node::is_element) {
            if !point.has_tag_name(field) {
                return Err("Échantillon de souris inconnu.".into());
            }
            fields(
                point,
                if modern {
                    &["x", "y", "time"]
                } else {
                    &["X", "Y", "Delay", "Type"]
                },
                &[],
            )?;
            if (modern && !self.relative) || (!modern && value(point, "Type") != Some("3")) {
                return Err(
                    "Seuls les déplacements de souris relatifs sont pris en charge.".into(),
                );
            }
            let coordinate = |name| {
                required(point, name)?
                    .parse::<i32>()
                    .map_err(|_| "Coordonnée relative invalide.".to_owned())
            };
            let (dx, dy) = (coordinate(x)?, coordinate(y)?);
            let delay = decimal(value(point, t).unwrap_or("0"))?;
            if dx != 0 || dy != 0 {
                self.append(format!("Déplacer {dx} {dy}"))?;
            }
            if delay > 0 {
                self.wait(delay)?;
                elapsed += u32::from(delay);
            }
            any |= dx != 0 || dy != 0 || delay > 0;
        }
        if !any {
            return Err("Déplacement vide.".into());
        }
        if let Some(total) = value(e, "Number")
            && u32::from(seconds(total)?) != elapsed
        {
            return Err("Durée du déplacement incohérente.".into());
        }
        Ok(())
    }

    fn text(&mut self, e: Node<'_, '_>, modern: bool) -> Result<()> {
        self.idle()?;
        let mut t = child(e, "Text")?;
        if !modern && t.first_element_child().is_some() {
            fields(t, &["Text"], &[])?;
            t = child(t, "Text")?;
        }
        if t.first_element_child().is_some() || t.children().filter(Node::is_text).count() != 1 {
            return Err("Texte vide ou complexe.".into());
        }
        let text = t.text().unwrap_or("");
        if text.is_empty() || text.chars().any(char::is_control) {
            return Err("Texte vide ou avec caractères de contrôle.".into());
        }
        self.append(format!("Texte {}", program::encode(text)))
    }
    fn block(&mut self, e: Node<'_, '_>, modern: bool) -> Result<()> {
        self.idle()?;
        let (state, count) = if modern {
            let item = child(e, "LoopEvent")?;
            fields(item, &["State"], &[])?;
            (required(item, "State")?, value(e, "Number"))
        } else {
            let item = child(e, "Loop")?;
            fields(item, &["Type", "Count"], &[])?;
            (value(item, "Type").unwrap_or("0"), value(item, "Count"))
        };
        match state {
            "0" => {
                let count = decimal(count.ok_or("Nombre de passages absent.")?)?;
                if !(1..=99).contains(&count) || self.loops.len() >= 12 {
                    return Err("Nombre de passages ou de boucles imbriquées hors limites.".into());
                }
                self.loops.push((count, self.steps.len()));
                self.append(format!("Boucle {count}"))
            }
            "1" => {
                let (expected, begin) = self.loops.pop().ok_or("Fin de boucle isolée.")?;
                if self.steps.len() == begin + 1 {
                    return Err("Boucle vide.".into());
                }
                if let Some(n) = count.filter(|s| !s.is_empty())
                    && decimal(n)? != expected
                {
                    return Err("Compteurs de boucle contradictoires.".into());
                }
                self.append("Fin boucle".into())
            }
            _ => Err("État de boucle invalide.".into()),
        }
    }
    fn push(&mut self, e: Node<'_, '_>, modern: bool) -> Result<()> {
        let kind = required(e, "Type")?;
        let nested: &[&str] = match kind {
            "0" => &["Number", "Delay"],
            "1" => &["KeyEvent"],
            "2" => &["MouseEvent"],
            "3" if modern => &["MouseEvent"],
            "3" => &["MouseMovement"],
            "4" => &["Text"],
            "6" if modern => &["LoopEvent"],
            "6" => &["Loop"],
            "5" | "10" => return Err("Commandes et lancements externes interdits.".into()),
            "7" => return Err("Référence externe. Développe la macro liée avant l’import.".into()),
            _ => return Err("Type d’événement non pris en charge.".into()),
        };
        let mut names = vec!["Type", "Id", "selected", "isPairing", "flag"];
        if kind != "0" {
            names.push("Delay");
        }
        if kind == "1" {
            names.push("ScanCode");
        }
        if modern && matches!(kind, "3" | "6") {
            names.push("Number");
        }
        fields(e, &names, nested)?;
        if kind != "2" {
            self.pulse = None;
        }
        if kind != "0"
            && let Some(s) = value(e, "Delay")
        {
            let ms = decimal(s)?;
            if ms > 0 {
                self.wait(ms)?;
            }
        }
        match kind {
            "0" => self.duration(e, modern),
            "1" => self.keyboard(e, modern),
            "2" => self.mouse(e, modern),
            "3" => self.movement(e, modern),
            "4" => self.text(e, modern),
            "6" => self.block(e, modern),
            _ => unreachable!(),
        }
    }
    fn finish(self) -> Result<String> {
        self.idle()?;
        if self.steps.is_empty() || !self.loops.is_empty() || !self.modifiers.is_empty() {
            return Err("Macro vide ou incomplète.".into());
        }
        // A single enclosing loop is the portable representation of ×N.
        // Inner loops remain editable. Never split inside a loop.
        if let Some(count) = self.steps[0].strip_prefix("Boucle ") {
            let mut depth = 0;
            for (i, s) in self.steps.iter().enumerate() {
                if s.starts_with("Boucle ") {
                    depth += 1;
                }
                if s == "Fin boucle" {
                    depth -= 1;
                }
                if depth == 0 {
                    if i == self.steps.len() - 1 {
                        return Ok(format!("{} ×{count}", self.steps[1..i].join(", ")));
                    }
                    break;
                }
            }
        }
        if self.steps.len() > MAX_STEPS {
            return Err("Séquence trop longue.".into());
        }
        if !self.steps.iter().any(|s| s == "Fin boucle") {
            // Preserve the legacy compact form for recorded literal repeats.
            let len = self.steps.len();
            for n in (2..=99).rev() {
                if len.is_multiple_of(n) {
                    let unit = &self.steps[..len / n];
                    if self.steps.chunks(unit.len()).all(|part| part == unit) {
                        return Ok(format!("{} ×{n}", unit.join(", ")));
                    }
                }
            }
        }
        Ok(self.steps.join(", "))
    }
}

pub(super) fn parse(bytes: &[u8]) -> Result<Rule> {
    if bytes.len() as u64 > crate::transfer::LIMIT {
        return Err("XML supérieur à 8 Mio.".into());
    }
    let xml = std::str::from_utf8(bytes).map_err(|_| "Un export XML UTF-8 est requis.")?;
    let doc = Document::parse_with_options(
        xml.trim_start_matches('\u{feff}'),
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 150_000,
            ..Default::default()
        },
    )
    .map_err(|_| "XML invalide, trop volumineux ou contenant une DTD.")?;
    let root = doc.root_element();
    if !root.has_tag_name("Macro")
        || doc.descendants().any(|n| {
            n.is_pi()
                || (n.is_element()
                    && (n.attributes().next().is_some()
                        || n.tag_name().namespace().is_some()
                        || n.first_element_child().is_some()
                            && n.children()
                                .any(|c| c.is_text() && !c.text().unwrap_or("").trim().is_empty())))
        })
    {
        return Err("Choisis un XML avec une seule macro Synapse.".into());
    }
    fields(
        root,
        &[
            "Name",
            "Guid",
            "FolderGuid",
            "IsFolder",
            "Version",
            "DelaySetting",
            "MouseMoveType",
        ],
        &["MacroEvents"],
    )?;
    if !matches!(value(root, "IsFolder"), None | Some("false" | "0"))
        || !matches!(value(root, "DelaySetting"), None | Some("" | "0"))
    {
        return Err("Dossier ou réglage de délai incompatible.".into());
    }
    let events = child(root, "MacroEvents")?;
    let modern = match value(root, "Version") {
        Some("4") => true,
        Some("3") => false,
        None if events.descendants().any(|n| n.has_tag_name("ScanCode"))
            || events
                .first_element_child()
                .is_some_and(|e| value(e, "Type") == Some("actionBar")) =>
        {
            true
        }
        None if value(root, "IsFolder").is_some() || value(root, "FolderGuid").is_some() => false,
        _ => {
            return Err(
                "Version XML ambiguë. Utilise un export original de Synapse 3 ou 4.".into(),
            );
        }
    };
    let mut sequence = Sequence::default();
    let mode = value(root, "MouseMoveType").filter(|s| !s.is_empty());
    sequence.relative = match mode {
        Some("relative") => true,
        None | Some("none") => false,
        _ => return Err("Déplacement absolu ou lié à une fenêtre incompatible.".into()),
    };
    for (i, e) in events.children().filter(Node::is_element).enumerate() {
        if !e.has_tag_name("MacroEvent") {
            return Err("Élément autre que MacroEvent.".into());
        }
        if i == 0 && modern && value(e, "Type") == Some("actionBar") {
            fields(e, &["Type", "selected"], &["recordProfile"])?;
            if let Ok(p) = child(e, "recordProfile") {
                fields(p, &["mmtSetting"], &[])?;
                if let Some(mmt) = value(p, "mmtSetting").filter(|s| !s.is_empty()) {
                    if !matches!(mmt, "0" | "3")
                        || (mode.is_some() && sequence.relative != (mmt == "3"))
                    {
                        return Err("Mode de souris incompatible ou ambigu.".into());
                    }
                    sequence.relative = mmt == "3";
                }
            }
            continue;
        }
        sequence
            .push(e, modern)
            .map_err(|why| format!("Événement {} · {why}", i + 1))?;
    }
    Ok(Rule {
        name: required(root, "Name")?.into(),
        trigger: String::new(),
        sequence: sequence.finish()?,
    })
}

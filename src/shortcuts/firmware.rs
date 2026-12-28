//! Physical HID usages for an ISO French keyboard. Only use lossless
//! translations and reject whole sequences when a step needs Windows.
use super::*;
use rustsynapse::hardware::onboard::firmware::{self, Step as Wire};

fn usage(key: u16) -> Result<u8, String> {
    Ok(match key {
        VK_A => 20,
        VK_Q => 4,
        VK_W => 29,
        VK_Z => 26,
        VK_M => 51,
        _ if (VK_A..=VK_Z).contains(&key) => (key - VK_A) as u8 + 4,
        VK_1..=VK_9 => (key - VK_1) as u8 + 30,
        VK_0 => 39,
        VK_F1..=VK_F12 => (key - VK_F1) as u8 + 58,
        VK_F13..=VK_F24 => (key - VK_F13) as u8 + 104,
        VK_NUMPAD1..=VK_NUMPAD9 => (key - VK_NUMPAD1) as u8 + 89,
        VK_NUMPAD0 => 98,
        VK_DECIMAL => 99,
        VK_DIVIDE => 84,
        VK_MULTIPLY => 85,
        VK_SUBTRACT => 86,
        VK_ADD => 87,
        VK_CONTROL => 224,
        VK_SHIFT => 225,
        VK_MENU => 226,
        VK_SPACE => 44,
        VK_TAB => 43,
        VK_RETURN => 40,
        VK_BACK => 42,
        VK_ESCAPE => 41,
        VK_RIGHT => 79,
        VK_LEFT => 80,
        VK_DOWN => 81,
        VK_UP => 82,
        VK_INSERT => 73,
        VK_HOME => 74,
        VK_PRIOR => 75,
        VK_DELETE => 76,
        VK_END => 77,
        VK_NEXT => 78,
        VK_OEM_7 => 53,
        VK_OEM_4 => 45,
        VK_OEM_PLUS => 46,
        VK_OEM_6 => 47,
        VK_OEM_1 => 48,
        VK_OEM_3 => 52,
        VK_OEM_5 => 50,
        VK_OEM_102 => 100,
        VK_OEM_COMMA => 16,
        VK_OEM_PERIOD => 54,
        VK_OEM_2 => 55,
        VK_OEM_8 => 56,
        _ => return Err("Cette touche multimédia ou web exige une affectation Windows.".into()),
    })
}

fn press(out: &mut Vec<Wire>, button: Button, delay: Option<u32>) -> Result<(), String> {
    let wait = delay.map(Wire::Delay);
    match button {
        Button::Key(chord) => {
            let keys = codes(chord)
                .into_iter()
                .map(usage)
                .collect::<Result<Vec<_>, _>>()?;
            out.extend(keys.iter().map(|&u| Wire::Key(u, true)));
            out.extend(wait);
            out.extend(keys.iter().rev().map(|&u| Wire::Key(u, false)));
        }
        Button::Mouse(btn) => {
            use MouseAction::*;
            let i = match btn {
                Left => 1,
                Right => 2,
                Middle => 3,
                Back => 4,
                Forward => 5,
                WheelUp | WheelDown => {
                    out.push(Wire::Wheel(if btn == WheelUp { 1 } else { -1 }));
                    return Ok(());
                }
                Double => {
                    out.extend([Wire::Mouse(1, true), Wire::Mouse(1, false), Wire::Delay(40)]);
                    1
                }
                WheelLeft | WheelRight => {
                    return Err("Le défilement horizontal exige Windows.".into());
                }
            };
            out.push(Wire::Mouse(i, true));
            out.extend(wait);
            out.push(Wire::Mouse(i, false));
        }
    }
    Ok(())
}

pub(crate) fn convert(rule: &Rule, rules: &[Rule]) -> Result<Vec<Wire>, String> {
    let mut out = vec![];
    let expanded = crate::program::expand(&rule.sequence, rules)?;
    for (i, step) in sequence(&expanded)?.into_iter().enumerate() {
        match step {
            Step::Press(c) => press(&mut out, Button::Key(c), None)?,
            Step::Hold(ms, b) => press(&mut out, b, Some(ms))?,
            Step::Pause(ms) => out.push(Wire::Delay(ms)),
            Step::Mouse(m) => press(&mut out, Button::Mouse(m), None)?,
            Step::Random(..) | Step::Text(_) | Step::Move(..) | Step::Command(_) => {
                return Err(format!(
                    "Étape {} incompatible. Texte, déplacement, délai aléatoire et lancement nécessitent Windows.",
                    i + 1
                ));
            }
        }
    }
    firmware::encode(&out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn make(sequence: &str) -> Rule {
        Rule {
            name: "Test".into(),
            sequence: sequence.into(),
            trigger: String::new(),
        }
    }
    #[test]
    fn keeps_azerty_holds_chords_and_wheel() {
        use Wire::*;
        assert_eq!(
            convert(
                &make("Maintien 25 Ctrl+A, 30 ms, Molette bas, Bouton 4"),
                &[]
            )
            .unwrap(),
            vec![
                Key(224, true),
                Key(20, true),
                Delay(25),
                Key(20, false),
                Key(224, false),
                Delay(30),
                Wheel(-1),
                Mouse(4, true),
                Mouse(4, false)
            ]
        );
        for (vk, u) in [
            (VK_Q, 4),
            (VK_W, 29),
            (VK_Z, 26),
            (VK_M, 51),
            (VK_OEM_COMMA, 16),
            (VK_F6, 63),
            (VK_F24, 115),
        ] {
            assert_eq!(usage(vk).unwrap(), u);
        }
    }
    #[test]
    fn resolves_nested_rules_but_never_skips_an_unsupported_step() {
        let a = make("Boucle 2, F6, Fin boucle");
        let b = make("Macro Test, 30 ms, Clic gauche");
        assert_eq!(convert(&b, &[a]).unwrap().len(), 7);
        for end in [
            "Texte ok",
            "Aléatoire 5 10",
            "Déplacer 5 20",
            "Volume haut",
            "Molette droite",
        ] {
            assert!(convert(&make(&format!("F6, {end}")), &[]).is_err());
        }
    }
}

//! Explicit imports never activate a key binding, launch a program, or send input.
mod keys;
mod read;
mod write;

use crate::{
    Control,
    shortcuts::{self, Rule},
    transfer,
};
use read::parse;
pub use write::export_xml;

impl Control {
    pub fn import_macro_ui(&mut self, ui: &mut egui::Ui) {
        let locked = self.armed || self.bindings.active() || crate::macros::recording(ui.ctx());
        let index = self.config.rules.len();
        const HELP: &str = concat!(
            "Synapse 3 (AZERTY) ou 4. Touches, clics, molette, délais, maintiens, texte, boucles et déplacements relatifs. ",
            "Les commandes, lancements et actions incompatibles sont refusés."
        );
        let enabled = !locked && index < shortcuts::MAX_RULES;
        let xml = ui
            .add_enabled(enabled, egui::Button::new("Importer une macro XML"))
            .on_hover_text(HELP)
            .clicked();
        let local = ui
            .add_enabled(enabled, egui::Button::new("Importer JSON"))
            .on_hover_text("Une macro RustSynapse sans son raccourci")
            .clicked();
        if xml || local {
            ui.close();
            let path = if xml {
                transfer::pick_xml()
            } else {
                transfer::pick_macro()
            };
            self.notice = Some(match path {
                Ok(None) => return,
                Err(error) => Err(error),
                Ok(Some(path)) => transfer::read_limited(&path)
                    .map_err(|why| format!("Lecture impossible. {why}"))
                    .and_then(|bytes| {
                        if xml {
                            append(&mut self.config.rules, &bytes)
                        } else {
                            append_local(&mut self.config.rules, &bytes)
                        }
                    })
                    .map(|()| {
                        ui.data_mut(|d| d.insert_temp(egui::Id::new("macro_selected"), index));
                        "Macro importée sans raccourci. Vérifie les étapes avant de l’associer."
                            .into()
                    }),
            });
        }
    }
}

fn append(rules: &mut Vec<Rule>, bytes: &[u8]) -> Result<(), String> {
    insert(rules, parse(bytes)?)
}

fn append_local(rules: &mut Vec<Rule>, bytes: &[u8]) -> Result<(), String> {
    let mut rule: Rule = serde_json::from_slice(bytes)
        .map_err(|_| "Choisis une macro au format JSON RustSynapse.")?;
    rule.trigger.clear();
    insert(rules, rule)
}

fn insert(rules: &mut Vec<Rule>, rule: Rule) -> Result<(), String> {
    if rules
        .iter()
        .any(|r| r.name.trim().to_lowercase() == rule.name.trim().to_lowercase())
    {
        return Err("Nom déjà utilisé. Renomme la macro existante avant l’import.".into());
    }
    crate::program::expand(&rule.sequence, rules)?;
    let mut next = rules.clone();
    next.push(rule);
    shortcuts::validate(&next)?;
    *rules = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(vk: u16, state: u8, delay: u16) -> String {
        format!(
            "<MacroEvent><Type>1</Type><Delay>{delay}</Delay><KeyEvent><Makecode>{vk}</Makecode><State>{state}</State></KeyEvent></MacroEvent>"
        )
    }
    fn pair(vk: u16) -> String {
        event(vk, 0, 0) + &event(vk, 1, 0)
    }
    fn xml(events: &str) -> String {
        format!(
            "<Macro><Name>Test</Name><MacroEvents>{events}</MacroEvents><Version>4</Version></Macro>"
        )
    }
    fn import(events: &str) -> Result<Rule, String> {
        let mut rules = Vec::new();
        append(&mut rules, xml(events).as_bytes())?;
        Ok(rules.pop().unwrap())
    }

    fn kind(typ: &str, body: &str) -> String {
        format!("<MacroEvent><Type>{typ}</Type>{body}</MacroEvent>")
    }

    fn mouse(button: u8, state: u8) -> String {
        kind(
            "2",
            &format!(
                "<MouseEvent><State>{state}</State><MouseButton>{button}</MouseButton></MouseEvent>"
            ),
        )
    }

    fn round_trip(rule: &Rule) -> Rule {
        let xml = write::render(rule, "253dd276-f897-4e16-ba89-76b0c487dfed").unwrap();
        let mut rules = Vec::new();
        append(&mut rules, xml.as_bytes()).unwrap();
        rules.pop().unwrap()
    }

    #[test]
    fn import_rejects_empty_sequences_and_calls_to_local_drafts() {
        let mut rules = vec![Rule {
            name: "Vide".into(),
            ..Default::default()
        }];
        for body in ["", " ", "Macro Vide", "Boucle 2, Macro Vide, Fin boucle"] {
            let source = serde_json::to_vec(&Rule {
                name: "Externe".into(),
                sequence: body.into(),
                ..Default::default()
            })
            .unwrap();
            assert!(append_local(&mut rules, &source).is_err());
            assert_eq!(rules.len(), 1);
        }
    }

    #[test]
    fn seven_synapse_4_import_cases_are_portable() {
        let bar = kind("actionBar", "<recordProfile/><selected>false</selected>");
        let a = pair(65);
        let b = pair(66);
        let pause = kind("0", "<Number>0.150</Number>");
        let start = kind(
            "6",
            "<Number>2</Number><LoopEvent><State>0</State></LoopEvent>",
        );
        let end = kind("6", "<LoopEvent><State>1</State></LoopEvent>");
        for (events, expected) in [
            (a.clone(), "A"),
            (
                format!("{a}{}{}", event(66, 0, 150), event(66, 1, 0)),
                "A, 150 ms, B",
            ),
            (format!("{a}{pause}{b}"), "A, 150 ms, B"),
            (event(65, 0, 0) + &event(65, 1, 150), "Maintien 150 A"),
            (mouse(1, 0) + &mouse(1, 1), "Clic droit"),
            (kind("4", "<Text>Exemple</Text>"), "Texte Exemple"),
            (format!("{start}{a}{end}"), "A ×2"),
        ] {
            let xml = format!(
                "<Macro><Name>Test</Name><MacroEvents>{bar}{events}</MacroEvents><DelaySetting>0</DelaySetting><Guid>essai</Guid><Version>4</Version><MouseMoveType>none</MouseMoveType></Macro>"
            );
            let mut rules = vec![];
            append(&mut rules, xml.as_bytes()).unwrap();
            assert_eq!(rules[0].sequence, expected);
            assert_eq!(round_trip(&rules[0]), rules[0]);
        }
    }

    #[test]
    fn xml_round_trip_preserves_special_text_motion_and_nested_blocks() {
        let text = crate::program::encode("  Avant, après ×3 <>&%'\" 🎨 %2C  ");
        for sequence in [
            format!("Texte {text}, Déplacer -12 23, Maintien 150 Ctrl+C"),
            "A, Boucle 2, Clic gauche, Boucle 3, F1, Fin boucle, Fin boucle, Fin ×2".into(),
            "Maintien 30 Clic droit, Clic molette, Bouton 4, Bouton 5, Double clic".into(),
            "Molette haut, Molette bas, Molette gauche, Molette droite".into(),
            "Ctrl+Début, Maj+F4, F24, Num0, Gauche, Muet".into(),
        ] {
            let rule = Rule {
                name: "A & B <C>".into(),
                sequence,
                ..Default::default()
            };
            assert_eq!(round_trip(&rule), rule);
        }
        for (button, label) in [
            (6, "Molette gauche"),
            (7, "Molette droite"),
            (8, "Molette haut"),
            (9, "Molette bas"),
        ] {
            assert_eq!(import(&mouse(button, 0)).unwrap().sequence, label);
        }
    }

    #[test]
    fn xml_round_trip_keeps_french_punctuation_navigation_and_extended_keys() {
        for sequence in [
            "², ), =, ^, $, ù, *, <, Virgule, ;, :, !",
            "Ctrl+Retour, Suppr, Page précédente, Page suivante, Actualiser, Arrêter la page, Recherche web, Favoris, Accueil web",
        ] {
            let rule = Rule {
                name: "AZERTY".into(),
                sequence: sequence.into(),
                ..Default::default()
            };
            assert_eq!(round_trip(&rule), rule);
        }
        let legacy = xml(&(pair(50) + &pair(41) + &pair(86))).replace("<Version>4", "<Version>3");
        assert_eq!(parse(legacy.as_bytes()).unwrap().sequence, "Virgule, ², <");
    }

    #[test]
    fn legacy_loop_text_buttons_and_milliseconds() {
        let events = kind("6", "<Loop><Count>2</Count></Loop>")
            + &mouse(1, 0)
            + &mouse(1, 1)
            + &mouse(6, 0)
            + &kind("0", "<Delay>125</Delay>")
            + &kind("4", "<Text><Text>Un, deux</Text></Text>")
            + &kind("6", "<Loop><Type>1</Type><Count>2</Count></Loop>");
        let xml = xml(&events).replace("<Version>4", "<Version>3");
        let mut rules = vec![];
        append(&mut rules, xml.as_bytes()).unwrap();
        assert_eq!(
            rules[0].sequence,
            "Clic gauche, Molette haut, 125 ms, Texte Un%2C%20deux ×2"
        );
    }

    #[test]
    fn arbitrary_xml_and_unresolved_json_are_rejected_without_partial_append() {
        for bad in [
            kind("5", "<TextCommand>example</TextCommand>"),
            kind(
                "10",
                "<RadioIndex>1</RadioIndex><Content1>example</Content1>",
            ),
            kind("7", "<guid>other</guid>"),
            kind("4", "<Text>Test&#xA;invalid</Text>"),
            kind("6", "<LoopEvent><State>1</State></LoopEvent>"),
            kind(
                "6",
                "<LoopEvent><State>0</State></LoopEvent><Number>200</Number>",
            ),
            kind("0", "<Number>60.001</Number>"),
            kind("0", "<Number>0.0001</Number>"),
            kind("0", "<Number>NaN</Number>"),
            mouse(1, 0) + &mouse(2, 1),
            mouse(11, 0),
        ] {
            assert!(import(&(pair(65) + &bad)).is_err(), "{bad}");
        }
        let mut rules = vec![];
        let data = br#"{"name":"Appel","trigger":"Ctrl+H","sequence":"Macro Base"}"#;
        assert!(append_local(&mut rules, data).is_err());
        assert!(rules.is_empty());
        append_local(
            &mut rules,
            br#"{"name":"Base","trigger":"","sequence":"Ctrl+C"}"#,
        )
        .unwrap();
        append_local(&mut rules, data).unwrap();
        let portable = transfer::portable_macro(&rules[1], &rules).unwrap();
        assert_eq!(portable.sequence, "Ctrl+C");
        assert!(portable.trigger.is_empty());
    }
    #[test]
    fn random_ranges_import_without_converting_them_to_a_constant() {
        let delay = kind("0", "<Number><min>0.025</min><max>0.300</max></Number>");
        let rule = import(&(pair(65) + &delay + &pair(66))).unwrap();
        assert_eq!(rule.sequence, "A, Aléatoire 25 300, B");
        assert!(write::render(&rule, "test").is_err());
    }

    #[test]
    fn legacy_azerty_uses_physical_keys_and_implicit_down() {
        let legacy = xml(&(pair(16) + &pair(30) + &pair(17) + &pair(44)))
            .replace(
                "<Version>4</Version>",
                "<IsFolder>false</IsFolder><FolderGuid/>",
            )
            .replace("<State>0</State>", "")
            .replace(
                "<Macro>",
                r#"<Macro xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">"#,
            );
        let mut rules = Vec::new();
        append(&mut rules, legacy.as_bytes()).unwrap();
        assert_eq!(rules[0].sequence, "A, Q, Z, W");
        assert!(rules[0].trigger.is_empty());
    }

    #[test]
    fn local_json_drops_hotkeys_and_validates_mouse_actions_before_insertion() {
        let mut rules = Vec::new();
        let data = br#"{"name":"Roue","trigger":"Ctrl+Z","sequence":"Molette haut, 120 ms, F3"}"#;
        append_local(&mut rules, data).unwrap();
        assert_eq!(rules[0].trigger, "");
        assert!(append_local(&mut rules, data).is_err());
        assert!(
            append_local(
                &mut rules,
                br#"{"name":"X","trigger":"","sequence":"Invalid"}"#
            )
            .is_err()
        );
        assert_eq!(rules.len(), 1);
    }

    #[test]
    fn modern_keyboard_preserves_chords_delays_and_repetition() {
        let chord =
            event(17, 0, 0) + &pair(67) + &event(17, 1, 0) + &event(32, 0, 150) + &event(32, 1, 0);
        let rule = import(&chord.repeat(3)).unwrap();
        assert_eq!(rule.sequence, "Ctrl+C, 150 ms, Espace ×3");
        assert!(rule.trigger.is_empty());
        let marked = pair(112).replace(
            "</MacroEvent>",
            "<ScanCode>59</ScanCode><selected>false</selected></MacroEvent>",
        );
        assert_eq!(import(&marked).unwrap().sequence, "F1");
        assert!(import(&marked.replace("59", "60")).is_err());
    }

    #[test]
    fn rejects_incompatible_holds_keys_and_actions() {
        for content in [
            event(65, 0, 0),
            event(65, 1, 0),
            event(65, 2, 0),
            pair(16),
            pair(91),
            event(65, 0, 0) + &pair(66) + &event(65, 1, 0),
            event(18, 0, 0) + &pair(115) + &event(18, 1, 0),
            pair(65) + "<MacroEvent><Type>2</Type><MouseEvent/></MacroEvent>",
            pair(65) + "<MacroEvent><Type>1</Type><Loop>2</Loop></MacroEvent>",
            pair(65).replace("</KeyEvent>", "<State>0</State></KeyEvent>"),
            pair(65).replace("</KeyEvent>", "<Command>example</Command></KeyEvent>"),
        ] {
            assert!(import(&content).is_err(), "{content}");
        }
    }

    #[test]
    fn limits_are_checked_before_insertion() {
        for delay in [1, 19, 20, 2000, 2001, 60_000, u16::MAX] {
            let rule = import(&(pair(65) + &event(66, 0, delay) + &event(66, 1, 0)));
            assert_eq!(rule.is_ok(), (1..=60_000).contains(&delay));
        }
        let text = xml(&pair(65));
        let mut rules = vec![];
        append(&mut rules, text.as_bytes()).unwrap();
        let before = rules.clone();
        assert!(append(&mut rules, text.as_bytes()).is_err());
        assert!(
            append(
                &mut rules,
                format!("<!DOCTYPE Macro [<!ENTITY x 'test'>]>{text}").as_bytes()
            )
            .is_err()
        );
        assert_eq!(rules, before);
    }
}

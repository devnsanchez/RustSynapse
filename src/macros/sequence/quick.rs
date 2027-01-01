//! Compose one complete step before changing the sequence.
use super::*;

fn append(text: &mut String, item: Item) -> Result<usize, &'static str> {
    let (body, repeat) = shortcuts::split_repeat(text);
    let body = body.trim_end();
    let count = if body.is_empty() {
        0
    } else {
        body.split(',').count()
    };
    if count >= MAX_STEPS {
        return Err("La séquence contient déjà 512 étapes.");
    }
    if !(1..=99).contains(&repeat) || body.contains('×') {
        return Err("Corrige le nombre de répétitions avant d’ajouter une action.");
    }
    let step = item.encode();
    // Keep imported steps and unfinished edits byte-for-byte, including
    // unfamiliar tokens. A single blank key row is still an empty draft.
    let mut next = body.to_owned();
    if !next.is_empty() {
        next.push_str(", ");
    }
    next.push_str(&step);
    if repeat != 1 {
        next.push_str(&format!(" ×{repeat}"));
    }
    if next.len() > 65536 {
        return Err("La séquence dépasserait la taille maximale de 64 Kio.");
    }
    *text = next;
    Ok(count)
}

fn tool(ui: &mut Ui, width: f32, icon: &str, name: &str, tip: &str) -> Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(icon, 0., TextFormat::simple(glyph(16.), ACCENT));
    job.append(name, 8., TextFormat::simple(bold(14.), TEXT));
    let response = ui.add_sized([width, 39.], Button::new(job).corner_radius(8));
    button_finish(ui, &response, false);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn pause(ui: &mut Ui, result: &mut Option<Item>) {
    ui.set_width(224.);
    ui.label(cap("DURÉE DE LA PAUSE"));
    ui.horizontal_wrapped(|ui| {
        for ms in [50, 100, 150, 250, 500, 1000] {
            let label = if ms == 1000 {
                "1 s".into()
            } else {
                format!("{ms} ms")
            };
            if ui.add_sized([68., 30.], Button::new(label)).clicked() {
                *result = Some(Item::Wait(ms));
                ui.close();
            }
        }
    });
    ui.separator();
    ui.horizontal(|ui| {
        let id = ui.id().with("duration");
        let mut ms = ui.data_mut(|d| d.get_temp::<u32>(id)).unwrap_or(150);
        ui.add(DragValue::new(&mut ms).range(1..=60_000).suffix(" ms"));
        ui.data_mut(|d| d.insert_temp(id, ms));
        if ui.button("Ajouter").clicked() {
            *result = Some(Item::Wait(ms));
            ui.close();
        }
    });
}

fn insert_text(ui: &mut Ui, id: Id, result: &mut Option<Item>) {
    ui.set_width(310.);
    let mut text = ui
        .data_mut(|d| d.remove_temp::<String>(id))
        .unwrap_or_default();
    ui.label(cap("TEXTE À SAISIR"));
    ui.add(
        TextEdit::singleline(&mut text)
            .char_limit(1024)
            .desired_width(f32::INFINITY)
            .hint_text("Écris ton message…"),
    );
    ui.horizontal(|ui| {
        let valid = !text.is_empty() && !text.contains(char::is_control);
        if ui
            .add_enabled(valid, Button::new("Ajouter le texte"))
            .clicked()
        {
            *result = Some(Item::Text(std::mem::take(&mut text)));
            ui.close();
        }
        if ui.link("Annuler").clicked() {
            text.clear();
            ui.close();
        }
    });
    ui.data_mut(|d| d.insert_temp(id, text));
}

pub(in crate::macros) fn bar(
    ui: &mut Ui,
    rule: &mut Rule,
    current: &mut Selection,
) -> Result<(), &'static str> {
    let id = selected_row(&rule.name);
    if ui
        .data_mut(|d| d.get_temp::<bool>(id.with("text")))
        .unwrap_or_default()
    {
        return Ok(());
    }
    let mut step = None;
    let count = super::super::library::sequence_count(&rule.sequence);
    let last = shortcuts::split_repeat(&rule.sequence)
        .0
        .rsplit(',')
        .next()
        .unwrap_or("")
        .trim();
    let terminal = last.starts_with("Site ") || last.starts_with("Lancer ");
    let allowed = !terminal && count < MAX_STEPS;
    ui.add_enabled_ui(allowed, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.spacing_mut().button_padding = vec2(5., 5.);
            let w = ((ui.available_width() - 24.) / 5.).floor();
            let keyboard = tool(
                ui,
                w,
                "\u{E765}",
                "Touche",
                "Choisir une touche ou un raccourci sur le clavier AZERTY",
            );
            let mut keys = String::new();
            crate::mapping::key_menu(ui, keyboard, &mut keys, false);
            if !keys.is_empty() {
                step = Some(Item::Keys(keys));
            }
            let mouse = tool(
                ui,
                w,
                "\u{E962}",
                "Souris",
                "Clic, double clic, bouton latéral ou molette",
            );
            Popup::menu(&mouse).show(|ui| {
                for label in MOUSE_ACTIONS {
                    if ui.button(label).clicked() {
                        step = Some(Item::Mouse(label.into()));
                        ui.close();
                    }
                }
            });
            let wait = tool(ui, w, "\u{E823}", "Pause", "Attendre de 1 ms à 60 secondes");
            Popup::menu(&wait)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| pause(ui, &mut step));
            let text = tool(
                ui,
                w,
                "\u{E8D2}",
                "Texte",
                "Ajouter un message sans écrire de code",
            );
            let draft = text.id.with("message");
            let popup = Popup::menu(&text)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| insert_text(ui, draft, &mut step));
            if popup.is_none() {
                ui.data_mut(|d| d.remove::<String>(draft));
            }
            let media = tool(ui, w, "\u{E768}", "Média", "Lecture, pistes et volume");
            Popup::menu(&media).show(|ui| {
                for label in MEDIA {
                    if ui.button(label).clicked() {
                        step = Some(Item::Media(label.into()));
                        ui.close();
                    }
                }
            });
        });
    })
    .response
    .on_disabled_hover_text(if terminal {
        "Un site ou une application doit rester en dernier. Utilise le menu d’une étape précédente."
    } else {
        "512 étapes maximum"
    });
    if let Some(item) = step {
        let index = append(&mut rule.sequence, item)?;
        *current = Selection::default();
        ui.data_mut(|d| d.insert_temp(id.with("scroll"), index));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_steps_produce_a_valid_rule_without_a_hotkey() {
        let mut rule = Rule {
            name: "Essai".into(),
            sequence: " ".into(),
            ..Rule::default()
        };
        for (i, step) in [
            Item::Keys("Ctrl+C".into()),
            Item::Wait(150),
            Item::Mouse("Double clic".into()),
            Item::Text("Bonjour, 50% × 2".into()),
            Item::Media("Lecture / pause".into()),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(append(&mut rule.sequence, step), Ok(i));
        }
        assert_eq!(
            rule.sequence,
            "Ctrl+C, 150 ms, Double clic, Texte Bonjour%2C%2050%25%20%D7%202, Lecture / pause"
        );
        assert!(rule.trigger.is_empty());
        shortcuts::validate(&[rule]).unwrap();
    }

    #[test]
    fn preserves_repeats_and_rejects_overflow_without_partial_edits() {
        let mut text = String::from("Ctrl+C ×3");
        append(&mut text, Item::Wait(150)).unwrap();
        assert_eq!(text, "Ctrl+C, 150 ms ×3");
        for original in [
            "A, ".repeat(MAX_STEPS) + "B",
            "A ×0".into(),
            "x".repeat(65535),
        ] {
            let mut text = original.clone();
            assert!(append(&mut text, Item::Wait(100)).is_err());
            assert_eq!(text, original);
        }
    }
}

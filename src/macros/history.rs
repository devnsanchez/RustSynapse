//! Undo and redo for the selected sequence, kept in memory only.
use super::sequence::{Selection, shortcuts_available};
use super::*;
use std::collections::VecDeque;

#[derive(Default, Clone)]
struct Snapshot {
    text: String,
    selection: Selection,
}

#[derive(Default, Clone)]
pub(super) struct History {
    owner: Option<(usize, String)>,
    last: Snapshot,
    pub selection: Selection,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    capture: Option<Snapshot>,
}

impl History {
    pub fn renamed(&mut self, title: &str) {
        if let Some((_, name)) = &mut self.owner {
            title.clone_into(name);
        }
    }

    pub fn begin(&mut self, index: usize, rule: &Rule) {
        if self
            .owner
            .as_ref()
            .is_none_or(|(i, name)| *i != index || *name != rule.name)
            || self.last.text != rule.sequence
        {
            *self = Self {
                owner: Some((index, rule.name.clone())),
                last: Snapshot {
                    text: rule.sequence.clone(),
                    ..Default::default()
                },
                ..Default::default()
            };
        }
    }

    fn restore(&mut self, text: &mut String, redo: bool) {
        let target = if redo {
            self.redo.pop()
        } else {
            self.undo.pop_back()
        };
        if let Some(target) = target {
            let previous = std::mem::replace(&mut self.last, target);
            if redo {
                self.undo.push_back(previous)
            } else {
                self.redo.push(previous)
            }
            text.clone_from(&self.last.text);
            self.selection.clone_from(&self.last.selection);
        }
    }

    pub fn controls(&mut self, ui: &mut Ui, text: &mut String) {
        let shortcut = shortcuts_available(ui)
            .then(|| {
                ui.input_mut(|input| {
                    if input.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::Z)
                        || input.consume_key(Modifiers::CTRL, Key::Y)
                    {
                        Some(true)
                    } else if input.consume_key(Modifiers::CTRL, Key::Z) {
                        Some(false)
                    } else {
                        None
                    }
                })
            })
            .flatten();
        // The toolbar lays out this pair from the right edge.
        for (redo, enabled, symbol, hint) in [
            (
                true,
                !self.redo.is_empty(),
                "\u{E7A6}",
                "Rétablir la modification de la séquence   ·   Ctrl+Y",
            ),
            (
                false,
                !self.undo.is_empty(),
                "\u{E7A7}",
                "Annuler la modification de la séquence   ·   Ctrl+Z",
            ),
        ] {
            if ui
                .add_enabled(
                    enabled,
                    Button::new(RichText::new(symbol).font(glyph(16.)))
                        .min_size(vec2(29., 29.))
                        .frame(false),
                )
                .on_hover_text(hint)
                .clicked()
                || enabled && shortcut == Some(redo)
            {
                self.restore(text, redo);
            }
        }
    }

    pub fn finish(&mut self, text: &str, recording: bool) {
        if recording {
            if self.capture.is_none() {
                self.capture = Some(std::mem::take(&mut self.last));
                self.selection = Selection::default();
            }
        } else {
            let previous = self
                .capture
                .take()
                .unwrap_or_else(|| std::mem::take(&mut self.last));
            if previous.text != text {
                if self.undo.len() == 32 {
                    self.undo.pop_front();
                }
                self.undo.push_back(previous);
                self.redo.clear();
            }
        }
        self.last = Snapshot {
            text: text.to_owned(),
            selection: self.selection.clone(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_rename_keeps_the_undo_stack() {
        let mut history = History::default();
        let mut rule = Rule {
            name: "Macro 1".into(),
            ..Default::default()
        };
        history.begin(0, &rule);
        rule.sequence = "Ctrl+C".into();
        history.finish(&rule.sequence, false);
        rule.name = "Copie".into();
        history.renamed(&rule.name);
        history.begin(0, &rule);
        history.restore(&mut rule.sequence, false);
        assert!(rule.sequence.is_empty());
        assert_eq!(rule.name, "Copie");
    }

    #[test]
    fn undo_groups_recording_and_never_crosses_macros() {
        let mut history = History::default();
        let mut rule = Rule {
            name: "Exemple".into(),
            sequence: "A".into(),
            ..Default::default()
        };
        history.begin(0, &rule);
        history.finish("A, B", true);
        history.finish("A, B, C", true);
        rule.sequence = "A, B, C".into();
        history.finish(&rule.sequence, false);
        history.restore(&mut rule.sequence, false);
        assert_eq!(rule.sequence, "A");
        history.restore(&mut rule.sequence, true);
        assert_eq!(rule.sequence, "A, B, C");
        history.begin(1, &rule);
        history.restore(&mut rule.sequence, false);
        assert_eq!(rule.sequence, "A, B, C");
        for i in 0..50 {
            history.finish(&format!("A, {i} ms"), false);
        }
        assert_eq!(history.undo.len(), 32);
        history.begin(1, &rule);
        assert!(history.undo.is_empty());
    }
}

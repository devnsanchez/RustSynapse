//! Selection indexes always refer to the unexpanded timeline. Neither waits
//! inside called macros nor generated repetitions are copied or re-timed.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::macros) struct Selection {
    // Sorted, unique, in visual order regardless of the order of Ctrl-clicks.
    indices: Vec<usize>,
    anchor: Option<usize>,
    editing: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Edit {
    Duplicate,
    Remove,
    Move(usize), // gap in the original sequence
    Wrap,
    Delay(DelayEdit),
    Clear,
    All,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DelayEdit {
    Uniform(u32),
    Scale(u32),
    Remove,
}

impl DelayEdit {
    /// False deletes a delay row. Holds, text, calls and other actions are
    /// unaffected even when included in the requested range.
    pub(super) fn keep(self, item: &mut Item) -> bool {
        if matches!(item, Item::Wait(_) | Item::Random(_, _)) {
            match self {
                Self::Remove => return false,
                Self::Uniform(ms) => *item = Item::Wait(ms.clamp(1, 60000)),
                Self::Scale(percent) => {
                    let scale = |ms: &mut u32| {
                        *ms = ((u64::from(*ms) * u64::from(percent) + 50) / 100).clamp(1, 60000)
                            as u32
                    };
                    match item {
                        Item::Wait(ms) => scale(ms),
                        Item::Random(lo, hi) => {
                            scale(lo);
                            scale(hi);
                        }
                        _ => {}
                    }
                }
            }
        }
        true
    }
}

impl Selection {
    fn block(first: usize, n: usize) -> Self {
        Self {
            indices: (first..first + n).collect(),
            anchor: (n != 0).then_some(first),
            editing: false,
        }
    }

    pub(super) fn editor(index: usize) -> Self {
        Self {
            editing: true,
            ..Self::block(index, 1)
        }
    }

    pub(super) fn editor_index(&self) -> Option<usize> {
        self.anchor.filter(|_| self.editing)
    }

    pub(super) fn contains(&self, index: usize) -> bool {
        self.indices.binary_search(&index).is_ok()
    }

    pub(super) fn len(&self) -> usize {
        self.indices.len()
    }

    pub(super) fn grouped(&self) -> bool {
        !self.editing && !self.indices.is_empty()
    }

    pub(super) fn first(&self) -> Option<usize> {
        self.indices.first().copied()
    }

    pub(super) fn last(&self) -> Option<usize> {
        self.indices.last().copied()
    }

    pub(super) fn click(&mut self, index: usize, mods: Modifiers) {
        let add = mods.ctrl || mods.command;
        if mods.shift {
            let from = self.anchor.unwrap_or(index);
            if !add {
                self.indices.clear();
            }
            self.indices.extend(from.min(index)..=from.max(index));
            self.indices.sort_unstable();
            self.indices.dedup();
            self.anchor = Some(from);
            self.editing = false;
        } else if add {
            match self.indices.binary_search(&index) {
                Ok(pos) => {
                    self.indices.remove(pos);
                    if self.anchor == Some(index) {
                        self.anchor = self.indices.get(pos).copied().or_else(|| self.last());
                    }
                }
                Err(pos) => {
                    self.indices.insert(pos, index);
                    self.anchor = Some(index);
                }
            }
            self.editing = false;
        } else if self.editor_index() == Some(index) {
            *self = Self::default();
        } else {
            *self = Self::editor(index);
        }
    }

    pub(super) fn delay_count(&self, items: &[Item]) -> usize {
        self.indices
            .iter()
            .filter(|&&i| matches!(items.get(i), Some(Item::Wait(_) | Item::Random(_, _))))
            .count()
    }

    fn contiguous(&self) -> bool {
        self.first()
            .zip(self.last())
            .is_some_and(|(lo, hi)| hi - lo + 1 == self.len())
    }

    fn can_wrap(&self, items: &[Item]) -> bool {
        if !self.contiguous() || items.len() + 2 > MAX_STEPS {
            return false;
        }
        // Do not turn two unrelated halves of existing loops into one loop.
        let mut depth = 0usize;
        for &i in &self.indices {
            match items.get(i) {
                Some(Item::Loop(_)) => depth += 1,
                Some(Item::End) if depth == 0 => return false,
                Some(Item::End) => depth -= 1,
                Some(_) => (),
                None => return false,
            }
        }
        depth == 0
    }

    /// Apply one atomic edit to all selected rows. For a scattered selection,
    /// move/duplicate collect a single contiguous block in display order.
    pub(super) fn apply(&mut self, items: &mut Vec<Item>, edit: Edit) {
        let n = items.len();
        if edit == Edit::All {
            *self = Self::block(0, n);
            return;
        }
        let (Some(first), Some(last)) = (self.first(), self.last()) else {
            return;
        };
        if last >= n {
            *self = Self::default();
            return;
        }
        match edit {
            Edit::Duplicate => {
                if n + self.len() > MAX_STEPS {
                    return;
                }
                let copy = self
                    .indices
                    .iter()
                    .map(|&i| items[i].clone())
                    .collect::<Vec<_>>();
                items.splice(last + 1..last + 1, copy);
                *self = Self::block(last + 1, self.len());
            }
            Edit::Move(gap) => {
                if gap > n || (self.contiguous() && (first..=last + 1).contains(&gap)) {
                    return;
                }
                let destination = gap - self.indices.partition_point(|&i| i < gap);
                let mut selected = Vec::with_capacity(self.len());
                let mut rest = Vec::with_capacity(n);
                for (i, item) in items.drain(..).enumerate() {
                    if self.contains(i) {
                        selected.push(item)
                    } else {
                        rest.push(item)
                    }
                }
                rest.splice(destination..destination, selected);
                *items = rest;
                *self = Self::block(destination, self.len());
            }
            Edit::Remove => {
                let mut i = 0;
                items.retain(|_| {
                    let keep = !self.contains(i);
                    i += 1;
                    keep
                });
                *self = Self::default();
            }
            Edit::Wrap if self.can_wrap(items) => {
                items.insert(first, Item::Loop(2));
                items.insert(last + 2, Item::End);
                *self = Self::block(first, self.len() + 2);
            }
            Edit::Delay(change) => {
                let mut rows = Vec::with_capacity(self.len());
                let mut removed = 0;
                let mut i = 0;
                items.retain_mut(|item| {
                    let selected = self.contains(i);
                    let keep = !selected || change.keep(item);
                    if !keep {
                        removed += 1;
                    } else if selected {
                        rows.push(i - removed);
                    }
                    i += 1;
                    keep
                });
                if removed > 0 {
                    self.indices = rows;
                    self.anchor = self.first();
                    self.editing = false;
                }
            }
            Edit::Clear => *self = Self::default(),
            _ => {}
        }
    }
}

pub(super) fn delay_controls(ui: &mut Ui) -> Option<DelayEdit> {
    let mut op = None;
    ui.horizontal(|ui| {
        let key = ui.id().with("delay");
        let mut ms = ui.data_mut(|d| d.get_temp::<u32>(key)).unwrap_or(150);
        ui.add(DragValue::new(&mut ms).range(1..=60000).suffix(" ms"));
        ui.data_mut(|d| d.insert_temp(key, ms));
        if ui.button("Uniformiser").clicked() {
            op = Some(DelayEdit::Uniform(ms));
        }
    });
    ui.horizontal(|ui| {
        for (text, percent) in [("Diviser par 2", 50), ("Doubler", 200)] {
            if ui.button(text).clicked() {
                op = Some(DelayEdit::Scale(percent));
            }
        }
    });
    if ui.button("Retirer les délais").clicked() {
        op = Some(DelayEdit::Remove);
    }
    ui.label(hint(
        "Les maintiens et les macros appelées restent inchangés.",
    ));
    op
}

pub(super) fn menu(
    ui: &mut Ui,
    current: &Selection,
    items: &[Item],
    command: &mut Option<RowAction>,
) {
    let (Some(first), Some(last)) = (current.first(), current.last()) else {
        return;
    };
    let n = items.len();
    let mut op = None;
    ui.set_min_width(221.);
    ui.label(cap(&format!("SÉLECTION   ·   {}", current.len())));
    if ui
        .add_enabled(
            n + current.len() <= MAX_STEPS,
            Button::new("Dupliquer la sélection"),
        )
        .on_hover_text("Ctrl+D   ·   Insérer une copie après la dernière étape choisie")
        .on_disabled_hover_text("La copie dépasserait 512 étapes.")
        .clicked()
    {
        op = Some(Edit::Duplicate);
    }
    if ui
        .add_enabled(
            current.can_wrap(items),
            Button::new("Entourer d’une boucle"),
        )
        .on_disabled_hover_text("Choisis des étapes consécutives, sans couper une boucle.")
        .clicked()
    {
        op = Some(Edit::Wrap);
    }
    ui.menu_button("Déplacer le bloc", |ui| {
        for (text, gap, enabled) in [
            ("Au début", 0, first > 0 || !current.contiguous()),
            ("Monter", first.saturating_sub(1), first > 0),
            ("Descendre", last + 2, last + 1 < n),
            ("À la fin", n, last + 1 < n || !current.contiguous()),
        ] {
            if ui.add_enabled(enabled, Button::new(text)).clicked() {
                op = Some(Edit::Move(gap));
            }
        }
    });
    let count = current.delay_count(items);
    if count > 0 {
        ui.menu_button("Délais sélectionnés", |ui| {
            ui.set_width(244.);
            ui.label(cap(&format!("DÉLAIS   ·   {count}")));
            if let Some(change) = delay_controls(ui) {
                op = Some(Edit::Delay(change));
            }
        });
    }
    ui.separator();
    if current.len() != n && ui.button("Tout sélectionner").clicked() {
        op = Some(Edit::All);
    }
    if ui.button("Désélectionner").on_hover_text("Échap").clicked() {
        op = Some(Edit::Clear);
    }
    ui.separator();
    if ui
        .button(RichText::new("Supprimer la sélection").color(RED))
        .on_hover_text("Suppr   ·   Annuler avec Ctrl+Z")
        .clicked()
    {
        op = Some(Edit::Remove);
    }
    if let Some(op) = op {
        *command = Some(RowAction::Block(op));
        ui.close();
    }
}

pub(super) fn header(
    ui: &mut Ui,
    current: &Selection,
    items: &[Item],
    command: &mut Option<RowAction>,
) {
    if !current.grouped() {
        let tip = "Clique pour modifier une étape. Fais glisser son numéro pour la déplacer.";
        ui.label(hint(
            "Ctrl + clic pour choisir   ·   Maj + clic pour une plage",
        ))
        .on_hover_text(tip);
        return;
    }
    let text = match current.len() {
        1 => "1 étape sélectionnée".to_owned(),
        n => format!("{n} étapes sélectionnées"),
    };
    let button = ui
        .add(
            Button::new(RichText::new(text).color(ACCENT))
                .fill(SELECTED)
                .corner_radius(4),
        )
        .on_hover_text("Dupliquer, déplacer, modifier les délais ou supprimer");
    Popup::menu(&button)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| menu(ui, current, items, command));
    if ui.link("Désélectionner").on_hover_text("Échap").clicked() {
        *command = Some(RowAction::Block(Edit::Clear));
    }
}

pub(in crate::macros) fn shortcuts_available(ui: &Ui) -> bool {
    ui.is_enabled()
        && !Popup::is_any_open(ui.ctx())
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.focused)
}

pub(super) fn shortcut(ui: &mut Ui, current: &Selection) -> Option<RowAction> {
    if !shortcuts_available(ui) {
        return None;
    }
    ui.input_mut(|input| {
        let op = if input.consume_key(Modifiers::CTRL, Key::A) {
            Edit::All
        } else if current.indices.is_empty() {
            return None;
        } else if input.consume_key(Modifiers::NONE, Key::Escape) {
            Edit::Clear
        } else if input.consume_key(Modifiers::CTRL, Key::D) {
            Edit::Duplicate
        } else if input.consume_key(Modifiers::NONE, Key::Delete) {
            Edit::Remove
        } else {
            return None;
        };
        Some(RowAction::Block(op))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_extends_from_anchor_and_control_toggles_without_opening_an_editor() {
        let mut s = Selection::default();
        s.click(4, Modifiers::NONE);
        assert_eq!(s.editor_index(), Some(4));
        s.click(1, Modifiers::SHIFT);
        assert_eq!(s.indices, [1, 2, 3, 4]);
        assert_eq!(s.editor_index(), None);
        s.click(2, Modifiers::SHIFT);
        assert_eq!(s.indices, [2, 3, 4]);
        s.click(3, Modifiers::CTRL);
        assert_eq!(s.indices, [2, 4]);
        s.click(7, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(s.indices, [2, 4, 5, 6, 7]);
        s.click(4, Modifiers::CTRL);
        assert_eq!(s.anchor, Some(5));
        s.click(6, Modifiers::SHIFT);
        assert_eq!(s.indices, [5, 6]);
        s.click(1, Modifiers::NONE);
        assert_eq!(s, Selection::editor(1));
        s.click(1, Modifiers::NONE);
        assert_eq!(s, Selection::default());
    }

    #[test]
    fn scattered_copy_and_move_preserve_order_and_repeats() {
        let mut steps = rows("A, 10 ms, B, Texte C%2C%20D, E");
        let mut s = Selection::default();
        for index in [3, 0, 2] {
            s.click(index, Modifiers::CTRL);
        }
        s.apply(&mut steps, Edit::Duplicate);
        assert_eq!(
            encode(&steps, 3),
            "A, 10 ms, B, Texte C%2C%20D, A, B, Texte C%2C%20D, E ×3"
        );
        assert_eq!(s.indices, [4, 5, 6]);
        s.apply(&mut steps, Edit::Move(0));
        assert_eq!(
            encode(&steps, 3),
            "A, B, Texte C%2C%20D, A, 10 ms, B, Texte C%2C%20D, E ×3"
        );
        assert_eq!(s.indices, [0, 1, 2]);
        s.apply(&mut steps, Edit::Move(2));
        assert_eq!(s.indices, [0, 1, 2]);
        s.apply(&mut steps, Edit::Move(8));
        assert_eq!(s.indices, [5, 6, 7]);
        s.apply(&mut steps, Edit::Remove);
        assert_eq!(encode(&steps, 3), "A, 10 ms, B, Texte C%2C%20D, E ×3");
        assert_eq!(s, Selection::default());
        s.apply(&mut steps, Edit::All);
        s.apply(&mut steps, Edit::Remove);
        assert_eq!(encode(&steps, 3), "");
    }

    #[test]
    fn delay_edits_target_only_selected_waits_and_preserve_unselected_steps() {
        let mut steps = rows("100 ms, A, 10 ms, Aléatoire 20 80, Maintien 90 A, Macro X, 80 ms");
        let mut s = Selection::block(1, 5);
        assert_eq!(s.delay_count(&steps), 2);
        s.apply(&mut steps, Edit::Delay(DelayEdit::Scale(200)));
        assert_eq!(
            encode(&steps, 1),
            "100 ms, A, 20 ms, Aléatoire 40 160, Maintien 90 A, Macro X, 80 ms"
        );
        s.apply(&mut steps, Edit::Delay(DelayEdit::Uniform(500)));
        assert_eq!(
            encode(&steps, 1),
            "100 ms, A, 500 ms, 500 ms, Maintien 90 A, Macro X, 80 ms"
        );
        s.apply(&mut steps, Edit::Delay(DelayEdit::Remove));
        assert_eq!(
            encode(&steps, 1),
            "100 ms, A, Maintien 90 A, Macro X, 80 ms"
        );
        assert_eq!(s.indices, [1, 2, 3]);
    }

    #[test]
    fn wraps_only_contiguous_balanced_intervals_and_respects_the_step_limit() {
        let mut steps = rows("A, Boucle 2, B, C, Fin boucle, D");
        let mut s = Selection::block(0, 3);
        assert!(!s.can_wrap(&steps));
        s.click(1, Modifiers::CTRL);
        assert!(!s.can_wrap(&steps));
        s = Selection::block(1, 4);
        s.apply(&mut steps, Edit::Wrap);
        assert_eq!(
            encode(&steps, 1),
            "A, Boucle 2, Boucle 2, B, C, Fin boucle, Fin boucle, D"
        );
        program::expand(&encode(&steps, 1), &[]).unwrap();
        let mut full = vec![Item::Wait(1); MAX_STEPS - 1];
        let before = full.clone();
        let mut pick = Selection::block(1, 2);
        pick.apply(&mut full, Edit::Wrap);
        pick.apply(&mut full, Edit::Duplicate);
        assert_eq!(full, before);
    }

    struct Harness {
        ctx: Context,
        rule: Rule,
        history: history::History,
    }

    impl Harness {
        fn new() -> Self {
            let ctx = Context::default();
            crate::theme::setup(&ctx);
            Self {
                ctx,
                rule: Rule {
                    name: "Test".into(),
                    sequence: "A, 25 ms, B, 80 ms, C, 100 ms".into(),
                    ..Default::default()
                },
                history: history::History::default(),
            }
        }

        fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) -> FullOutput {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(638., 580.))),
                modifiers,
                events,
                ..Default::default()
            };
            self.ctx.run_ui(input, |ui| {
                self.history.begin(0, &self.rule);
                ui.horizontal_wrapped(|ui| toolbar(ui, &mut self.rule, &mut self.history));
                edit_sequence(ui, &mut self.rule, &[], &mut self.history.selection);
                self.history.finish(&self.rule.sequence, false);
            })
        }

        fn pos(&mut self, label: &str) -> Pos2 {
            self.frame(vec![], Modifiers::NONE);
            let output = self.frame(vec![], Modifiers::NONE);
            output
                .shapes
                .iter()
                .rev()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing label {label}"))
        }

        fn click(&mut self, label: &str, mods: Modifiers) {
            let pos = self.pos(label);
            for pressed in [true, false] {
                self.frame(
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            pressed,
                            button: PointerButton::Primary,
                            modifiers: mods,
                        },
                    ],
                    mods,
                );
            }
        }

        fn key(&mut self, key: Key, mods: Modifiers) {
            for pressed in [true, false] {
                self.frame(
                    vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: mods,
                    }],
                    mods,
                );
            }
        }
    }

    #[test]
    fn block_edits_undo_and_redo_with_their_selection_in_disconnected_egui() {
        let mut h = Harness::new();
        let original = h.rule.sequence.clone();
        h.click("25 ms", Modifiers::NONE);
        h.click("80 ms", Modifiers::SHIFT);
        assert_eq!(h.history.selection.indices, [1, 2, 3]);
        h.click("Séquence", Modifiers::NONE);
        h.click("Doubler", Modifiers::NONE);
        assert_eq!(h.rule.sequence, "A, 50 ms, B, 160 ms, C, 100 ms");
        h.click("3 étapes sélectionnées", Modifiers::NONE);
        h.click("Dupliquer la sélection", Modifiers::NONE);
        assert_eq!(
            h.rule.sequence,
            "A, 50 ms, B, 160 ms, 50 ms, B, 160 ms, C, 100 ms"
        );
        assert_eq!(h.history.selection.indices, [4, 5, 6]);
        h.key(Key::Z, Modifiers::CTRL);
        assert_eq!(h.rule.sequence, "A, 50 ms, B, 160 ms, C, 100 ms");
        assert_eq!(h.history.selection.indices, [1, 2, 3]);
        h.key(Key::Z, Modifiers::CTRL);
        assert_eq!(h.rule.sequence, original);
        h.key(Key::Y, Modifiers::CTRL);
        assert_eq!(h.rule.sequence, "A, 50 ms, B, 160 ms, C, 100 ms");
        h.key(Key::Delete, Modifiers::NONE);
        assert_eq!(h.rule.sequence, "A, C, 100 ms");
        h.click("\u{E7A7}", Modifiers::NONE);
        assert_eq!(h.history.selection.indices, [1, 2, 3]);
        h.key(Key::A, Modifiers::CTRL);
        assert_eq!(h.history.selection.len(), 6);
        h.key(Key::Escape, Modifiers::NONE);
        assert_eq!(h.history.selection.len(), 0);
    }

    #[test]
    fn dragging_a_selected_handle_moves_all_ctrl_clicked_rows_in_display_order() {
        let mut h = Harness::new();
        h.click("80 ms", Modifiers::CTRL);
        h.click("25 ms", Modifiers::CTRL);
        assert_eq!(h.history.selection.indices, [1, 3]);
        let from = h.pos("≡ 04");
        let to = h.pos("≡ 06") + vec2(0., 6.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        h.frame(
            vec![Event::PointerMoved(from), button(from, true)],
            Modifiers::NONE,
        );
        h.frame(vec![Event::PointerMoved(to)], Modifiers::NONE);
        h.frame(vec![Event::PointerMoved(to)], Modifiers::NONE);
        h.frame(
            vec![Event::PointerMoved(to), button(to, false)],
            Modifiers::NONE,
        );
        assert_eq!(h.rule.sequence, "A, B, C, 100 ms, 25 ms, 80 ms");
        assert_eq!(h.history.selection.indices, [4, 5]);
        h.key(Key::Z, Modifiers::CTRL);
        assert_eq!(h.history.selection.indices, [1, 3]);
        h.key(Key::D, Modifiers::CTRL);
        assert_eq!(
            h.rule.sequence,
            "A, 25 ms, B, 80 ms, 25 ms, 80 ms, C, 100 ms"
        );
    }
}

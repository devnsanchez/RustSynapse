//! Syntax and bounds for expanded macros. Input triggers always use chord()
//! directly so an output token can never become a global shortcut.
use super::*;

pub(super) const MAX_ACTIONS: usize = 4096;
pub(super) const MAX_MS: u64 = 600_000;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Step {
    Press(Chord),
    Mouse(MouseAction),
    Pause(u32),
    Random(u32, u32),
    Hold(u32, Button),
    Text(Arc<str>),
    Move(i32, i32),
    Command(Arc<Command>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Button {
    Key(Chord),
    Mouse(MouseAction),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MouseAction {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    WheelUp,
    WheelDown,
    Double,
    WheelLeft,
    WheelRight,
}

impl Step {
    pub(super) fn cost(&self) -> (usize, u64) {
        match self {
            Self::Text(text) => (text.chars().count(), 0),
            Self::Pause(ms) | Self::Random(_, ms) => (0, u64::from(*ms)),
            Self::Hold(ms, _) => (1, u64::from(*ms)),
            Self::Mouse(MouseAction::Double) => (2, 40),
            _ => (1, 0),
        }
    }

    pub(super) fn pressed_key(&self) -> Option<Chord> {
        match self {
            Self::Press(c) | Self::Hold(_, Button::Key(c)) => Some(*c),
            _ => None,
        }
    }
}

fn output(text: &str) -> Result<Step, String> {
    use MouseAction::*;
    let actions = [
        Left, Right, Middle, Back, Forward, WheelUp, WheelDown, Double, WheelLeft, WheelRight,
    ];
    if let Some((_, action)) = MOUSE_ACTIONS
        .iter()
        .zip(actions)
        .find(|(name, _)| name.eq_ignore_ascii_case(text.trim()))
    {
        return Ok(Step::Mouse(action));
    }
    chord(text).map(Step::Press)
}

fn milliseconds(text: &str) -> Result<u32, String> {
    text.trim()
        .parse::<u32>()
        .ok()
        .filter(|v| (1..=60_000).contains(v))
        .ok_or_else(|| "Délai de 1 à 60 000 ms requis.".into())
}

fn token(text: &str) -> Result<Step, String> {
    let text = text.trim();
    if let Some(raw) = text.strip_prefix("Texte ") {
        let plain = crate::program::decode(raw)?;
        if plain.is_empty() || plain.chars().count() > 1024 || plain.contains(char::is_control) {
            return Err("Texte de 1 à 1 024 caractères sans commande de contrôle requis.".into());
        }
        return Ok(Step::Text(plain.into()));
    }
    if text.starts_with("Lancer ") || text.starts_with("Site ") {
        let command = crate::commands::parse_token(text)?;
        if command.is_hold() {
            return Err("Commande maintenue interdite dans une macro.".into());
        }
        return Ok(Step::Command(Arc::new(command)));
    }
    if let Some(raw) = text.strip_prefix("Déplacer ") {
        let mut parts = raw.split_whitespace();
        let dx = parts.next().and_then(|v| v.parse::<i32>().ok());
        let dy = parts.next().and_then(|v| v.parse::<i32>().ok());
        return match (dx, dy, parts.next()) {
            (Some(x @ -1000..=1000), Some(y @ -1000..=1000), None) if (x, y) != (0, 0) => {
                Ok(Step::Move(x, y))
            }
            _ => Err(
                "Deux déplacements de −1 000 à 1 000 pixels sont requis, non nuls ensemble.".into(),
            ),
        };
    }
    if let Some(raw) = text.strip_prefix("Maintien ") {
        let (ms, button) = raw
            .split_once(' ')
            .ok_or("Choisis une durée et une touche à maintenir.")?;
        let ms = milliseconds(ms)?;
        let button = match output(button.trim())? {
            Step::Press(c) if c.key != VK_ESCAPE => Button::Key(c),
            Step::Mouse(
                m @ (MouseAction::Left
                | MouseAction::Right
                | MouseAction::Middle
                | MouseAction::Back
                | MouseAction::Forward),
            ) => Button::Mouse(m),
            _ => {
                return Err(
                    "Choisis une touche ou un bouton simple à maintenir, hors Échap.".into(),
                );
            }
        };
        return Ok(Step::Hold(ms, button));
    }
    if let Some(raw) = text.strip_prefix("Aléatoire ") {
        let (min, max) = raw.split_once(' ').ok_or("Deux délais sont requis.")?;
        let (min, max) = (milliseconds(min)?, milliseconds(max)?);
        if min > max {
            return Err("Le délai minimal dépasse le maximum.".into());
        }
        return Ok(Step::Random(min, max));
    }
    if let Some(value) = text.strip_suffix("ms") {
        return milliseconds(value).map(Step::Pause);
    }
    output(text)
}

pub(super) fn budget(steps: &[Step], repeats: usize) -> Result<(), String> {
    let (mut count, mut wait) = (0usize, 0u64);
    for (index, step) in steps.iter().enumerate() {
        if matches!(step, Step::Command(_)) && (index + 1 != steps.len() || repeats != 1) {
            return Err("Place une seule ouverture de site ou d’application en fin de macro, sans répétition.".into());
        }
        let (actions, ms) = step.cost();
        count = count.saturating_add(actions);
        wait = wait.saturating_add(ms);
    }
    if count == 0 {
        return Err("Ajoute au moins une action.".into());
    }
    if count.saturating_mul(repeats) > MAX_ACTIONS || wait.saturating_mul(repeats as u64) > MAX_MS {
        return Err("Limite de 4 096 actions et dix minutes par lecture.".into());
    }
    Ok(())
}

pub(super) fn sequence(text: &str) -> Result<Vec<Step>, String> {
    if text.len() > 65536 {
        return Err("Séquence trop longue.".into());
    }
    let (base, repeats) = split_repeat(text);
    if !(1..=99).contains(&repeats) {
        return Err("Choisis 1 à 99 répétitions.".into());
    }
    let mut steps = Vec::new();
    for item in base.split(',') {
        if steps.len() >= MAX_STEPS {
            return Err(format!("{MAX_STEPS} étapes maximum."));
        }
        steps.push(token(item)?);
    }
    let times = usize::from(repeats);
    budget(&steps, times)?;
    // Bound the expanded allocation even for sequences of 1 ms delays.
    if steps.len() * times > 8192 {
        return Err("Plus de 8 192 étapes après répétition.".into());
    }
    let initial = steps.len();
    for _ in 1..times {
        steps.extend_from_within(..initial);
    }
    Ok(steps)
}

pub(super) fn shortcut(text: &str) -> Result<(), String> {
    if text.len() > 80 {
        return Err("Combinaison trop longue.".into());
    }
    output(text).map(drop)
}

pub(super) fn validate_playback(b: &Binding) -> Result<(), String> {
    let held_mode = matches!(b.mode, Playback::Held(_) | Playback::Phases { .. })
        || b.command.as_ref().is_some_and(Command::is_hold);
    if held_mode && (is_wheel(b.trigger.key) || !matches!(b.trigger.mods, 0 | SIDE | SIDE_5)) {
        return Err(
            "Le maintien requiert un bouton ou une touche sans Ctrl, Alt, Maj ni défilement."
                .into(),
        );
    }
    if matches!(b.mode, Playback::Toggle(_)) && !matches!(b.trigger.mods, 0 | SIDE | SIDE_5) {
        return Err("La bascule exige une touche sans Ctrl, Alt ou Maj.".into());
    }
    if b.steps.iter().any(|step| matches!(step, Step::Command(_)))
        && !matches!(b.mode, Playback::Once | Playback::Sequence)
    {
        return Err(
            "L’ouverture d’une application ou d’un site exige une lecture unique ou pas à pas."
                .into(),
        );
    }
    if b.command.is_some() && b.mode != Playback::Once {
        return Err("Pour cette commande, choisis une seule exécution.".into());
    }
    if b.steps.is_empty() && b.mode != Playback::Once {
        return Err("Mode de lecture sans action.".into());
    }
    match b.mode {
        Playback::Times(n @ 1..=99) => budget(&b.steps, usize::from(n)),
        Playback::Times(_) => Err("Choisis 1 à 99 répétitions.".into()),
        Playback::Phases { start, end, .. }
            if start == 0 || end == 0 || usize::from(start) + usize::from(end) >= b.steps.len() =>
        {
            Err(
                "Garde au moins une étape pour chaque phase, après développement de la macro."
                    .into(),
            )
        }
        Playback::Held(ms) | Playback::Toggle(ms) | Playback::Phases { interval: ms, .. }
            if !(20..=2000).contains(&ms) =>
        {
            Err("Intervalle de 20 à 2 000 ms requis.".into())
        }
        _ => Ok(()),
    }
}

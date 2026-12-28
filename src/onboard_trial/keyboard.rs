//! One F7 binding at a time. Fn is the keyboard's own layer selector.
//! Compare the two assignments per key and the raw analog records without
//! exporting the keyboard identity or logging any keystrokes.
use super::*;
use hardware::analog;

const F7: Target = Target {
    device: Device::Keyboard,
    id: 118,
    shifted: false,
};
const PID: u16 = 0x02a6;
const SLOT: u8 = 1;
const DIR: &str = "test-huntsman";

#[derive(PartialEq, Eq)]
struct Audit {
    bindings: Vec<(u8, Action, Action)>,
    thresholds: Vec<analog::Snapshot>,
    settings: Value,
}
impl Audit {
    fn read(original: Snapshot, dir: &Path) -> Result<Self, String> {
        let reading = hardware::read(Device::Keyboard)?.ok_or("Clavier absent.")?;
        if reading.pid != PID {
            return Err("Huntsman V3 Pro absent.".into());
        }
        let mut bindings = Vec::new();
        for &(id, name) in onboard::sources(Device::Keyboard) {
            if id >= 200 {
                continue;
            }
            let key = onboard::read(Target { id, ..F7 }, dir)?;
            if !original.same_bank(key) || !key.layers_verified() {
                return Err(format!(
                    "Les deux couches de {name} ne sont pas confirmées."
                ));
            }
            bindings.push((id, key.action(), key.sibling()));
        }
        let mut thresholds = Vec::new();
        for (id, name) in analog::keys() {
            let value = analog::read(id, dir)?;
            if value.slot != SLOT || value.id != id {
                return Err(format!("Seuil de {name} non confirmé."));
            }
            thresholds.push(value);
        }
        if bindings.len() != 83 || thresholds.len() != 104 {
            return Err("Le relevé des touches ou des seuils est incomplet.".into());
        }
        Ok(Self {
            bindings,
            thresholds,
            settings: json!(reading),
        })
    }
}
fn original(key: Snapshot) -> Result<(), String> {
    let f7 = assignment("F7")?;
    if key.pid() != PID
        || key.slot() != SLOT
        || !key.writable()
        || key.action() != f7
        || key.sibling() != f7
        || key.original().is_some_and(|a| a != f7)
    {
        return Err(
            "Le test nécessite F7 sur les deux couches de la mémoire 1 du Huntsman V3 Pro.".into(),
        );
    }
    Ok(())
}

fn restore_key(dir: &Path, before: Snapshot) -> Result<Snapshot, String> {
    let now = onboard::read(before.target(), dir)?;
    if !now.same_bank(before) || !firmware::has_backup(now, dir) {
        return Err(
            "Aucun journal correspondant à ce clavier, cette mémoire et cette couche.".into(),
        );
    }
    let restored = firmware::restore(now, dir, synapse_running)?;
    original(restored)?;
    if !restored.same_bank(before) || firmware::has_backup(restored, dir) {
        return Err("Restauration de F7 non confirmée.".into());
    }
    Ok(restored)
}

impl Task {
    pub(super) fn run_keyboard(self, ready: impl FnOnce()) -> Result<Value, String> {
        let dir = Config::path()?.with_file_name(DIR);
        let target = Target {
            shifted: self.shifted,
            ..F7
        };
        if synapse_running() {
            return Err("Synapse est actif.".into());
        }
        let before = onboard::read(target, &dir)?;
        if before.pid() != PID || before.slot() != SLOT || !before.layers_verified() {
            return Err(
                "Vérifie la connexion du Huntsman, la mémoire 1 et les deux couches de F7.".into(),
            );
        }
        if self.inspect {
            let other = onboard::read(
                Target {
                    shifted: true,
                    ..F7
                },
                &dir,
            )?;
            if !other.same_bank(before)
                || !other.layers_verified()
                || other.sibling() != before.action()
                || other.action() != before.sibling()
            {
                return Err("Les deux lectures de F7 diffèrent.".into());
            }
            let owner = if firmware::has_backup(other, &dir) {
                other
            } else {
                before
            };
            let info = firmware::read(&dir)?;
            let allocation = if firmware::has_backup(owner, &dir) {
                Some(firmware::inspect_keyboard_trial(owner, &dir)?)
            } else {
                None
            };
            return Ok(
                json!({"inspected":true,"standard":before.action().description(),"hypershift":other.action().description(),
                "free":info.free,"recyclable":info.recyclable,"macro_ids":info.ids,"pending":allocation}),
            );
        }
        if self.recover {
            restore_key(&dir, before)?;
            let info = firmware::read(&dir)?;
            return Ok(
                json!({"recovered":true,"source":"1532:02A6","macro_ids":info.ids,"free":info.free,"standard":"F7","hypershift":"F7"}),
            );
        }
        original(before)?;
        let other = onboard::read(
            Target {
                shifted: !self.shifted,
                ..F7
            },
            &dir,
        )?;
        original(other)?;
        if !before.same_bank(other)
            || firmware::has_backup(before, &dir)
            || firmware::has_backup(other, &dir)
        {
            return Err("Un essai de F7 reste à restaurer ou le clavier a changé.".into());
        }
        let storage = firmware::read(&dir)?;
        if !storage.ids.is_empty() {
            return Err("Ce test exige une liste de macros embarquées vide sur le clavier.".into());
        }
        let prior = Audit::read(before, &dir)?;
        if !matches!(self.rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
            return Err("Essai annulé avant écriture.".into());
        }
        if storage != firmware::read(&dir)? || before != onboard::read(target, &dir)? {
            return Err("F7 ou la mémoire du clavier a changé pendant le relevé.".into());
        }
        // install() journals first and rolls back any failed transfer itself.
        let installed = firmware::install(before, &PROGRAM, &dir, synapse_running)?;
        let listen = || -> Result<Option<u128>, String> {
            if installed.target() != target
                || !installed.same_bank(before)
                || !installed.layers_verified()
                || installed.sibling() != before.sibling()
                || installed.action().macro_id() != Some(1)
                || firmware::read(&dir)?.ids != [1]
            {
                return Err("Affectation de la macro de test non confirmée.".into());
            }
            ready();
            let pulse = self.rx.recv_timeout(LIMIT).ok().flatten();
            if pulse.is_some() {
                std::thread::sleep(Duration::from_millis(900));
            }
            Ok(pulse)
        };
        // Do not propagate a verification error before the rollback.
        let outcome = listen();
        restore_key(&dir, before)?;
        let after = firmware::read(&dir)?;
        let end = onboard::read(target, &dir)?;
        original(end)?;
        if !before.same_bank(end)
            || end.action() != before.action()
            || end.sibling() != before.sibling()
            || after != storage
        {
            return Err(
                "Restauration effectuée, contrôle de F7 ou de la mémoire à vérifier.".into(),
            );
        }
        let final_state = Audit::read(before, &dir)?;
        if final_state != prior {
            return Err(
                "F7 rétablie et macro retirée. Le relevé du clavier diffère du relevé initial."
                    .into(),
            );
        }
        let pulse = outcome?;
        Ok(
            json!({"passed":pulse.is_some(),"source":"1532:02A6","slot":end.slot(),"trigger":"F7",
            "modifier":self.shifted.then_some("Fn"),"layer":if self.shifted{"hypershift"}else{"standard"},
            "key":"F23","pulse_ms":pulse,"settings_unchanged":true,
            "restored":{"standard":end.action().description(),"hypershift":end.sibling().description()},
            "assignments_checked":2*prior.bindings.len(),"thresholds_checked":prior.thresholds.len(),
            "macro_ids":after.ids,"free_before":storage.free,"free":after.free,
            "recyclable_before":storage.recyclable,"recyclable":after.recyclable,"settings":final_state.settings}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_huntsman_target_and_program() {
        assert_eq!(F7.label(), "F7");
        assert_eq!(assignment("F7").unwrap().description(), "F7");
        assert_eq!(
            onboard::sources(Device::Keyboard)
                .iter()
                .filter(|(id, _)| *id < 200)
                .count(),
            83
        );
        assert_eq!(analog::keys().count(), 104);
        assert_eq!(
            firmware::encode_for(Device::Keyboard, &PROGRAM).unwrap(),
            [1, 114, 17, 80, 2, 114]
        );
    }
}

//! User-requested comparisons and narrowly scoped, self-restoring checks.
//! Runs on the ordinary serial USB worker, never on a second HID connection.
use crate::{Config, Control, Job, worker::synapse_running};
use rustsynapse::{
    Device,
    hardware::{
        self, analog,
        onboard::{self, Target, firmware},
        snaptap,
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Check {
    Read,
    Analog(bool),
    Copy(bool),
    Gamepad,
    Depth,
    Sensor,
    Meter,
}
fn digest(v: &Value) -> String {
    format!("{:x}", Sha256::digest(v.to_string().as_bytes()))
}
fn keyboard(dir: &Path) -> Result<Value, String> {
    let ids = analog::keys().map(|x| x.0).collect::<Vec<_>>();
    let g = analog::read_group(&ids, dir)?;
    if g.pending() || g.keys().len() != 104 {
        return Err("Relevé incomplet ou correction en attente.".into());
    }
    let mut keys = vec![];
    let mut rows = vec![];
    let mut first = None;
    for &(id, label) in onboard::sources(Device::Keyboard) {
        if id >= 200 {
            continue;
        }
        let key = onboard::read(
            Target {
                device: Device::Keyboard,
                id,
                shifted: false,
            },
            dir,
        )?;
        if key.pid() != 0x02a6
            || key.slot() != g.keys()[0].slot
            || !key.layers_verified()
            || first.is_some_and(|k| !key.same_bank(k))
        {
            return Err(format!("Affectations de {label} non confirmées."));
        }
        first = Some(key);
        let k = g
            .keys()
            .iter()
            .find(|k| k.id == id)
            .ok_or("Seuil manquant.")?;
        rows.push(json!({"key":label,"standard":key.action().description(),"hypershift":key.sibling().description(),"press":k.values.press,"rapid":k.values.rapid}));
        keys.push(json!([id, key.action(), key.sibling()]));
    }
    let thresholds = g
        .keys()
        .iter()
        .map(|k| {
            json!([
                k.id,
                k.values.press,
                k.values.rapid,
                k.values.up,
                k.values.down
            ])
        })
        .collect::<Vec<_>>();
    let info = firmware::read(dir)?;
    let snap = snaptap::read(dir).map(|s| s.values());
    let mut report = json!({"pid":"02A6","slot":g.keys()[0].slot,"bindings":keys.len()*2,"thresholds":thresholds.len(),
        "rapid":g.keys().iter().filter(|k|k.values.rapid).count(),"profile_digest":digest(&json!([keys,thresholds])),
        "snap_tap":snap,"free":info.free,"macro_ids":info.ids});
    report["keys"] = Value::Array(rows);
    report["controller"] = json!(
        analog::joystick::read(dir)
            .map(|s| json!({"enabled":s.enabled,"mapping":s.mapping,"slot":s.slot}))
    );
    report["lighting"] = json!(hardware::read(Device::Keyboard)?);
    Ok(report)
}
fn mouse(dir: &Path) -> Result<Value, String> {
    let map = onboard::mouse_map::read(dir)?;
    let info = firmware::read_for(Device::Mouse, dir)?;
    let data: Value = serde_json::from_str(&map.export_json()?).map_err(|e| e.to_string())?;
    Ok(
        json!({"pid":format!("{:04X}",map.pid),"slot":map.slot,"bindings":map.entries.len()*2,
        "profiles":onboard::mouse_map::stored_maps(&map),"ambiguous":map.ambiguous,"profile_digest":digest(&data),"free":info.free,"macro_ids":info.ids}),
    )
}
fn group_test(dir: &Path, recover: bool) -> Result<Value, String> {
    use analog::{Edit, apply_group, read_group};
    let pair = [117, 118];
    let ids = analog::keys().map(|x| x.0).collect::<Vec<_>>();
    let before = read_group(&pair, dir)?;
    if recover {
        let mut current = before;
        if current.pending() {
            current = apply_group(&current, Edit::Recover, dir, synapse_running)?;
        }
        if current.trial_needs_restore(dir)? {
            current = apply_group(&current, Edit::Restore, dir, synapse_running)?;
        }
        if current.pending() || current.keys().iter().any(|k| k.original().is_some()) {
            return Err("Reprise à vérifier.".into());
        }
        current.finish_trial(dir)?;
        return Ok(json!({"restored":true,"keys":["F6","F7"]}));
    }
    if before.pending()
        || before.keys().len() != 2
        || before
            .keys()
            .iter()
            .any(|k| k.original().is_some() || k.slot != 1)
    {
        return Err("Historique, restauration ou profil incompatible. Aucune écriture.".into());
    }
    let full = read_group(&ids, dir)?;
    if full.pending() || full.keys().len() != 104 {
        return Err("Relevé initial incomplet.".into());
    }
    let press = (1..=40)
        .filter(|x| before.keys().iter().all(|k| k.values.press != *x))
        .min_by_key(|x| {
            before
                .keys()
                .iter()
                .map(|k| k.values.press.abs_diff(*x) as u16)
                .sum::<u16>()
        })
        .ok_or("Pas de seuil utilisable.")?;
    let edit = Edit::Set {
        press: Some(press),
        rapid: None,
        up: None,
        down: None,
    };
    if before.changes(edit)?.len() != 2 {
        return Err("Deux touches attendues.".into());
    }
    before.begin_trial(dir, edit)?;
    let written = apply_group(&before, edit, dir, synapse_running)?;
    let observed = written.keys().iter().all(|k| k.values.press == press);
    let restored = apply_group(&written, Edit::Restore, dir, synapse_running)?;
    restored.finish_trial(dir)?;
    if !before.same_settings(&restored) || !full.same_settings(&read_group(&ids, dir)?) {
        return Err("Seuils rétablis, différence au contrôle complet.".into());
    }
    Ok(
        json!({"passed":observed,"restored":true,"keys":["F6","F7"],"checked":104,"tenths_mm":press,
        "previous":before.keys().iter().map(|s|s.values.press).collect::<Vec<_>>()}),
    )
}
fn copy_test(dir: &Path, recover: bool) -> Result<Value, String> {
    use firmware::Step::*;
    let target = Target {
        device: Device::Keyboard,
        id: 118,
        shifted: false,
    };
    let before = onboard::read(target, dir)?;
    if before.slot() != 1 || before.pid() != 0x02a6 || !before.layers_verified() {
        return Err("Vérifie le Huntsman et son profil actif.".into());
    }
    if recover {
        // An isolated directory contains only this check’s fixed F7 journal.
        let restored = firmware::restore(before, dir, synapse_running)?;
        return Ok(
            json!({"restored":true,"key":restored.action().description(),"free":firmware::read(dir)?.free}),
        );
    }
    let initial = firmware::read(dir)?;
    if before.action() != before.sibling()
        || before.action().description() != "F7"
        || !before.writable()
        || !initial.ids.is_empty()
        || firmware::has_backup(before, dir)
    {
        return Err(
            "Le contrôle de copie nécessite F7 d’origine et aucun emplacement occupé.".into(),
        );
    }
    let program = [Key(114, true), Delay(90), Key(114, false)];
    let written = firmware::install(before, &program, dir, synapse_running)?;
    let verified = written.action().macro_id() == Some(1)
        && written.sibling() == before.sibling()
        && written.same_bank(before);
    let restored = firmware::restore(written, dir, synapse_running)?;
    let info = firmware::read(dir)?;
    if !before.same_bank(restored)
        || before.action() != restored.action()
        || before.sibling() != restored.sibling()
        || info != initial
        || firmware::has_backup(restored, dir)
    {
        return Err("Restauration à vérifier.".into());
    }
    Ok(
        json!({"passed":verified,"restored":true,"key":"F7","macro_ids":info.ids,"free":info.free,"secondary":info.recyclable}),
    )
}
/// A short VU stream. Only read the render endpoint meter; no sound is
/// played, recorded or altered. Never leave custom frames on an unknown effect.
fn meter_test() -> Result<Value, String> {
    use rustsynapse::studio::{Motion, Movement, Scene};
    let prior = hardware::read(Device::Keyboard)?.ok_or("Clavier absent.")?;
    if prior.pid != 0x02a6
        || prior.effect != Some(rustsynapse::Effect::Static)
        || !prior.warnings.is_empty()
    {
        return Err("Essai réservé au Huntsman en éclairage fixe.".into());
    }
    let scene = Scene::default();
    let motion = Motion {
        effect: Movement::VuMeter,
        ..Default::default()
    };
    let meter = crate::microphone::OutputMeter::open()?;
    let sample = || motion.meter_frame(&scene, meter.peak()?);
    let output = hardware::StudioStream::reversible(&sample()?, prior.pid)?;
    let run = || -> Result<(), String> {
        for _ in 1..8 {
            std::thread::sleep(std::time::Duration::from_millis(167));
            if synapse_running() {
                return Err("Synapse a démarré.".into());
            }
            output.frame(&sample()?)?;
        }
        Ok(())
    };
    let result = run();
    output.finish(&scene)?;
    result?;
    if json!(hardware::read(Device::Keyboard)?) != json!(prior) {
        return Err("Contrôle de l’éclairage à vérifier.".into());
    }
    Ok(json!({"passed":true,"restored":true,"frames":8,"source":"windows_render_peak"}))
}

impl Check {
    pub(crate) fn run(self) -> Result<Value, String> {
        let path = Config::path()?;
        if synapse_running() {
            return Err("Ferme Synapse avant le contrôle.".into());
        }
        match self {
            Self::Read => {
                let dir = path.with_file_name("releve");
                let kb = keyboard(&dir);
                let m = mouse(&dir);
                Ok(json!({"keyboard":kb,"mouse":m,"dock":hardware::read_dock()}))
            }
            Self::Analog(recover) => group_test(&path.with_file_name("test-seuils"), recover),
            Self::Copy(recover) => copy_test(&path.with_file_name("test-copie"), recover),
            Self::Gamepad => crate::gamepad_output::verify_neutral()
                .map(|()| json!({"passed":true,"xinput_neutral":true,"removed":true})),
            Self::Depth => analog::depth::probe().map(|p| json!({"inspected":true,"depth":p})),
            Self::Sensor => hardware::inspect_mouse_tracking(),
            Self::Meter => meter_test(),
        }
    }
}
impl Control {
    pub(crate) fn check(&mut self, check: Check) -> Result<(), String> {
        if self.synapse()
            || self.waiting
            || self.streaming
            || self.indicating
            || self.trial.active()
            || self.dialog.is_some()
            || self.auto
            || self.armed
            || self.bindings.active()
            || self.energy.state.rule.is_some()
            || self.config != self.saved
            || self.load_error.is_some()
        {
            return Err(
                "Enregistre le profil et suspends les automatismes avant la vérification.".into(),
            );
        }
        if !self.send(Job::Check(check)) {
            return Err("Service USB indisponible.".into());
        }
        self.waiting = true;
        self.audit = json!({"pending":true});
        Ok(())
    }
}

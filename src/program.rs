//! Small, bounded expansion pass shared by activation, validation and export.
//! Escaping keeps legacy comma-delimited sequences compatible with arbitrary text.
use crate::shortcuts::{MAX_STEPS, Rule, split_repeat};
const MAX_DEPTH: usize = 12;
const MAX_CHARS: usize = 65536;

pub fn encode(s: &str) -> String {
    s.replace('%', "%25")
        .replace(',', "%2C")
        .replace('×', "%D7")
        .replace(' ', "%20")
}

pub fn decode(s: &str) -> Result<String, String> {
    let out = s
        .replace("%20", " ")
        .replace("%D7", "×")
        .replace("%2C", ",")
        .replace("%25", "%");
    if out.chars().any(char::is_control) {
        return Err("Caractère de contrôle interdit.".into());
    }
    Ok(out)
}

pub fn refers(sequence: &str, name: &str) -> bool {
    let (body, _) = split_repeat(sequence);
    body.split(',').any(|p| {
        (name.is_empty() && p.trim() == "Macro")
            || p.trim()
                .strip_prefix("Macro ")
                .and_then(|k| decode(k).ok())
                .as_deref()
                == Some(name)
    })
}

pub fn rename(sequence: &mut String, old: &str, new: &str) {
    if !refers(sequence, old) {
        return;
    }
    let (body, n) = split_repeat(sequence);
    let mut s = body
        .split(',')
        .map(|p| {
            if (old.is_empty() && p.trim() == "Macro")
                || p.trim()
                    .strip_prefix("Macro ")
                    .and_then(|k| decode(k).ok())
                    .as_deref()
                    == Some(old)
            {
                format!("Macro {}", encode(new))
            } else {
                p.trim().to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    if n != 1 {
        s.push_str(&format!(" ×{n}"))
    }
    *sequence = s;
}

#[derive(Default)]
struct Output {
    parts: Vec<String>,
    size: usize,
}

impl Output {
    fn push(&mut self, value: &str) -> Result<(), String> {
        if self.parts.len() >= MAX_STEPS || self.size + value.len() + 2 > MAX_CHARS {
            return Err("Séquence développée trop longue (512 étapes ou 64 Kio).".into());
        }
        self.size += value.len() + 2;
        self.parts.push(value.to_owned());
        Ok(())
    }
    fn repeat(&mut self, start: usize, times: u8) -> Result<(), String> {
        if self.parts.len() == start || !(1..=99).contains(&times) {
            return Err("Une boucle exige au moins une étape et 1 à 99 passages.".into());
        }
        let end = self.parts.len();
        if start + (end - start) * usize::from(times) > MAX_STEPS {
            return Err("Plus de 512 étapes après expansion.".into());
        }
        for _ in 1..times {
            for j in start..end {
                self.push(&self.parts[j].clone())?;
            }
        }
        Ok(())
    }
    fn append(
        &mut self,
        sequence: &str,
        rules: &[Rule],
        stack: &mut Vec<usize>,
    ) -> Result<(), String> {
        if sequence.len() > MAX_CHARS || stack.len() > MAX_DEPTH {
            return Err("Corps trop long ou plus de 12 appels imbriqués.".into());
        }
        let mut pairs = Vec::new();
        let start = self.parts.len();
        let (body, n) = split_repeat(sequence);
        for term in body.split(',').map(str::trim) {
            if let Some(times) = term.strip_prefix("Boucle ") {
                if pairs.len() >= MAX_DEPTH {
                    return Err("Limite de 12 boucles imbriquées.".into());
                }
                pairs.push((
                    self.parts.len(),
                    times
                        .parse::<u8>()
                        .map_err(|_| "Nombre de passages incorrect.")?,
                ));
            } else if term == "Fin boucle" {
                let (begin, count) = pairs.pop().ok_or("Fin de boucle isolée.")?;
                self.repeat(begin, count)?;
            } else if let Some(name) = term.strip_prefix("Macro ") {
                let name = decode(name)?;
                let mut matches = rules.iter().enumerate().filter(|(_, r)| r.name == name);
                let (index, rule) = matches
                    .next()
                    .ok_or_else(|| format!("Macro « {name} » introuvable."))?;
                if matches.next().is_some() {
                    return Err(format!("Nom de macro ambigu « {name} »."));
                }
                if stack.contains(&index) {
                    return Err(format!("Appel circulaire vers « {name} »."));
                }
                stack.push(index);
                self.append(&rule.sequence, rules, stack)?;
                stack.pop();
            } else {
                if term.is_empty() {
                    return Err("Étape vide. Choisis une action.".into());
                }
                self.push(term)?;
            }
        }
        if !pairs.is_empty() {
            return Err("Ajoute une fin de boucle.".into());
        }
        if !stack.is_empty() {
            self.repeat(start, n)?
        }
        Ok(())
    }
}

pub fn expand(sequence: &str, rules: &[Rule]) -> Result<String, String> {
    let mut out = Output::default();
    out.append(sequence, rules, &mut Vec::new())?;
    let mut text = out.parts.join(", ");
    let (_, n) = split_repeat(sequence);
    if !(1..=99).contains(&n) {
        return Err("Choisis 1 à 99 passages.".into());
    }
    if n > 1 {
        text.push_str(&format!(" ×{n}"))
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(name: &str, sequence: &str) -> Rule {
        Rule {
            name: name.into(),
            sequence: sequence.into(),
            ..Default::default()
        }
    }
    #[test]
    fn repeat_blocks_calls_and_rename() {
        let mut s = "Boucle 2, Macro A, Fin boucle, B ×3".to_owned();
        rename(&mut s, "A", "Copier, ×2");
        assert!(refers(&s, "Copier, ×2"));
        assert_eq!(
            expand(&s, &[rule("Copier, ×2", "Ctrl+C ×2")]).unwrap(),
            "Ctrl+C, Ctrl+C, Ctrl+C, Ctrl+C, B ×3"
        );
        for text in ["  café, × %D7 %2C %25 %20", "🎨  "] {
            assert_eq!(decode(&encode(text)).unwrap(), text)
        }
    }
    #[test]
    fn prevents_recursion_and_oversize_expansion() {
        let rules = [rule("A", "Macro B"), rule("B", "Macro A")];
        for s in [
            "Macro A",
            "Fin boucle",
            "Boucle 2, A",
            "Boucle 3, Fin boucle",
            "Boucle 99, Boucle 99, B, Fin boucle, Fin boucle",
            "Macro Z",
            "A ×0",
        ] {
            assert!(expand(s, &rules).is_err(), "{s}")
        }
    }

    #[test]
    fn rename_survives_an_empty_field_while_typing() {
        let mut s = String::from("Macro Avant, A ×2");
        rename(&mut s, "Avant", "");
        rename(&mut s, "", "Après, moi");
        assert_eq!(expand(&s, &[rule("Après, moi", "Z")]).unwrap(), "Z, A ×2");
    }
}

//! Windows "Français (France)" 0000040C, ISO keyboard, PC scan set 1.
//! Keep the keycap, text grammar and both Synapse XML versions consistent.
//! A comma always separates steps, so its public token is "Virgule".
use super::*;

// (physical scan code, Windows virtual key, keycap, macro token)
pub(crate) const PUNCTUATION: [(u16, u16, &str, &str); 12] = [
    (41, VK_OEM_7, "²", "²"),
    (12, VK_OEM_4, ")", ")"),
    (13, VK_OEM_PLUS, "=", "="),
    (26, VK_OEM_6, "^", "^"),
    (27, VK_OEM_1, "$", "$"),
    (40, VK_OEM_3, "ù", "ù"),
    (43, VK_OEM_5, "*", "*"),
    (86, VK_OEM_102, "<", "<"),
    (50, VK_OEM_COMMA, ",", "Virgule"),
    (51, VK_OEM_PERIOD, ";", ";"),
    (52, VK_OEM_2, ":", ":"),
    (53, VK_OEM_8, "!", "!"),
];

pub(crate) fn punctuation(key: u16) -> Option<&'static str> {
    PUNCTUATION.iter().find(|p| p.1 == key).map(|p| p.3)
}

pub(crate) const BROWSER: [(u16, &str, u16); 7] = [
    (VK_BROWSER_BACK, "Page précédente", 106),
    (VK_BROWSER_FORWARD, "Page suivante", 105),
    (VK_BROWSER_REFRESH, "Actualiser", 103),
    (VK_BROWSER_STOP, "Arrêter la page", 104),
    (VK_BROWSER_SEARCH, "Recherche web", 101),
    (VK_BROWSER_FAVORITES, "Favoris", 102),
    (VK_BROWSER_HOME, "Accueil web", 50),
];

pub(crate) fn browser_key(vk: u16) -> Option<&'static str> {
    BROWSER.iter().find(|p| p.0 == vk).map(|p| p.1)
}

pub(super) fn extra_key(upper: &str) -> Option<u16> {
    PUNCTUATION
        .iter()
        .map(|&(_, vk, _, name)| (vk, name))
        .chain(BROWSER.iter().map(|&(vk, name, _)| (vk, name)))
        .find(|(_, name)| name.to_uppercase() == upper)
        .map(|(vk, _)| vk)
}

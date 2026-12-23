//! Les touches des onglets, sous Windows : il n'y a pas de barre de menus pour
//! les porter. Celles-ci et rien d'autre ; le chat n'en emploie aucune.
//!
//! - Ctrl+Tab, Ctrl+Maj+Tab : onglet suivant, précédent ;
//! - Ctrl+1 à Ctrl+9 : l'onglet de ce rang ;
//! - Ctrl+W : fermer l'onglet (le chat ne se ferme pas).
//!
//! Quand le focus est dans la page du chat, c'est elle qui les lit
//! (`src/coque/onglets.ts`), avec la même règle.

#![cfg_attr(not(windows), allow(dead_code))]

const TAB: u32 = 0x09;
const ONE: u32 = 0x31;
const NINE: u32 = 0x39;
const W: u32 = 0x57;

/// L'entrée de menu que cette touche vaut (`coque::menu`). `code` : la touche
/// virtuelle de Windows, la même sur un clavier français, où les chiffres
/// demandent Maj. `other` : Alt ou la touche Windows, donc AltGr aussi.
pub fn gesture(code: u32, ctrl: bool, shift: bool, other: bool) -> Option<&'static str> {
    const RANKS: [&str; 9] = ["tab-1", "tab-2", "tab-3", "tab-4", "tab-5", "tab-6", "tab-7", "tab-8", "tab-9"];
    if !ctrl || other {
        return None;
    }
    match (code, shift) {
        (TAB, false) => Some("tab-next"),
        (TAB, true) => Some("tab-previous"),
        (W, false) => Some("tab-close"),
        (ONE..=NINE, false) => RANKS.get((code - ONE) as usize).copied(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_gestes_d_onglets_et_rien_d_autre() {
        assert_eq!(gesture(TAB, true, false, false), Some("tab-next"));
        assert_eq!(gesture(TAB, true, true, false), Some("tab-previous"));
        assert_eq!(gesture(W, true, false, false), Some("tab-close"));
        assert_eq!(gesture(ONE, true, false, false), Some("tab-1"));
        assert_eq!(gesture(NINE, true, false, false), Some("tab-9"));
        // Sans Ctrl, avec AltGr (Ctrl et Alt), avec Maj, ou une autre touche : à la page.
        for code in 0..=0xFFu32 {
            assert_eq!(gesture(code, false, false, false), None);
            assert_eq!(gesture(code, true, false, true), None);
            assert!(code == TAB || gesture(code, true, true, false).is_none());
            let known = [TAB, W].contains(&code) || (ONE..=NINE).contains(&code);
            assert_eq!(gesture(code, true, false, false).is_some(), known, "{code:#x}");
        }
    }
}

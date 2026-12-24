//! Les touches des onglets, sous Windows : il n'y a pas de barre de menus pour
//! les porter. Celles-ci et rien d'autre ; le chat n'en emploie aucune.
//!
//! - Ctrl+Tab, Ctrl+Maj+Tab : onglet suivant, précédent ;
//! - Ctrl+1 à Ctrl+9 : l'onglet de ce rang ;
//! - Ctrl+W : fermer l'onglet (le chat ne se ferme pas) ;
//! - Ctrl++, Ctrl+- et Ctrl+0 : la taille du texte du chat, que les onglets suivent.
//!
//! Quand le focus est dans la page du chat, c'est elle qui les lit
//! (`src/coque/onglets.ts`), avec la même règle ; la taille du texte, elle, est
//! réglée par WebView2.

#![cfg_attr(not(windows), allow(dead_code))]

const TAB: u32 = 0x09;
const ONE: u32 = 0x31;
const NINE: u32 = 0x39;
const W: u32 = 0x57;
const ZERO: u32 = 0x30;
/// La touche « + » : « = » sans Maj, sur un clavier français comme américain.
const PLUS: u32 = 0xBB;
const MINUS: u32 = 0xBD;
/// Celles du pavé numérique.
const PAD_ZERO: u32 = 0x60;
const PAD_PLUS: u32 = 0x6B;
const PAD_MINUS: u32 = 0x6D;

/// Tailles du texte de WebView2, celles de ses propres touches.
const ZOOMS: [f64; 17] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0];

/// Ce qu'une touche fait à la taille du texte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    In,
    Out,
    Reset,
}

/// Les touches de WebView2 pour la taille du texte, avec ou sans Maj pour « + » et
/// « - ». Sur un clavier français, « - » est la touche du 6 : comme dans le chat,
/// c'est le rang d'onglet qui l'a, et on réduit par le pavé numérique.
pub fn zoom(code: u32, ctrl: bool, shift: bool, other: bool) -> Option<Zoom> {
    if !ctrl || other {
        return None;
    }
    match (code, shift) {
        (PLUS, _) | (PAD_PLUS, false) => Some(Zoom::In),
        (MINUS, _) | (PAD_MINUS, false) => Some(Zoom::Out),
        (ZERO | PAD_ZERO, false) => Some(Zoom::Reset),
        _ => None,
    }
}

impl Zoom {
    /// La taille qui suit `current` : elle peut être entre deux crans.
    pub fn after(self, current: f64) -> f64 {
        const NEAR: f64 = 0.005;
        match self {
            Self::Reset => 1.0,
            Self::In => ZOOMS.into_iter().find(|zoom| *zoom > current + NEAR).unwrap_or(current),
            Self::Out => ZOOMS.into_iter().rev().find(|zoom| *zoom < current - NEAR).unwrap_or(current),
        }
    }
}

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

    #[test]
    fn la_taille_du_texte_sans_prendre_une_autre_touche() {
        // Clavier français : « + » demande Maj. Et le pavé numérique.
        for (code, shift, wanted) in [
            (PLUS, false, Zoom::In),
            (PLUS, true, Zoom::In),
            (PAD_PLUS, false, Zoom::In),
            (MINUS, false, Zoom::Out),
            (MINUS, true, Zoom::Out),
            (PAD_MINUS, false, Zoom::Out),
            (ZERO, false, Zoom::Reset),
            (PAD_ZERO, false, Zoom::Reset),
        ] {
            assert_eq!(zoom(code, true, shift, false), Some(wanted), "{code:#x}");
        }
        for code in 0..=0xFFu32 {
            for shift in [false, true] {
                // AltGr, c'est Ctrl et Alt : à la page.
                assert_eq!(zoom(code, true, shift, true), None);
                assert_eq!(zoom(code, false, shift, false), None);
                let both = zoom(code, true, shift, false).is_some() && gesture(code, true, shift, false).is_some();
                assert!(!both, "{code:#x} : deux gestes pour une touche");
            }
        }
        let known = (0..=0xFFu32).filter(|code| zoom(*code, true, false, false).is_some()).count();
        assert_eq!(known, 6);
    }

    #[test]
    fn la_taille_suivante() {
        assert_eq!(Zoom::In.after(1.0), 1.1);
        assert_eq!(Zoom::Out.after(1.0), 0.9);
        assert_eq!(Zoom::Reset.after(1.75), 1.0);
        // Entre deux crans, et tel que WebView2 arrondit.
        assert_eq!(Zoom::In.after(1.2), 1.25);
        assert_eq!(Zoom::Out.after(1.2), 1.1);
        assert_eq!(Zoom::In.after(1.100_000_023), 1.25);
        assert_eq!(Zoom::Out.after(0.669_999_9), 0.5);
        assert_eq!((Zoom::In.after(5.0), Zoom::Out.after(0.25)), (5.0, 0.25));
    }
}

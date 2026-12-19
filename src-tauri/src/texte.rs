//! Caractères invisibles et de mise en forme : une seule source pour le moteur
//! (#448). Trois règles s'en servent, chacune à sa façon :
//!
//! - un nom (personne, salon, équipe) fait seulement de caractères qui ne
//!   s'affichent pas est tenu pour absent ([`invisible`], #381) ;
//! - un nom de fichier, reçu ou envoyé, voit ses contrôles et ses caractères
//!   de mise en forme devenir « _ », mais garde ses espaces
//!   (`antivirus::visible_name`, #144, #371) ;
//! - le texte d'une notification du système perd ses contrôles du sens
//!   d'écriture, qu'elle ne sait pas isoler
//!   (`notifications::without_direction_controls`, #334).
//!
//! La page applique les mêmes règles (`hasVisibleText`, `attachmentName` et
//! `stripBidiControls`). De chaque côté, un essai compare les siennes à la
//! même liste, `src/lib/caracteres-invisibles.json`.

/// Contrôle du sens d'écriture (propriété Unicode Bidi_Control) : il marque,
/// force ou isole le sens d'écriture. U+061C, U+200E, U+200F, U+202A à U+202E
/// et U+2066 à U+2069 (#334).
pub(crate) fn is_direction_control(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Caractère de mise en forme invisible (catégorie Unicode Cf, Unicode 16) :
/// sens d'écriture, espaces sans chasse, marques. Les navigateurs les retirent
/// aussi des noms de fichiers téléchargés.
pub(crate) fn is_format(c: char) -> bool {
    matches!(
        c as u32,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// Séparateur de ligne ou de paragraphe (U+2028, U+2029) : il couperait un nom
/// en deux lignes.
pub(crate) fn is_line_separator(c: char) -> bool {
    matches!(c, '\u{2028}' | '\u{2029}')
}

/// Caractère qu'un texte ne montre pas (propriété Unicode
/// Default_Ignorable_Code_Point, Unicode 16, DerivedCoreProperties.txt) :
/// U+200B, U+2060, U+FEFF…, les contrôles du sens d'écriture et les
/// sélecteurs de variante.
pub(crate) fn is_default_ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFF8}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// Remplissage : un caractère qui se dessine comme un blanc sans en être un.
/// Les remplissages de hangeul (U+115F, U+1160, U+3164, U+FFA0) sont aussi
/// Default_Ignorable ; le braille vide (U+2800) ne l'est pas.
pub(crate) fn is_filler(c: char) -> bool {
    matches!(c, '\u{115F}' | '\u{1160}' | '\u{3164}' | '\u{FFA0}' | '\u{2800}')
}

/// Caractère qui ne s'affiche pas, ou seulement comme un blanc : espaces,
/// contrôles C0 et C1 (#468), caractères Default_Ignorable (contrôles du sens
/// d'écriture compris) et remplissages. Un nom fait seulement de ceux-là est
/// tenu pour absent (#381).
pub(crate) fn invisible(c: char) -> bool {
    c.is_whitespace() || c.is_control() || is_default_ignorable(c) || is_filler(c)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Une liste commune au moteur et à la page : `nom` (règle des noms),
    /// `fichier` (règle des noms de fichiers) ou `sens` (contrôles du sens
    /// d'écriture).
    pub(crate) fn listed(list: &str) -> impl Fn(char) -> bool {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../src/lib/caracteres-invisibles.json")).unwrap();
        let ranges: Vec<(u32, u32)> = json[list]
            .as_array()
            .unwrap_or_else(|| panic!("liste « {list} » absente"))
            .iter()
            .map(|range| {
                let range = range.as_str().unwrap();
                let (start, end) = range.split_once('-').unwrap_or((range, range));
                (u32::from_str_radix(start, 16).unwrap(), u32::from_str_radix(end, 16).unwrap())
            })
            .collect();
        move |c| ranges.iter().any(|&(start, end)| (start..=end).contains(&(c as u32)))
    }

    /// Tous les caractères d'Unicode.
    pub(crate) fn all_chars() -> impl Iterator<Item = char> {
        (0..=0x10FFFF).filter_map(char::from_u32)
    }

    /// Les règles des noms et du sens d'écriture, comparées à la liste commune
    /// sur tous les caractères. La page compare les siennes à la même liste
    /// (`src/lib/caracteres.test.ts`).
    #[test]
    fn liste_commune_des_noms_et_du_sens() {
        let (nom, sens) = (listed("nom"), listed("sens"));
        let differ: Vec<String> = all_chars()
            .filter(|&c| invisible(c) != nom(c) || is_direction_control(c) != sens(c))
            .map(|c| format!("U+{:04X}", c as u32))
            .collect();
        assert!(differ.is_empty(), "hors de la liste commune : {differ:?}");
    }

    /// Comment les classes s'emboîtent.
    #[test]
    fn classes_emboitees() {
        for c in all_chars() {
            if is_direction_control(c) {
                assert!(is_format(c) && is_default_ignorable(c), "U+{:04X}", c as u32);
            }
            if is_line_separator(c) {
                assert!(c.is_whitespace() && !is_format(c), "U+{:04X}", c as u32);
            }
        }
        assert!(['\u{115F}', '\u{1160}', '\u{3164}', '\u{FFA0}'].into_iter().all(is_default_ignorable));
        assert!(!is_default_ignorable('\u{2800}') && !is_format('\u{2800}') && invisible('\u{2800}'));
        // Les contrôles C0 et C1 (#468).
        assert!(['\u{1}', '\u{1B}', '\u{7F}', '\u{90}', '\u{9F}'].into_iter().all(invisible));
        for c in ['a', 'é', 'Ж', '\u{05E9}', '\u{0628}', '中', '7', '_', '😀'] {
            assert!(!invisible(c) && !is_format(c), "U+{:04X}", c as u32);
        }
    }
}

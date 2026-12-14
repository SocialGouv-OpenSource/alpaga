//! Typographie des textes que le moteur fait afficher (#250), comme ceux de
//! l'interface (#211) : une espace insécable (`\u{a0}`) après « et avant », et
//! devant : ; ? !. Avec une espace ordinaire, le navigateur peut couper la
//! ligne entre le guillemet ou le signe et le mot.
//!
//! L'essai lit les fichiers de `src/` et n'en garde que les chaînes, sans les
//! commentaires. Il écarte les journaux (`tracing`), que personne ne voit dans
//! l'app, le code des essais, et les textes envoyés dans les salons : les
//! autres clients les lisent tels quels.

use std::{fs, path::Path};

/// Textes envoyés dans les salons, laissés tels que les autres clients les lisent.
const SENT_TO_ROOMS: &[&str] = &["{title} : {url}"];

/// Macros des journaux.
const LOGS: &[&str] = &["trace", "debug", "info", "warn", "error"];

/// Une espace ordinaire (ou un retour à la ligne) là où il faut une insécable.
fn faute(text: &str) -> bool {
    let blank = |c: char| matches!(c, ' ' | '\t' | '\r' | '\n');
    let chars: Vec<char> = text.chars().collect();
    (1..chars.len()).any(|i| {
        let (before, c) = (chars[i - 1], chars[i]);
        (before == '«' && blank(c))
            || (blank(before) && c == '»')
            || (blank(before)
                && matches!(c, ':' | ';' | '?' | '!')
                && !chars.get(i + 1).is_some_and(|next| next.is_alphanumeric()))
    })
}

/// Une chaîne du code, avec sa ligne.
#[derive(Debug, PartialEq)]
struct Literal {
    line: usize,
    text: String,
}

/// Les chaînes d'un fichier Rust que l'app peut montrer : hors commentaires,
/// journaux et code des essais (`#[cfg(test)]`). Les échappements sont lus :
/// `\u{a0}` est bien une espace insécable.
fn strings(source: &str) -> Vec<Literal> {
    let chars: Vec<char> = source.chars().collect();
    let mut found = Vec::new();
    let mut line = 1;
    let mut i = 0;
    // Délimiteurs ouverts : vrai quand leur contenu est écarté.
    let mut open: Vec<bool> = Vec::new();
    // Le prochain délimiteur ouvre une macro de journal, ou un bloc d'essais.
    let mut log_call = false;
    let mut test_block = false;
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let excluded = open.last().copied().unwrap_or(false);
        match c {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if next == Some('/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if next == Some('*') => {
                let mut depth = 0;
                while i < chars.len() {
                    if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                        depth += 1;
                        i += 2;
                    } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        line += usize::from(chars[i] == '\n');
                        i += 1;
                    }
                }
            }
            '"' => {
                let (text, end, lines) = read_string(&chars, i + 1);
                if !excluded {
                    found.push(Literal { line, text });
                }
                line += lines;
                i = end;
            }
            '\'' => {
                // Caractère ('a', '"', '\n', '\u{a0}') ou durée de vie ('static).
                if next == Some('\\') {
                    i += 3;
                    while i < chars.len() && chars[i] != '\'' {
                        i += 1;
                    }
                    i += 1;
                } else if chars.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            '#' if source_at(&chars, i, "#[cfg(test)]") => {
                test_block = true;
                i += "#[cfg(test)]".len();
            }
            '(' | '[' | '{' => {
                open.push(excluded || log_call || (c == '{' && test_block));
                log_call = false;
                if c == '{' {
                    test_block = false;
                }
                i += 1;
            }
            ')' | ']' | '}' => {
                open.pop();
                i += 1;
            }
            ';' => {
                test_block = false;
                i += 1;
            }
            c if ident(c) && (i == 0 || !ident(chars[i - 1])) => {
                let start = i;
                while i < chars.len() && ident(chars[i]) {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                // Chaînes brutes et d'octets : r"…", r#"…"#, b"…", br"…", b'…'.
                let hashes = chars[i..].iter().take_while(|&&c| c == '#').count();
                if matches!(word.as_str(), "r" | "br") && chars.get(i + hashes) == Some(&'"') {
                    let (text, end, lines) = read_raw(&chars, i + hashes + 1, hashes);
                    if word == "r" && !excluded {
                        found.push(Literal { line, text });
                    }
                    line += lines;
                    i = end;
                } else if word == "b" && matches!(chars.get(i), Some('"') | Some('\'')) {
                    if chars[i] == '"' {
                        let (_, end, lines) = read_string(&chars, i + 1);
                        line += lines;
                        i = end;
                    }
                } else {
                    // Macro de journal : `warn!(…)`, `tracing::warn!(…)`, pas `error != x`.
                    let skip = |mut n: usize| {
                        while chars.get(n).is_some_and(|c| c.is_whitespace()) {
                            n += 1;
                        }
                        n
                    };
                    let bang = skip(i);
                    log_call = LOGS.contains(&word.as_str())
                        && chars.get(bang) == Some(&'!')
                        && matches!(chars.get(skip(bang + 1)), Some('(' | '[' | '{'));
                }
            }
            _ => i += 1,
        }
    }
    found
}

fn source_at(chars: &[char], at: usize, text: &str) -> bool {
    text.chars().enumerate().all(|(n, c)| chars.get(at + n) == Some(&c))
}

/// Une chaîne ordinaire, échappements lus. Rend son texte, l'indice qui suit
/// le guillemet fermant et le nombre de retours à la ligne traversés.
fn read_string(chars: &[char], mut i: usize) -> (String, usize, usize) {
    let mut text = String::new();
    let mut lines = 0;
    while i < chars.len() {
        match chars[i] {
            '"' => return (text, i + 1, lines),
            '\\' => {
                i += 1;
                match chars.get(i) {
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some('r') => text.push('\r'),
                    Some('u') => {
                        let close = (i..chars.len()).find(|&n| chars[n] == '}').unwrap_or(i);
                        let hex: String = chars.get(i + 2..close).unwrap_or_default().iter().collect();
                        text.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                        i = close;
                    }
                    Some('\n') => {
                        // Suite à la ligne : les blancs du début sont sautés.
                        lines += 1;
                        while chars.get(i + 1).is_some_and(|c| c.is_whitespace()) {
                            i += 1;
                            lines += usize::from(chars[i] == '\n');
                        }
                    }
                    Some(&other) => text.push(other),
                    None => break,
                }
                i += 1;
            }
            other => {
                lines += usize::from(other == '\n');
                text.push(other);
                i += 1;
            }
        }
    }
    (text, i, lines)
}

/// Une chaîne brute (`r#"…"#`), sans échappement.
fn read_raw(chars: &[char], mut i: usize, hashes: usize) -> (String, usize, usize) {
    let mut text = String::new();
    let mut lines = 0;
    while i < chars.len() {
        if chars[i] == '"' && (1..=hashes).all(|n| chars.get(i + n) == Some(&'#')) {
            return (text, i + 1 + hashes, lines);
        }
        lines += usize::from(chars[i] == '\n');
        text.push(chars[i]);
        i += 1;
    }
    (text, i, lines)
}

/// Les fautes des fichiers d'un dossier : « fichier:ligne : texte ».
fn visit(dir: &Path, faults: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            visit(&path, faults);
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy();
        if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        let shown = path.strip_prefix(env!("CARGO_MANIFEST_DIR")).unwrap_or(&path).display().to_string();
        for literal in strings(&source) {
            if faute(&literal.text) && !SENT_TO_ROOMS.contains(&literal.text.as_str()) {
                faults.push(format!("{shown}:{} : {}", literal.line, literal.text.trim()));
            }
        }
    }
}

#[test]
fn insecables_dans_les_textes_du_moteur() {
    let mut faults = Vec::new();
    visit(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut faults);
    assert!(
        faults.is_empty(),
        "espace ordinaire là où il faut une insécable (\\u{{a0}}), dans {} textes :\n{}",
        faults.len(),
        faults.join("\n")
    );
}

#[test]
fn ce_qui_est_une_faute() {
    for text in ["Erreur : {e}", "« canal »", "le canal « {name} » a été créé", "Fin !", "Vraiment ?", "a ;", "fin :"]
    {
        assert!(faute(text), "{text}");
    }
    for text in [
        "Erreur\u{a0}: {e}",
        "«\u{a0}canal\u{a0}»",
        "Fin\u{a0}!",
        "{state:?}",
        "https://exemple.fr",
        "a :b",
        "12 h 30",
        "",
    ] {
        assert!(!faute(text), "{text}");
    }
}

#[test]
fn seules_les_chaines_montrables_sont_lues() {
    let source = r##"// Un commentaire : écarté.
/* Un bloc : écarté, /* imbriqué : aussi */ toujours écarté. */
fn f() -> Result<()> {
    tracing::warn!("journal : écarté {}", "aussi : écarté");
    warn!(
        "journal sur plusieurs lignes : écarté"
    );
    let c = '"';
    let l: &'static str = "montré : 9";
    let r = r#"brut : 10"#;
    let e = "échappé\u{a0}: bon";
    let suite = "sur deux \
                 lignes : 12";
    let octets = b"octets : écartés";
    Err(anyhow!("erreur « {x} » : 15"))
}
#[cfg(test)]
mod tests {
    const T: &str = "essai : écarté";
}
fn g() {
    let apres = "après les essais : 22";
    if error != 0 { return Err(anyhow!("pas un journal : 23")); }
}
"##;
    let shown: Vec<(usize, String)> =
        strings(source).into_iter().filter(|l| faute(&l.text)).map(|l| (l.line, l.text)).collect();
    let expected: Vec<(usize, String)> = [
        (9, "montré : 9"),
        (10, "brut : 10"),
        (12, "sur deux lignes : 12"),
        (15, "erreur « {x} » : 15"),
        (22, "après les essais : 22"),
        (23, "pas un journal : 23"),
    ]
    .into_iter()
    .map(|(line, text)| (line, text.to_owned()))
    .collect();
    assert_eq!(shown, expected);
}

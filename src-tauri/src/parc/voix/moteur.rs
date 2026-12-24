//! La reconnaissance de la parole, sur le poste : un modèle Whisper au format
//! CTranslate2, lu tel quel par `ct2rs-sys`. Seul fichier à toucher cette bibliothèque :
//! ce qui l'appelle est derrière la fonction Cargo `voix`, le reste se compile et s'essaie
//! sans elle.
//!
//! Prototype pour mesurer. Le son entre en mono, 16 kHz, 16 bits, et ressort en
//! texte. Rien n'est écrit nulle part. Le spectrogramme et les jetons sont faits
//! ici : cela tient en deux pages, et évite plusieurs dépendances.

use std::{collections::HashMap, f64::consts::PI, path::Path};

use anyhow::{Context, Result, ensure};
#[cfg(feature = "voix")]
use ct2rs_sys::{ComputeType, Config, Device, StorageView, Whisper, WhisperOptions};

pub const RATE: usize = 16_000;
/// Ce qu'un segment peut durer : au-delà, il est refusé.
pub const MAX_SECONDS: usize = 13;
const FFT: usize = 400;
const HOP: usize = 160;
const MELS: usize = 80;
/// Images de dix millisecondes, en une seconde.
const FRAMES: usize = RATE / HOP;
/// En dessous de ce niveau, il n'y a rien à entendre.
const SILENCE: f32 = 0.006;
/// La liste des jetons d'un modèle pèse 2 à 3 Mio.
const MAX_TOKENS: u64 = 16 * 1024 * 1024;
/// Jetons d'indices au plus : chacun allonge le calcul.
const MAX_HINTS: usize = 120;

/// Combien de secondes le modèle reçoit ; ce qui manque au son est du silence. Whisper a appris
/// sur trente.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(try_from = "usize")]
pub enum Input {
    #[default]
    Full,
    /// Tout juste une phrase : plus vite lu, mais des phrases s'y perdent.
    Short,
}

impl Input {
    pub fn seconds(self) -> usize {
        match self {
            Self::Full => 30,
            Self::Short => MAX_SECONDS,
        }
    }
}

impl TryFrom<usize> for Input {
    type Error = &'static str;

    fn try_from(seconds: usize) -> Result<Self, Self::Error> {
        [Self::Full, Self::Short].into_iter().find(|input| input.seconds() == seconds).ok_or("ni 30 ni 13 secondes")
    }
}

/// Le modèle de ce dossier, prêt à lire. `threads` : fils de calcul.
#[cfg(feature = "voix")]
pub fn load(folder: &Path, threads: usize) -> Result<Box<dyn super::Reader>> {
    Ok(Box::new(Engine::load(folder, threads)?))
}

/// Les essais ordinaires compilent la voix sans sa bibliothèque : aucun modèle à charger.
#[cfg(not(feature = "voix"))]
pub fn load(_folder: &Path, _threads: usize) -> Result<Box<dyn super::Reader>> {
    anyhow::bail!("app construite sans la voix")
}

#[cfg(feature = "voix")]
struct Engine {
    model: Whisper,
    tokens: Tokens,
    mel: Mel,
}

#[cfg(feature = "voix")]
impl Engine {
    fn load(folder: &Path, threads: usize) -> Result<Self> {
        let config = Config {
            device: Device::CPU,
            compute_type: ComputeType::INT8,
            num_threads_per_replica: threads,
            ..Config::default()
        };
        Ok(Self {
            tokens: Tokens::read(&folder.join("tokenizer.json"))?,
            model: Whisper::new(folder, config).context("modèle illisible")?,
            mel: Mel::new(),
        })
    }
}

#[cfg(feature = "voix")]
impl super::Reader for Engine {
    fn read(&self, sound: &[i16], hints: &str, input: Input) -> Result<String> {
        let Some(sound) = audible(sound)? else { return Ok(String::new()) };
        let (shape, mut features) = self.mel.of(&sound, input);
        let view = StorageView::new(&shape, &mut features, Device::CPU)?;
        let prompt = self.tokens.prompt(hints);
        let options = WhisperOptions {
            beam_size: 3,
            max_length: prompt.len() + 52,
            return_no_speech_prob: true,
            ..WhisperOptions::default()
        };
        let results = self.model.generate(&view, &[prompt], &options)?;
        let Some(result) = results.first().filter(|result| result.no_speech_prob < 0.85) else {
            return Ok(String::new());
        };
        Ok(result.sequences.first().map(|sequence| self.tokens.join(sequence)).unwrap_or_default())
    }
}

/// Le son, entre −1 et 1 ; rien s'il n'y a que du silence.
fn audible(sound: &[i16]) -> Result<Option<Vec<f32>>> {
    ensure!(sound.len() <= MAX_SECONDS * RATE, "segment trop long");
    let sound: Vec<f32> = sound.iter().map(|value| f32::from(*value) / 32768.0).collect();
    Ok(sound.iter().any(|value| value.abs() >= SILENCE).then_some(sound))
}

/// Les jetons du modèle : des octets, écrits avec un alphabet à eux (celui de GPT-2).
struct Tokens {
    known: HashMap<String, ()>,
    longest: usize,
}

impl Tokens {
    fn read(path: &Path) -> Result<Self> {
        let file: serde_json::Value =
            serde_json::from_slice(&super::read(path, MAX_TOKENS).context("jetons absents")?)?;
        let vocabulary = file["model"]["vocab"].as_object().context("jetons illisibles")?;
        let longest = vocabulary.keys().map(|token| token.chars().count()).max().unwrap_or(0);
        Ok(Self { known: vocabulary.keys().map(|token| (token.clone(), ())).collect(), longest })
    }

    /// Le caractère qui écrit cet octet dans un jeton.
    fn letter(byte: u8) -> char {
        let printable = |b: u8| (33..=126).contains(&b) || (161..=172).contains(&b) || b >= 174;
        if printable(byte) {
            return char::from(byte);
        }
        let rank = (0..byte).filter(|b| !printable(*b)).count() as u32;
        char::from_u32(256 + rank).unwrap_or('?')
    }

    /// Découpe un texte en jetons connus, le plus long d'abord : assez pour des indices.
    fn split(&self, text: &str) -> Vec<String> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        let letters: Vec<char> = format!(" {}", text.trim()).bytes().map(Self::letter).collect();
        let (mut tokens, mut at) = (Vec::new(), 0);
        while at < letters.len() {
            let most = self.longest.min(letters.len() - at);
            let token = (1..=most)
                .rev()
                .map(|length| letters[at..at + length].iter().collect::<String>())
                .find(|token| self.known.contains_key(token));
            at += token.as_ref().map_or(1, |token| token.chars().count());
            tokens.extend(token);
        }
        tokens
    }

    /// Ce que le modèle lit avant le son : les indices, puis ce qu'on lui demande.
    fn prompt(&self, hints: &str) -> Vec<String> {
        let mut prompt: Vec<String> = Vec::new();
        let hints = self.split(hints);
        if !hints.is_empty() {
            prompt.push("<|startofprev|>".into());
            prompt.extend(hints.into_iter().take(MAX_HINTS));
        }
        prompt.extend(["<|startoftranscript|>", "<|fr|>", "<|transcribe|>", "<|notimestamps|>"].map(String::from));
        prompt
    }

    fn join(&self, tokens: &[String]) -> String {
        let bytes: HashMap<char, u8> = (0..=255).map(|byte| (Self::letter(byte), byte)).collect();
        let text = tokens.iter().filter(|token| !token.starts_with("<|")).flat_map(|token| token.chars());
        let raw: Vec<u8> = text.filter_map(|letter| bytes.get(&letter).copied()).collect();
        String::from_utf8_lossy(&raw).trim().to_owned()
    }
}

/// Le spectrogramme de Whisper : quatre-vingts bandes, dix millisecondes par image.
struct Mel {
    window: Vec<f64>,
    /// Pour chaque bande, sa première fréquence et ses poids.
    bands: Vec<(usize, Vec<f64>)>,
}

impl Mel {
    fn new() -> Self {
        // Échelle de Slaney : droite jusqu'à 1 000 Hz, logarithmique au-dessus.
        let step = 6.4f64.ln() / 27.0;
        let hertz = |mel: f64| if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * (step * (mel - 15.0)).exp() };
        let top = 15.0 + (RATE as f64 / 2.0 / 1000.0).ln() / step;
        let edges: Vec<f64> = (0..MELS + 2).map(|i| hertz(top * i as f64 / (MELS + 1) as f64)).collect();
        let bands = edges
            .windows(3)
            .map(|edge| {
                let weight = |bin: usize| {
                    let hz = (bin * RATE) as f64 / FFT as f64;
                    let rise = (hz - edge[0]) / (edge[1] - edge[0]);
                    let fall = (edge[2] - hz) / (edge[2] - edge[1]);
                    rise.min(fall).max(0.0) * 2.0 / (edge[2] - edge[0])
                };
                let first = (0..=FFT / 2).find(|bin| weight(*bin) > 0.0).unwrap_or(0);
                (first, (first..=FFT / 2).map(weight).take_while(|w| *w > 0.0).collect())
            })
            .collect();
        let window = (0..FFT).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / FFT as f64).cos()).collect();
        Self { window, bands }
    }

    /// Les données d'un son pour le modèle, et leur forme.
    fn of(&self, sound: &[f32], input: Input) -> ([usize; 3], Vec<f32>) {
        let frames = input.seconds() * FRAMES;
        // L'image est centrée sur son instant : le début se prolonge en miroir.
        let half = FFT / 2;
        let at = |i: isize| sound.get(i.unsigned_abs()).copied().map_or(0.0, f64::from);
        // Au-delà du son, tout est silence : une seule valeur, inutile à calculer.
        let used = (sound.len() / HOP + 3).min(frames);
        let mut out = vec![1e-10f64.log10(); MELS * frames];
        for frame in 0..used {
            let start = (frame * HOP) as isize - half as isize;
            let samples: Vec<(f64, f64)> = (0..FFT).map(|i| (at(start + i as isize) * self.window[i], 0.0)).collect();
            let power: Vec<f64> = fft(&samples).iter().take(half + 1).map(|(re, im)| re * re + im * im).collect();
            for (band, (first, weights)) in self.bands.iter().enumerate() {
                let energy: f64 = weights.iter().zip(&power[*first..]).map(|(w, p)| w * p).sum();
                out[band * frames + frame] = energy.max(1e-10).log10();
            }
        }
        let loudest = out.iter().copied().fold(f64::MIN, f64::max);
        let features = out.iter().map(|value| ((value.max(loudest - 8.0) + 4.0) / 4.0) as f32).collect();
        ([1, MELS, frames], features)
    }
}

/// Transformée de Fourier, par facteurs premiers (400 = 2⁴ × 5²).
fn fft(input: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let n = input.len();
    if n == 1 {
        return input.to_vec();
    }
    let factor = (2..=n).find(|f| n.is_multiple_of(*f)).unwrap_or(n);
    let size = n / factor;
    let parts: Vec<Vec<(f64, f64)>> =
        (0..factor).map(|r| fft(&input.iter().skip(r).step_by(factor).copied().collect::<Vec<_>>())).collect();
    (0..n)
        .map(|k| {
            parts.iter().enumerate().fold((0.0, 0.0), |(re, im), (r, part)| {
                let (sin, cos) = (-2.0 * PI * (r * k % n) as f64 / n as f64).sin_cos();
                let (a, b) = part[k % size];
                (re + a * cos - b * sin, im + a * sin + b * cos)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une note pure tombe dans sa fréquence, et dans la bonne bande.
    #[test]
    fn une_note_tombe_dans_sa_bande() {
        let note = |hz: f64| -> Vec<f32> {
            (0..RATE).map(|i| (0.5 * (2.0 * PI * hz * i as f64 / RATE as f64).sin()) as f32).collect()
        };
        let wave: Vec<(f64, f64)> = note(1000.0).iter().take(FFT).map(|v| (f64::from(*v), 0.0)).collect();
        let power: Vec<f64> = fft(&wave).iter().take(FFT / 2).map(|(re, im)| re * re + im * im).collect();
        let peak = (0..power.len()).max_by(|a, b| power[*a].total_cmp(&power[*b])).unwrap();
        assert_eq!(peak, 25);
        let mel = Mel::new();
        assert_eq!(mel.bands.len(), MELS);
        let loudest = |sound: &[f32]| {
            let ([_, _, frames], out) = mel.of(sound, Input::Full);
            // Le silence ajouté après le son est au plancher.
            assert!(out[frames - 1] <= out[50]);
            (0..MELS).max_by(|a, b| out[a * frames + 50].total_cmp(&out[b * frames + 50])).unwrap()
        };
        let bands = [200.0, 1000.0, 4000.0].map(|hz| loudest(&note(hz)));
        assert!(bands.is_sorted() && bands[0] < bands[1] && bands[1] < bands[2], "{bands:?}");
    }

    /// L'entrée courte ne retire que du silence : la plus longue des phrases y tient, et ses images
    /// sont celles de l'entrée entière.
    #[test]
    fn l_entree_courte_ne_retire_que_du_silence() {
        let mel = Mel::new();
        let sound: Vec<f32> = (0..2 * RATE).map(|i| (0.5 * (i as f64 / 7.0).sin()) as f32).collect();
        let (whole, full) = mel.of(&sound, Input::Full);
        let (shape, short) = mel.of(&sound, Input::Short);
        assert_eq!((whole, full.len()), ([1, 80, 3000], 80 * 3000));
        assert_eq!((shape, short.len()), ([1, 80, 1300], 80 * 1300));
        for band in 0..MELS {
            let (of_full, of_short) = (&full[band * 3000..][..3000], &short[band * 1300..][..1300]);
            assert_eq!(of_full[..1300], *of_short);
            assert!(of_full[1300..].iter().all(|value| *value == of_full[1299]));
        }
        // La plus longue phrase remplit l'entrée courte, sans la dépasser.
        assert_eq!(mel.of(&vec![0.5; MAX_SECONDS * RATE], Input::Short).0, shape);
    }

    /// Les jetons écrivent des octets : les accents font l'aller-retour.
    #[test]
    fn les_jetons_font_l_aller_retour() {
        let known = ["ĠGa", "let", "Ġ", "Ã", "©", "t"].map(|token| (token.to_owned(), ())).into();
        let tokens = Tokens { known, longest: 3 };
        assert_eq!(tokens.split("Galet été"), ["ĠGa", "let", "Ġ", "Ã", "©", "t", "Ã", "©"]);
        assert_eq!(tokens.join(&tokens.split("Galet été")), "Galet été");
        assert_eq!(tokens.join(&["<|fr|>".into(), "ĠGa".into(), "let".into()]), "Galet");
        assert!(tokens.split("  ").is_empty());
        // Les indices sont bornés, et viennent avant la demande.
        assert_eq!(tokens.prompt(""), ["<|startoftranscript|>", "<|fr|>", "<|transcribe|>", "<|notimestamps|>"]);
        let prompt = tokens.prompt(&"Galet ".repeat(MAX_HINTS));
        assert_eq!((prompt.len(), prompt[0].as_str()), (MAX_HINTS + 5, "<|startofprev|>"));
    }

    /// Le fichier de jetons du modèle : lu s'il est entier, refusé sinon.
    #[test]
    fn les_jetons_se_lisent_dans_leur_fichier() {
        let path = std::env::temp_dir().join(format!("alpaga-jetons-{}.json", std::process::id()));
        std::fs::write(&path, r#"{"model":{"vocab":{"ĠGa":0,"let":1}}}"#).unwrap();
        let tokens = Tokens::read(&path).unwrap();
        assert_eq!((tokens.longest, tokens.split("Galet")), (3, vec!["ĠGa".into(), "let".into()]));
        std::fs::write(&path, r#"{"model":{}}"#).unwrap();
        assert!(Tokens::read(&path).is_err());
        std::fs::remove_file(&path).unwrap();
        assert!(Tokens::read(&path).is_err());
    }

    /// La bibliothèque est bien là : un dossier sans modèle est un refus, pas une chute de l'app.
    #[cfg(feature = "voix")]
    #[test]
    fn un_dossier_sans_modele_est_refuse() {
        let folder = std::env::temp_dir().join(format!("alpaga-sans-modele-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("tokenizer.json"), r#"{"model":{"vocab":{"a":0}}}"#).unwrap();
        let refused = load(&folder, 1).err().map(|error| error.to_string());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(refused.as_deref(), Some("modèle illisible"));
    }

    /// Un silence ne se lit pas ; un son trop long est refusé.
    #[test]
    fn le_silence_ne_se_lit_pas() {
        assert!(audible(&[0, 100, -100]).unwrap().is_none());
        assert_eq!(audible(&[0, 16_384]).unwrap(), Some(vec![0.0, 0.5]));
        assert!(audible(&vec![0; MAX_SECONDS * RATE + 1]).is_err());
    }
}

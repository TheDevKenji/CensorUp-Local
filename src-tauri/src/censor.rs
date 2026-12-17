//! Decides which parts of the audio get muted, from the transcribed words.

use crate::transcribe::Word;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuteRange {
    /// Seconds.
    pub start: f64,
    pub end: f64,
    pub word: String,
    /// Inside the "only censor within a specific range" window (always true when the range is off).
    pub in_range: bool,
    /// Gets the sound effect instead of plain silence.
    pub beep: bool,
}

#[derive(Debug, Clone)]
pub struct CensorOptions {
    pub blocked: Vec<String>,
    /// (start, end) in seconds, when "Only censor within a specific range" is on.
    pub range: Option<(f64, f64)>,
    /// "Only apply sound effect within range": censor everywhere, but only beep inside the range.
    pub beep_only_in_range: bool,
    pub has_beep: bool,
    /// How much of each word stays audible at the start / end (0.0 - 0.5).
    pub keep_start: f64,
    pub keep_end: f64,
}

const MIN_KEEP_SECONDS: f64 = 0.00001;
/// Small padding so the cut isn't razor sharp.
const PAD: f64 = 0.02;

/// Lower-cases and strips surrounding punctuation, like the original app did.
pub fn clean_word(text: &str) -> String {
    text.trim()
        .trim_matches(|c: char| ".!?,\":;`()[]{}".contains(c))
        .trim()
        .to_lowercase()
}

/// Whisper sometimes writes swear words already bleeped, like "f***" or "f**king".
/// Treat '*' as "any letters" so those still get muted.
fn star_match(pattern: &str, word: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let w: Vec<char> = word.chars().collect();
    // Classic wildcard match where '*' matches one or more characters.
    fn go(p: &[char], w: &[char]) -> bool {
        match p.first() {
            None => w.is_empty(),
            Some('*') => {
                let rest = {
                    let mut i = 0;
                    while i < p.len() && p[i] == '*' {
                        i += 1;
                    }
                    &p[i..]
                };
                (1..=w.len()).any(|k| go(rest, &w[k..]))
            }
            Some(c) => !w.is_empty() && w[0] == *c && go(&p[1..], &w[1..]),
        }
    }
    go(&p, &w)
}

pub fn is_blocked(clean: &str, blocked: &[String]) -> bool {
    if clean.is_empty() {
        return false;
    }
    if blocked.iter().any(|b| b == clean) {
        return true;
    }
    // Only treat as a bleeped word if there is at least one real letter too.
    if clean.contains('*') && clean.chars().any(|c| c.is_alphabetic()) {
        return blocked.iter().any(|b| star_match(clean, b));
    }
    false
}

pub fn find_mute_ranges(words: &[Word], opt: &CensorOptions) -> Vec<MuteRange> {
    let range = opt.range.filter(|(a, b)| b > a);
    let beep_only_in_range = opt.beep_only_in_range && range.is_some();
    let keep_start_frac = opt.keep_start.clamp(0.0, 0.5);
    let keep_end_frac = opt.keep_end.clamp(0.0, 0.5);

    let mut out = Vec::new();
    for w in words {
        let clean = clean_word(&w.text);
        if !is_blocked(&clean, &opt.blocked) {
            continue;
        }
        let mut in_range = true;
        if let Some((rs, re)) = range {
            in_range = w.start >= rs && w.start <= re;
            if !beep_only_in_range && !in_range {
                // Range-only mode: words outside the window are left alone.
                continue;
            }
        }

        let dur = w.end - w.start;
        let mut keep_start = dur * keep_start_frac;
        let mut keep_end = dur * keep_end_frac;
        if keep_start < MIN_KEEP_SECONDS {
            keep_start = 0.0;
        }
        if keep_end < MIN_KEEP_SECONDS {
            keep_end = 0.0;
        }
        let mut start = (w.start + keep_start - PAD).max(0.0);
        let mut end = w.end - keep_end + PAD;
        if end <= start {
            // Word too short for the fractions: mute the whole thing.
            start = (w.start - 0.15).max(0.0);
            end = w.end + 0.18;
        }

        let beep = opt.has_beep && (!beep_only_in_range || in_range);
        log_info!("Muted word: {} at {:.2}-{:.2}", w.text, start, end);
        out.push(MuteRange { start, end, word: clean, in_range, beep });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(t: &str, s: f64, e: f64) -> Word {
        Word { text: t.into(), start: s, end: e }
    }

    #[test]
    fn matches_words() {
        let b = vec!["fuck".to_string(), "fucking".to_string()];
        assert!(is_blocked(&clean_word(" Fuck!"), &b));
        assert!(is_blocked(&clean_word("f***"), &b));
        assert!(is_blocked(&clean_word("f**king,"), &b));
        assert!(!is_blocked(&clean_word("duck"), &b));
        assert!(!is_blocked(&clean_word("***"), &b));
    }

    #[test]
    fn keeps_start_and_end() {
        let opt = CensorOptions {
            blocked: vec!["fuck".into()],
            range: None,
            beep_only_in_range: false,
            has_beep: true,
            keep_start: 0.2,
            keep_end: 0.2,
        };
        let r = find_mute_ranges(&[w("fuck", 1.0, 2.0), w("hello", 2.0, 3.0)], &opt);
        assert_eq!(r.len(), 1);
        assert!((r[0].start - 1.18).abs() < 1e-9);
        assert!((r[0].end - 1.82).abs() < 1e-9);
        assert!(r[0].beep);
    }

    /// Full pipeline on a real file (downloads the model the first time):
    /// set CENSORUP_TEST_MEDIA (and optionally CENSORUP_TEST_BEEP, CENSORUP_TEST_MODEL), then
    /// `cargo test --release -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn end_to_end() {
        let media = std::path::PathBuf::from(std::env::var("CENSORUP_TEST_MEDIA").expect("CENSORUP_TEST_MEDIA"));
        let beep = std::env::var("CENSORUP_TEST_BEEP").ok().map(std::path::PathBuf::from);
        let model_name = std::env::var("CENSORUP_TEST_MODEL").unwrap_or_else(|_| "small".into());
        let model = crate::transcribe::ensure_model(&model_name, |p| {
            if p as i64 % 10 == 0 {
                println!("download {p}%")
            }
        })
        .unwrap();
        let pcm = crate::ffmpeg::decode_for_whisper(&media).unwrap();
        let t = std::time::Instant::now();
        let words = crate::transcribe::transcribe(&model, &pcm, |p| println!("progress {p}%")).unwrap();
        println!("transcribed in {:?}", t.elapsed());
        for w in &words {
            println!("{:>7.2} {:>7.2}  {}", w.start, w.end, w.text);
        }
        let opt = CensorOptions {
            blocked: crate::config::parse_words(crate::config::DEFAULT_WORDS),
            range: None,
            beep_only_in_range: false,
            has_beep: beep.is_some(),
            keep_start: 0.12,
            keep_end: 0.12,
        };
        let ranges = find_mute_ranges(&words, &opt);
        println!("{ranges:#?}");
        assert!(!ranges.is_empty());
        let dir = std::env::temp_dir().join("CensorUp-Local").join("e2e");
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out_censored.mp4");
        crate::ffmpeg::build_censored_output(&media, &ranges, beep.as_deref(), &out, &dir).unwrap();
        println!("wrote {}", out.display());
    }

    #[test]
    fn range_modes() {
        let words = [w("fuck", 1.0, 1.5), w("fuck", 5.0, 5.5)];
        let mut opt = CensorOptions {
            blocked: vec!["fuck".into()],
            range: Some((4.0, 6.0)),
            beep_only_in_range: false,
            has_beep: true,
            keep_start: 0.0,
            keep_end: 0.0,
        };
        let r = find_mute_ranges(&words, &opt);
        assert_eq!(r.len(), 1);
        assert!(r[0].beep);

        opt.beep_only_in_range = true;
        let r = find_mute_ranges(&words, &opt);
        assert_eq!(r.len(), 2);
        assert!(!r[0].beep && !r[0].in_range);
        assert!(r[1].beep && r[1].in_range);
    }
}

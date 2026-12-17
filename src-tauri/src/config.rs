//! config.ini next to the exe. Created with defaults on first launch.

use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_WORDS: &str = "fuck,fucks,fucking,fuckin,fucked,fucker,fuckers,bitch,bitches,retard,retards,retarded,cunt,cunts,suicide,suicides,suicidal,rape,rapes,raped,rapist,rapists,raping,rapings,raper,rapers";
pub const DEFAULT_START_FRACTION: f64 = 0.12;
pub const DEFAULT_END_FRACTION: f64 = 0.12;
pub const DEFAULT_SOUND_PATH: &str = r"assets\default_censor.mp3";
pub const DEFAULT_MODEL: &str = "small";

#[derive(Debug, Clone)]
pub struct Config {
    /// Raw value of defaultCensorSoundPath (may be relative to the exe folder).
    pub default_censor_sound_path: String,
    pub default_start_fraction: f64,
    pub default_end_fraction: f64,
    pub default_censor_words: String,
    /// Whisper model name (tiny, base, small, medium, ...) or a path to a ggml .bin file.
    pub whisper_model: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            default_censor_sound_path: DEFAULT_SOUND_PATH.into(),
            default_start_fraction: DEFAULT_START_FRACTION,
            default_end_fraction: DEFAULT_END_FRACTION,
            default_censor_words: DEFAULT_WORDS.into(),
            whisper_model: DEFAULT_MODEL.into(),
        }
    }
}

/// Folder that holds the exe (config.ini, logs, ffmpeg and models live here).
pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.ini")
}

/// Resolves a path from config.ini: relative paths are taken from the exe folder.
pub fn resolve(p: &str) -> PathBuf {
    let pb = PathBuf::from(p);
    if pb.is_absolute() {
        pb
    } else {
        app_dir().join(pb)
    }
}

fn default_file_text() -> String {
    format!(
        "; CensorUp-Local settings. Lines starting with ; are comments.\n\
         ; Restart the app after changing this file.\n\
         \n\
         ; Sound effect that plays over censored words when you don't pick one in the app.\n\
         ; Relative paths start from this folder. If the file doesn't exist, censored words are just muted.\n\
         defaultCensorSoundPath={DEFAULT_SOUND_PATH}\n\
         \n\
         ; How much of the start / end of each censored word stays audible (0.0 to 0.5, so 0.12 = 12%).\n\
         default_start_fraction={DEFAULT_START_FRACTION}\n\
         default_end_fraction={DEFAULT_END_FRACTION}\n\
         \n\
         ; Words to censor, separated by commas. Spaces are ignored.\n\
         default_censor_words={DEFAULT_WORDS}\n\
         \n\
         ; Speech model: tiny, base, small, medium (bigger = more accurate but slower),\n\
         ; or a full path to a ggml .bin model. Downloaded into the models folder on first use.\n\
         whisper_model={DEFAULT_MODEL}\n"
    )
}

/// Cleans a value the way a person might have typed it: surrounding quotes,
/// a trailing comma, or a "(default=...)" note after the value.
fn clean_value(v: &str) -> String {
    let mut v = v.trim();
    if let Some(i) = v.find("(default") {
        v = v[..i].trim();
    }
    let v = v.trim_end_matches(',').trim();
    let v = v
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(v);
    v.trim().to_string()
}

fn parse_fraction(v: &str, fallback: f64) -> f64 {
    let v = v.trim_end_matches('%');
    match v.parse::<f64>() {
        // Accept 12 as well as 0.12.
        Ok(x) if x > 1.0 => (x / 100.0).clamp(0.0, 0.5),
        Ok(x) if x >= 0.0 => x.clamp(0.0, 0.5),
        _ => fallback,
    }
}

pub fn load() -> Config {
    let path = config_path();
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => {
            let t = default_file_text();
            match fs::write(&path, &t) {
                Ok(_) => log_info!("Created {}", path.display()),
                Err(e) => log_warn!("Could not create {}: {e}", path.display()),
            }
            t
        }
    };

    let mut cfg = Config::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let key = k.trim().to_ascii_lowercase();
        let val = clean_value(v);
        match key.as_str() {
            "defaultcensorsoundpath" | "default_censor_sound_path" | "default_sound_effect" => {
                cfg.default_censor_sound_path = val
            }
            "default_start_fraction" => {
                cfg.default_start_fraction = parse_fraction(&val, DEFAULT_START_FRACTION)
            }
            "default_end_fraction" => {
                cfg.default_end_fraction = parse_fraction(&val, DEFAULT_END_FRACTION)
            }
            "default_censor_words" => cfg.default_censor_words = val,
            "whisper_model" if !val.is_empty() => cfg.whisper_model = val,
            _ => {}
        }
    }
    log_info!(
        "Config: sound='{}', start={}, end={}, model={}",
        cfg.default_censor_sound_path,
        cfg.default_start_fraction,
        cfg.default_end_fraction,
        cfg.whisper_model
    );
    cfg
}

/// The default sound effect from config.ini, if that file actually exists.
pub fn default_sound(cfg: &Config) -> Option<PathBuf> {
    let raw = cfg.default_censor_sound_path.trim();
    if raw.is_empty() {
        return None;
    }
    let p = resolve(raw);
    p.is_file().then_some(p)
}

/// Splits the comma-separated word list. All whitespace is removed from each
/// entry (so " fu ck " becomes "fuck") and matching is case-insensitive.
pub fn parse_words(list: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in list.split(',') {
        let w: String = w.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
        if !w.is_empty() && !out.contains(&w) {
            out.push(w);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_drop_spaces() {
        assert_eq!(parse_words(" Fuck, bi tch ,,\tcunt\n,FUCK"), vec!["fuck", "bitch", "cunt"]);
    }

    #[test]
    fn values_are_cleaned() {
        assert_eq!(clean_value(" 0.12 (default=0.12),"), "0.12");
        assert_eq!(clean_value("\"C:\\a b\\c.mp3\""), "C:\\a b\\c.mp3");
        assert_eq!(parse_fraction("12", 0.0), 0.12);
        assert_eq!(parse_fraction("0.9", 0.0), 0.5);
    }
}

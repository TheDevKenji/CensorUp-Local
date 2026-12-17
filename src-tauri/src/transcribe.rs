//! Speech-to-text with word timestamps, using whisper.cpp (via whisper-rs).
//! Also finds / downloads the Whisper model file.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

#[derive(Debug, Clone)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

const MODEL_BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

fn model_dirs() -> Vec<PathBuf> {
    let mut v = vec![crate::config::app_dir().join("models")];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        v.push(PathBuf::from(local).join("CensorUp-Local").join("models"));
    }
    v
}

/// Returns the model file, downloading it on first use.
/// `progress(pct)` is called while downloading.
pub fn ensure_model(name_or_path: &str, mut progress: impl FnMut(f64)) -> Result<PathBuf, String> {
    let looks_like_path = name_or_path.ends_with(".bin")
        || name_or_path.contains('\\')
        || name_or_path.contains('/');
    if looks_like_path {
        let p = crate::config::resolve(name_or_path);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(format!("The whisper_model file in config.ini was not found: {}", p.display()))
        };
    }

    let file_name = format!("ggml-{name_or_path}.bin");
    for d in model_dirs() {
        let p = d.join(&file_name);
        if p.is_file() {
            return Ok(p);
        }
    }

    let url = format!("{MODEL_BASE_URL}/{file_name}");
    let mut last_err = String::new();
    for dir in model_dirs() {
        if fs::create_dir_all(&dir).is_err() {
            continue;
        }
        let dest = dir.join(&file_name);
        let part = dir.join(format!("{file_name}.part"));
        log_info!("Downloading model {url} -> {}", dest.display());
        match download(&url, &part, &mut progress) {
            Ok(()) => {
                fs::rename(&part, &dest).map_err(|e| format!("Could not save the model: {e}"))?;
                log_info!("Model saved to {}", dest.display());
                return Ok(dest);
            }
            Err(e) => {
                let _ = fs::remove_file(&part);
                log_warn!("Model download into {} failed: {e}", dir.display());
                last_err = e;
            }
        }
    }
    Err(format!(
        "Could not download the speech model ({file_name}). Check your internet connection, \
         or download it yourself from {url} and put it in the 'models' folder next to the app. ({last_err})"
    ))
}

fn download(url: &str, dest: &Path, progress: &mut impl FnMut(f64)) -> Result<(), String> {
    let resp = ureq::get(url).call().map_err(|e| e.to_string())?;
    let total: u64 = resp
        .header("Content-Length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut reader = resp.into_reader();
    let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 1 << 16];
    let mut done: u64 = 0;
    let mut last_pct = -1.0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if total > 0 {
            let pct = (done as f64 / total as f64 * 1000.0).floor() / 10.0;
            if pct != last_pct {
                last_pct = pct;
                progress(pct);
            }
        }
    }
    if total > 0 && done != total {
        return Err(format!("download incomplete ({done} of {total} bytes)"));
    }
    file.flush().map_err(|e| e.to_string())?;
    Ok(())
}

/// Transcribes 16 kHz mono audio into words with start/end times (seconds).
/// `progress(pct)` is called with 0-100 as whisper works through the audio.
pub fn transcribe(
    model: &Path,
    pcm: &[f32],
    progress: impl FnMut(i32) + 'static,
) -> Result<Vec<Word>, String> {
    let ctx = WhisperContext::new_with_params(
        model,
        WhisperContextParameters::default(),
    )
    .map_err(|e| format!("Could not load the speech model ({}): {e}", model.display()))?;
    let mut state = ctx.create_state().map_err(|e| format!("Whisper error: {e}"))?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 5 });
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    params.set_n_threads(threads as i32);
    params.set_language(Some("en"));
    params.set_translate(false);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    // One segment per word, each with its own start/end time.
    params.set_token_timestamps(true);
    params.set_max_len(1);
    params.set_split_on_word(true);
    params.set_progress_callback_safe(progress);

    log_info!("Transcribing {:.1}s of audio with {threads} threads", pcm.len() as f64 / 16000.0);
    state.full(params, pcm).map_err(|e| format!("Transcription failed: {e}"))?;

    let mut words = Vec::new();
    for seg in state.as_iter() {
        let text = match seg.to_str_lossy() {
            Ok(t) => t.trim().to_string(),
            Err(_) => continue,
        };
        if text.is_empty() {
            continue;
        }
        // whisper.cpp timestamps are in 10 ms units.
        let start = seg.start_timestamp() as f64 / 100.0;
        let end = seg.end_timestamp() as f64 / 100.0;
        words.push(Word { text, start, end: end.max(start) });
    }
    Ok(words)
}

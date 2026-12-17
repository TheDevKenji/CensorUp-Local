// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod logger;
mod censor;
mod config;
mod ffmpeg;
mod transcribe;

use censor::{CensorOptions, MuteRange};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// What we keep about the last finished job, so "restore segment" edits made in
/// the preview can be baked into the saved file (FFmpeg only, no re-transcribing).
struct ResultState {
    original: PathBuf,
    censored: PathBuf,
    beep: Option<PathBuf>,
    ranges: Vec<MuteRange>,
    work_dir: PathBuf,
}

struct AppState {
    cfg: config::Config,
    busy: AtomicBool,
    result: Mutex<Option<ResultState>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    start_fraction: f64,
    end_fraction: f64,
    censor_words: String,
    default_sound: Option<String>,
    version: &'static str,
    config_path: String,
    log_path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CensorRequest {
    media_path: String,
    sound_path: Option<String>,
    words: String,
    range_enabled: bool,
    range_start: f64,
    range_end: f64,
    beep_only_in_range: bool,
    keep_start: f64,
    keep_end: f64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    stage: String,
    /// 0-100, or None when there's no way to measure this step.
    progress: Option<f64>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct CensorResult {
    censored_path: String,
    original_path: String,
    duration: f64,
    ranges: Vec<MuteRange>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Finished {
    /// "done", "no_match" or "error"
    status: &'static str,
    error: Option<String>,
    result: Option<CensorResult>,
}

fn jobs_root() -> PathBuf {
    std::env::temp_dir().join("CensorUp-Local")
}

/// Removes temp files left by earlier runs.
fn clean_old_jobs() {
    if let Ok(entries) = std::fs::read_dir(jobs_root()) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("job-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    let cfg = &state.cfg;
    Settings {
        start_fraction: cfg.default_start_fraction,
        end_fraction: cfg.default_end_fraction,
        censor_words: cfg.default_censor_words.clone(),
        default_sound: config::default_sound(cfg).map(|p| file_name(&p)),
        version: env!("CARGO_PKG_VERSION"),
        config_path: config::config_path().display().to_string(),
        log_path: logger::log_path().map(|p| p.display().to_string()).unwrap_or_default(),
    }
}

#[tauri::command(async)]
fn pick_file(app: AppHandle, kind: String) -> Option<String> {
    let mut dlg = app.dialog().file();
    dlg = if kind == "sound" {
        dlg.set_title("Choose a censor sound effect")
            .add_filter("Audio", &["mp3", "wav", "ogg", "m4a", "aac", "flac", "opus", "wma"])
    } else {
        dlg.set_title("Choose the audio or video file to censor")
            .add_filter(
                "Audio / Video",
                &["mp4", "mov", "mkv", "webm", "avi", "m4v", "wmv", "flv", "mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "wma"],
            )
    };
    dlg = dlg.add_filter("All files", &["*"]);
    dlg.blocking_pick_file()
        .and_then(|f| f.into_path().ok())
        .map(|p| p.display().to_string())
}

#[tauri::command]
fn start_censor(app: AppHandle, state: State<AppState>, req: CensorRequest) -> Result<(), String> {
    let media = PathBuf::from(&req.media_path);
    if !media.is_file() {
        return Err("Please choose a file to censor.".into());
    }
    let blocked = config::parse_words(&req.words);
    if blocked.is_empty() {
        return Err("Please enter at least one word to censor.".into());
    }
    if state.busy.swap(true, Ordering::SeqCst) {
        return Err("A file is already being censored.".into());
    }
    // Drop the previous result's temp files.
    if let Some(old) = state.result.lock().unwrap().take() {
        let _ = std::fs::remove_dir_all(&old.work_dir);
    }

    // Sound effect: the one picked in the app, else config.ini's default, else silence.
    let beep = req
        .sound_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| config::default_sound(&state.cfg));

    let opts = CensorOptions {
        blocked,
        range: req.range_enabled.then_some((req.range_start, req.range_end)),
        beep_only_in_range: req.beep_only_in_range,
        has_beep: beep.is_some(),
        keep_start: req.keep_start,
        keep_end: req.keep_end,
    };
    let model = state.cfg.whisper_model.clone();
    log_info!(
        "Censor job: {} | sound={:?} | words={} | range={:?} beep_only_in_range={} | keep {:.3}/{:.3}",
        media.display(),
        beep,
        opts.blocked.len(),
        opts.range,
        opts.beep_only_in_range,
        opts.keep_start,
        opts.keep_end
    );

    std::thread::spawn(move || {
        let finished = match run_job(&app, &media, beep, &opts, &model) {
            Ok(Some((res, st))) => {
                *app.state::<AppState>().result.lock().unwrap() = Some(st);
                Finished { status: "done", error: None, result: Some(res) }
            }
            Ok(None) => Finished { status: "no_match", error: None, result: None },
            Err(e) => {
                log_error!("Censor job failed: {e}");
                Finished { status: "error", error: Some(e), result: None }
            }
        };
        app.state::<AppState>().busy.store(false, Ordering::SeqCst);
        let _ = app.emit("censor-finished", finished);
    });
    Ok(())
}

fn emit_progress(app: &AppHandle, stage: &str, progress: Option<f64>) {
    let _ = app.emit("censor-progress", Progress { stage: stage.into(), progress });
}

fn run_job(
    app: &AppHandle,
    media: &Path,
    beep: Option<PathBuf>,
    opts: &CensorOptions,
    model_name: &str,
) -> Result<Option<(CensorResult, ResultState)>, String> {
    // 1. Speech model (downloaded once).
    let dl_app = app.clone();
    let model = transcribe::ensure_model(model_name, move |pct| {
        emit_progress(&dl_app, "📦 Downloading the speech model (first run only)...", Some(pct));
    })?;

    // 2. Audio.
    emit_progress(app, "🎧 Reading the audio...", None);
    let pcm = ffmpeg::decode_for_whisper(media)?;

    // 3. Transcribe.
    let stage = "🗣️ Transcribing & finding censored words...";
    emit_progress(app, stage, Some(0.0));
    let tr_app = app.clone();
    let words = transcribe::transcribe(&model, &pcm, move |pct| {
        emit_progress(&tr_app, stage, Some(pct.clamp(0, 100) as f64));
    })?;
    drop(pcm);

    let ranges = censor::find_mute_ranges(&words, opts);
    if ranges.is_empty() {
        let heard: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        log_info!("No blocked words found. Whisper heard: {}", heard.join(" "));
        return Ok(None);
    }

    // 4. Build the censored file in a temp folder.
    emit_progress(app, "✂️ Applying the censor...", None);
    let duration = ffmpeg::duration(media).unwrap_or_else(|_| words.last().map(|w| w.end).unwrap_or(0.0));
    let work_dir = jobs_root().join(format!("job-{}", chrono::Local::now().format("%Y%m%d-%H%M%S-%3f")));
    std::fs::create_dir_all(&work_dir).map_err(|e| format!("Could not create a temp folder: {e}"))?;
    let stem = media.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "output".into());
    let ext = media.extension().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "mp4".into());
    let censored = work_dir.join(format!("{stem}_censored.{ext}"));
    ffmpeg::build_censored_output(media, &ranges, beep.as_deref(), &censored, &work_dir)?;
    log_info!("Censored {} word(s) -> {}", ranges.len(), censored.display());

    let res = CensorResult {
        censored_path: censored.display().to_string(),
        original_path: media.display().to_string(),
        duration,
        ranges: ranges.clone(),
    };
    let st = ResultState { original: media.to_path_buf(), censored, beep, ranges, work_dir };
    Ok(Some((res, st)))
}

/// "Download Censored Video": asks where to save, then writes the file there.
/// If segments were restored in the preview, the file is rebuilt without them.
#[tauri::command(async)]
fn save_censored(app: AppHandle, state: State<AppState>, restored: Vec<usize>) -> Result<Option<String>, String> {
    let (original, censored, beep, ranges, work_dir) = {
        let guard = state.result.lock().unwrap();
        let r = guard.as_ref().ok_or("Nothing to save yet. Censor a file first.")?;
        (r.original.clone(), r.censored.clone(), r.beep.clone(), r.ranges.clone(), r.work_dir.clone())
    };

    let default_name = file_name(&censored);
    let ext = censored.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let mut dlg = app.dialog().file().set_title("Save censored file").set_file_name(&default_name);
    if let Some(dir) = original.parent() {
        dlg = dlg.set_directory(dir);
    }
    if !ext.is_empty() {
        dlg = dlg.add_filter(&ext.to_uppercase(), &[ext.as_str()]);
    }
    let Some(dest) = dlg.blocking_save_file().and_then(|f| f.into_path().ok()) else {
        return Ok(None);
    };
    if dest == original {
        return Err("That's your original file. Pick a different name so it isn't overwritten.".into());
    }

    if restored.is_empty() {
        std::fs::copy(&censored, &dest).map_err(|e| format!("Could not save the file: {e}"))?;
    } else {
        let active: Vec<MuteRange> = ranges
            .iter()
            .enumerate()
            .filter(|(i, _)| !restored.contains(i))
            .map(|(_, r)| r.clone())
            .collect();
        log_info!("Saving with {} restored segment(s)", restored.len());
        ffmpeg::build_censored_output(&original, &active, beep.as_deref(), &dest, &work_dir)?;
    }
    log_info!("Saved {}", dest.display());
    Ok(Some(dest.display().to_string()))
}

/// "Start Over": forget the last result and delete its temp files.
#[tauri::command]
fn reset(state: State<AppState>) {
    if let Some(old) = state.result.lock().unwrap().take() {
        let _ = std::fs::remove_dir_all(&old.work_dir);
    }
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web links can be opened.".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// If the default window doesn't fit this screen, maximize it instead.
fn fit_window(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else { return };
    let (Ok(Some(mon)), Ok(size)) = (win.current_monitor(), win.outer_size()) else { return };
    let screen = mon.size();
    if size.width as f64 > screen.width as f64 * 0.95 || size.height as f64 > screen.height as f64 * 0.9 {
        let _ = win.maximize();
    }
}

fn main() {
    logger::init();
    log_info!("=== CensorUp-Local {} starting ===", env!("CARGO_PKG_VERSION"));
    let cfg = config::load();
    clean_old_jobs();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState { cfg, busy: AtomicBool::new(false), result: Mutex::new(None) })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            pick_file,
            start_censor,
            save_censored,
            reset,
            open_url
        ])
        .setup(|app| {
            fit_window(app.handle());
            Ok(())
        })
        .on_window_event(|win, ev| {
            if let tauri::WindowEvent::Destroyed = ev {
                if let Some(old) = win.state::<AppState>().result.lock().unwrap().take() {
                    let _ = std::fs::remove_dir_all(&old.work_dir);
                }
            }
        })
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            log_error!("Tauri failed to start: {e}");
            std::process::exit(1);
        });
}

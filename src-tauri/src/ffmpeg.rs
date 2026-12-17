//! Everything that runs the bundled ffmpeg.exe / ffprobe.exe.

use crate::censor::MuteRange;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn find_tool(name: &str) -> PathBuf {
    let exe = format!("{name}.exe");
    let mut dirs = vec![
        crate::config::app_dir().join("ffmpeg"),
        crate::config::app_dir().join("assets").join("ffmpeg"),
    ];
    // Running with `cargo run`: use the ffmpeg folder in the project.
    if cfg!(debug_assertions) {
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("ffmpeg"));
    }
    for d in dirs {
        let p = d.join(&exe);
        if p.is_file() {
            return p;
        }
    }
    // Last resort: whatever is on PATH.
    PathBuf::from(exe)
}

pub fn ffmpeg_path() -> PathBuf {
    find_tool("ffmpeg")
}

pub fn ffprobe_path() -> PathBuf {
    find_tool("ffprobe")
}

/// A Command that never flashes a console window.
fn hidden(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.stdin(Stdio::null());
    cmd
}

fn last_lines(s: &[u8], n: usize) -> String {
    let text = String::from_utf8_lossy(s);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

fn tool_error(name: &str, e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        format!("{name}.exe was not found. Put it in the 'ffmpeg' folder next to CensorUp-Local.exe.")
    } else {
        format!("Could not run {name}: {e}")
    }
}

/// Duration of a media file in seconds.
pub fn duration(path: &Path) -> Result<f64, String> {
    let out = hidden(&ffprobe_path())
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "default=noprint_wrappers=1:nokey=1"])
        .arg(path)
        .output()
        .map_err(|e| tool_error("ffprobe", e))?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.trim()
        .parse::<f64>()
        .map_err(|_| format!("Could not read the length of this file. {}", last_lines(&out.stderr, 2)))
}

/// Decodes the audio track to 16 kHz mono f32 samples, which is what Whisper wants.
pub fn decode_for_whisper(path: &Path) -> Result<Vec<f32>, String> {
    let out = hidden(&ffmpeg_path())
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "f32le", "-acodec", "pcm_f32le", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| tool_error("ffmpeg", e))?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(format!(
            "Could not read the audio from this file. {}",
            last_lines(&out.stderr, 3)
        ));
    }
    Ok(out
        .stdout
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}

/// Builds `output` from the untouched `original`, muting exactly the given ranges.
/// Ranges flagged `beep` get the sound effect mixed in (looped/trimmed to fill the
/// gap) instead of silence. Video is stream-copied, only the audio is re-encoded.
/// Always run against the original, so restoring / re-censoring words in the
/// preview can be applied any number of times without compounding.
pub fn build_censored_output(
    original: &Path,
    ranges: &[MuteRange],
    beep: Option<&Path>,
    output: &Path,
    work_dir: &Path,
) -> Result<(), String> {
    let mut cmd = hidden(&ffmpeg_path());
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(original);

    if ranges.is_empty() {
        // Everything was restored: just copy the original through.
        cmd.args(["-map", "0", "-c", "copy"]);
    } else {
        let volume_expr = ranges
            .iter()
            .map(|r| format!("between(t,{:.3},{:.3})", r.start, r.end))
            .collect::<Vec<_>>()
            .join("+");
        let volume_filter = format!("volume=enable='{volume_expr}':volume=0");

        let beep = beep.filter(|p| p.is_file());
        let beep_idx: Vec<usize> = match beep {
            Some(_) => (0..ranges.len()).filter(|&i| ranges[i].beep).collect(),
            None => vec![],
        };

        let mut graph = String::new();
        if beep_idx.is_empty() {
            let _ = write!(graph, "[0:a]{volume_filter}[aout]");
        } else {
            cmd.arg("-i").arg(beep.unwrap());
            let fmt = "aformat=sample_fmts=fltp:sample_rates=44100:channel_layouts=stereo";
            let _ = write!(graph, "[0:a]{volume_filter},{fmt}[muted];");
            let n = beep_idx.len();
            // One copy of the sound effect per censored word.
            let _ = write!(graph, "[1:a]{fmt}");
            if n > 1 {
                let _ = write!(graph, ",asplit={n}");
            }
            for k in 0..n {
                let _ = write!(graph, "[bsrc{k}]");
            }
            graph.push(';');
            for (k, &i) in beep_idx.iter().enumerate() {
                let r = &ranges[i];
                let seg = (r.end - r.start).max(0.05);
                let delay_ms = (r.start * 1000.0).max(0.0) as u64;
                let _ = write!(
                    graph,
                    "[bsrc{k}]aloop=loop=-1:size=200000000,atrim=0:{seg:.3},asetpts=N/SR/TB,adelay={delay_ms}:all=1[beep{k}];"
                );
            }
            graph.push_str("[muted]");
            for k in 0..n {
                let _ = write!(graph, "[beep{k}]");
            }
            let _ = write!(
                graph,
                "amix=inputs={}:duration=first:dropout_transition=0:normalize=0[aout]",
                n + 1
            );
        }

        // The filter goes in a file: a long word list can exceed the Windows
        // command-line length limit.
        let script = work_dir.join("filter.txt");
        std::fs::write(&script, &graph).map_err(|e| format!("Could not write temp file: {e}"))?;
        cmd.arg("-/filter_complex").arg(&script);
        cmd.args(["-map", "0:v?", "-map", "[aout]", "-c:v", "copy"]);
    }

    cmd.arg(output);
    log_info!("Running ffmpeg -> {}", output.display());
    let out = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| tool_error("ffmpeg", e))?;
    if !out.status.success() {
        let msg = last_lines(&out.stderr, 4);
        log_error!("ffmpeg failed: {msg}");
        return Err(format!("FFmpeg could not build the censored file: {msg}"));
    }
    Ok(())
}

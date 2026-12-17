# CensorUp-Local

Automatically censors chosen words in an audio or video file. It transcribes the speech, finds the words,
and mutes them (or plays a sound effect over them), keeping a little of the start and end of each word if you want.

Built with Rust + [Tauri 2](https://v2.tauri.app/): a real Windows app whose window is drawn by Windows' built-in
WebView2 (the Edge engine). Speech recognition is [whisper.cpp](https://github.com/ggml-org/whisper.cpp) through the
`whisper-rs` crate, compiled into the exe. No Python.

## Build the app

Needs:
- Rust (rustup, MSVC toolchain) and the Visual Studio C++ Build Tools.
- CMake, used to compile whisper.cpp. Either on PATH, or the "C++ CMake tools for Windows" part of Visual Studio,
  which `build.bat` finds by itself.

### Getting FFmpeg and the model

These are too big for GitHub, so they aren't in the repo:

- **FFmpeg:** download the "essentials" build from https://www.gyan.dev/ffmpeg/builds/ and put `ffmpeg.exe` and
  `ffprobe.exe` from its `bin` folder into this project's `ffmpeg\` folder. `build.bat` copies them next to the app.
- **Whisper model:** nothing to do. The app downloads it into `models\` the first time you censor something. To bundle
  it ahead of time, put `ggml-small.bin` from https://huggingface.co/ggerganov/whisper.cpp in this project's
  `models\` folder and `build.bat` will copy it.

Then double-click `build.bat`. The first build compiles whisper.cpp and takes 10-15 minutes. When it says Done, the
app is in `dist\CensorUp-Local\`:

```
dist\CensorUp-Local\
  CensorUp-Local.exe
  ffmpeg\ffmpeg.exe, ffprobe.exe
  assets\        put default_censor.mp3 here (optional)
  models\        the speech model is downloaded here on first use (~470 MB for "small")
  config.ini     created on first launch
  logs\          censorup-local.log
```

Copy that whole folder wherever you like. Node.js is **not** needed to build. It's only needed if you change CSS
classes in `ui\` (see below).

For development: `cd src-tauri` then `cargo run`. It uses the `ffmpeg\` folder of the project.

## config.ini

| Key | Default | What it does |
|---|---|---|
| `defaultCensorSoundPath` | `assets\default_censor.mp3` | Sound effect used when you don't pick one. Relative to the app folder. Missing file = plain mute |
| `default_start_fraction` | `0.12` | Starting value of "Audible start of each word" (0 to 0.5) |
| `default_end_fraction` | `0.12` | Starting value of "Audible end of each word" (0 to 0.5) |
| `default_censor_words` | the old app's list | Words to censor, comma separated. Spaces are ignored |
| `whisper_model` | `small` | `tiny`, `base`, `small`, `medium`... or a full path to a ggml `.bin` model |

## How it works

1. FFmpeg decodes the audio to 16 kHz mono.
2. whisper.cpp transcribes it with one timestamp per word (`src-tauri/src/transcribe.rs`).
3. Each word is lower-cased and stripped of punctuation, then matched against the list. Words Whisper writes
   already bleeped (like `f***`) also match (`src-tauri/src/censor.rs`).
4. FFmpeg mutes those time ranges, mixing in the sound effect where it applies. Video is stream-copied
   (`src-tauri/src/ffmpeg.rs`).
5. The preview plays the censored file with the untouched original in a hidden, synced audio player, so restoring a
   segment is instant. Saving bakes restored segments into the file, without transcribing again.

## Project layout

```
build.bat                     one-click release build into dist\CensorUp-Local
ffmpeg\                       ffmpeg.exe + ffprobe.exe (copied next to the exe)
ui\index.html, app.js         the window's page and its logic
ui\styles.css                 generated: Tailwind + daisyUI "silk" theme
ui-src\                       source for styles.css (npm install, then npm run build:css)
src-tauri\src\main.rs         commands the UI calls, job thread, save dialog
src-tauri\src\config.rs       config.ini
src-tauri\src\transcribe.rs   whisper.cpp + model download
src-tauri\src\censor.rs       which ranges to mute
src-tauri\src\ffmpeg.rs       ffmpeg / ffprobe calls
src-tauri\vendor\whisper-rs-sys   whisper-rs-sys 0.15 with its bindings adjusted for Windows (see Cargo.toml)
```

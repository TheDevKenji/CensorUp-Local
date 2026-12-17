# 🤫CensorUp-Local

### *'CensorUp-Local'* is a complete overhaul of The original project *'CensorUp'*, focusing on Ease Of Use & Detailed Additions!

### What '*CensorUp/CensorUp-Local*' Does:

-CensorUp & CensorUp-Local Both Aim For One Purpose.. ***To easily censor all specified swear words to any chosen video in one click!***


### How ***CensorUp-Local*** Differs From ***CensorUp***:
-In the original CensorUp, the project was very hard and complicated to setup on your system.. In this version, the project is *literally* one click away from being ready to use! There's even an installer as of V3!

-In both the original & ***CensorUp-Local***, you are able to censor any set of swear words throughout a chosen video.. However CensorUp-Local
Brings Extremely Useful Features To the Table (See Below For All New Features):


<img width="1388" height="1258" alt="image" src="https://github.com/user-attachments/assets/4a60ad5b-e2da-4440-bd66-8070b91b81d2" />

### Firstly, let's cover everything before clicking the ***'Censor Now'*** Button:

#### 1. Censor Sound Effect
The first feature I added is the ability to have a sound effect play over the muted segments where swear words will be censored. All you have to do is upload your sound effect in the slot/button above the ***'Choose Video File'*** button.

#### 2. Defaults
The second feature I felt was missing from the original was the ability to save time on inputting all swear words/sound effect each time I wanted to censor a video. SO.. I did just that! All default swear words and sound affects are located in ***'defaults.json'*** (With the default found effect being located in the ***'assets'*** folder)

#### 3. Muting Range (V2 Upcoming)

The third feature I wanted to add is the ability to only apply censoring to within a selected in/out slider range if needed! This is only applied if the ***'Only censor within a specific range'*** checkbox is ticked.
##### 3(sub category). Muting Modifier
A Small Feature I wanted to add related to the *Ranged Muting*, is a modifier to the feature where if the ***'Only apply sound effect within range'*** checkbox is ticked, then the ranged muting behaviour will be modified to still mute outside the in/out range, however it will not apply any sound effect outside the in/out range (If there is no sound effect uploaded, this option is redundant).

<img width="2000" height="946" alt="image" src="https://github.com/user-attachments/assets/0c5801a1-46cb-49cf-86d7-f26760354568" />


### Secondly, let's cover everything after clicking the ***'Censor Now'*** Button:

#### 1. Progress Bar
#### The Censoring of your video now has a progress bar! :D
<img width="2048" height="652" alt="image" src="https://github.com/user-attachments/assets/ea02941b-54e7-4377-969b-9021ed3c3533" />


#### 2. Playback & Timestamp
After your video is done censoring, you now have a playback window to preview your video before you even download it! Not only that but there's also a timeline which shows where each part of the video was censored and what word was censored!

<img width="1170" height="1204" alt="image" src="https://github.com/user-attachments/assets/308d16eb-c3e4-41d9-8173-3dec84220421" />



## I hope this project serves people well as it does for me!


# Enjoy!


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

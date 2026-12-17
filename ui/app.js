// CensorUp-Local front end. Talks to the Rust side through Tauri commands/events.
(function () {
  'use strict';

  const T = window.__TAURI__;
  const invoke = T ? T.core.invoke : mockInvoke;
  const listen = T ? T.event.listen : function () { return Promise.resolve(function () {}); };
  const fileSrc = T ? function (p) { return T.core.convertFileSrc(p); } : function (p) { return p; };

  const $ = function (id) { return document.getElementById(id); };

  // ---------------------------------------------------------------- helpers
  function formatTime(t) {
    t = Math.max(0, Math.floor(t || 0));
    const h = Math.floor(t / 3600);
    const m = Math.floor((t % 3600) / 60);
    const s = t % 60;
    const ss = String(s).padStart(2, '0');
    return h > 0 ? h + ':' + String(m).padStart(2, '0') + ':' + ss : m + ':' + ss;
  }
  function pctLabel(v) { return Math.round(v * 1000) / 10 + '%'; }
  function baseName(p) { return (p || '').split(/[\\/]/).pop(); }
  function showView(name) {
    ['form', 'processing', 'message', 'result'].forEach(function (v) {
      $('view-' + v).classList.toggle('hidden', v !== name);
    });
    window.scrollTo({ top: 0 });
  }

  // No browser right-click menu, except in text boxes (for copy/paste).
  document.addEventListener('contextmenu', function (e) {
    if (!e.target.closest('textarea, input[type=text]')) e.preventDefault();
  });

  $('github-btn').addEventListener('click', function () {
    invoke('open_url', { url: 'https://github.com' }).catch(function () {});
  });

  // ---------------------------------------------------------------- main menu
  let settings = null;
  let soundPath = null;
  let mediaPath = null;

  const startSlider = $('keep-start-slider');
  const endSlider = $('keep-end-slider');
  startSlider.addEventListener('input', function () { $('keep-start-value').textContent = pctLabel(this.value); });
  endSlider.addEventListener('input', function () { $('keep-end-value').textContent = pctLabel(this.value); });

  function setPickName(pickEl, path, emptyText) {
    const nameEl = pickEl.querySelector('.file-pick-name');
    nameEl.textContent = path ? baseName(path) : emptyText;
    nameEl.title = path || '';
    const clear = pickEl.querySelector('.file-pick-clear');
    if (clear) clear.classList.toggle('hidden', !path);
  }

  function bindPicker(pickEl, kind, onPicked) {
    function pick(e) {
      if (e.target.closest('.file-pick-clear')) return;
      invoke('pick_file', { kind: kind }).then(function (p) { if (p) onPicked(p); });
    }
    pickEl.addEventListener('click', pick);
    pickEl.addEventListener('keydown', function (e) {
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick(e); }
    });
  }

  bindPicker($('sound-pick'), 'sound', function (p) {
    soundPath = p;
    setPickName($('sound-pick'), p, 'No file chosen');
  });
  $('sound-pick').querySelector('.file-pick-clear').addEventListener('click', function (e) {
    e.stopPropagation();
    soundPath = null;
    setPickName($('sound-pick'), null, 'No file chosen');
  });

  bindPicker($('media-pick'), 'media', function (p) {
    mediaPath = p;
    setPickName($('media-pick'), p, 'No file chosen');
    rangeFileSelected(p);
  });

  // ---- "Only censor within a specific range" (same behaviour as before)
  const previewVideo = $('range-preview-video');
  const enableCb = $('range-enable-checkbox');
  const beepOnlyCb = $('range-beep-only-checkbox');
  const wrapper = $('range-controls-wrapper');
  const rTrack = $('range-slider-track');
  const handleIn = $('range-handle-in');
  const handleOut = $('range-handle-out');
  const rFill = $('range-fill');
  let rDuration = 0, inTime = 0, outTime = 0, dragging = null;

  function updateRangeUI() {
    if (!rDuration) return;
    const pIn = (inTime / rDuration) * 100;
    const pOut = (outTime / rDuration) * 100;
    handleIn.style.left = pIn + '%';
    handleOut.style.left = pOut + '%';
    rFill.style.left = pIn + '%';
    rFill.style.width = Math.max(pOut - pIn, 0) + '%';
    $('range-label-in').textContent = formatTime(inTime);
    $('range-label-out').textContent = formatTime(outTime);
  }

  function setRangeEnabled(on) {
    wrapper.classList.toggle('opacity-50', !on);
    wrapper.classList.toggle('pointer-events-none', !on);
    if (!on) beepOnlyCb.checked = false;
  }

  function rangeFileSelected(path) {
    rDuration = 0;
    previewVideo.src = fileSrc(path);
    enableCb.disabled = false;
    $('range-no-file-hint').style.display = 'none';
    previewVideo.addEventListener('loadedmetadata', function onMeta() {
      previewVideo.removeEventListener('loadedmetadata', onMeta);
      rDuration = isFinite(previewVideo.duration) ? previewVideo.duration : 0;
      inTime = 0;
      outTime = rDuration;
      updateRangeUI();
    });
  }

  enableCb.addEventListener('change', function () { setRangeEnabled(enableCb.checked); });
  beepOnlyCb.addEventListener('change', function () {
    // "Only apply sound effect within range" only means something with the range on.
    if (beepOnlyCb.checked && !enableCb.checked) beepOnlyCb.checked = false;
  });

  function rangePosToTime(clientX) {
    const rect = rTrack.getBoundingClientRect();
    const pct = Math.min(Math.max((clientX - rect.left) / rect.width, 0), 1);
    return pct * rDuration;
  }
  function startDrag(which) {
    return function (e) {
      if (!enableCb.checked || !rDuration) return;
      dragging = which;
      e.preventDefault();
    };
  }
  handleIn.addEventListener('pointerdown', startDrag('in'));
  handleOut.addEventListener('pointerdown', startDrag('out'));
  window.addEventListener('pointermove', function (e) {
    if (!dragging) return;
    const t = rangePosToTime(e.clientX);
    if (dragging === 'in') {
      inTime = Math.max(0, Math.min(t, outTime));
      previewVideo.currentTime = inTime;
    } else {
      outTime = Math.min(rDuration, Math.max(t, inTime));
      previewVideo.currentTime = outTime;
    }
    updateRangeUI();
  });
  window.addEventListener('pointerup', function () { dragging = null; });

  // ---- Censor Now
  function formError(msg) {
    const el = $('form-error');
    el.textContent = msg ? '⚠️ ' + msg : '';
    el.classList.toggle('hidden', !msg);
  }

  $('censor-btn').addEventListener('click', function () {
    formError(null);
    if (!mediaPath) { formError('Please choose a file to censor.'); return; }
    // Spaces are dropped from every word (the Rust side does the same).
    const words = $('censor-words').value.split(',')
      .map(function (w) { return w.replace(/\s+/g, ''); })
      .filter(Boolean).join(',');
    if (!words) { formError('Please enter at least one word to censor.'); return; }

    const rangeOn = enableCb.checked && rDuration > 0 && outTime > inTime;
    const req = {
      mediaPath: mediaPath,
      soundPath: soundPath,
      words: words,
      rangeEnabled: rangeOn,
      rangeStart: rangeOn ? inTime : 0,
      rangeEnd: rangeOn ? outTime : 0,
      beepOnlyInRange: rangeOn && beepOnlyCb.checked,
      keepStart: parseFloat(startSlider.value),
      keepEnd: parseFloat(endSlider.value),
    };
    previewVideo.pause();
    setProgress({ stage: '🗣️ Transcribing & finding censored words...', progress: 0 });
    showView('processing');
    invoke('start_censor', { req: req }).catch(function (err) {
      showView('form');
      formError(String(err));
    });
  });

  // ---------------------------------------------------------------- progress
  function setProgress(p) {
    $('job-stage').textContent = p.stage;
    const bar = $('job-progress');
    if (p.progress === null || p.progress === undefined) {
      bar.removeAttribute('value');       // indeterminate animation
      $('job-pct').textContent = '';
    } else {
      const pct = Math.max(0, Math.min(100, Math.floor(p.progress)));
      bar.value = pct;
      $('job-pct').textContent = pct + '%';
    }
  }

  listen('censor-progress', function (e) { setProgress(e.payload); });
  listen('censor-finished', function (e) {
    const f = e.payload;
    if (f.status === 'done') {
      showResult(f.result);
    } else if (f.status === 'no_match') {
      showMessage('✅ No blocked words found in that file.', 'warning');
    } else {
      showMessage('⚠️ ' + (f.error || 'Something went wrong.'), 'error');
    }
  });

  function showMessage(text, kind) {
    const box = $('message-box');
    box.textContent = text;
    box.className = 'alert alert-' + kind;
    const btn = document.querySelector('#view-message .restart-btn');
    btn.className = 'btn btn-soft btn-' + kind + ' mt-3 restart-btn';
    showView('message');
  }

  // ---------------------------------------------------------------- final menu
  const video = $('preview-video');
  const originalAudio = $('original-audio');
  const track = $('timeline-track');
  const playhead = $('playhead');
  const menu = $('segment-context-menu');
  const menuAction = $('segment-context-menu-action');
  const tooltip = $('seg-tooltip');

  let duration = 0;
  let segments = [];          // { el, start, end, word, restored }
  let activeIdx = null;       // restored segment currently playing, if any
  let mutedBeforeSegment = false;
  let rafId = null;
  let scrubbing = false, wasPlaying = false;

  function showResult(res) {
    duration = res.duration || 0;
    segments.forEach(function (s) { s.el.remove(); });
    segments = [];
    activeIdx = null;
    $('save-status').classList.add('hidden');

    video.src = fileSrc(res.censoredPath);
    originalAudio.src = fileSrc(res.originalPath);
    originalAudio.muted = true;
    playhead.style.left = '0%';
    $('timeline-now').textContent = '0:00';
    $('timeline-total').textContent = formatTime(duration);

    res.ranges.forEach(function (r, idx) {
      const block = document.createElement('div');
      block.className = 'absolute top-0 h-full bg-error/70 mute-block cursor-context-menu';
      block.style.left = (r.start / duration * 100) + '%';
      block.style.width = Math.max((r.end - r.start) / duration * 100, 0.3) + '%';
      block.dataset.idx = idx;
      track.appendChild(block);
      segments.push({ el: block, start: r.start, end: r.end, word: r.word, restored: false });
    });

    $('timeline-hint').textContent =
      'Red blocks mark censored sections (' + segments.length + ' total) — hover one to see the word, ' +
      'click or drag the bar to jump around, right-click a marker to restore or re-censor it.';
    showView('result');
  }

  // ---- playhead + scrubbing
  video.addEventListener('timeupdate', function () {
    if (!duration) return;
    playhead.style.left = (video.currentTime / duration * 100) + '%';
    $('timeline-now').textContent = formatTime(video.currentTime);
  });
  video.addEventListener('loadedmetadata', function () {
    if (!duration && isFinite(video.duration)) {
      duration = video.duration;
      $('timeline-total').textContent = formatTime(duration);
    }
  });

  function seekToClientX(clientX) {
    const rect = track.getBoundingClientRect();
    const pct = Math.min(Math.max((clientX - rect.left) / rect.width, 0), 1);
    video.currentTime = pct * duration;
    playhead.style.left = (pct * 100) + '%';
    $('timeline-now').textContent = formatTime(pct * duration);
  }

  track.addEventListener('pointerdown', function (e) {
    if (e.button !== 0 || !duration) return;   // right-click opens the segment menu instead
    hideMenu();
    scrubbing = true;
    wasPlaying = !video.paused;
    if (wasPlaying) video.pause();              // don't fight playback while dragging
    track.setPointerCapture(e.pointerId);
    seekToClientX(e.clientX);
  });
  track.addEventListener('pointermove', function (e) {
    if (scrubbing) seekToClientX(e.clientX);
  });
  function stopScrubbing() {
    if (!scrubbing) return;
    scrubbing = false;
    if (wasPlaying) video.play();
  }
  track.addEventListener('pointerup', stopScrubbing);
  track.addEventListener('pointercancel', stopScrubbing);

  // ---- hover tooltip: which word was censored
  track.addEventListener('mousemove', function (e) {
    const block = e.target.closest('.mute-block');
    if (!block || scrubbing) { tooltip.classList.add('hidden'); return; }
    const s = segments[parseInt(block.dataset.idx, 10)];
    tooltip.textContent = '"' + s.word + '"  (' + s.start.toFixed(2) + 's - ' + s.end.toFixed(2) + 's)' +
      (s.restored ? '  · restored' : '');
    tooltip.classList.remove('hidden');
    const w = tooltip.offsetWidth;
    tooltip.style.left = Math.min(Math.max(e.clientX - w / 2, 4), window.innerWidth - w - 4) + 'px';
    tooltip.style.top = (track.getBoundingClientRect().top - tooltip.offsetHeight - 6) + 'px';
  });
  track.addEventListener('mouseleave', function () { tooltip.classList.add('hidden'); });

  // ---- restore / re-censor a word with no re-processing
  // The visible <video> plays the censored file. A hidden <audio> plays the same
  // timeline from the untouched original, silent and in sync. A restored segment
  // just swaps which one you hear while the playhead is inside it. A
  // requestAnimationFrame loop makes the swap catch even very short words.
  function setAudioTime(t) {
    if (originalAudio.readyState >= 1) originalAudio.currentTime = t;
  }
  function resyncAudioTime() {
    if (Math.abs(originalAudio.currentTime - video.currentTime) > 0.08) setAudioTime(video.currentTime);
  }
  function updateSegmentState() {
    const t = video.currentTime;
    const SYNC_PAD = 0.12;  // covers the small latency difference between the two players
    let newActive = null;
    for (let i = 0; i < segments.length; i++) {
      const s = segments[i];
      if (s.restored && t >= s.start - SYNC_PAD && t <= s.end + SYNC_PAD) { newActive = i; break; }
    }
    if (newActive !== activeIdx) {
      if (activeIdx === null) {
        mutedBeforeSegment = video.muted;
        video.muted = true;
        originalAudio.muted = false;
      } else if (newActive === null) {
        video.muted = mutedBeforeSegment;
        originalAudio.muted = true;
      }
      activeIdx = newActive;
    }
  }
  function tick() {
    resyncAudioTime();
    updateSegmentState();
    rafId = requestAnimationFrame(tick);
  }
  function stopTick() {
    if (rafId !== null) { cancelAnimationFrame(rafId); rafId = null; }
  }

  originalAudio.addEventListener('loadedmetadata', function () { setAudioTime(video.currentTime); });
  video.addEventListener('seeking', function () { setAudioTime(video.currentTime); });
  video.addEventListener('seeked', function () { setAudioTime(video.currentTime); updateSegmentState(); });
  video.addEventListener('play', function () {
    setAudioTime(video.currentTime);
    originalAudio.play().catch(function () {});
    if (rafId === null) rafId = requestAnimationFrame(tick);
  });
  video.addEventListener('pause', function () { originalAudio.pause(); stopTick(); });
  video.addEventListener('ended', stopTick);
  video.addEventListener('volumechange', function () { originalAudio.volume = video.volume; });

  function setRestored(idx, restored) {
    const seg = segments[idx];
    seg.restored = restored;
    seg.el.classList.toggle('bg-error/70', !restored);
    seg.el.classList.toggle('bg-success/70', restored);
    if (!restored && activeIdx === idx) {
      video.muted = mutedBeforeSegment;
      originalAudio.muted = true;
      activeIdx = null;
    } else {
      updateSegmentState();
    }
  }

  // ---- right-click menu
  function hideMenu() { menu.classList.add('hidden'); }
  function showMenuFor(idx, x, y) {
    const seg = segments[idx];
    menuAction.textContent = seg.restored ? '🔁 Re-apply Censor To Segment' : '↩️ Restore Segment';
    menuAction.dataset.idx = idx;
    menu.style.left = Math.min(x, window.innerWidth - 240) + 'px';
    menu.style.top = Math.min(y, window.innerHeight - 60) + 'px';
    menu.classList.remove('hidden');
  }
  track.addEventListener('contextmenu', function (e) {
    const block = e.target.closest('.mute-block');
    if (!block) return;
    e.preventDefault();
    tooltip.classList.add('hidden');
    showMenuFor(parseInt(block.dataset.idx, 10), e.clientX, e.clientY);
  });
  menuAction.addEventListener('click', function (e) {
    e.preventDefault();
    const idx = parseInt(menuAction.dataset.idx, 10);
    setRestored(idx, !segments[idx].restored);
    hideMenu();
  });
  document.addEventListener('click', function (e) { if (!menu.contains(e.target)) hideMenu(); });
  document.addEventListener('contextmenu', function (e) { if (!e.target.closest('.mute-block')) hideMenu(); });
  window.addEventListener('scroll', hideMenu, true);
  window.addEventListener('blur', hideMenu);

  // ---- Download (Save As). Restored segments are baked into the saved file.
  const downloadBtn = $('download-btn');
  downloadBtn.addEventListener('click', function () {
    const restored = [];
    segments.forEach(function (s, i) { if (s.restored) restored.push(i); });
    const label = downloadBtn.textContent;
    downloadBtn.textContent = restored.length ? '⏳ Applying your edits...' : '⏳ Saving...';
    downloadBtn.classList.add('btn-disabled');
    const status = $('save-status');
    invoke('save_censored', { restored: restored })
      .then(function (path) {
        if (!path) return;  // Save dialog cancelled
        status.className = 'text-sm mt-3 text-success';
        status.textContent = '✅ Saved to ' + path;
      })
      .catch(function (err) {
        status.className = 'text-sm mt-3 text-error';
        status.textContent = '⚠️ Could not save: ' + err;
      })
      .finally(function () {
        downloadBtn.textContent = label;
        downloadBtn.classList.remove('btn-disabled');
      });
  });

  // ---- Start Over
  document.querySelectorAll('.restart-btn').forEach(function (b) {
    b.addEventListener('click', function () {
      video.pause();
      originalAudio.pause();
      stopTick();
      video.removeAttribute('src'); video.load();
      originalAudio.removeAttribute('src'); originalAudio.load();
      invoke('reset').catch(function () {});
      showView('form');
    });
  });

  // ---------------------------------------------------------------- startup
  invoke('get_settings').then(function (s) {
    settings = s;
    startSlider.value = s.startFraction;
    endSlider.value = s.endFraction;
    $('keep-start-value').textContent = pctLabel(startSlider.value);
    $('keep-end-value').textContent = pctLabel(endSlider.value);
    $('censor-words').value = s.censorWords;
    if (s.defaultSound) {
      $('sound-hint').textContent = '🔊 Optional: sound effect to play instead of silence (default: ' + s.defaultSound + ')';
    }
  });

  // Lets ui/index.html open in a normal browser for styling work (no Rust side).
  function mockInvoke(cmd) {
    if (cmd === 'get_settings') {
      return Promise.resolve({ startFraction: 0.12, endFraction: 0.12, censorWords: 'fuck,bitch', defaultSound: null });
    }
    return Promise.resolve(null);
  }
})();

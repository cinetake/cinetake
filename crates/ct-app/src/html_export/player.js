"use strict";
(() => {
  const video = document.getElementById("video");
  const installCaptions = () => {
    const data = document.getElementById("caption-cues");
    const toggle = document.getElementById("captions-toggle");
    const unsupported = document.getElementById("captions-unsupported");
    if (!data || !toggle) return;
    let track;
    const unavailable = () => {
      if (track) track.mode = "disabled";
      toggle.disabled = true;
      toggle.setAttribute("aria-pressed", "false");
      if (unsupported) unsupported.hidden = false;
    };
    if (typeof video.addTextTrack !== "function" || typeof window.VTTCue !== "function") {
      unavailable();
      return;
    }
    try {
      // HTML textContent and WebVTT cue text are separate parsing boundaries.
      const literal = text => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
      const cues = Array.from(data.content.querySelectorAll("span[data-caption-start][data-caption-end]"), node => {
        const start = Number(node.dataset.captionStart);
        const end = Number(node.dataset.captionEnd);
        if (!Number.isFinite(start) || !Number.isFinite(end) || start < 0 || end <= start) {
          throw new Error("Invalid caption interval");
        }
        return new VTTCue(start, end, literal(node.textContent));
      });
      // The interface language labels the control, not the spoken cue language.
      track = video.addTextTrack("captions", toggle.textContent.trim());
      cues.forEach(cue => track.addCue(cue));
      const sync = () => toggle.setAttribute("aria-pressed", String(track.mode === "showing"));
      toggle.addEventListener("click", () => {
        track.mode = track.mode === "showing" ? "disabled" : "showing";
        sync();
      });
      video.textTracks.addEventListener("change", sync);
      track.mode = "showing";
      sync();
    } catch {
      unavailable();
    }
  };
  installCaptions();
  const chapters = Array.from(document.querySelectorAll("button[data-start][data-end]"), button => ({
    button, start: Number(button.dataset.start), end: Number(button.dataset.end)
  }));
  let current;
  const update = () => {
    const time = video.currentTime;
    if (current && time >= current.start && time < current.end) return;
    // The exporter emits sorted, disjoint intervals. Find the last start at or before time.
    let low = 0, high = chapters.length;
    while (low < high) {
      const mid = Math.floor((low + high) / 2);
      if (chapters[mid].start <= time) low = mid + 1;
      else high = mid;
    }
    const candidate = chapters[low - 1];
    const next = candidate && (time < candidate.end || (video.ended && low === chapters.length))
      ? candidate : undefined;
    if (next === current) return;
    current?.button.removeAttribute("aria-current");
    next?.button.setAttribute("aria-current", "true");
    current = next;
  };
  chapters.forEach(({ button, start }) => button.addEventListener("click", () => {
    // Seeking preserves the current paused/playing state; never force playback.
    video.currentTime = start;
    update();
  }));
  ["timeupdate", "seeked", "loadedmetadata", "ended"].forEach(event => {
    video.addEventListener(event, update);
  });
  update();
})();

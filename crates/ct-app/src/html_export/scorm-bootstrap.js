"use strict";
(() => {
  const panel = document.getElementById("scorm-panel");
  const video = document.getElementById("video");
  if (!panel || !video) return;
  const labels = Object.fromEntries(Array.from(document.querySelectorAll("[data-scorm-label]"),
    node => [node.dataset.scormLabel, node.textContent]));
  const status = document.getElementById("scorm-status");
  const error = document.getElementById("scorm-error");
  const retry = document.getElementById("scorm-retry");
  const exit = document.getElementById("scorm-exit");
  const practice = document.getElementById("scorm-practice");
  const replace = document.getElementById("scorm-replace");
  const restart = document.getElementById("training-restart");
  if (restart && labels.restart) restart.textContent = labels.restart;
  const present = state => {
    panel.dataset.mode = state.mode;
    panel.dataset.reason = state.reason;
    panel.dataset.unsaved = String(state.unsaved);
    status.textContent = labels[state.reason] || labels["initialize-failed"];
    const diagnostic = state.error;
    error.textContent = diagnostic ? [diagnostic.method, diagnostic.code, diagnostic.message,
      diagnostic.detail].filter(Boolean).join(" — ") : "";
    error.hidden = !error.textContent;
    retry.hidden = !state.canRetry;
    exit.hidden = !state.active;
    replace.hidden = !state.needsResumeChoice;
    practice.hidden = state.mode === "practice";
  };
  try {
    const session = window.CtScorm12.mount({ training: window.CtTraining,
      video, fingerprint: panel.dataset.fingerprint, onStatus: present });
    retry.addEventListener("click", () => session.retry());
    exit.addEventListener("click", () => session.exit());
    practice.addEventListener("click", () => session.practice());
    replace.addEventListener("click", () => session.replaceResume());
  } catch {
    // A broken/unsupported delivery never advertises an initialized or saved session.
    present({mode:"practice",reason:"initialize-failed",unsaved:true,error:null,
      active:false,canRetry:false,needsResumeChoice:false});
  }
})();

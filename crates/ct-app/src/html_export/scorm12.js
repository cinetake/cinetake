"use strict";
(() => {
  const METHODS = ["LMSInitialize", "LMSFinish", "LMSGetValue", "LMSSetValue", "LMSCommit",
    "LMSGetLastError", "LMSGetErrorString", "LMSGetDiagnostic"];
  const MAX_RESUME = 4096;
  const CHECKPOINT_MS = 30000;
  let mounted = false;

  const findApi = () => {
    const visited = new Set();
    const walk = start => {
      let current = start;
      while (current && visited.size < 32 && !visited.has(current)) {
        visited.add(current);
        try {
          const api = current.API;
          if (api && METHODS.every(name => typeof api[name] === "function")) return api;
        } catch { /* An inaccessible origin is not permission to cross it. */ }
        try {
          const parent = current.parent;
          if (parent === current) break;
          current = parent;
        } catch { break; }
      }
      return null;
    };
    const current = walk(window);
    if (current) return current;
    try { return walk(window.opener); } catch { return null; }
  };

  const mount = ({ training, video, fingerprint, onStatus }) => {
    if (mounted) throw new Error("SCORM adapter already mounted");
    if (!training || !video || typeof onStatus !== "function" ||
        typeof fingerprint !== "string" || !/^[0-9a-f]{64}$/.test(fingerprint) || !Number.isInteger(training.questionCount) ||
        training.questionCount < 0 || training.questionCount > 256) {
      throw new Error("Invalid SCORM delivery configuration");
    }
    mounted = true;
    video.pause();
    const api = findApi();
    let initialized = false, finishAttempted = false, tracking = false;
    let writeFailed = false, resumeChoice = false, restoring = false, dirty = false;
    let writeAuthorized = false, replacementScorePending = false;
    let started = 0, lastCheckpoint = 0, lastError = null, report;
    let metadataListener;
    const emit = (mode, reason) => {
      report = Object.freeze({ mode, reason, error: lastError, unsaved: dirty,
        active: initialized && !finishAttempted, canRetry: tracking && writeFailed && !finishAttempted,
        needsResumeChoice: resumeChoice && !finishAttempted });
      try { onStatus(report); } catch { /* Presentation cannot change LMS lifecycle. */ }
    };
    const call = (method, ...args) => Reflect.apply(api[method], api, args);
    const diagnostic = method => {
      const result = { method, code: "", message: "", detail: "" };
      try {
        const code = call("LMSGetLastError");
        if (typeof code === "string") result.code = code.slice(0, 32);
        if (result.code) {
          const message = call("LMSGetErrorString", result.code);
          const detail = call("LMSGetDiagnostic", result.code);
          if (typeof message === "string") result.message = message.slice(0, 512);
          if (typeof detail === "string") result.detail = detail.slice(0, 512);
        }
      } catch { /* Keep the primary failure even if diagnostic methods throw. */ }
      lastError = Object.freeze(result);
    };
    const active = () => initialized && !finishAttempted;
    const dataCall = (method, ...args) => {
      if (!active()) throw new Error("Inactive LMS session");
      try {
        if (call(method, ...args) !== "true") throw new Error("LMS refused operation");
      } catch (error) { diagnostic(method); throw error; }
    };
    const read = (element, limit, optional = false) => {
      if (!active()) throw new Error("Inactive LMS session");
      try {
        const value = call("LMSGetValue", element);
        const code = call("LMSGetLastError");
        // SCORM 1.2 allows an optional field to be unimplemented (empty, error 401).
        if (optional && code === "401" && value === "") return null;
        if (code !== "0" || typeof value !== "string" || value.length > limit) {
          throw new Error("LMS data read failed");
        }
        return value;
      } catch (error) { diagnostic("LMSGetValue"); throw error; }
    };
    // Best effort: a refusal leaves the session read-only exactly as before.
    const markBrowsed = () => {
      try {
        if (read("cmi.core.lesson_status", 32) !== "not attempted") return;
        dataCall("LMSSetValue", "cmi.core.lesson_status", "browsed");
        dataCall("LMSCommit", "");
      } catch { /* diagnostic() kept the refusal in lastError. */ }
    };
    const statusFor = summary => !summary.complete ? "incomplete" :
      summary.questions ? (summary.passed ? "passed" : "failed") : "completed";
    // One token per question: "-" unanswered, a digit for one choice, or "x" and two
    // lowercase hex digits for a multiple-answer selection (bit n = choice n).
    const ANSWERS = /^(?:-|[0-7]|x[0-9a-f]{2})*$/;
    const encodeAnswer = answer => answer === null ? "-" : !Array.isArray(answer) ? String(answer) :
      "x" + answer.reduce((mask, choice) => mask | (1 << choice), 0).toString(16).padStart(2, "0");
    const decodeAnswer = token => {
      if (token === "-") return null;
      if (token[0] !== "x") return Number(token);
      const mask = parseInt(token.slice(1), 16);
      return Array.from({ length: 8 }, (_, choice) => choice).filter(choice => mask & (1 << choice));
    };
    const encode = state => {
      if (!training.validate(state)) throw new Error("Invalid local training state");
      const item = { v: state.version, f: fingerprint,
        a: state.answers.map(encodeAnswer).join(""),
        s: state.shown.map(value => value ? "1" : "0").join(""),
        e: state.reachedEnd ? 1 : 0, b: state.bookmark };
      if (state.version === 2) {
        item.q = state.active;
        item.p = state.pending;
      }
      const text = JSON.stringify(item);
      if (text.length > MAX_RESUME || /[^\x20-\x7e]/.test(text)) throw new Error("Resume bound exceeded");
      return text;
    };
    const decode = text => {
      if (!text || text.length > MAX_RESUME || /[^\x20-\x7e]/.test(text)) throw new Error("Invalid resume encoding");
      const item = JSON.parse(text);
      const tokens = item && typeof item.a === "string" && ANSWERS.test(item.a) ?
        item.a.match(/-|[0-7]|x[0-9a-f]{2}/g) ?? [] : null;
      if (!item || typeof item !== "object" || Array.isArray(item) ||
          (item.v !== 1 && item.v !== 2) || item.f !== fingerprint || !tokens ||
          typeof item.s !== "string" || !/^[01]*$/.test(item.s) ||
          tokens.length !== training.questionCount || item.s.length !== training.questionCount ||
          (item.e !== 0 && item.e !== 1)) throw new Error("Resume identity or shape mismatch");
      const keys = item.v === 1 ? "a,b,e,f,s,v" : "a,b,e,f,p,q,s,v";
      if (Object.keys(item).sort().join(",") !== keys) throw new Error("Invalid resume fields");
      const state = { version: item.v,
        answers: tokens.map(decodeAnswer),
        shown: Array.from(item.s, value => value === "1"), reachedEnd: item.e === 1, bookmark: item.b };
      if (item.v === 2) {
        state.active = item.q;
        state.pending = item.p;
      }
      // Only this encoder's canonical representation is accepted, including key order.
      // This also rejects duplicate keys, alternate numeric spellings and extra fields.
      if (encode(state) !== text) throw new Error("Noncanonical resume state");
      return state;
    };
    const sessionTime = () => {
      const centiseconds = Math.floor((performance.now() - started) / 10);
      if (!Number.isSafeInteger(centiseconds) || centiseconds < 0 || centiseconds > 3599999999) {
        throw new Error("Session time outside SCORM 1.2 range");
      }
      const hours = Math.floor(centiseconds / 360000);
      const minutes = Math.floor(centiseconds / 6000) % 60;
      const seconds = Math.floor(centiseconds / 100) % 60;
      return `${String(hours).padStart(4, "0")}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}.${String(centiseconds % 100).padStart(2, "0")}`;
    };
    const checkpoint = (explicit = false, exiting = false) => {
      if (!tracking || !active() || restoring || (writeFailed && !explicit)) return false;
      dirty = true;
      try {
        const state = training.snapshot();
        const text = encode(state);
        const summary = training.summarize(state);
        const location = String(state.bookmark);
        if (location.length > 255) throw new Error("Bookmark bound exceeded");
        if (summary.complete && summary.questions) {
          const fields = read("cmi.core.score._children", 32).split(",").map(field => field.trim());
          if (!fields.includes("raw")) throw new Error("LMS does not advertise the required raw score");
          if (fields.includes("min")) dataCall("LMSSetValue", "cmi.core.score.min", "0");
          if (fields.includes("max")) dataCall("LMSSetValue", "cmi.core.score.max", "100");
          dataCall("LMSSetValue", "cmi.core.score.raw", String(summary.score));
        } else if (replacementScorePending) {
          // Clear the old grade before replacing progress. Keep this obligation
          // until Commit succeeds so an explicit retry can repeat the clear.
          dataCall("LMSSetValue", "cmi.core.score.raw", "");
        }
        dataCall("LMSSetValue", "cmi.core.lesson_status", statusFor(summary));
        dataCall("LMSSetValue", "cmi.suspend_data", text);
        dataCall("LMSSetValue", "cmi.core.lesson_location", location);
        dataCall("LMSSetValue", "cmi.core.session_time", sessionTime());
        if (exiting) dataCall("LMSSetValue", "cmi.core.exit", summary.complete ? "" : "suspend");
        dataCall("LMSCommit", "");
        replacementScorePending = false;
        dirty = false;
        writeFailed = false;
        lastError = null;
        lastCheckpoint = performance.now();
        emit("tracking", "saved");
        return true;
      } catch {
        writeFailed = true;
        if (!lastError) lastError = Object.freeze({ method: "snapshot", code: "", message: "", detail: "" });
        emit("tracking", "save-failed");
        return false;
      }
    };
    const finish = (explicit = false) => {
      if (!active()) return !dirty;
      if (tracking) checkpoint(explicit, true);
      tracking = false;
      resumeChoice = false;
      // Mark before the foreign call: exceptions/re-entry never cause a second Finish.
      finishAttempted = true;
      let success = false;
      try { success = call("LMSFinish", "") === "true"; } catch { /* Diagnose below. */ }
      if (!success) { dirty = true; diagnostic("LMSFinish"); }
      emit("finished", success ? (dirty ? "finish-unsaved" : "finished") : "finish-failed");
      return success && !dirty;
    };
    const practice = (save = false) => {
      // Continuing untracked revokes checkpoint authority before Finish.
      if (!save) tracking = false;
      finish(save);
      emit("practice", dirty ? "practice-unsaved" : "untracked-practice");
    };
    training.setRestartHandler(reset => {
      practice(true);
      reset();
    });
    const unsubscribe = training.subscribe(() => {
      if (restoring || !tracking || !active()) return;
      dirty = true;
      checkpoint();
    });
    const bookmark = () => {
      if (!tracking || !active() || restoring) return;
      dirty = true;
      checkpoint();
    };
    const progress = () => {
      if (!tracking || !active() || restoring || video.paused) return;
      dirty = true;
      if (performance.now() - lastCheckpoint >= CHECKPOINT_MS) checkpoint();
    };
    const visibility = () => { if (document.visibilityState === "hidden") bookmark(); };
    const pagehide = () => { finish(); };
    const pageshow = event => {
      if (event.persisted && finishAttempted) emit("finished", "relaunch-required");
    };
    video.addEventListener("pause", bookmark);
    video.addEventListener("seeked", bookmark);
    video.addEventListener("timeupdate", progress);
    document.addEventListener("visibilitychange", visibility);
    window.addEventListener("pagehide", pagehide);
    window.addEventListener("pageshow", pageshow);

    const conflict = () => {
      tracking = false;
      resumeChoice = true;
      emit("blocked", "resume-conflict");
    };
    const prepareResume = values => {
      if (!active()) return;
      try {
        const state = training.snapshot();
        // Do not overwrite local interactions that happened while metadata loaded.
        if (state.answers.some(value => value !== null) || state.shown.some(Boolean) || state.reachedEnd) {
          conflict(); return;
        }
        if (values.resume) {
          const restored = decode(values.resume);
          const expected = statusFor(training.summarize(restored));
          // An LMS may keep no status for an uncredited session (ILIAS does not), so
          // there only "not attempted" stands in for the status this state implies.
          const status = values.status === expected ||
            (values.credit === "no-credit" && ["", "not attempted"].includes(values.status));
          if (!status || values.location !== String(restored.bookmark)) {
            conflict(); return;
          }
          restoring = true;
          try { if (!training.restore(restored)) throw new Error("Resume refused"); }
          finally { restoring = false; }
        } else if (values.entry === "resume" ||
                   !["", "not attempted"].includes(values.status) || values.location !== "") {
          conflict(); return;
        }
        tracking = true;
        checkpoint();
      } catch { conflict(); }
    };
    if (!api) emit("practice", "api-unavailable");
    else {
      try {
        if (call("LMSInitialize", "") !== "true") throw new Error("LMS initialization refused");
        initialized = true;
        started = performance.now();
      } catch {
        diagnostic("LMSInitialize");
        emit("practice", "initialize-failed");
      }
      if (initialized) {
        try {
          const mode = read("cmi.core.lesson_mode", 32, true);
          const credit = read("cmi.core.credit", 32);
          if ((mode !== null && !["normal", "browse", "review"].includes(mode)) ||
              !["credit", "no-credit"].includes(credit)) {
            throw new Error("Unsupported LMS mode");
          }
          if (mode === "browse" || mode === "review") {
            // Browse and review never record results. A browsed SCO says so before
            // Finish: an LMS that completes an unset status would otherwise mark a
            // learner complete who only looked. Review leaves every value as it was.
            if (mode === "browse") markBrowsed();
            finish();
            emit("practice", "read-only-mode");
          } else {
            // A normal session tracks whether or not the LMS credits it: credit is the
            // LMS's decision, and an uncredited session still keeps the learner's place.
            const entry = read("cmi.core.entry", 32);
            if (!["", "ab-initio", "resume"].includes(entry)) throw new Error("Unsupported LMS entry");
            writeAuthorized = true;
            const values = { entry, credit, status: read("cmi.core.lesson_status", 32),
              resume: read("cmi.suspend_data", MAX_RESUME), location: read("cmi.core.lesson_location", 255) };
            if (Number.isFinite(video.duration) && video.duration > 0) prepareResume(values);
            else {
              emit("waiting", "video-metadata");
              metadataListener = () => { video.removeEventListener("loadedmetadata", metadataListener); prepareResume(values); };
              video.addEventListener("loadedmetadata", metadataListener);
            }
          }
        } catch {
          // Only a normal session that passed the mode check can offer replacement.
          // Invalid/oversized resume data still needs an explicit user choice.
          if (writeAuthorized) conflict();
          else { finish(); emit("practice", "read-failed"); }
        }
      }
    }
    return Object.freeze({
      state: () => report,
      retry: () => checkpoint(true),
      exit: () => { video.pause(); return finish(true); },
      practice,
      replaceResume: () => {
        if (!active() || !writeAuthorized || !resumeChoice || !Number.isFinite(video.duration) || video.duration <= 0) return false;
        // Explicit caller choice replaces invalid saved progress with current local practice.
        replacementScorePending = true;
        resumeChoice = false;
        tracking = true;
        return checkpoint(true);
      },
      dispose: () => {
        finish();
        unsubscribe();
        // Keep the restart interceptor after Finish: it must never become a new tracked attempt.
        video.removeEventListener("pause", bookmark);
        video.removeEventListener("seeked", bookmark);
        video.removeEventListener("timeupdate", progress);
        if (metadataListener) video.removeEventListener("loadedmetadata", metadataListener);
        document.removeEventListener("visibilitychange", visibility);
        window.removeEventListener("pagehide", pagehide);
        window.removeEventListener("pageshow", pageshow);
        // No implicit remount/reinitialization for the lifetime of this page.
      }
    });
  };
  window.CtScorm12 = Object.freeze({ mount });
})();

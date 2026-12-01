"use strict";
(() => {
  const root = document.getElementById("training");
  const video = document.getElementById("video");
  const data = document.getElementById("training-data");
  if (!root || !video || !data) return;
  const labels = Object.fromEntries(Array.from(data.content.querySelectorAll("[data-training-label]"), node => [node.dataset.trainingLabel, node.textContent]));
  // Multiple-answer questions keep their ascending correct choices and learner
  // selections as arrays; the other types use one choice index.
  const questions = Array.from(data.content.querySelectorAll("[data-question-id]"), (node, index) => ({
    index,
    id: node.dataset.questionId,
    time: Number(node.dataset.questionTime),
    multiple: node.dataset.kind === "multiple",
    correct: node.dataset.kind === "multiple" ? node.dataset.correct.split(" ").map(Number) : Number(node.dataset.correct),
    weight: node.dataset.weight === undefined ? 1 : Number(node.dataset.weight),
    prompt: node.querySelector(".question-prompt").textContent,
    choices: Array.from(node.querySelectorAll(".question-choices li"), choice => choice.textContent),
    correctFeedback: node.querySelector(".feedback-correct").textContent,
    incorrectFeedback: node.querySelector(".feedback-incorrect").textContent
  }));
  const byId = new Map(questions.map(question => [question.id, question]));
  const totalWeight = questions.reduce((sum, question) => sum + question.weight, 0);
  // All or nothing: a multiple-answer selection must equal the correct choices.
  const isCorrect = (question, answer) => question.multiple
    ? Array.isArray(answer) && answer.length === question.correct.length &&
      answer.every((choice, order) => choice === question.correct[order])
    : answer === question.correct;
  // The number of correct questions and their points (sum of their weights).
  const tally = answerAt => questions.reduce((sum, question, index) => {
    const answer = answerAt(question, index);
    if (answer === null || !isCorrect(question, answer)) return sum;
    return { correct: sum.correct + 1, points: sum.points + question.weight };
  }, { correct: 0, points: 0 });
  const threshold = Number(root.dataset.passPercent);
  const panel = document.getElementById("question-panel");
  const form = document.getElementById("question-form");
  const fieldset = form.querySelector("fieldset");
  const choices = document.getElementById("question-choices");
  const feedback = document.getElementById("question-feedback");
  const submit = document.getElementById("training-submit");
  const overlay = document.getElementById("hotspot-overlay");
  const hotspots = Array.from(overlay.querySelectorAll("[data-hotspot-id]"), button => ({
    id: button.dataset.hotspotId, button,
    start: Number(button.dataset.hotspotStart), end: Number(button.dataset.hotspotEnd), target: Number(button.dataset.hotspotTarget),
    x: Number(button.dataset.x), y: Number(button.dataset.y), width: Number(button.dataset.width), height: Number(button.dataset.height),
    link: document.querySelector(`[data-hotspot-link="${button.dataset.hotspotId}"]`)
  }));
  const answers = new Map();
  const shown = new Set();
  const pending = [];
  const number = new Intl.NumberFormat(document.documentElement.lang);
  let active;
  let reachedEnd = false;
  let lastTime = video.currentTime;
  let seeking = false;
  let resumeSeek;
  const subscribers = new Set();
  let restartHandler;
  const notify = reason => {
    for (const listener of subscribers) {
      try { listener(reason); } catch { /* An optional persistence adapter cannot break playback. */ }
    }
  };
  const setText = (id, text) => {
    const node = document.getElementById(id);
    if (node && node.textContent !== text) node.textContent = text;
  };
  const results = () => {
    const { correct, points } = tally(question => answers.has(question.id) ? answers.get(question.id) : null);
    const allAnswered = answers.size === questions.length;
    if (questions.length) {
      setText("training-progress", `${number.format(answers.size)} / ${number.format(questions.length)}`);
      setText("training-score", `${number.format(points)} / ${number.format(totalWeight)} (${number.format(Math.floor(points * 100 / totalWeight))}%)`);
      setText("training-pass", allAnswered ? (points * 100 >= threshold * totalWeight ? labels.passed : labels.failed) : "");
    }
    setText("training-completion", allAnswered && reachedEnd ? labels.completed : labels.incomplete);
    root.dataset.completed = String(allAnswered && reachedEnd);
    if (questions.length && allAnswered) root.dataset.passed = String(points * 100 >= threshold * totalWeight);
    else delete root.dataset.passed;
    root.dataset.answered = String(answers.size);
    root.dataset.correct = String(correct);
    root.dataset.points = String(points);
    const status = document.getElementById("training-status");
    status.dataset.answered = String(answers.size);
    status.dataset.correct = String(correct);
    status.dataset.points = String(points);
    status.dataset.complete = String(allAnswered && reachedEnd);
    status.dataset.passed = questions.length ? String(allAnswered && points * 100 >= threshold * totalWeight) : "none";
    for (const question of questions) setText(`question-state-${question.id}`, answers.has(question.id) ? labels.answered : labels.unanswered);
  };
  const renderQuestion = () => {
    if (!active) return;
    setText("question-prompt", active.prompt);
    choices.replaceChildren();
    const answered = answers.has(active.id);
    const answer = answers.get(active.id);
    if (active.multiple) {
      // Checkboxes for multiple answers; the hint describes the whole group.
      const hint = document.createElement("p");
      hint.id = "question-hint";
      hint.textContent = labels["select-all"] ?? "";
      choices.append(hint);
      fieldset.setAttribute("aria-describedby", hint.id);
    } else fieldset.removeAttribute("aria-describedby");
    active.choices.forEach((text, index) => {
      const label = document.createElement("label");
      const input = document.createElement("input");
      input.type = active.multiple ? "checkbox" : "radio";
      input.name = "training-choice";
      input.value = String(index);
      input.disabled = answered;
      input.checked = answered && (active.multiple ? answer.includes(index) : answer === index);
      label.append(input, document.createTextNode(text));
      choices.append(label);
    });
    submit.disabled = answered;
    if (answered) {
      const correct = isCorrect(active, answer);
      feedback.textContent = `${correct ? labels.correct : labels.incorrect}${(correct ? active.correctFeedback : active.incorrectFeedback) ? " — " : ""}${correct ? active.correctFeedback : active.incorrectFeedback}`;
    } else feedback.textContent = "";
  };
  const showQuestion = question => {
    video.pause();
    active = question;
    shown.add(question.id);
    panel.hidden = false;
    panel.dataset.questionId = question.id;
    renderQuestion();
    notify("shown");
    panel.focus({ preventScroll: true });
    panel.scrollIntoView({ block: "nearest" });
  };
  const showPending = () => {
    while (pending.length) {
      const question = pending.shift();
      if (!shown.has(question.id) && !answers.has(question.id)) {
        showQuestion(question);
        return true;
      }
    }
    return false;
  };
  const queueCrossed = (from, to) => {
    for (const question of questions) {
      if (question.time >= from && question.time <= to && !shown.has(question.id) && !answers.has(question.id) && !pending.includes(question)) pending.push(question);
    }
    showPending();
  };
  document.querySelectorAll("[data-open-question]").forEach(button => {
    button.addEventListener("click", () => showQuestion(byId.get(button.dataset.openQuestion)));
  });
  form.addEventListener("submit", event => {
    event.preventDefault();
    if (!active || answers.has(active.id)) return;
    // Document order is ascending choice order.
    const selected = Array.from(choices.querySelectorAll("input:checked"), input => Number(input.value));
    if (!selected.length) {
      feedback.textContent = labels.select;
      choices.querySelector("input")?.focus();
      return;
    }
    answers.set(active.id, active.multiple ? selected : selected[0]);
    renderQuestion();
    results();
    notify("answer");
    document.getElementById("training-continue").focus();
  });
  document.getElementById("training-continue").addEventListener("click", () => {
    panel.hidden = true;
    active = undefined;
    delete panel.dataset.questionId;
    if (showPending()) return;
    lastTime = video.currentTime;
    video.focus({ preventScroll: true });
    notify("continue");
    // Playback starts only from the learner's explicit Continue action.
    if (!video.ended) video.play().catch(() => {});
  });
  const layout = () => {
    const width = video.clientWidth, height = video.clientHeight;
    if (!(video.videoWidth > 0 && video.videoHeight > 0)) return;
    const scale = Math.min(width / video.videoWidth, height / video.videoHeight);
    const drawnWidth = video.videoWidth * scale, drawnHeight = video.videoHeight * scale;
    overlay.style.left = `${video.offsetLeft + (width - drawnWidth) / 2}px`;
    overlay.style.top = `${video.offsetTop + (height - drawnHeight) / 2}px`;
    overlay.style.width = `${drawnWidth}px`;
    overlay.style.height = `${drawnHeight}px`;
  };
  const updateHotspots = () => {
    let visible = 0;
    const time = video.currentTime;
    for (const item of hotspots) {
      const show = time >= item.start && time < item.end;
      if (show) visible++;
      if (!show && (document.activeElement === item.button || document.activeElement === item.link)) video.focus({ preventScroll: true });
      item.button.hidden = !show;
      if (item.link) item.link.parentElement.hidden = !show;
    }
    const empty = document.getElementById("hotspots-empty");
    if (empty) empty.hidden = visible !== 0;
  };
  for (const item of hotspots) {
    item.button.style.left = `${item.x * 100}%`;
    item.button.style.top = `${item.y * 100}%`;
    item.button.style.width = `${item.width * 100}%`;
    item.button.style.height = `${item.height * 100}%`;
    const navigate = () => {
      // Like the existing TOC, navigation never starts playback or resets answers.
      video.currentTime = item.target;
      updateHotspots();
    };
    item.button.addEventListener("click", navigate);
    item.link?.addEventListener("click", navigate);
  }
  video.addEventListener("seeking", () => {
    seeking = true;
    // Only the seek that restores the saved bookmark keeps the saved queue.
    if (video.currentTime !== resumeSeek) pending.length = 0;
  });
  video.addEventListener("seeked", () => {
    seeking = false;
    resumeSeek = undefined;
    lastTime = video.currentTime;
    updateHotspots();
  });
  const advanceQuestions = () => {
    if (seeking || video.seeking) return;
    const now = video.currentTime;
    if (!active && now >= lastTime) queueCrossed(lastTime, now);
    lastTime = now;
  };
  video.addEventListener("timeupdate", () => {
    updateHotspots();
    // The terminal timeupdate can arrive after playback has paused. Leave
    // its remaining interval for the native ended event.
    if (!video.paused) advanceQuestions();
  });
  video.addEventListener("play", () => {
    if (active) video.pause();
    else {
      queueCrossed(video.currentTime, video.currentTime);
    }
  });
  video.addEventListener("ended", () => {
    reachedEnd = true;
    advanceQuestions();
    results();
    updateHotspots();
    notify("ended");
  });
  video.addEventListener("loadedmetadata", () => { layout(); updateHotspots(); });
  window.addEventListener("resize", layout);
  if (typeof ResizeObserver === "function") new ResizeObserver(layout).observe(video);
  const reset = () => {
    video.pause();
    answers.clear();
    shown.clear();
    pending.length = 0;
    resumeSeek = undefined;
    reachedEnd = false;
    active = undefined;
    panel.hidden = true;
    delete panel.dataset.questionId;
    video.currentTime = 0;
    lastTime = 0;
    results();
    updateHotspots();
    notify("reset");
  };
  document.getElementById("training-restart").addEventListener("click", () => {
    if (restartHandler) restartHandler(reset);
    else reset();
  });
  const snapshot = () => {
    const state = {
      version: 1,
      answers: questions.map(question => {
        if (!answers.has(question.id)) return null;
        const answer = answers.get(question.id);
        return Array.isArray(answer) ? [...answer] : answer;
      }),
      shown: questions.map(question => shown.has(question.id)),
      reachedEnd,
      bookmark: video.currentTime
    };
    if (!active) return state;
    const queue = video.seeking && video.currentTime !== resumeSeek ? [] : pending;
    return { ...state, version: 2, active: active.index,
      pending: queue.filter(question => !shown.has(question.id)).map(question => question.index) };
  };
  const validSnapshot = state => {
    if (!state || typeof state !== "object" || Array.isArray(state) ||
        !Array.isArray(state.answers) || !Array.isArray(state.shown) ||
        state.answers.length !== questions.length || state.shown.length !== questions.length ||
        typeof state.reachedEnd !== "boolean" || !Number.isFinite(state.bookmark) ||
        !Number.isFinite(video.duration) || video.duration <= 0 ||
        state.bookmark < 0 || state.bookmark > video.duration) return false;
    const keys = Object.keys(state).sort().join(",");
    if (state.version === 1) {
      if (keys !== "answers,bookmark,reachedEnd,shown,version") return false;
    } else if (state.version === 2) {
      if (keys !== "active,answers,bookmark,pending,reachedEnd,shown,version" ||
          !Number.isInteger(state.active) || state.active < 0 ||
          state.active >= questions.length || state.shown[state.active] !== true ||
          !Array.isArray(state.pending) || state.pending.length >= questions.length ||
          !Array.from(state.pending).every((index, order) => Number.isInteger(index) &&
            index >= 0 && index < questions.length &&
            state.shown[index] === false && state.answers[index] === null &&
            (order === 0 || index > state.pending[order - 1]))) return false;
    } else return false;
    const validChoice = (question, choice) => Number.isInteger(choice) && choice >= 0 &&
      choice < question.choices.length;
    return questions.every((question, index) => {
      const answer = state.answers[index];
      // A multiple-answer selection is a nonempty, strictly ascending choice list.
      const valid = question.multiple
        ? Array.isArray(answer) && answer.length > 0 && answer.every((choice, order) =>
          validChoice(question, choice) && (order === 0 || choice > answer[order - 1]))
        : validChoice(question, answer);
      return typeof state.shown[index] === "boolean" &&
        (answer === null || (valid && state.shown[index]));
    });
  };
  const summarize = state => {
    if (!validSnapshot(state)) throw new Error("Invalid training state");
    const answered = state.answers.filter(answer => answer !== null).length;
    const { correct, points } = tally((question, index) => state.answers[index]);
    const allAnswered = answered === questions.length;
    return {
      questions: questions.length, answered, correct, points, maxPoints: totalWeight,
      complete: allAnswered && state.reachedEnd,
      passed: questions.length && allAnswered ? points * 100 >= threshold * totalWeight : null,
      score: questions.length ? Math.floor(points * 100 / totalWeight) : null
    };
  };
  // Indexed state is an optional delivery interface, not a persisted project transcript.
  // Validation completes before changing any live player state.
  const restore = state => {
    if (!validSnapshot(state)) return false;
    video.pause();
    // Complete the only browser setter that may refuse before replacing answers.
    video.currentTime = state.bookmark;
    resumeSeek = video.seeking ? video.currentTime : undefined;
    answers.clear();
    shown.clear();
    questions.forEach((question, index) => {
      const answer = state.answers[index];
      if (answer !== null) answers.set(question.id, Array.isArray(answer) ? [...answer] : answer);
      if (state.shown[index]) shown.add(question.id);
    });
    reachedEnd = state.reachedEnd;
    pending.length = 0;
    active = undefined;
    panel.hidden = true;
    delete panel.dataset.questionId;
    // A no-op seek need not dispatch seeked; video.seeking guards real seeks.
    seeking = video.seeking;
    lastTime = video.currentTime;
    if (state.version === 2) {
      pending.push(...state.pending.map(index => questions[index]));
      showQuestion(questions[state.active]);
    }
    results();
    updateHotspots();
    notify("restore");
    return true;
  };
  window.CtTraining = Object.freeze({
    snapshot, validate: validSnapshot, summarize, restore,
    questionCount: questions.length,
    subscribe(listener) {
      if (typeof listener !== "function") throw new TypeError("A listener is required");
      subscribers.add(listener);
      return () => subscribers.delete(listener);
    },
    setRestartHandler(handler) {
      if (typeof handler !== "function" || restartHandler) throw new Error("Restart handler already set or invalid");
      restartHandler = handler;
      return () => { if (restartHandler === handler) restartHandler = undefined; };
    }
  });
  results();
  layout();
  updateHotspots();
})();

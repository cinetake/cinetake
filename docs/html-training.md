# HTML training: questions and navigation hotspots

Use **HTML training** from the toolbar or command palette to add interactive
content to an HTML5 ZIP export. Work at the root composition with its tracks
unlocked. Ordinary video, GIF and image exports do not contain these widgets.

## Author and save

1. Place the playhead and choose **Add question at playhead** or
   **Add hotspot at playhead**.
2. For a question, enter the prompt, choose its **Question type** and its
   **Points** (1–100, default 1), then add optional correct/incorrect feedback.
   **Single choice** has 2–8 choices and one correct choice. **Multiple answers**
   has 2–8 choices with every correct choice marked (at least one). **True/False**
   has two fixed options; the player shows them in the export language. Switching
   a question to True/False and back before Apply restores its typed choices and
   correct answers. Set the question time and the passing threshold.
3. For a hotspot, enter a label, start/end, seek target and rectangle. X/Y/width/
   height use fractions from 0 to 1 within the video image. A hotspot only navigates;
   it never contributes to the score.
4. Use **Preview time** to inspect the layout sketch. This sketch contains no
   video playback. Reorder or delete items as needed.
5. Choose **Apply training** to commit the draft in one Undo step. Cancel changes
   nothing. Save the project normally; reopen HTML training to edit it again.

Times are fixed absolute root-composition times. Moving, trimming or ripple-editing
clips does not move questions or hotspots. A project can retain metadata outside
its current content length, but those times must be corrected before HTML export.
Changing the project, selection or editing state while the dialog is open can
invalidate the draft; cancel and reopen rather than applying stale edits.

Projects with nondefault training metadata use schema 20. Multiple-answer or
true/false questions and points other than 1 need schema 49; single-choice projects
with one point per question keep schema 20 and their exact file bytes. Default
training metadata is omitted, so projects without it retain the oldest schema their
other features require. Learner answers and results are never saved in the project.

## Export and play

Choose **HTML5 ZIP** in Export, the export queue, or the existing CLI
`--delivery html` route. Extract the ZIP and open `index.html` in a browser.
The package remains local and includes its rendered H264 video, optional AAC,
player assets and authored training content. Existing table-of-contents buttons
and Off/Burn In/switchable browser caption choices remain available.

Questions pause forward playback when their times are crossed. Choose one answer
(radio buttons), or every correct answer of a multiple-answer question (checkboxes
with a "select all correct answers" hint), and submit it to see feedback. The first
submitted answer is final for that attempt. **Continue video** is the explicit playback action; simultaneous questions
are presented in turn. A question crossed in the final playback interval still
opens at the video end. Continue then closes it and leaves playback ended.
The prompt and permanent Questions list preserve authored
line breaks. The list also exposes questions skipped by seeking. Buttons, radio
and checkbox choices support normal keyboard focus and activation.

A correct answer earns the question's points. A multiple-answer question is all
or nothing: the selection must match its correct choices exactly. The score is the
points earned out of the total points of the exported questions, and passing
compares that percentage with the selected threshold. With one point per question
this is the number correct, as before. Passing and completion are separate:
completion requires every exported question answered and the video end reached at
least once. With no questions, reaching the end completes the package without a
score/pass.
**Restart attempt** clears answers/results and returns to time 0 paused. Reloading
the page also starts a new attempt; there is no browser storage or results service.

Hotspots appear during their start-inclusive/end-exclusive intervals. Their
overlay rectangles follow the contained image when the video is letterboxed or
resized. The Navigation list offers the same active targets as labeled buttons.
Seeking through hotspots or the table of contents preserves paused/playing state.

Use the page view for questions and hotspots. Native video fullscreen can hide
page widgets; browsers may ignore the package's request to hide that native control.
Interactive training requires JavaScript. Browser timing is not frame-accurate.

## Exporting a range

For range `[start,end)`, only questions in that range are included. Hotspot
intervals intersecting the range are clipped to it. All delivered times are rebased
to the exported video's zero. A visible hotspot whose target lies outside the
range causes an export error: correct its target or choose a different range.
The score denominator and completion rule use only the included questions.

## Limits

Questions are single choice, multiple answers or true/false, with 1–100 points
each; hotspots only navigate. There are up to 256 of each, with bounded plain text.
There is no arbitrary HTML/JavaScript, external-link action, source-clip following, learner identity or protected scoring.
The package contains the answer key and runs on the learner's computer; it cannot
prove attendance or prevent result modification. Ordinary HTML remains local
practice; the separate [SCORM 1.2 Preview](scorm-export.md) adds bounded LMS
reporting and resume. Native fullscreen, additional browsers and assistive-tech
combinations remain part of release stabilization.

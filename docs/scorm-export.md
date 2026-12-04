# SCORM 1.2 export preview

**SCORM 1.2 (Preview)** exports one SCO—a single launchable learning unit—for an
LMS. It reuses the HTML player's video, captions, questions and navigation
hotspots. This is a development interoperability preview, not a certification or
a claim of compatibility with a particular LMS. Supporting XML schema/control
files are not bundled; formal conformance is not claimed. Once approved files
are installed, every SCORM export carries them at the package root and declares
them in the manifest; see
[the control slot](../crates/ct-app/src/html_export/scorm_controls/README.md).
Moodle 5.3 and ILIAS 10.13 imported and tracked a package without them in a
local test. SCORM 2004 and xAPI are not supported.

## Export

In **Export**, select **SCORM 1.2 (Preview)** under **Delivery** and choose a new
`.zip` destination. The same delivery choice is available for each export-queue
row. Use the existing H.264/MP4 profile with optional AAC audio, canvas size,
frame rate, range, table of contents and Off/Burn In/switchable-caption options.
ASS delivery is refused. Existing destination files are not overwritten.

The CLI requires an explicit delivery choice; a ZIP suffix alone does not select
SCORM:

```text
cinetake-cli export lesson.ctproj lesson-scorm.zip --delivery scorm12 --software --captions soft
```

The ZIP contains a root `imsmanifest.xml`, `index.html`, the rendered video and
local player/training/LMS adapter assets. Upload the ZIP through the LMS's course
import workflow. For local practice, extract it and open `index.html`; without
an available LMS API, the page clearly reports untracked practice. The ZIP32
package, including archive metadata, must be smaller than 4 GiB. This profile
does not use ZIP64.

The delivery choice does not add a project field or schema version. Existing
[HTML training](html-training.md) metadata is reused. File and ordinary HTML
exports retain their separate behavior. Learner answers are not saved into the
Cinetake project.

## Tracked learning and resume

A normal, credited LMS session can save answers (a multiple-answer selection is
saved as one compact token per question), shown-question state, the video
bookmark and whether the end was reached. Completion requires every included
question answered and the end reached at least once. A completed quiz reports
passed or failed according to the authored threshold, with an integer percentage
score. A package without questions reports completed after the end, without a
quiz score. Partial quizzes report incomplete rather than an early score.
For a completed quiz, the player reports the required raw score and writes the
optional score bounds when the LMS advertises them.
[ADL Run-Time Environment, score._children](https://www.drupal.org/files/issues/2019-04-11/SCORM-12-RunTimeEnv.pdf).

The player checkpoints changes and progress through the LMS API. **Progress
saved** means the LMS calls accepted that checkpoint; actual LMS persistence and
relaunch behavior still require testing in the chosen LMS. There is no separate
server or browser-storage fallback.

Resume data must match this exact export and its current video duration. The
player validates it and recomputes results rather than trusting a saved score.
Resume reopens the question that was visible and keeps any questions already
queued by playback. It stays paused and does not queue questions skipped by a
seek. Older bookmarks without a saved question panel still restore.
Invalid, mismatched or conflicting saved data is not silently overwritten. The
page offers two explicit choices when the LMS permits them:

- **Continue untracked** keeps the local attempt and finishes the LMS session
  without another checkpoint, even after a failed save. Finish can persist fields
  that the LMS already accepted.
  [ADL Conformance Requirements, 6.7](https://lms.technology/for/scorm/1.2/standards/SCORM_1.2_ConformanceReq.pdf).
- **Overwrite saved progress with this attempt** replaces the previous learner
  progress with the current local attempt. Choose this only when that replacement
  is intended.

An explicit replacement by an incomplete or question-free attempt clears the old
raw score before saving new progress. An ungraded attempt uses the blank value
defined by SCORM 1.2. If the LMS refuses the clear or the checkpoint fails, the
page reports unsaved progress and offers Retry save.
[ADL Run-Time Environment, score.raw](https://www.drupal.org/files/issues/2019-04-11/SCORM-12-RunTimeEnv.pdf).

## Errors and finishing

**Retry save** appears after a failed save. Local answers remain available, and
the player stops automatic save retries until an explicit retry. Check the shown
LMS diagnostic rather than treating the attempt as saved.

**Save and finish** pauses the video, attempts the final checkpoint and finishes
the LMS session. The page distinguishes a successful finish, unsaved progress and
a failed finish. It does not silently start another tracked session after
finishing; relaunch through the LMS when needed. Browser/page shutdown handling
is best effort, so use the explicit finish action before leaving.

**Restart practice** first attempts to save and finish the current tracked
session, then clears the local attempt and restarts the video paused. It does not
create or reset a graded LMS attempt. Use the LMS's own launch/reset workflow for
a new tracked attempt.

No API, failed initialization, or LMS browse/review mode results in visible
untracked practice. In browse mode the player marks a not-yet-attempted SCO as
`browsed` before finishing, so an LMS that completes an unset status cannot mark
the learner complete; review mode changes nothing. A normal session (lesson mode
`normal` or not implemented) is tracked whether the LMS reports `credit` or
`no-credit`: crediting is the LMS's decision, and an uncredited session still keeps
the learner's answers and place. Some LMS keep no lesson status for uncredited
sessions (ILIAS without SCORM learning progress); there a resume is accepted with
the status `not attempted` as long as the saved bookmark matches. Other mode read
failures or conflicting resume may also prevent tracking. Untracked results are
not reported as saved.

## Scope

Use the page view for questions, hotspots and LMS controls; native video
fullscreen can hide them. The preview does not send question-level interaction
analytics or collect learner identity. The answer key and scoring execute in the
learner's browser, so this is not protected assessment or proof of attendance.
Real LMS import, commit/relaunch, grading overrides and attempt-management
behavior remain separate interoperability acceptance work.

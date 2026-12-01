# Native saved-history acceptance

This opt-in Windows UI Automation runner checks the editor's saved-state indicator
and Undo/Redo behavior using one generated empty project. It requires a trusted,
already-built GUI/package with its FFmpeg DLLs. It never builds, opens a picker,
sends physical input, captures a screen, plays audio or opens a recording device.

Supply explicit absolute paths from an interactive Windows session:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/native_history_acceptance/accept-e8.ps1 -RepositoryRoot "D:/repo" -BinaryPath "D:/package/APP_ID.exe" -SettingsPath "C:/Users/USER/AppData/Roaming/ORGANIZATION/APP_NAME/config/settings.json"
```

The paths are placeholders. Product name, executable identifier, organization and
project extension are read from the exact plain string constants in `crates/ct-brand`.
The binary filename must match that identifier. The settings path must equal the
current Windows roaming configuration path derived from those constants; arbitrary
settings paths are refused. PowerShell 7 uses the same invocation with `pwsh`.
An editor/CLI process without a positively observed exit, a path reparse point or
an ambiguous UIA action is rejected. Exit-query and enumeration failures also refuse
mutation/restoration; the previously owned GUI has no special exemption.

## Required observations

- The owned window exposes the exact clean project title. Enabling the composition
  camera through accessible controls adds the dirty title marker without changing
  the saved project file.
- Undo restores the clean title and accessible Enable control; Redo restores the
  dirty title. The original saved bytes remain unchanged throughout.
- Save publishes the camera edit and restores the clean title. Undo is then dirty;
  Redo returns to the saved, clean state. Neither changes the newly saved file.
- Normal File/Exit finishes with exit code zero and no remaining owned processes.
  The parent restores settings byte-identically and removes only its own fixtures.

English control labels come from the local Fluent resource. All controls are
restricted to the owned GUI PID. Menu actions must uniquely appear with a new
runtime identity after opening that menu; persistent toolbar actions are excluded.
egui exposes both as ordinary buttons, so a menu-role assumption is insufficient.
Ambiguity reports bounded names, control types, runtime IDs and owned ancestors.
Unsupported, missing or ambiguous accessibility patterns fail. There is no
mouse/keyboard fallback. Unexpected startup recovery or
other modals are not dismissed. A missing native title observation is a limitation,
not permission to infer saved state from an unrelated control.

## Supervision and restoration

`accept-e8.ps1` validates the real profile and calls the shared `session.ps1` helper.
Only this parent backs up, mutates and restores settings. It exclusively creates a
token-owned stage and verified original-byte backup, temporarily selects English
and makes the drawer visible. Project edits stay in the generated project.

The unchanged `../portable_acceptance/owned_process.cs` helper launches the worker
suspended, assigns it to a fresh kill-on-close Job, then resumes it. The worker
starts the GUI without breakaway. Before any UIA operation it publishes a bounded,
atomically renamed token/worker-PID/GUI-PID record and waits for an ACK. The parent
checks both PIDs with `ContainsProcess` on the exact supervising Job, including an
exact match to its worker ID, before atomically publishing that ACK. Membership in
some other Job is insufficient. Between two membership checks the parent retains
the child's actual process handle. An empty Job count alone cannot permit output
reads or restoration: that handle must also report exit, within the existing
five-second drain and total execution limits. An unknown exit query fails closed.
Once exit proof is immutable, parent-owned output, Job, worker and GUI handles are
closed before logs are read. Missing or mismatched ownership blocks restoration
even after the known Job drains, and retains the backup. No nested Job,
process-name kill or foreign window operation is used. The worker owns no settings
restoration, so a blocked UIA call cannot prevent the healthy parent from restoring.

The native total worker/GUI/output-read deadline is fixed at 60 seconds, followed
by at most five seconds to prove worker exit and zero active processes. On failure,
only the owned Job is terminated. Restoration happens only after confirmed drain;
forced termination remains a failed acceptance run. Combined worker and GUI logs
are limited to 4 MiB by polling, not by an instantaneous filesystem write cap.

Unknown drain, failed restoration or a newly appearing foreign editor retains the
verified backup and stage, reports failure, and makes no restoration/cleanup claim.
A supervisor crash itself is outside this guarantee; the on-disk backup remains
the recovery source. Cleanup checks the exact stage parent/name/token and refuses
links or excessive file counts before literal deletion. Ordinary native/runtime
caches outside the explicit settings file are not claimed to remain unchanged.

Settings restoration and stage cleanup have separate results. After confirmed
process exit and handle closure, settings are restored even if an unrelated reader
still locks a log. Exclusive opens must then prove the four owned logs (and any
diagnostic logs) available within the **remaining existing five-second teardown
budget**. A failed probe or late sharing error retains the entire stage, including
`.owner` and the original backup; recursive cleanup does not start. A final
immediate probe runs before cleanup. This is an observed readiness check, not a
claim that unrelated software can never open a file afterward.

The first sharing failure for each owned log launches a read-only Restart Manager
query in a separate hidden private Job after the GUI Job has closed. It registers
only that exact owned log and reports bounded PID/start-time/name data. It exposes
no shutdown/restart or foreign-process control API. Query and helper teardown share
the remaining teardown time; timeout reports unavailable diagnostics and cannot
extend the UI budget. An unconfirmed diagnostic-child drain also forbids cleanup.

The worker explicitly uses UTF-8 console output so redirected PS5/PS7 evidence
preserves title punctuation. Scalar logs under `target/phase11-e8-native-GUID.log` include binary SHA256, title
observations, settings SHA256 and restoration outcome. No screen images are made.
This checks visible saved-state round trips, not drag input, sound, languages other
than English, native macOS/Linux or clean-machine dependency completeness.

## Verified results — 2026-10-31

The old package fails the intended E8 baseline in
`target/phase11-e8-quiescent-old-red.log`: Undo visibly removes the camera, then
the saved project fails to regain its exact clean title. Original settings were
verified byte-identical and no fixture stage remained. This run observed a
temporary `worker.stdout` lock; Restart Manager returned zero lockers, then the
resource probe and cleanup completed within the unchanged budget. That snapshot
does not identify the lock's cause.

The fresh package passes the complete native sequence in
`target/phase11-e8-quiescent-fixed-green.log`: edit/Undo/Redo, Save/Undo/Redo,
unchanged saved-file assertions, normal File/Exit code zero, proven process drain,
exact settings restoration and private-stage cleanup. Its GUI SHA256 is
`217D2DB89639082811F2D6B744FA2DC2048796357DA3A77E67F64B596050ABBC`.
The restored settings SHA256 is
`840D7B766DB74423F487AE359660FC2ACFB3AED19BB444DF5F37B411E5A96C7A`.
This is native E8 acceptance for that binary. The separate current Rust workspace
gate passes 1670 tests, 0 failed, 22 ignored in
`target/phase12-startup-recovery-reviewed-workspace.log`; fmt, Clippy and
license/source/ban checks also pass. That source includes the later R9 correction
which this package does not contain.

## Synthetic supervisor controls

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/native_history_acceptance/fault-controls.ps1 -RepositoryRoot "D:/repo"
pwsh -NoProfile -File tools/native_history_acceptance/fault-controls.ps1 -RepositoryRoot "D:/repo"
```

These invoke the same `Invoke-E8Session` helper with owned temporary binary settings
fixtures and real private-Job child processes. They never call the native entry or
access real AppData. Only the private helper accepts shorter deadlines/fault seams;
the native entry exposes no testing mode, profile bypass or timeout override.

1. Good: child edits the fixture and emits the exact marker; verify drain before
   byte-identical restoration.
2. BadMarker: malformed proof fails acceptance, but the fixture is restored.
3. Hang: a real descendant holds an exclusive fixture lock; at eight seconds the
   Job is terminated, drained within two seconds, then the fixture is restored.
4. UnknownDrain: a real process wrapper fails a status query after exit. The helper
   retains the backup and refuses restoration. The control independently proves
   real drain before recovering its own fixture.
5. RestoreDenied: a parent-held file lock causes the actual restore write to fail
   with Windows sharing violation 32. The helper retains the backup and unconfirmed
   flag; the control releases its own lock before recovering its own fixture.

Every case checks exact original/sentinel bytes, backup contents, actual process
drain and owned cleanup. Failed controls retain their stage for diagnosis. All five
reviewed controls passed under Windows PowerShell 5.1 and PowerShell 7.6.5 in
`target/phase11-e8-controls-ps5.log` and `target/phase11-e8-controls-ps7.log` before
installation here. The installed scripts additionally derive identity from
`ct-brand`. Installed-path controls also pass in
`target/phase11-e8-installed-controls-ps{5,7}.log`; the PS7 run includes preservation
of bounded worker diagnostics on failure after confirmed drain/restoration.
After exact-Job and retained-handle changes, all five pass again under both hosts
in `target/phase11-e8-reviewed-faults-ps{5,7}.log`.

Pure `selection-controls.ps1` controls exercise the exact exit-guard and runtime-ID
selection helpers without process enumeration, UIA calls, settings or app launch:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/native_history_acceptance/selection-controls.ps1
pwsh -NoProfile -File tools/native_history_acceptance/selection-controls.ps1
```

The pure selection controls pass under both hosts in
`target/phase11-e8-reviewed-selection-ps{5,7}.log` (earlier passes are retained in
`phase11-e8-selection-ps{5,7}.log`).
The first old-package native attempt reached clean/dirty camera titles but failed
on three Undo activations, so it is not an E8 regression result. A subsequent
foreign-process restoration refusal left the backup intact; root then independently
confirmed no editor remained, restored exact original settings and removed the
owned stage. The transient process state is not established. Fresh-package native
saved-history acceptance subsequently passed as recorded above; these initial
failures remain historical tooling evidence.

`ownership-controls.ps1 -RepositoryRoot <absolute repo>` additionally exercises the
same ownership poll and supervisor with real hidden synthetic descendants. It
checks a valid exact-Job handshake, a reported outsider PID that must receive no
ACK, and a missing record. The latter two must retain the original backup and
refuse settings restoration despite the known Job draining. Controls independently
prove their actual child tree drained before recovering only their own temporary
settings. The outsider is only checked for membership, never stopped or modified.
All three pass under both hosts in
`target/phase11-e8-reviewed-ownership-ps{5,7}.log`; the initial runs are retained in
`phase11-e8-ownership-ps{5,7}.log`.

`exit-controls.ps1 -RepositoryRoot <absolute repo>` uses a fault proxy reporting an
exited worker and empty Job while a real private child still holds the settings
fixture. The shared supervisor must wait for the retained handle before restoring;
a failing handle query must retain the backup. The outer control keeps real Job
ownership for bounded cleanup, so an erroneous early proxy disposal cannot hide
the defect by killing the child first. Both pass under both hosts in
`target/phase11-e8-retained-exit-ps{5,7}.log`.
They test this additional ordering guarantee, not the cause of an earlier native
sharing violation. The second old-package run reached Undo but failed output/cleanup
file access; root separately verified/restored the profile and removed its known
remaining private files. The third worker trace, `target/phase11-e8-confirmed-worker.log`,
then proves Undo disabled the camera before the old package failed the clean-title
assertion. That is the saved-state baseline; its supervisor's separate sharing
failure remains in `phase11-e8-old-package-confirmed-red.log`.

`resource-controls.ps1 -RepositoryRoot <absolute repo>` uses the actual session,
resource and cleanup helpers with generated settings and real parent-held file
locks. It checks handle-release-before-read ordering, exact settings restoration
despite a persistent log locker, and refusal of cleanup before `.owner` or backup
can be deleted. A third case requires the real bounded Restart Manager helper to
identify the control's own PID for its locked log. The first Windows PowerShell run
passes all three, including actual locker PID identification, in
`target/phase11-e8-quiescence-powershell-resource-controls.log`.

The complete post-quiescence matrix now passes under Windows PowerShell 5.1 and
PowerShell 7.6.5: resource (three cases), fault (five), selection, ownership (three)
and retained-exit (two) controls. The ten current logs are
`target/phase11-e8-quiescence-{powershell,pwsh}-{resource,fault,selection,ownership,exit}-controls.log`.
These reruns cover the final shared-session lifecycle and replace earlier control
passes as the current tooling acceptance evidence.

The repeated native sharing failure has no established cause. In particular,
[Windows process-termination documentation](https://learn.microsoft.com/en-us/windows/win32/procthread/terminating-a-process)
states that process resources/handles close on termination; retaining a process
object alone is not evidence that its former file handles stay open. Current
changes separate and observe process, profile and filesystem completion rather
than attributing the lock to an unproven mechanism.

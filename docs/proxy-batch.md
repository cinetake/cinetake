# Explicit preview proxy batches (E19)

The Media drawer and command palette offer **Generate proxy batch…**, independent
of the selected media tile. Open the picker, explicitly include analyzed videos,
choose 360p, 720p (the default) or 1080p, and choose **Start proxy batch**. Each
opening starts with an empty selection. Closing or cancelling this draft starts
no work and makes no project/history edit.

The picker lists root-project media in virtualized rows and identifies namesakes
with a distinguishing path and visible media number. Removed or changed selected
entries remain visible for explicit deselection. An unrelated timeline/style edit
does not change source ownership. New imports are unchecked and cannot enter a
batch after Start. Individual Generate/use/original/remove controls retain their
existing selected-media behavior; the batch has separate global command IDs
`media.proxy.batch` and `media.proxy.batch-cancel`.

At most 128 selected entries are admitted, counting aliases before grouping. The
manager refuses empty, duplicate-ID, mixed-document, over-limit or non-video
submissions atomically, without starting a prefix. This is a finite-operation
policy, not a guarantee about metadata bytes, memory, throughput or completion time.

Exact path and complete interpretation metadata coalesce selected aliases into
one source operation. Both selected-entry and source counts remain visible. The
existing alias adoption rule also allows current unselected aliases to share a
completed representation; they do not become additional selected inputs or owners
of queued work. No canonical-path, symlink or content deduplication is introduced.

## Runtime ownership

The manager captures the document instance, cache owner/epoch, profile and selected
Requests. Only ordinary application polling advances the finite queue, including
when the picker/report/drawer is hidden. One native job remains owned until its
thread has finished and been joined. Public busy covers pending batch work and
cancellation; internal dispatch checks the actual native slot independently.

Every source group needs an eligible originally selected Request at dispatch.
Document, media generation, project membership, exact path, metadata and captured
refresh-ticket validity are checked. Current captured Some tickets take priority
over None. If a group originally contained Some authority and none of those
captured owners remains eligible, the group is skipped instead of falling back to
None or borrowing a new/unselected ticket. No automatic Reload or whole-job retry
is added. Lower-cache revision, canonical-source, cancellation and publication
checks remain authoritative.

An active owner is never rebound to another alias. Observed invalidation is
latched through retirement, even if Undo later restores a matching model. A source
change skips its group while other accepted sources can continue. Document or
cache-owner/epoch changes stop the complete batch before the running-worker early
return. Numerical epochs alone do not identify unrelated cache instances.

Success or partial success advances the queue. File-local Generation/Storage
failure records the failure and advances once. Busy, Budget, Disabled and worker
failure stop remaining work without automatic retry. A synchronous native-thread
launch failure is also a worker failure; file-local worker Storage results still
advance once. A due cleanup operation
waits behind the finite accepted batch and resumes afterwards; an already running
cleanup blocks batch admission. Ordinary library/cache-maintenance workers retain
their existing independent lifetimes.

## Progress, cancellation and preserved originals

A nonmodal report shows source work, stream/frame progress and terminal outcomes.
It initially opens near the upper-right viewport edge and can be moved or hidden.
**Hide proxy batch** and the window close button hide the report without cancelling.
**Show proxy batch** reopens it. A terminal report remains until dismissed or
replaced by a new batch.

**Cancel proxy batch** stops pending dispatch immediately and signals the existing
worker. It remains reachable without selecting a tile. The per-media Cancel
command is unavailable during a batch so its scope is unambiguous. Cancellation
retains native ownership until retirement; it does not guarantee a fixed native
cancellation latency. A working cancelled row becomes cancelled after retirement,
while pending rows become Not started immediately.

Earlier successful proxies remain usable. Cancelled or failed replacements retain
valid previous Ready descriptors/profiles and leases; changed-source/document/cache
ownership still invalidates stale representations. Already published cache output
uses the ordinary cache lifecycle, so cancellation is not an all-or-nothing disk
transaction. Original media bytes, project content/history, audio clocks and
original-only export paths are unchanged by successful proxy generation.

There is no saved queue, new project/settings field, schema reservation,
dependency, new proxy format or automatic enrollment. The existing profile format
and lease rules are documented in [proxy resolutions](proxy-resolutions.md).

## Acceptance boundaries

The original-API visible-flow baseline reached the missing global launcher at
runtime after generated-media setup. Two separate original-API ticket/alias
diagnostics passed; these establish safe stale-ticket refusal and refresh-authority
distinctions, not a wrong-picture or unsafe-publication defect.

Generated Manager tests exercise exact 127/128/129 admission, aliases, captured
authority, cache changes, cancellation/retirement, old Ready retention, file-local
continuation, external Busy/Budget stopping and real deferred cleanup. Actual
global command dispatch is checked with no selected tile. Headless GPU workflows
exercise explicit selection, palette dispatch, profiles and both real players
with original-only frame/video/GIF exports. Existing engine controls cover original
PCM, source clocks and fallback. EN/DE/RU picker/report screenshots and all 14 locale
keys accompany the UI work.

These fixtures do not establish native-window, physical-device, long/network-file,
performance, macOS/Linux or arbitrary metadata-size acceptance.

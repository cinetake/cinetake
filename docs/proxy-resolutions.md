# Additional preview proxy resolutions (E19)

This slice adds explicit 360p and 1080p generation alongside the existing 720p
default. Its contract comes from SPEC E19 and the local proxy implementation.
It introduces no project schema, settings field, dependency or source-refresh
operation. Frame rates, source PTS, audio playback and export readers retain
their existing semantics. A profile name describes its maximum landscape box;
aspect ratio is preserved and a smaller source is never enlarged.

| Profile | Maximum box | Cache ID | Opaque index | Alpha index |
| --- | --- | --- | --- | --- |
| 360p | 640 × 360 | 2 | CTPXIDX3 | CTPXIDX4 |
| 720p (default) | 1280 × 720 | 1 | CTPXIDX1 | CTPXIDX2 |
| 1080p | 1920 × 1080 | 3 | CTPXIDX5 | CTPXIDX6 |

The closed mappings preserve the old 48-byte index header, count limits and
literal V1/V2 bytes. Owner, requested profile and index must agree before native
open. Older applications do not recognize the new owners and are not promised
cache reuse. Unknown owners remain untouched, are not adopted, and do not count
towards the logical budget for recognized owned cache objects. That budget is
not a physical quota for arbitrary files in the cache directory.

Each profile has an immutable bundle and a reader lease. Generation keeps the
old ready descriptor until successful publication. Then exact-path aliases
switch together. Cancellation/failure retains the old descriptor and profile;
the UI still identifies that retained representation. Removal retires all known
profiles under the original cache epoch and reclaims each after its last lease.

The existing generation command retains its stable ID and gains a 720p label.
Two additional commands are exposed through the media panel/context menu and
command palette, targeting the selected media-bin item. All 14 translations include
the profile actions and current-profile label.

## Validation

The initial literal-format baseline failed at runtime for both new formats while
the old 720p byte round-trip control passed. Generated media tests independently
check literal dimensions/magic, opaque and late-alpha storage, premultiplication,
original PTS versus the private ordinal clock, odd VFR sources without upscaling,
raw-opacity rejection, terminal failure latching, cancellation and no-clobber.

Cache tests use equal-sized small sources so wrong profile acceptance cannot hide
behind dimensions. They check persisted and generated reuse, owner/index/request
disagreement before native open, exact recognized-byte admission, independent
reader leases across removal, and preserved unknown-profile bytes. Manager tests
cover alias replacement, unchanged library generation, cancellation and a real
source-open failure while retaining the previous ready descriptor.

The existing app scenarios now switch all profiles in both real players. The
alpha scenario keeps a separately decoded frozen patch active throughout and
checks its pixels, original time, pause state, source bytes, model and Undo.
The opaque scenario compares original frame, decoded lossless video and GIF
exports with every profile active. EN/DE/RU screenshots remain part of the
existing scenarios, with extra profile screenshots for the alpha flow.
The real MediaPlayer additionally switches profiles while playing and paused
against manual audio output: exact non-period-aligned PCM slices, sample-derived
position, buffer readiness and the device-clear counter remain unchanged by the
representation switch. The existing 720p PCM control remains intact.

These checks do not establish a new performance benchmark or native-window, long-file,
network-storage or cross-platform acceptance.

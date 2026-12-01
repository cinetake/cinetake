# Screenshot tutorials on Windows

Open **File → Create screenshot tutorial** or find the same command in the
palette. Add explicit PNG, JPEG or BMP screenshots. Review the picker order,
move, duplicate or remove steps, and set each duration. A label, focus rectangle and timed
click mark are optional. Positions are fractions of the fitted image. A
dissolve uses the timeline's normal transition fitting and leaves the total
duration unchanged.

Select a reviewed step and choose **Duplicate step** to put an exact copy just
after it and select the copy. Its preview starts at that new step. Duration,
label, focus, click and requested dissolve are copied without normalization or
renaming; editing the copy does not edit the original. Both share the immutable
loaded image, and insertion uses one media reference with independently editable
clips/annotations. Copies count toward32 steps. Busy, stale and full reviews
cannot duplicate. This edits only the temporary review until **Insert tutorial**.

JPEG screenshots retain all eight standard primary-image EXIF orientations,
including reflections. Review, inserted clips, saved projects and project
packages use the same orientation without rewriting the original image.
Malformed orientation fields are refused. Rotation stays in media metadata;
reflection uses the inserted clip's editable perspective corners. Duplicating
that clip preserves the reflection. Creating a fresh clip from its media-bin
entry retains only the rotation, so reuse the inserted clip when a reflection
is needed. Focus rectangles and click marks use the final displayed coordinates.

The isolated preview shows the tutorial on the current composition's canvas
and applies its camera at the captured insertion time plus the preview offset.
The slider stays relative to the tutorial, and existing layers remain outside
the preview. **Insert tutorial** uses the playhead position captured when the
review opened.
It puts screenshot, focus, click and label clips on new nonmagnetic tracks
above existing content. One Undo removes the whole insertion and its new media
entries. After inserting, edit the result with the normal timeline and
Properties controls. Save/reopen and project packaging use the normal media
and clip model.

The review admits up to 32 steps, each 100 ms to 60 seconds. Input files must
be local supported still images up to 32 MiB, 8,192 pixels per edge and
32 million pixels. Animated images and percent signs in file paths are
refused. The preview uses bounded thumbnails. Closing the review cancels
adoption while any active native read retires. Original images stay external
until packed. The review itself is temporary.

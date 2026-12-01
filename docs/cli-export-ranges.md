# Command-line export ranges

### CLI export range

`--start-ticks N --end-ticks N` selects an explicit half-open timeline range using exact integer ticks (705600000 ticks/second). Both flags are required together, each may occur only once, and values must be canonical nonnegative i64 decimal strings: `0` or digits without a leading zero/sign/space/decimal/exponent. Require `start < end <= project timeline content end`; the CLI refuses an outside range before job construction/render/publication. No flags retain the existing full-project default. Frame/sample scheduling and HTML/SCORM metadata rebasing continue through the existing shared delivery implementation.

```powershell
cinetake-cli export lesson.ctproj excerpt.mp4 --software --start-ticks 352800000 --end-ticks 2469600000
cinetake-cli export lesson.ctproj excerpt.zip --delivery html --software --start-ticks 352800000 --end-ticks 2469600000
cinetake-cli export lesson.ctproj preview.zip --delivery scorm12 --software --start-ticks 352800000 --end-ticks 2469600000
```

These examples request0.5..3.5seconds and require at least3.5seconds of project content. Existing delivery/container/caption/training/SCORM Preview/no-clobber restrictions remain. No new GUI, LMS or encoded-quality claim.

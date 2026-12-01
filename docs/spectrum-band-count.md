# U7 — spectrum band count

This slice adds 8, 16 or 32 displayed frequency bands per stereo channel to the
existing audio-spectrum annotation. Choose **Spectrum bands** in the selected
annotation's properties or use the corresponding command-palette entry. Each
choice is one Undo step; selecting the current value does not change history.
The same command guards selected kind, local track locks and locked ancestors.

The existing 32-band source analysis, frequency boundaries, source bindings,
sidechains, timing and audio output are unchanged. For 16 or 8 displayed bands,
each bar takes the maximum normalized height from two or four adjacent source
bands respectively. This is a visual peak grouping, not an energy average or a
new FFT resolution. The existing rasterizer and annotation cache supply preview
and visual exports. Style changes retain compatible audio analysis while the
new annotation fingerprint invalidates the displayed raster.

The default is 32. Its new field is omitted, retaining existing annotation JSON
and minimal project versions. Numeric `spectrum_bands: 8` or `16` requires schema
18, recursively including hidden groups. Other values are rejected; a nondefault
setting on a nonspectrum annotation is invalid. Returning to 32 removes the
field and the additional version requirement. Favorites and clipboard content
carry the visual setting; local audio sources retain their existing remapping.

## Limits

There is no new browser, audible playback, native window/accessibility, device,
RSS/latency, native-speaker or macOS/Linux acceptance claim. Temporal smoothing,
extra styles and configurable analysis boundaries remain outside this slice.
Current generated test TempDirs clean up on panic; a future evidence-retention
helper is only an unexecuted target proposal. Historical HTML pixel and
incremental-linker observations remain undiagnosed and unchanged.

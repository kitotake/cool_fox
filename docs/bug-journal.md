# GPU residency bug journal

> Historical engineering notes from local experiments. They describe the
> investigations and fixes reported at the time, not guaranteed behavior of
> the current checkout. No title files, captures, machine paths, or build
> hashes are included. Re-run the listed checks before relying on any result.

## 2026-11-25

### Resource lifetime and staging

- Deferred descriptor-table scans now retain the host heap that owns their
  ranges and verify the buffer identity before processing them. Periodic
  maintenance can drain expired pieces and trim fully free texture and upload
  blocks.
- Automatic speculative staging is capped under memory pressure; required
  material bakes keep their separate budget, and explicit overrides take
  precedence. Maintenance releases eligible spare staging blocks.
- Failed block creation backs off briefly while existing blocks remain
  reusable. Upload allocation failures interrupt the texture sweep so work can
  be retried; ordinary prefetch is deferred at low commit headroom.
- A later change separated mild from critical memory pressure so ordinary
  prefetch can continue under mild pressure. Treat this as a tuning decision,
  not a measured improvement for other hardware.

### Rendering and descriptor issues

- One alias-propagation/lookahead experiment was reverted after it caused
  incomplete bake passes and a visible rendering regression.
- Historical NVIDIA runs reported dynamic descriptor-pool exhaustion and
  dropped draws. The proposed correction releases completed tables after GPU
  work finishes and retries a deferred settle operation. Validate this under
  load before changing its timing or limits.
- A shader translation issue involved lane guards at control-flow joins. The
  report described a correction to resource-use tracking; broad Wave32
  translation remained disabled because of a separate timeout risk.
- Typed integer lowering was narrowed after applying it to unrelated
  operations caused a rendering regression. Keep format-specific shader
  changes isolated and compare output before widening their scope.

### Validation limits

- The historical performance comparisons used different run lengths and did
  not establish a controlled A/B result. A reported low-memory session also
  ended in allocation failures; later retests did not reproduce those failures
  but still observed descriptor pressure.
- Window capture was required because the earlier capture method returned
  blank surfaces. Present timing data was incomplete, and shader/pipeline
  coverage was not exhaustive.
- Historical unit and device-test passes are not evidence that the current
  branch builds, that all pipelines translate, or that performance improves
  on the GTX 1660 Super. Use repeatable cold and warm scenarios and preserve a
  baseline for every change.

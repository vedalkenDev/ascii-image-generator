# Build storage

After every completed build task, remove disposable build targets, temporary
distributions, and scratch build copies created by that task. Check for active
processes and shared users before removal; never delete an active or uncertain
cache. Keep the reusable native cache at
`/Volumes/LUQMAAN/projects/ascii-image-generator/target`.

Use the external native cache when available. Keep any internal WebAssembly
build cache bounded, reuse it within the task, then remove it after verification.
Do not create a replacement internal cache silently when the drive is absent.
Check free internal disk space before builds and after cleanup, and report it.

Preserve source files, user downloads, validation reports and evidence, and
unrelated caches. Do not clear global Cargo or application caches as part of
routine cleanup. If a task fails or is interrupted, clean up its disposable
build outputs when safe before handing back.

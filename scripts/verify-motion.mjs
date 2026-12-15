// Run after studio-smoke.cjs with the same output directory.
import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { strict as assert } from "node:assert";

const directory = process.argv[2];
if (!directory) throw new Error("Usage: node scripts/verify-motion.mjs <studio-smoke-output>");

for (const extension of ["gif", "webm", "mp4"]) {
  const fps = extension === "gif" ? 10 : 24;
  const file = join(directory, "clip." + extension);
  const { frames, format, streams: [video] } = JSON.parse(execFileSync("ffprobe", [
    "-v", "error", "-select_streams", "v:0", "-show_entries",
    "frame=best_effort_timestamp_time:stream=width,height:format=duration",
    "-of", "json", file
  ], { encoding: "utf8" }));
  try {
    assert.equal(Math.max(video.width, video.height), 1920, "long edge in pixels");
    assert.equal(frames.length, 3 * fps, "decoded frame count");
    for (const [index, frame] of frames.entries()) {
      const timestamp = Number(frame.best_effort_timestamp_time);
      // WebM stores whole milliseconds. ffprobe reports six decimal places.
      const tolerance = extension === "webm" ? 0.001 : 0.000001;
      assert(Math.abs(timestamp - index / fps) < tolerance, "timestamp at frame " + index + " was " + timestamp);
    }
    assert.equal(Number(format.duration), 3, "duration in seconds");
    console.log(extension, video.width, video.height, frames.length, "frames at", fps, "fps, 3 seconds");
  } catch (error) {
    console.error(extension, error.message);
    process.exitCode = 1;
  }
}

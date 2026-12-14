// Run after studio-smoke.cjs with the same output directory.
import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { strict as assert } from "node:assert";

const directory = process.argv[2];
if (!directory) throw new Error("Usage: node scripts/verify-motion.mjs <studio-smoke-output>");

for (const extension of ["gif", "webm", "mp4"]) {
  const file = join(directory, "clip." + extension);
  const { frames, format, streams: [video] } = JSON.parse(execFileSync("ffprobe", [
    "-v", "error", "-select_streams", "v:0", "-show_entries",
    "frame=best_effort_timestamp_time:stream=width,height:format=duration",
    "-of", "json", file
  ], { encoding: "utf8" }));
  try {
    assert.equal(Math.max(video.width, video.height), 1920, "long edge in pixels");
    assert.equal(frames.length, 30, "decoded frame count");
    for (const [index, frame] of frames.entries()) {
      assert.equal(Number(frame.best_effort_timestamp_time), index / 10, "timestamp at frame " + index);
    }
    assert.equal(Number(format.duration), 3, "duration in seconds");
    console.log(extension, video.width, video.height, "30 frames at 100 ms intervals, 3 seconds");
  } catch (error) {
    console.error(extension, error.message);
    process.exitCode = 1;
  }
}

# Final editor pass

The local release uses the existing export encoder on the current grid. Closing the file preview releases its URL immediately unless a download was requested. In that case the browser has 60 seconds to pick it up. Text previews show up to 16 KiB. The main download button still works directly.

Run `node scripts/finish-smoke.cjs DIST SHOTS chromium` or replace chromium with webkit. Supply Playwright Core on NODE_PATH, the Chrome executable in CHROME, and a writable screenshot directory. Set THROTTLE=1 for the Chrome CPU simulation. The script intercepts local assets and uses a fresh profile.

The clock starts on the loaded editor before sample.png enters the file input. It includes choosing Stipple, choosing 1600 px, encoding the PNG, opening and capturing the preview, downloading it, and checking its dimensions and byte count. The subsequent direct download matched byte for byte. The PNG checks use 500 columns. Chrome also opened previews for the six other formats at 96 columns. The test simulates a decoder failure and closes the preview immediately after requesting a download, then compares the downloaded file with the first PNG. These are single automated runs per configuration on one Mac. They exclude startup and human decision time. A CPU throttle does not simulate a full mobile device.

[Opening artwork](webkit-start.png) · [File preview](chromium-proof.png) · [Narrow export menu](webkit-small.png) · [Test output](checks.txt)

Safari WebDriver reported that remote automation was off. Firefox Nightly could not find its temporary profile and Zen stalled at its updater. Neither those browsers nor a physical phone or camera were verified. WebKit was tested separately. No first-time user study was run.

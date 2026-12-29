<p align="center"><img src="Visual/iflow-app-icon-black.svg" width="84" alt="iFlow"></p>

# iFlow

**Import iPhone and iPad footage to Windows. Resume interrupted copies and check the files against the device.**

iFlow is an early Windows x64 desktop build. It reads shared app documents and device media through Apple Mobile Device Support. The Rust worker reads source data and rclone verifies saved bytes. The desktop has light and dark themes, a queue with pause and stop controls, and an exportable diagnostic log.

<picture><source media="(prefers-color-scheme: dark)" srcset="Visual/dark.png"><img alt="iFlow transfer library on Windows" src="Visual/light.png"></picture>

## Quick start

1. Install [Apple Devices](https://apps.microsoft.com/detail/9np83lwlpz9k) and apply applicable Apple USB updates in Windows Update. The engine requires the 64-bit Apple Mobile Device Support libraries under Common Files and a running Apple Mobile Device Service. Connect one unlocked device and complete pairing in Apple Devices.
2. Install rclone with `winget install --id Rclone.Rclone -e` if it is not included beside the executable. Install the [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/) if needed.
3. Launch **iFlow.exe** from the extracted desktop folder. Keep the engine and DLLs together.
4. Choose **New transfer**, pick a source, and scan. Blackmagic Camera opens its shared Media folder. For another file-sharing app, enter its bundle ID and the shared folder path.
5. Select the files and a local destination, then start the transfer. Closing the window during an import minimizes it. Reopening after an interruption loads the saved job.
6. Review the JSON report in the destination. Check empty files and keep the originals until you have a second backup.

## What gets verified

- The source provides its AFC SHA-1 file checksum. rclone reads the destination back and compares it before the temporary file gets its final name. This catches accidental corruption. It is not a proof of authenticity.
- Existing files must match the source. Conflicting files remain untouched. Two files with the same checksum can use a verified local copy to save USB bandwidth. Turn off the single-copy option to keep both destination names.
- **Save one copy of matching files in the same folder** lets the queue reuse a verified nonempty sibling with matching content. The report maps each omitted filename to its retained path. Existing files are left untouched. This setting starts enabled for new desktop imports. On resume the engine rechecks existing files first, rebuilds its index by folder, size and digest, and verifies a retained file before skipping a duplicate. Different subfolders keep separate copies.
- After repeated interruptions on a file of at least 512 MiB, iFlow requests checksums in 128 MiB sections and saves the completed ranges under the job ID. In that mode the Rust worker compares each section during local readback and records the whole-file SHA-1. Unsupported devices can fall back to a whole-file request.
- iFlow stores partial files beside their destination. Progress survives disconnects and is tied to the device and source metadata. An interrupted or damaged partial must still pass the final checksum.
- The queue waits for a stable USB listing and backs off on Apple errors. It never accepts a Trust prompt for you. A missing device can leave the queue waiting until it reconnects or you press Stop.
- **Help & support → Diagnostics → Export to .md** saves recent events locally. Review logs before sharing. Job state and per-file receipts are in `%LOCALAPPDATA%\iFlow`.

See the [troubleshooting guide](TROUBLESHOOTING.md) for pairing loops, driver failures, incomplete clips and recovery.

## Compatibility

This release imports to Windows from the media and file-sharing paths exposed by a paired iOS or iPadOS device. The device and app determine which folders are available. Private apps, protected libraries, cloud-only originals, backups, Apple Watch and Macs are outside this build. Hardware testing so far covers one iPhone. USB link speed is a ceiling. Device reads, reconnects, disk writes and verification all affect delivery time.

## Build and test

Use Windows x64 with Rust stable, a working Windows linker, .NET Framework 4.8, Windows PowerShell 5.1 and Node.js for the JavaScript check.

```powershell
cargo test --release --locked
node --check src/app.js
.\build.ps1
.\Desktop\iFlow.exe
```

The build pins and checks the WebView2 SDK package and uses the supplied SVG for the executable icon. The desktop uses locally installed Switzer with a Segoe UI fallback. Builds are unsigned unless you sign them with your own trusted certificate. Apple's binaries are loaded from the system and are not redistributed.

## Architecture

| Component | Purpose |
| --- | --- |
| [Desktop.cs](Desktop.cs) | Windows window, native folder and save dialogs, WebView2 host |
| [src/ui.rs](src/ui.rs) | Token-protected loopback API, queue, recovery and local report |
| [src/usb.rs](src/usb.rs) | Apple service connection and AFC packets |
| [src/main.rs](src/main.rs) | Discovery, pipelined reads, seek, checksum and file handling |
| [src/ranges.rs](src/ranges.rs) | Checkpointed source checksums and local range verification |
| [src/app.js](src/app.js) | Transfer selection, activity, device detail and diagnostics |

The USB bridge uses version-sensitive Apple interfaces. Validate each new driver and OS combination with a small known file before relying on it for a shoot.

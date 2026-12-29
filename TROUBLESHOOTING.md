# iFlow transfer troubleshooting

**Keep the originals until you have reconciled the entire shoot, checked playback and made an independent backup.** A completed progress bar for one clip only describes that clip. A zero-byte file can pass an integrity check and still contain no footage.

Use this guide for Windows imports from a trusted iPhone or iPad. iFlow reads media and app documents exposed over USB. It cannot grant access to private app data, approve Trust prompts, download arbitrary cloud originals or repair a damaged recording.

## At the end of a shoot

1. Stop recording and wait for the camera app to finish saving. Confirm that the last take plays on the device. Keep the PC awake, connected to power and on a stable destination volume.
2. Connect one device. Choose the app and folder containing the originals. Blackmagic Camera commonly exposes **App files → /Documents/Media**. The Camera Roll may contain a different selection. Preserve the relative paths of originals, proxies and sidecars.
3. Scan and record the expected filenames, byte counts and number of files. Clear search filters and review all pages. A source folder can contain two different files with similar names or a suffix such as “2”. Include each intended version.
4. Choose a writable local folder with enough space for the remaining footage, temporary files and reports. Use NTFS or exFAT for large clips. FAT32 cannot store a single file of 4 GiB or larger.
5. Start one transfer. Avoid writing to the same filenames from Explorer, iMazing, another iFlow worker or a synchronization tool. Leave the app running during brief disconnects.
6. Reconcile the files against the **original selection**, including every subfolder. Review the verification report and empty files before clearing any card or phone. See [Verify a delivery](#verify-a-delivery).

## What the status means

| Status or symptom | What to do |
| --- | --- |
| Checking source | The device computes a checksum. A large recording can take time before any USB payload appears. |
| Copying | The speed describes the current copy attempt. A resumed transfer starts at its saved offset. |
| Verifying | The destination is being read back. Do not disconnect the drive, even at 100% copied. |
| Reconnecting | The queue waits for a stable USB listing and backs off after Apple session errors. Leave the job running during a brief outage. Check the connection and the diagnostics if the same failure repeats with no increase in saved bytes. |
| Paused | Resume when the device and destination are available. Pause can take time to appear during a reconnect delay. |
| Stopped | Use **Stop** to interrupt a running transfer while keeping partial files. Read the message and export diagnostics. Correct the cause before choosing **Retry**. **Dismiss** clears the saved job, so retain the original selection before using it. |
| Finished or completed with empty files | Check the report for the expected number of verified files. Review each zero-byte item separately. |
| Window disappears during transfer | Check the taskbar. Closing an active window can minimize it while the engine continues. Avoid starting another copy. |

### One problem file versus a stopped job

The queue can mark individual paths **Needs attention** and continue with the remaining selection. These cases include an existing destination conflict, a changed source, a failed checksum comparison, an unavailable source checksum and AFC error 8. At the end, unresolved items produce a **Stopped** status and a report listing both successes and failures. Review every issue before retrying. Re-scan if a source changed since selection.

A wrong device, permissions problem, full volume or unusable rclone can stop the job before the final report. Transport retries may continue while an Apple session remains unavailable. If a repeatable error prevents progress, use **Stop** rather than unplugging a drive.

## Connection and Trust alerts

A phone can appear in Windows while Apple's device service has no usable USB session. Explorer can also show photos when app file sharing is unavailable. Check these layers separately.

| Symptom | Diagnosis and recovery |
| --- | --- |
| No Apple device appears in Windows | Check Device Manager for Apple USB entries. Connect directly to the PC, remove hubs or adapters for a test, and compare ports with a known data cable. Change one variable at a time. Charging alone cannot confirm a data connection. |
| Apple USB entries repeatedly disappear | Pause the job. Observe Device Manager with the transfer apps closed or idle. If enumeration still cycles, investigate the USB controller, device, power, connector and driver. A cable or app alone cannot be identified as the cause from a disconnect message. |
| Windows lists the phone but iFlow cannot connect | Unlock it and check Apple Devices. In Services, check **Apple Mobile Device Service**. If stopped, start it. Restarting it interrupts Apple sessions, so first pause any copy, sync, restore or backup. Reconnect once and wait for a stable device. |
| Trust appears every few seconds | Pause repeated connection attempts, avoid automatic USB resets and close competing device managers. Accept Trust only on your own known PC and enter the passcode on the device. If the prompt repeats, check for device disappearance and driver failures at the same timestamps. Repeated approval cannot stabilize a failing USB link. |
| Persistent pairing failure on a stable link | Update Apple's Windows components and the device using supported Apple tools. Follow [Apple's Trust guidance](https://support.apple.com/en-us/109054) if pairing still fails. Resetting privacy settings affects other permissions and trusted computers. Avoid deleting pairing files or changing security settings as a first step. |
| Different device | Reconnect the same device used for the scan. Disconnect other Apple devices. For another phone, use a fresh selection and a separate folder. |
| Apple error 0xe8000084 or 0xe8000012 | These codes occurred during connection attempts. Record the precise code and time. Check unlock state, pairing and USB stability. The generic unlock message cannot identify the failing Apple call by itself. |
| USB read interrupted, USB send interrupted or short read | Preserve the partial file. Wait for reconnection and confirm progress continues from the saved offset. If the offset keeps resetting, check whether the source or destination changed. |
| Repeated failure at the same byte | Check the original's playback, available disk space and filesystem limits. Test a smaller clip and a different local destination. A reproducible failure on one take warrants preserving it for recovery. |

### Windows evidence to collect

The following read-only PowerShell checks do not start an iPhone pairing session. Compare results before and after the interruption. Some Windows installations require elevated access to read event logs.

~~~powershell
Get-Service -Name 'Apple Mobile Device Service' |
    Select-Object Status, StartType

Get-PnpDevice -PresentOnly |
    Where-Object { $_.InstanceId -like 'USB\VID_05AC*' } |
    Select-Object FriendlyName, Status, Problem

Get-CimInstance Win32_PnPSignedDriver |
    Where-Object { $_.DeviceName -like 'Apple Mobile Device USB*' } |
    Select-Object DeviceName, DriverVersion, IsSigned

Get-WinEvent -FilterHashtable @{
    LogName = 'System'
    ProviderName = 'Microsoft-Windows-DriverFrameworks-UserMode'
    StartTime = (Get-Date).AddHours(-2)
} -ErrorAction SilentlyContinue |
    Select-Object TimeCreated, Id, Message
~~~

In one field test, Windows reported a runtime failure in **AppleUsbFilter.dll** in event 10121. Nearby 10116 events described the iPhone and USB device going offline. A driver update from 538.0.0.0 to 552.0.0.0 requested a restart. Those versions describe one machine. Use the applicable signed update offered for yours. If Windows requests a restart, preserve progress, stop other work safely, restart the PC and recheck the active version. A successful installation alone does not demonstrate sustained stability.

For more help, see [Apple's Windows device recognition checklist](https://support.apple.com/en-us/108643). If multiple devices drop on the same host, collect controller and driver details. If one device drops on multiple hosts, include that comparison when contacting Apple.

## Missing files, conflicting names and destination problems

| Symptom | What to check |
| --- | --- |
| Only photos are visible | Look under the recording app's shared documents. Camera Roll access and app file sharing use different services. |
| App missing or File Sharing denied | Check that the app is installed and allows sharing. For custom apps verify the bundle ID and path. Export to a shared folder from the app if necessary. |
| Scan appears empty or incomplete | Check the selected source, search terms, filters and page count. Confirm the original exists locally on the phone and the app has finished writing. Try a narrower folder. A new scan is needed for clips added later. |
| Large scan hangs or fails | Split the job by folder or select smaller batches. The desktop worker allows up to one hour without a progress message during scans, source hashing and verification. Other phases have a three-minute inactivity limit. Save the timing in diagnostics. |
| Unsafe Windows name, invalid path or path too long | Use a shorter destination root. Check for reserved names, trailing spaces or periods, unsupported characters and two names differing only in case. Preserve the originals and export safely named copies where necessary. |
| Destination conflict or destination appeared during transfer | Keep both versions. Compare sizes and hashes. Use a fresh folder if they differ. Never overwrite an unknown existing take to clear the error. |
| Access denied, drive full or drive disconnected | Verify the drive letter, volume identity, free space, write permissions, quotas and filesystem. Check antivirus or controlled-folder alerts without disabling protection. Retry after fixing the cause. A mapped drive may vanish between logins. Prefer a local volume. |
| Source changed during transfer | Wait for recording, relinking, cloud download or editing to finish. Scan again. Keep the earlier partial until you have verified the intended take. |
| Source checksum unavailable or AFC error | Record the source type, folder and numeric error. The Apple File Conduit service may reject the operation. Try a locally stored file in an accessible shared folder. Do not count unsupported verification as success. |
| Install rclone or rclone verification failed | Run `rclone version` in PowerShell, check the installed executable location and reopen iFlow after installation. iFlow uses rclone to read the saved file and compute its checksum. A missing executable, locked file or read failure can block verification even after the bytes were copied. |
| Checksum mismatch | Preserve the original and the suspect copy. An existing final file that differs must be resolved separately. A failed partial may be quarantined and rebuilt. Recurring mismatches warrant checking the disk, connection and source stability. |
| Empty MOV or missing clip number | Check byte count and playback on the device. A zero-byte master and proxy were both observed on a source phone. Copying an empty file cannot recreate missing frames. Keep any alternate take, backup or camera recovery data. Clip numbers alone do not prove a missing import. |

## Resume and crash recovery

The desktop queue stores its pending job under `%LOCALAPPDATA%\iFlow\pending.json`. On relaunch it can revisit earlier files and verify them before resuming the interrupted item. A standalone command-line copy does not necessarily create a desktop job.

The desktop app appends individual outcomes to `%LOCALAPPDATA%\iFlow\receipts.jsonl`. Each line is a separate JSON object. The file can include earlier jobs, repeated verification attempts and failures. Never count its lines as a delivered file count. Use the job-specific report in the destination and reconcile it against the original selection.

- Leave `.iflow-*.part` beside its intended destination. The resume key depends on device identity, source path, size and modification time. Changing the source or destination can leave an older partial unused. Other utilities' temporary files are not interchangeable.
- A full-size partial may still need verification. Do not rename it to a finished clip. Keep any quarantined `.corrupt-*` files separate until a verified replacement exists.
- If the application exits, check for a still-running worker before starting another copy. Reopen iFlow with the same device and destination. If the queue is unavailable, scan the same source and select the intended files again. Existing final files must pass verification.
- If the app cannot start, confirm the desktop executable, engine, WebView2 libraries and loader are together. Check the WebView2 Runtime, Apple Mobile Device Support and that the Windows account can write its local app-data folder. A blank window or an unavailable engine warrants checking Windows Application events.
- If startup fails while restoring a job, close iFlow and preserve a private copy of the pending job and activity log. With no worker running, move the pending job aside to test a clean launch. Recreate the selection from the source. Never post raw job files publicly.

## Verify a delivery

The USB engine asks the device for a SHA-1 checksum and compares it with a local readback using rclone. Empty files use the known empty-file checksum. The SHA-256-looking temporary filename identifies resume metadata. The content checksum is the `sha1` value in the verification receipt.

1. Locate the completed desktop job's `iFlow-*.json` report in the destination. Match every expected relative path with a verified receipt. Check total bytes, empty files, existing files and all proxies. A missing report can also mean the destination could not save it or a different transfer tool was used.
2. Compare the local file size and checksum with the receipt. Replace both example paths below. The script reads only the report and the listed local files. It cannot discover source files omitted from the selection.
3. Check that representative originals open in the editing application and scrub the beginning, middle and end. Confirm audio, duration and the expected recording format. A matching checksum means the copied bytes agree with the source, including any source defects.
4. Keep a second verified copy on independent storage before deleting anything from the recording device.

~~~powershell
$root = 'D:\Shoot'
$report = Join-Path $root 'iFlow-example.json'
$receipts = Get-Content -LiteralPath $report -Raw | ConvertFrom-Json
foreach ($item in $receipts) {
    if ($item.phase -ne 'Verified') {
        [pscustomobject]@{ File = $item.name; Result = 'Needs attention' }
        continue
    }
    $file = Join-Path $root $item.name
    $state = 'Missing'
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        try {
            $length = (Get-Item -LiteralPath $file -ErrorAction Stop).Length
            $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA1 -ErrorAction Stop).Hash
            if ($length -ne $item.size -or $hash -ne $item.sha1) {
                $state = 'Mismatch'
            } elseif ($length -eq 0) {
                $state = 'Empty source — review'
            } else {
                $state = 'Matches receipt'
            }
        } catch {
            $state = 'Read error'
        }
    }
    [pscustomobject]@{ File = $item.name; Result = $state }
}
~~~

## When two names refer to the same footage

A retry does not increase the number of source files. Reconcile one receipt per full source path and job. With the optional single-copy setting, look up the relative path in the receipt’s `retained` field before reporting a file missing. This is a local reference within the delivery. Keep proxies and originals distinct, including empty placeholders. Existing duplicate files remain in place. If you clean up after the import, record the path mapping separately and keep the original receipt.

After two failed attempts, supported devices can verify a large file in 128 MiB ranges. The source-check progress bar can advance before payload transfer begins. Partial hash journals are scoped to one job and device. An interruption during this check can resume without repeating completed sections. A damaged journal, changed source, or checksum mismatch still requires investigation.

## Transfer speed

USB link speed, current copy speed and verified delivery speed measure different things. A 5 Gbit/s link has a raw ceiling of 625 MB/s before overhead. The phone must read the source, Apple services must deliver it, and the PC must write and re-read the copy. Scanning, checksum calculation, retries and many short clips add time.

In one test the same clip averaged about 62 MB/s to an NVMe SSD and 61 MB/s to a hard drive. That small difference gave little evidence that the disk limited that transfer. Compare a representative large clip to two separate local volumes, one at a time. Measure **verified bytes divided by elapsed time**, including retries. Reusing an existing verified file measures verification instead of a fresh transfer.

## Export a useful incident report

Open **Help & support → Diagnostics → Refresh → Export to .md**. Wait for the log text before exporting. Review the file before sharing. The desktop activity log is in `%LOCALAPPDATA%\iFlow\activity.log`. The export may only include the most recent entries. Operations run outside the GUI may require their own logs.

Include the app build, Windows and device OS versions, Apple driver version, general source type, approximate file size, failure phase, UTC timestamp, retry count, saved offset and whether the same file ever completed. Include the precise error code and relevant Windows events. State whether disconnects continued with all transfer tools idle.

Remove names, private paths, device identifiers, local session URLs, access tokens and client footage from shared reports. Never share a pairing record or passcode. Keep the full verification manifest privately with the shoot.

### Maintainer checklist

- Correlate transport loss, Windows USB enumeration, Apple session setup, source reads, destination writes and checksum failures separately.
- Test unplugging during a large file, reconnecting a different device, pausing during a retry, reopening a saved job and verifying an interrupted full-size partial.
- Exercise insufficient space, destination name collisions, same-size mismatches, changing originals, empty files, long scans, unsupported source hashes and slow verification.
- Confirm a terminal error remains actionable. A retry counter or a live process alone cannot establish progress. Count only verified receipts, preserve conflicting files and report incomplete jobs explicitly.

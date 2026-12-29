use super::*;
use std::os::windows::process::CommandExt;
fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("iFlow")
}
fn record(message: &str) {
    let path = folder().join("activity.log");
    if let Ok(mut file) = File::options().append(true).create(true).open(path) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let _ = writeln!(file, "{now} {}", message.replace(['\n', '\r'], " "));
    }
}

use std::{
    io::{BufRead, BufReader},
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use tiny_http::{Header, Response, Server};
static CANCEL: AtomicBool = AtomicBool::new(false);
type State = Arc<Mutex<Value>>;
// Observe the Apple USB multiplexer without starting a pairing session.
fn usb_ticket() -> Option<String> {
    use std::net::TcpStream;
    let mut c =
        TcpStream::connect_timeout(&"127.0.0.1:27015".parse().ok()?, Duration::from_secs(2))
            .ok()?;
    c.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let body=br#"<?xml version="1.0"?><plist version="1.0"><dict><key>MessageType</key><string>ListDevices</string><key>ClientVersionString</key><string>iFlow</string><key>kLibUSBMuxVersion</key><integer>3</integer></dict></plist>"#;
    for v in [body.len() as u32 + 16, 1, 8, 1] {
        c.write_all(&v.to_le_bytes()).ok()?
    }
    c.write_all(body).ok()?;
    let mut header = [0; 16];
    c.read_exact(&mut header).ok()?;
    let len = u32::from_le_bytes(header[..4].try_into().ok()?) as usize;
    if !(16..=4194304).contains(&len) {
        return None;
    }
    let mut buf = vec![0; len - 16];
    c.read_exact(&mut buf).ok()?;
    let reply = String::from_utf8(buf).ok()?;
    if !reply.contains("<string>USB</string>") {
        return None;
    }
    Some(reply)
}
fn wait_for_usb(pause: &AtomicBool) {
    while !pause.load(Ordering::Relaxed) && !CANCEL.load(Ordering::Relaxed) {
        let before = usb_ticket();
        thread::sleep(Duration::from_secs(6));
        if before.is_some() && before == usb_ticket() {
            return;
        }
    }
}
fn child(args: &[&str], mut event: impl FnMut(Value), paused: &AtomicBool) -> Result<()> {
    let mut p = Command::new(std::env::current_exe()?)
        .creation_flags(0x08000000)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let reader = BufReader::new(p.stdout.take().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in reader.lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut last = Instant::now();
    let mut timeout = if args[0] == "scan" { 3600 } else { 180 };
    loop {
        if paused.load(Ordering::Relaxed)
            || last.elapsed().as_secs() > timeout
            || (args[0] == "get" && CANCEL.load(Ordering::Relaxed))
        {
            let _ = p.kill();
            let _ = p.wait();
            anyhow::bail!("Transfer interrupted")
        }
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(line) => {
                last = Instant::now();
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    timeout = if v["phase"] == "Verifying"
                        || v["phase"] == "Checking source"
                        || v["phase"] == "Copying verified local file"
                    {
                        3600
                    } else {
                        180
                    };
                    event(v)
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
    }
    let result = p.wait_with_output()?;
    ensure!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().context("Missing field")
}
// A retry is an attempt on one entry, never another completed source.
// Check destination collisions before opening a file on a Windows volume.
pub(super) fn validate_paths(items: &[Value], root: &str) -> Result<()> {
    let mut keys = std::collections::HashSet::new();
    for item in items {
        let rel = text(item, "path")?
            .strip_prefix(root.trim_end_matches('/'))
            .and_then(|v| v.strip_prefix('/'))
            .context("Wrong source")?;
        ensure!(rel.split('/').all(safe), "Invalid Windows path");
        ensure!(
            keys.insert(rel.to_lowercase()),
            "Duplicate or case-conflicting path: {rel}"
        );
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_versions_and_proxies() {
        let files = json!([{"path":"/Media/Take.mov"},{"path":"/Media/Take 2.mov"},{"path":"/Media/Proxy/Take.mov"}]);
        assert!(validate_paths(files.as_array().unwrap(), "/Media").is_ok());
    }
    #[test]
    fn repeated_paths_are_not_counted_twice() {
        for second in ["/Media/take.mov", "/Media/Take.mov", "/Media/../other.mov"] {
            let files = json!([{"path":"/Media/Take.mov"},{"path":second}]);
            assert!(validate_paths(files.as_array().unwrap(), "/Media").is_err());
        }
    }
}
// On restart, recheck existing destinations first, even if the device listed
// the duplicate first. The index is scoped to the relative directory.
fn order_unique(items: &mut [&Value], root: &str, dest: &Path) {
    items.sort_by_cached_key(|item| {
        let rel = item["path"]
            .as_str()
            .unwrap()
            .strip_prefix(root.trim_end_matches('/'))
            .unwrap()
            .trim_start_matches('/');
        let path = dest.join(rel);
        let suffix = path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.ends_with(" 2"));
        (!path.is_file(), suffix, rel.to_owned())
    });
}
#[test]
fn existing_original_precedes_alias_on_resume() {
    let root = std::env::temp_dir().join(format!("iflow-test-{}", rand::random::<u64>()));
    fs::create_dir(&root).unwrap();
    let a = json!({"path":"/Media/Take 2.mov"});
    let b = json!({"path":"/Media/Take.mov"});
    let mut list = [&a, &b];
    order_unique(&mut list, "/Media", &root);
    assert_eq!(list[0], &b);
    let path = root.join("Take 2.mov");
    fs::write(&path, b"existing").unwrap();
    order_unique(&mut list, "/Media", &root);
    assert_eq!(list[0], &a);
    fs::remove_file(path).unwrap();
    fs::remove_dir(root).unwrap();
}
struct Candidates(PathBuf);
impl Drop for Candidates {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn queue(v: Value, state: &State, pause: &AtomicBool) -> Result<()> {
    let app = text(&v, "app")?;
    let root = text(&v, "root")?;
    let dest = PathBuf::from(text(&v, "dest")?);
    ensure!(
        dest.is_absolute() && dest.to_string_lossy().as_bytes().get(1) == Some(&b':'),
        "Choose a local drive"
    );
    let items = v["items"].as_array().context("Choose files")?;
    validate_paths(items, root)?;
    ensure!(!items.is_empty(), "Choose at least one file");
    fs::create_dir_all(&dest)?;
    let mut journal = File::options()
        .create(true)
        .append(true)
        .open(folder().join("receipts.jsonl"))?;
    let mut items = items.iter().collect::<Vec<_>>();
    let unique = v["unique"] == true;
    if unique {
        order_unique(&mut items, root, &dest);
    }
    let mut by_folder = std::collections::HashMap::<
        (PathBuf, u64),
        std::collections::BTreeMap<String, String>,
    >::new();
    let candidates = Candidates(folder().join("candidates.json"));
    let mut done = 0;
    let mut issues = vec![];
    let mut verified = std::collections::HashMap::<u64, (String, String)>::new();
    let mut duplicates = 0;
    let mut skipped = 0;
    let mut receipts = vec![];
    let mut empty = 0;
    let job_id = v["jobId"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{:x}", rand::random::<u128>()));
    for (index, item) in items.iter().enumerate() {
        let remote = text(item, "path")?;
        let rel = remote
            .strip_prefix(root.trim_end_matches('/'))
            .context("Wrong source")?
            .strip_prefix('/')
            .context("Invalid source")?;
        ensure!(rel.split('/').all(safe), "Invalid path");
        let path = dest.join(rel);
        let mut receipt = Value::Null;
        let size = item["size"].as_u64().context("Missing file length")?;
        let (hash, local) = verified.get(&size).cloned().unwrap_or_default();
        let key = (path.parent().context("Missing parent")?.to_owned(), size);
        let index_file = if unique && size > 0 && by_folder.contains_key(&key) {
            fs::write(&candidates.0, serde_json::to_vec(&by_folder[&key])?)?;
            candidates
                .0
                .to_str()
                .context("Invalid local app data path")?
        } else {
            ""
        };
        let mut attempts = 0;
        record(&format!(
            "Checking file {} of {} ({} bytes)",
            index + 1,
            items.len(),
            item["size"]
        ));
        loop {
            while pause.load(Ordering::Relaxed) && !CANCEL.load(Ordering::Relaxed) {
                state.lock().unwrap()["phase"] = json!("Paused");
                thread::sleep(Duration::from_millis(300))
            }
            ensure!(
                !CANCEL.load(Ordering::Relaxed),
                "Transfer stopped. Partial files kept."
            );
            let base = json!({"name":rel,"done":done,"total":items.len(),"skipped":skipped,"phase":"Connecting","retries":attempts});
            *state.lock().unwrap() = base.clone();
            let r = child(
                &[
                    "get",
                    app,
                    remote,
                    path.to_str().context("Invalid destination")?,
                    "3",
                    text(&v, "device")?,
                    &item["size"].to_string(),
                    text(item, "mtime")?,
                    &hash,
                    &local,
                    if attempts >= 2 { &job_id } else { "" },
                    if unique { "unique" } else { "all" },
                    index_file,
                ],
                |mut event| {
                    for (k, val) in base.as_object().unwrap() {
                        if k != "phase" {
                            event[k] = val.clone()
                        }
                    }
                    if event["phase"] == "Verified" {
                        receipt = event.clone();
                        receipt["source"] = json!(remote);
                        receipt["modified"] = item["mtime"].clone();
                        receipt["done"] = json!(done + 1);
                    }
                    *state.lock().unwrap() = event;
                },
                pause,
            );
            match r {
                Ok(()) => {
                    ensure!(
                        receipt["phase"] == "Verified",
                        "Worker stopped before verification"
                    );
                    if let Some(name) = receipt["retained"].as_str() {
                        let retained = Path::new(rel).with_file_name(name);
                        receipt["retained"] = json!(retained.to_string_lossy().replace('\\', "/"));
                        duplicates += 1;
                    }
                    receipt["jobId"] = json!(job_id);
                    if receipt["existing"] == true {
                        skipped += 1
                    }
                    if receipt["size"] == 0 {
                        empty += 1
                    }
                    serde_json::to_writer(&mut journal, &receipt)?;
                    writeln!(journal)?;
                    journal.sync_data()?;
                    if !receipt["retained"].is_string() {
                        let hash = text(&receipt, "sha1")?.to_owned();
                        if unique {
                            by_folder.entry(key.clone()).or_default().insert(
                                hash,
                                path.file_name().unwrap().to_string_lossy().to_string(),
                            );
                        } else {
                            verified.insert(size, (hash, path.to_string_lossy().to_string()));
                        }
                    }
                    receipts.push(receipt.clone());
                    done += 1;
                    record(&format!(
                        "Verified file {} of {} after {} retries",
                        index + 1,
                        items.len(),
                        attempts
                    ));
                    break;
                }
                Err(e) => {
                    if pause.load(Ordering::Relaxed) {
                        continue;
                    }
                    ensure!(
                        !CANCEL.load(Ordering::Relaxed),
                        "Transfer stopped. Partial files kept."
                    );
                    attempts += 1;
                    let msg = e.to_string();
                    record(&format!(
                        "Retry {attempts} - {}",
                        msg.split(" at ")
                            .next()
                            .unwrap_or("USB interrupted")
                            .split(" for ")
                            .next()
                            .unwrap_or("Transfer interrupted")
                    ));
                    if [
                        "Destination conflict",
                        "Source changed",
                        "Checksum mismatch",
                        "Source checksum unavailable",
                        "AFC error 8",
                    ]
                    .iter()
                    .any(|k| msg.contains(k))
                    {
                        issues.push(rel.to_owned());
                        let failure = json!({"name":rel,"source":remote,"modified":item["mtime"],"retries":attempts,"phase":"Needs attention","message":msg});
                        serde_json::to_writer(&mut journal, &failure)?;
                        writeln!(journal)?;
                        journal.sync_data()?;
                        receipts.push(failure);
                        break;
                    }
                    if [
                        "Destination",
                        "Different device",
                        "rclone",
                        "denied",
                        "space",
                        "Checksum",
                    ]
                    .iter()
                    .any(|k| msg.contains(k))
                        || (attempts >= 5
                            && ![
                                "USB",
                                "Apple error",
                                "Connect and unlock",
                                "interrupted",
                                "Short read",
                            ]
                            .iter()
                            .any(|k| msg.contains(k)))
                    {
                        return Err(e);
                    }
                    *state.lock().unwrap() = json!({"phase":"Reconnecting","name":rel,"message":msg,"retries":attempts,"done":done,"total":items.len()});
                    if msg.contains("Apple error") {
                        for _ in 0..20 {
                            if CANCEL.load(Ordering::Relaxed) || pause.load(Ordering::Relaxed) {
                                break;
                            }
                            thread::sleep(Duration::from_secs(1));
                        }
                    }
                    wait_for_usb(pause)
                }
            }
        }
    }
    let report = dest.join(format!("iFlow-{:016x}.json", rand::random::<u64>()));
    let mut out = File::create_new(&report)?;
    serde_json::to_writer_pretty(&mut out, &receipts)?;
    out.sync_all()?;
    ensure!(
        issues.is_empty(),
        "{} verified. {} files need attention. See {}",
        done,
        issues.len(),
        report.display()
    );
    *state.lock().unwrap() = json!({"phase":"Finished","done":done,"skipped":skipped,"empty":empty,"total":items.len(),"message":format!("{done} verified, including {skipped} existing, {duplicates} duplicates and {empty} empty. Report saved to {}",report.display())});
    Ok(())
}
fn launch(v: Value, state: &State, busy: &Arc<AtomicBool>, pause: &Arc<AtomicBool>, job: &Path) {
    let (s, b, p, job) = (state.clone(), busy.clone(), pause.clone(), job.to_owned());
    CANCEL.store(false, Ordering::SeqCst);
    b.store(true, Ordering::SeqCst);
    p.store(false, Ordering::Relaxed);
    *s.lock().unwrap() = json!({"phase":"Starting"});
    thread::spawn(move || {
        match queue(v, &s, &p) {
            Ok(()) => {
                record("Import completed and report written");
                let _ = fs::remove_file(job);
            }
            Err(e) => {
                let mut status = s.lock().unwrap();
                record(&format!(
                    "Stopped after {} verified. {}",
                    status["done"].as_u64().unwrap_or(0),
                    e.to_string().lines().next().unwrap_or("Unknown error")
                ));
                status["phase"] = json!("Stopped");
                status["message"] = json!(e.to_string());
                status["speed"] = Value::Null;
            }
        }
        b.store(false, Ordering::SeqCst);
    });
}
pub fn serve() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::create_dir_all(folder())?;
    let _guard = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .share_mode(0)
        .open(folder().join("engine.lock"))
        .context("An iFlow engine is already running or the state folder is unavailable")?;
    let server = Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!("{e}"))?;
    let addr = server.server_addr().to_string();
    let token = format!("{:032x}", rand::random::<u128>());
    let url = format!("http://{addr}/#{token}");
    println!("{url}");
    let state = Arc::new(Mutex::new(json!({"phase":"Ready"})));
    let busy = Arc::new(AtomicBool::new(false));
    let pause = Arc::new(AtomicBool::new(false));
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Local app data missing")?)
        .join("iFlow");
    fs::create_dir_all(&folder)?;
    let job = folder.join("pending.json");
    record("iFlow desktop started");
    if job.exists() {
        launch(
            serde_json::from_slice(&fs::read(&job)?)?,
            &state,
            &busy,
            &pause,
            &job,
        )
    }
    for mut req in server.incoming_requests() {
        let host = req
            .headers()
            .iter()
            .any(|h| h.field.equiv("Host") && h.value.as_str() == addr);
        if !host {
            continue;
        }
        if req.url() == "/" {
            let _ = req.respond(
                Response::from_string(
                    include_str!("index.html")
                        .replace("/*APP*/", include_str!("app.js"))
                        .replace(
                            "MARK",
                            include_str!("../Visual/iflow-mark-white.svg")
                                .split("path d=\"")
                                .nth(1)
                                .unwrap()
                                .split('"')
                                .next()
                                .unwrap(),
                        ),
                )
                .with_header(
                    Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap(),
                )
                .with_header(Header::from_bytes("X-Frame-Options", "DENY").unwrap()),
            );
            continue;
        }
        if req.method().as_str() != "POST"
            || !req
                .headers()
                .iter()
                .any(|h| h.field.equiv("X-iFlow") && h.value.as_str() == token)
        {
            let _ = req.respond(Response::empty(403));
            continue;
        }
        let result = (|| -> Result<Value> {
            let mut body = String::new();
            req.as_reader()
                .take(128_000_001)
                .read_to_string(&mut body)?;
            ensure!(
                body.len() <= 128_000_000,
                "Selection too large. Import in smaller batches."
            );
            let mut v: Value = serde_json::from_str(&body)?;
            match req.url() {
                "/info" => {
                    ensure!(!busy.load(Ordering::Relaxed), "Busy");
                    let mut data = Value::Null;
                    child(
                        &["info", "@info", "/"],
                        |x| data = x,
                        &AtomicBool::new(false),
                    )?;
                    Ok(data)
                }
                "/logs" => {
                    let lines = fs::read_to_string(folder.join("activity.log")).unwrap_or_default();
                    let mut tail = lines.lines().rev().take(500).collect::<Vec<_>>();
                    tail.reverse();
                    Ok(json!({"lines":tail}))
                }
                "/retry" => {
                    ensure!(!busy.load(Ordering::Relaxed), "Busy");
                    launch(
                        serde_json::from_slice(&fs::read(&job)?)?,
                        &state,
                        &busy,
                        &pause,
                        &job,
                    );
                    Ok(json!({}))
                }
                "/connected" => Ok(json!({"connected":usb_ticket().is_some()})),
                "/status" => Ok(state.lock().unwrap().clone()),
                "/job" => {if !job.is_file(){return Ok(json!({}))}
                    let saved:Value=serde_json::from_slice(&fs::read(&job)?)?;
                    Ok(json!({"root":saved["root"],"app":saved["app"],"dest":saved["dest"],"info":saved["info"],"items":saved["items"],"device":saved["device"],"unique":saved["unique"]}))},
                "/stop" => {
                    CANCEL.store(true, Ordering::SeqCst);
                    Ok(json!({}))
                }
                "/pause" => {
                    pause.store(v["pause"] == true, Ordering::Relaxed);
                    Ok(json!({}))
                }
                "/scan" => {
                    ensure!(!busy.load(Ordering::Relaxed), "Transfer in progress");
                    let mut data = Value::Null;
                    child(
                        &["scan", text(&v, "app")?, text(&v, "root")?],
                        |x| data = x,
                        &AtomicBool::new(false),
                    )?;
                    Ok(data)
                }
                "/clear" => {
                    ensure!(!busy.load(Ordering::SeqCst), "Import running");
                    if job.exists() {
                        fs::remove_file(&job)?
                    }
                    *state.lock().unwrap() = json!({"phase":"Ready"});
                    Ok(json!({}))
                }
                "/start" => {
                    ensure!(!busy.load(Ordering::SeqCst), "Transfer in progress");
                    ensure!(
                        !job.exists(),
                        "Resolve the stored import before starting another"
                    );
                    validate_paths(v["items"].as_array().context("Choose files")?,text(&v,"root")?)?;
                    v["jobId"]=json!(format!("{:x}",rand::random::<u128>()));
                    let temp = job.with_extension("tmp");
                    let mut out = File::create(&temp)?;
                    serde_json::to_writer(&mut out, &v)?;
                    out.sync_all()?;
                    drop(out);
                    fs::rename(temp, &job)?;
                    launch(v, &state, &busy, &pause, &job);
                    Ok(json!({}))
                }
                _ => anyhow::bail!("Unknown action"),
            }
        })()
        .unwrap_or_else(|e| {
            record(&format!(
                "Request failed - {}",
                e.to_string().lines().next().unwrap_or("Unknown")
            ));
            json!({"error":e.to_string()})
        });
        let _ = req.respond(Response::from_string(result.to_string()));
    }
    Ok(())
}

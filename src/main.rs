mod ranges;
use std::os::windows::fs::OpenOptionsExt;
mod ui;
mod usb;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};
use usb::Usb;
fn safe(s: &str) -> bool {
    let stem = s.split('.').next().unwrap().to_ascii_uppercase();
    !s.is_empty()
        && !s.ends_with(['.', ' '])
        && !s.contains(['\\', '/', ':', '?', '*', '"', '<', '>', '|'])
        && !s.chars().any(char::is_control)
        && !matches!(stem.as_str(), "CON" | "NUL" | "PRN" | "AUX")
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}
fn stat(u: &mut Usb, p: &str) -> Result<(String, u64, String)> {
    let data = u.list(10, p)?;
    let field = |k: &str| {
        data.chunks_exact(2)
            .find(|a| a[0] == k)
            .map(|a| a[1].clone())
            .unwrap_or_default()
    };
    Ok((
        field("st_ifmt"),
        field("st_size").parse()?,
        field("st_mtime"),
    ))
}
fn scan(u: &mut Usb, p: &str, recursive: bool, out: &mut Vec<Value>) -> Result<()> {
    ensure!(p.len() < 2048);
    for s in u.list(3, p)? {
        if matches!(s.as_str(), "." | ".." | "") {
            continue;
        }
        ensure!(safe(&s), "Unsafe Windows name {s}");
        let path = format!("{}/{s}", p.trim_end_matches('/'));
        let (kind, size, mtime) = stat(u, &path)?;
        if kind == "S_IFDIR" && recursive {
            scan(u, &path, true, out)?
        } else if kind == "S_IFREG" || kind == "S_IFDIR" {
            out.push(json!({"path":path,"size":size,"mtime":mtime,"dir":kind=="S_IFDIR"}))
        }
    }
    Ok(())
}
fn rclone() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        let path = exe.with_file_name("rclone.exe");
        if path.is_file() {
            return path;
        }
    }
    if let Some(user) = std::env::var_os("LOCALAPPDATA") {
        let packages = PathBuf::from(user)
            .join("Microsoft/WinGet/Packages/Rclone.Rclone_Microsoft.Winget.Source_8wekyb3d8bbwe");
        if let Ok(entries) = fs::read_dir(packages) {
            for e in entries.flatten() {
                let p = e.path().join("rclone.exe");
                if p.is_file() {
                    return p;
                }
            }
        }
    }
    PathBuf::from("rclone.exe")
}
fn source_hash(u: &mut Usb, remote: &str, size: u64) -> Result<String> {
    if size == 0 {
        return Ok("da39a3ee5e6b4b0d3255bfef95601890afd80709".into());
    }
    let h = u.cmd(29, std::ffi::CString::new(remote)?.as_bytes_with_nul())?;
    ensure!(h.len() == 20, "Source checksum unavailable");
    Ok(h.iter().map(|b| format!("{b:02x}")).collect())
}
fn check_local(path: &Path, expected: &str) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let r = Command::new(rclone())
        .creation_flags(0x08000000)
        .args(["hashsum", "SHA-1"])
        .arg(path)
        .args(["--download", "--config", "NUL", "--retries", "3"])
        .output()
        .context("Install rclone")?;
    ensure!(
        r.status.success(),
        "rclone verification failed: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    ensure!(
        String::from_utf8_lossy(&r.stdout).split_whitespace().next() == Some(expected),
        "Checksum mismatch for {}",
        path.display()
    );
    Ok(())
}
// A previously verified sibling can supply a second independent copy.
// Never infer equality from a filename or file length alone.
fn local_copy(from: &Path, part: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let r = Command::new(rclone())
        .creation_flags(0x08000000)
        .arg("copyto")
        .arg(from)
        .arg(part)
        .args(["--immutable", "--config", "NUL", "--retries", "3"])
        .output()?;
    ensure!(r.status.success(), "Local copy failed");
    Ok(())
}
fn publish(part: &Path, dest: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileW(from: *const u16, to: *const u16) -> i32;
    }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (a, b) = (wide(part), wide(dest));
    if unsafe { MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error())
            .context("Destination conflict or rename failure");
    }
    Ok(())
}
#[test]
fn publishing_never_replaces() {
    let p = std::env::temp_dir().join(format!("iflow-{}.part", rand::random::<u64>()));
    let d = p.with_extension("mov");
    fs::write(&p, b"new").unwrap();
    fs::write(&d, b"existing").unwrap();
    assert!(publish(&p, &d).is_err());
    assert_eq!(fs::read(&d).unwrap(), b"existing");
    fs::remove_file(&d).unwrap();
    publish(&p, &d).unwrap();
    assert_eq!(fs::read(&d).unwrap(), b"new");
    fs::remove_file(d).unwrap();
}
fn transfer(
    u: &mut Usb,
    remote: &str,
    dest: &Path,
    depth: usize,
    sibling: Option<(&str, &str)>,
    args: &[String],
) -> Result<()> {
    let (kind, size, mtime) = stat(u, remote)?;
    ensure!(kind == "S_IFREG");
    if let (Some(expected), Some(time)) = (args.get(6), args.get(7)) {
        ensure!(
            *expected == size.to_string() && *time == mtime,
            "Source changed since scan. Scan again."
        );
    }
    let exists = dest.exists();
    if exists {
        ensure!(
            dest.is_file() && dest.metadata()?.len() == size,
            "Destination conflict at {}",
            dest.display()
        );
    }
    println!("{}", json!({"phase":"Checking source","size":size}));
    let ranges = match args.get(10) {
        Some(job) if !job.is_empty() && size >= 512 * 1024 * 1024 => {
            ranges::Ranges::collect(u, &args[1], remote, size, &mtime, job)?
        }
        _ => None,
    };
    let source = if ranges.is_none() {
        source_hash(u, remote, size)?
    } else {
        String::new()
    };
    ensure!(
        stat(u, remote)? == (kind.clone(), size, mtime.clone()),
        "Source changed"
    );
    let verify = |path: &Path| -> Result<String> {
        if let Some(ref r) = ranges {
            r.verify(path)
        } else {
            check_local(path, &source)?;
            Ok(source.clone())
        }
    };
    if exists {
        println!("{}", json!({"phase":"Verifying","size":size,"bytes":size}));
        let source = verify(dest)?;
        if let Some(r) = ranges {
            r.finish();
        }
        println!(
            "{}",
            json!({"phase":"Verified","sha1":source,"size":size,"bytes":size,"existing":true})
        );
        return Ok(());
    }
    let dir = dest.parent().context("Missing destination")?;
    fs::create_dir_all(dir)?;
    let tag = format!(
        "{:x}",
        Sha256::digest(format!("{}|{remote}|{size}|{mtime}", u.id))
    );
    let part = dir.join(format!(".iflow-{tag}.part"));
    if args.get(11).map(String::as_str) == Some("unique") && size > 0 {
        if let Some(index) = args.get(12).filter(|s| !s.is_empty()) {
            let candidates: std::collections::BTreeMap<String, String> =
                serde_json::from_slice(&fs::read(index)?)?;
            for (hash, name) in candidates {
                ensure!(safe(&name), "Invalid retained filename");
                if !source.is_empty() && hash != source {
                    continue;
                }
                let local = dir.join(&name);
                if !local.is_file() {
                    continue;
                }
                println!("{}", json!({"phase":"Verifying","size":size}));
                let digest = match verify(&local) {
                    Ok(h) => h,
                    Err(e) if ranges.is_some() && e.to_string().contains("Checksum mismatch") => {
                        continue;
                    }
                    Err(e) => return Err(e),
                };
                if let Some(r) = ranges {
                    r.finish();
                }
                println!(
                    "{}",
                    json!({"phase":"Verified","sha1":digest,"bytes":size,"size":size,"retained":name})
                );
                return Ok(());
            }
        }
    } else if let Some((hash, local)) = sibling {
        if !part.exists() && Path::new(local).is_file() && !source.is_empty() && hash == source {
            println!(
                "{}",
                json!({"phase":"Copying verified local file","size":size})
            );
            let _ = local_copy(Path::new(local), &part);
        }
    }
    let mut out = File::options()
        .create(true)
        .append(true)
        .share_mode(0)
        .open(&part)?;
    let offset = out.metadata()?.len();
    ensure!(offset <= size);

    if offset < size {
        let mut arg = 1u64.to_le_bytes().to_vec();
        arg.extend(remote.as_bytes());
        arg.push(0);
        let handle = u.cmd(13, &arg)?;
        ensure!(handle.len() == 8);
        if offset > 0 {
            u.cmd(17, &[&handle[..], &[0; 8], &offset.to_le_bytes()].concat())?;
        }
        let start = Instant::now();
        let mut last = start;
        let mut pos = offset;
        let mut pending = std::collections::VecDeque::new();
        let mut requested = offset;
        let mut buf = Vec::new();
        while pos < size {
            while pending.len() < depth && requested < size {
                let n = (size - requested).min(4 * 1024 * 1024);
                u.request(15, &[&handle[..], &n.to_le_bytes()].concat())?;
                pending.push_back(n);
                requested += n;
            }
            u.response(&mut buf)?;
            ensure!(Some(buf.len() as u64) == pending.pop_front(), "Short read");
            out.write_all(&buf)?;

            pos += buf.len() as u64;
            if last.elapsed().as_millis() > 250 || pos == size {
                println!(
                    "{}",
                    json!({"phase":"Copying","bytes":pos,"size":size,"speed":(pos-offset) as f64/start.elapsed().as_secs_f64()/1e6,"offset":offset})
                );
                last = Instant::now();
            }
        }
        u.cmd(20, &handle)?;
        ensure!(stat(u, remote)? == (kind, size, mtime), "Source changed");
    }
    out.sync_all()?;
    drop(out);
    println!("{}", json!({"phase":"Verifying","bytes":size,"size":size}));
    let source = match verify(&part) {
        Ok(digest) => digest,
        Err(e) => {
            if e.to_string().contains("Checksum mismatch") {
                fs::rename(
                    &part,
                    part.with_extension(format!("corrupt-{:x}", rand::random::<u64>())),
                )?;
                anyhow::bail!("Rebuilding corrupted partial file")
            }
            return Err(e);
        }
    };
    publish(&part, dest)?;
    if let Some(r) = ranges {
        r.finish();
    }
    println!(
        "{}",
        json!({"phase":"Verified","sha1":source,"bytes":size,"size":size})
    );
    Ok(())
}
fn worker(args: &[String]) -> Result<()> {
    ensure!((args[1] == "@info") == (args[0] == "info"));
    let mut u = Usb::open(&args[1])?;
    let path = &args[2];
    ensure!(path.starts_with('/') && path.split('/').filter(|s| !s.is_empty()).all(safe));
    match args[0].as_str() {
        "info" => println!("{}", u.info),
        "ls" | "scan" => {
            let mut items = vec![];
            scan(&mut u, path, args[0] == "scan", &mut items)?;
            println!(
                "{}",
                json!({"items":items,"device":format!("{:x}",Sha256::digest(&u.id))})
            );
        }
        // The caller can retain each line and submit only unfinished paths on reconnect.
        "manifest" => {
            let input: Value = serde_json::from_reader(std::io::stdin().lock())?;
            ensure!(
                input["device"] == format!("{:x}", Sha256::digest(&u.id)),
                "Different device"
            );
            let selection = input["items"].as_array().context("Missing selection")?;
            ui::validate_paths(selection, path)?;
            for item in selection {
                let remote = item["path"].as_str().context("Missing path")?;
                let before = stat(&mut u, remote)?;
                ensure!(
                    before.0 == "S_IFREG" && item["size"] == before.1 && item["mtime"] == before.2,
                    "Source changed"
                );
                let digest = source_hash(&mut u, remote, before.1)?;
                ensure!(stat(&mut u, remote)? == before, "Source changed");
                println!(
                    "{}",
                    json!({"source":remote,"sha1":digest,"size":before.1,"mtime":before.2})
                );
                std::io::stdout().flush()?;
            }
        }
        "hash" => {
            let (_, size, _) = stat(&mut u, path)?;
            println!("{}", source_hash(&mut u, path, size)?);
        }
        "get" => {
            if let Some(id) = args.get(5) {
                ensure!(
                    *id == format!("{:x}", Sha256::digest(&u.id)),
                    "Different device"
                )
            }
            transfer(
                &mut u,
                path,
                Path::new(args.get(3).context("Destination required")?),
                args.get(4)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(3)
                    .clamp(1, 8),
                args.get(8)
                    .zip(args.get(9))
                    .map(|(h, p)| (h.as_str(), p.as_str())),
                args,
            )?
        }
        _ => anyhow::bail!("Expected ls, scan or get"),
    }
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return ui::serve();
    }
    ensure!(args.len() >= 3);
    worker(&args)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn safe_windows_components() {
        for name in [
            "..", ".", "a/b", "a:b", "CON.mov", "aux", "COM1", "a\\b", "bad.",
        ] {
            assert!(!safe(name))
        }
        assert!(safe("Take 03.mov"))
    }
    #[test]
    fn ui_embeds_assets() {
        assert!(include_str!("app.js").contains("Export to .md"));
        assert!(include_str!("../Visual/iflow-mark-white.svg").contains("path d="));
    }
    #[test]
    fn rclone_detects_corruption() {
        if Command::new(rclone()).arg("version").output().is_err() {
            return;
        }
        let p = std::env::temp_dir().join(format!("iflow-{}.mov", rand::random::<u64>()));
        fs::write(&p, b"abc").unwrap();
        let expected = "a9993e364706816aba3e25717850c26c9cd0d89d";
        check_local(&p, expected).unwrap();
        fs::write(&p, b"xyz").unwrap();
        assert!(check_local(&p, expected).is_err());
        fs::remove_file(p).unwrap();
    }
}

use super::*;
use sha1::Sha1;

const BLOCK: u64 = 128 * 1024 * 1024;

// Keep device-computed checksums for completed ranges within one import.
// A USB reset during a large hash only loses the current request.
pub struct Ranges {
    file: PathBuf,
    digests: Vec<String>,
    length: u64,
}
impl Ranges {
    pub fn collect(
        u: &mut Usb,
        app: &str,
        remote: &str,
        size: u64,
        mtime: &str,
        job: &str,
    ) -> Result<Option<Self>> {
        let id = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&(
                &u.id, app, remote, size, mtime, job, BLOCK
            ))?)
        );
        let cache =
            PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Local app data missing")?)
                .join("iFlow/ranges");
        fs::create_dir_all(&cache)?;
        let file = cache.join(id);
        let mut digests: Vec<String> = if file.exists() {
            serde_json::from_slice(&fs::read(&file)?)?
        } else {
            vec![]
        };
        ensure!(
            digests.len() as u64 <= size.div_ceil(BLOCK)
                && digests
                    .iter()
                    .all(|d| d.len() == 40 && d.bytes().all(|v| v.is_ascii_hexdigit())),
            "Invalid checksum journal"
        );
        let mut offset = digests.len() as u64 * BLOCK;
        while offset < size {
            let len = BLOCK.min(size - offset);
            let mut payload = offset.to_le_bytes().to_vec();
            payload.extend(len.to_le_bytes());
            payload.extend(std::ffi::CString::new(remote)?.as_bytes_with_nul());
            let bytes = match u.cmd(31, &payload) {
                Ok(data) => data,
                Err(e)
                    if offset == 0
                        && matches!(
                            e.to_string().as_str(),
                            "AFC error 15" | "AFC error 7" | "AFC error 8"
                        ) =>
                {
                    return Ok(None);
                }
                Err(e) => return Err(e),
            };
            ensure!(bytes.len() == 20, "Source checksum unavailable");
            digests.push(bytes.iter().map(|b| format!("{b:02x}")).collect());
            let tmp = file.with_extension("tmp");
            let mut f = File::create(&tmp)?;
            serde_json::to_writer(&mut f, &digests)?;
            f.sync_all()?;
            drop(f);
            fs::rename(tmp, &file)?;
            offset += len;
            println!(
                "{}",
                json!({"phase":"Checking source","bytes":offset,"size":size})
            );
        }
        Ok(Some(Self {
            file,
            digests,
            length: size,
        }))
    }
    pub fn verify(&self, path: &Path) -> Result<String> {
        let mut f = File::open(path)?;
        ensure!(f.metadata()?.len() == self.length, "Destination conflict");
        let mut whole = Sha1::new();
        let mut buf = vec![0; 4 * 1024 * 1024];
        let mut left = self.length;
        for digest in &self.digests {
            let mut block = Sha1::new();
            let mut remaining = left.min(BLOCK);
            left -= remaining;
            while remaining > 0 {
                let n = remaining.min(buf.len() as u64) as usize;
                f.read_exact(&mut buf[..n])?;
                block.update(&buf[..n]);
                whole.update(&buf[..n]);
                remaining -= n as u64;
            }
            ensure!(
                *digest == format!("{:x}", block.finalize()),
                "Checksum mismatch for {}",
                path.display()
            );
        }
        ensure!(
            left == 0 && f.read(&mut buf[..1])? == 0,
            "Incomplete range coverage"
        );
        Ok(format!("{:x}", whole.finalize()))
    }
    pub fn finish(self) {
        let _ = fs::remove_file(self.file);
    }
}
#[test]
fn rejects_missing_or_incorrect_range() {
    let path = std::env::temp_dir().join(format!("iflow-{}.test", rand::random::<u64>()));
    fs::write(&path, b"abc").unwrap();
    let mut r = Ranges {
        file: path.clone(),
        digests: vec![],
        length: 3,
    };
    assert!(r.verify(&path).is_err());
    r.digests
        .push("a9993e364706816aba3e25717850c26c9cd0d89d".into());
    assert_eq!(r.verify(&path).unwrap(), r.digests[0]);
    fs::write(&path, b"xyz").unwrap();
    assert!(r.verify(&path).is_err());
    r.finish();
}

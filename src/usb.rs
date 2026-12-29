use anyhow::{Result, bail, ensure};
use std::{
    ffi::CString,
    sync::atomic::{AtomicUsize, Ordering},
};
type P = usize;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, file: P, flags: u32) -> P;
    fn GetProcAddress(lib: P, name: *const u8) -> P;
}
fn library(name: &str) -> Result<P> {
    let path = format!(
        r"C:\Program Files\Common Files\Apple\Mobile Device Support\{name}.dll{}",
        "\0"
    );
    let h = unsafe { LoadLibraryExW(path.encode_utf16().collect::<Vec<_>>().as_ptr(), 0, 0x1100) };
    ensure!(
        h != 0,
        "Install Apple Mobile Device Support for Windows ({name})"
    );
    Ok(h)
}
macro_rules! call {
 ($lib:expr,$name:ident,($($ty:ty),*)->$ret:ty,$($arg:expr),*) => {{
 let addr=unsafe{GetProcAddress($lib,concat!(stringify!($name),"\0").as_ptr())};
 ensure!(addr!=0,"Missing {}",stringify!($name));
 let f=unsafe{std::mem::transmute::<usize,unsafe extern "C" fn($($ty),*)->$ret>(addr)};
 unsafe{f($($arg),*)}
 }}
}
static DEVICE: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn notify(info: *const usize, _: P) {
    if unsafe { *info.add(1) & 255 } == 1 {
        DEVICE.store(unsafe { *info }, Ordering::SeqCst)
    }
}
pub struct Usb {
    lib: P,
    conn: P,
    seq: u64,
    pub id: String,
    pub info: serde_json::Value,
}
fn status(v: i32) -> Result<()> {
    ensure!(v == 0, "Apple error {v:#x}. Unlock and trust this PC.");
    Ok(())
}
impl Usb {
    pub fn open(app: &str) -> Result<Self> {
        let m = library("MobileDevice")?;
        let cf = library("CoreFoundation")?;
        let mut sub = 0usize;
        status(
            call!(m,AMDeviceNotificationSubscribe,(P,P,P,P,*mut P)->i32,notify as *const () as P,0,0,0,&mut sub),
        )?;
        let mode = unsafe { GetProcAddress(cf, c"kCFRunLoopDefaultMode".as_ptr().cast()) };
        ensure!(mode != 0);
        for _ in 0..50 {
            call!(cf,CFRunLoopRunInMode,(P,f64,u8)->i32,*(mode as *const P),0.1,1);
            if DEVICE.load(Ordering::SeqCst) != 0 {
                break;
            }
        }
        let d = DEVICE.load(Ordering::SeqCst);
        ensure!(d != 0, "Connect and unlock your iPhone");
        status(call!(m,AMDeviceConnect,(P)->i32,d))?;
        status(call!(m,AMDeviceValidatePairing,(P)->i32,d))?;
        status(call!(m,AMDeviceStartSession,(P)->i32,d))?;
        let id = call!(m,AMDeviceCopyDeviceIdentifier,(P)->P,d);
        ensure!(id != 0);
        let mut buf = [0u8; 128];
        ensure!(
            call!(cf,CFStringGetCString,(P,*mut u8,P,u32)->u8,id,buf.as_mut_ptr(),128,0x8000100)
                != 0
        );
        let id = String::from_utf8(buf.to_vec())?;
        let value = |key: &str| -> Result<String> {
            let k = CString::new(key)?;
            let ck =
                call!(cf,CFStringCreateWithCString,(P,*const i8,u32)->P,0,k.as_ptr(),0x8000100);
            let v = call!(m,AMDeviceCopyValue,(P,P,P)->P,d,0,ck);
            if v == 0 {
                return Ok(String::new());
            }
            let mut out = [0u8; 1024];
            ensure!(
                call!(cf,CFStringGetCString,(P,*mut u8,P,u32)->u8,v,out.as_mut_ptr(),1024,0x8000100)
                    != 0
            );
            Ok(std::ffi::CStr::from_bytes_until_nul(&out)?
                .to_string_lossy()
                .to_string())
        };
        let info = if app == "@info" {
            serde_json::json!({"name":value("DeviceName")?,"product":value("ProductType")?,"version":value("ProductVersion")?,"class":value("DeviceClass")?,"model":value("ModelNumber")?})
        } else {
            serde_json::Value::Null
        };
        if app == "@info" {
            return Ok(Self {
                lib: m,
                conn: 0,
                seq: 0,
                id,
                info,
            });
        }
        let name = CString::new(if app.is_empty() {
            "com.apple.afc"
        } else {
            "com.apple.mobile.house_arrest"
        })?;
        let svc =
            call!(cf,CFStringCreateWithCString,(P,*const i8,u32)->P,0,name.as_ptr(),0x8000100);
        let mut conn = 0;
        status(call!(m,AMDeviceSecureStartService,(P,P,P,*mut P)->i32,d,svc,0,&mut conn))?;
        let u = Self {
            lib: m,
            conn,
            seq: 0,
            id,
            info,
        };
        if !app.is_empty() {
            ensure!(
                app.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c)),
                "Invalid app ID"
            );
            let xml = format!(
                r#"<?xml version="1.0"?><plist version="1.0"><dict><key>Command</key><string>VendDocuments</string><key>Identifier</key><string>{app}</string></dict></plist>"#
            );
            u.send(&[&(xml.len() as u32).to_be_bytes()[..], xml.as_bytes()].concat())?;
            let mut size = [0; 4];
            u.recv(&mut size)?;
            let n = u32::from_be_bytes(size) as usize;
            ensure!(n < 65536);
            let mut reply = vec![0; n];
            u.recv(&mut reply)?;
            ensure!(
                String::from_utf8_lossy(&reply).contains("Complete"),
                "App is missing or does not allow File Sharing"
            );
        }
        Ok(u)
    }
    fn send(&self, mut b: &[u8]) -> Result<()> {
        while !b.is_empty() {
            let n = call!(self.lib,AMDServiceConnectionSend,(P,*const u8,u32)->i32,self.conn,b.as_ptr(),b.len() as u32);
            ensure!(n > 0 && n as usize <= b.len(), "USB send interrupted");
            b = &b[n as usize..]
        }
        Ok(())
    }
    fn recv(&self, mut b: &mut [u8]) -> Result<()> {
        let f = unsafe { GetProcAddress(self.lib, c"AMDServiceConnectionReceive".as_ptr().cast()) };
        ensure!(f != 0);
        let read =
            unsafe { std::mem::transmute::<P, unsafe extern "C" fn(P, *mut u8, u32) -> i32>(f) };
        while !b.is_empty() {
            let n = unsafe { read(self.conn, b.as_mut_ptr(), b.len() as u32) };
            ensure!(n > 0 && n as usize <= b.len(), "USB read interrupted");
            b = &mut b[n as usize..]
        }
        Ok(())
    }
    pub fn request(&mut self, op: u64, data: &[u8]) -> Result<()> {
        let mut b = b"CFA6LPAA".to_vec();
        let n = 40 + data.len() as u64;
        for v in [n, n, self.seq, op] {
            b.extend(v.to_le_bytes())
        }
        self.seq += 1;
        b.extend(data);
        self.send(&b)
    }
    pub fn response(&self, buf: &mut Vec<u8>) -> Result<()> {
        let mut h = [0; 40];
        self.recv(&mut h)?;
        ensure!(&h[..8] == b"CFA6LPAA");
        let len = word(&h[8..]);
        ensure!((40..=16777256).contains(&len));
        buf.resize((len - 40) as usize, 0);
        self.recv(buf)?;
        match word(&h[32..]) {
            1 if buf.len() >= 8 => ensure!(word(buf) == 0, "AFC error {}", word(buf)),
            2 | 14 => (),
            _ => bail!("Unexpected AFC reply"),
        }
        Ok(())
    }
    pub fn cmd(&mut self, op: u64, b: &[u8]) -> Result<Vec<u8>> {
        self.request(op, b)?;
        let mut v = vec![];
        self.response(&mut v)?;
        Ok(v)
    }
    pub fn list(&mut self, op: u64, path: &str) -> Result<Vec<String>> {
        let bytes = self.cmd(op, CString::new(path)?.as_bytes_with_nul())?;
        Ok(String::from_utf8(bytes)?
            .trim_end_matches('\0')
            .split('\0')
            .map(String::from)
            .collect())
    }
}
pub fn word(b: &[u8]) -> u64 {
    u64::from_le_bytes(b[..8].try_into().unwrap())
}

#![windows_subsystem = "windows"]
mod preferences;
use std::ffi::c_void;
type Window = *mut c_void;
type Callback = extern "system" fn(Window, u32, usize, isize) -> isize;

#[link(name = "user32")]
unsafe extern "system" {
    fn DialogBoxIndirectParamW(
        module: Window,
        template: *const u32,
        parent: Window,
        callback: Callback,
        param: isize,
    ) -> isize;
    fn SetWindowPos(w: Window, after: Window, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn SetTimer(w: Window, id: usize, ms: u32, callback: usize) -> usize;
    fn KillTimer(w: Window, id: usize) -> i32;
    fn EndDialog(w: Window, result: isize) -> i32;
    fn SetDlgItemTextW(w: Window, id: i32, text: *const u16) -> i32;
    fn GetDlgItem(w: Window, id: i32) -> Window;
    fn SendDlgItemMessageW(w: Window, id: i32, msg: u32, wp: usize, lp: isize) -> isize;
    fn GetDlgItemTextW(w: Window, id: i32, text: *mut u16, count: i32) -> u32;
    fn EnableWindow(w: Window, on: i32) -> i32;
    fn InvalidateRect(w: Window, rect: *const c_void, erase: i32) -> i32;
    fn GetWindowLongPtrW(w: Window, index: i32) -> isize;
    fn SetWindowLongPtrW(w: Window, index: i32, value: isize) -> isize;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Window;
}

// Standard Win32 DLGTEMPLATE, serialized as words and aligned to DWORDs.
struct Template(Vec<u16>);
impl Template {
    fn string(&mut self, s: &str) {
        self.0.extend(s.encode_utf16().chain([0]));
    }
    fn control(&mut self, id: u16, rect: [u16; 4], text: &str, kind: (u16, u16, u16)) {
        self.0[4] += 1;
        if self.0.len() % 2 == 1 {
            self.0.push(0)
        }
        let (lo, hi, class) = kind;
        self.0.extend([lo, hi, 0, 0]);
        self.0.extend(rect);
        self.0.extend([id, 0xffff, class]);
        self.string(text);
        self.0.push(0);
    }
    fn finish(mut self) -> Vec<u32> {
        self.0.push(0);
        self.0
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u32::from(p[0]) | (u32::from(p[1]) << 16))
            .collect()
    }
}

use opendp_controller::KD21A;
use opendp_controller::lighting::{EFFECTS, Settings};
use std::cell::Cell;
const BUTTON: (u16, u16, u16) = (0, 0x5001, 0x80);
const TEXT: (u16, u16, u16) = (0x80, 0x5000, 0x82);
const DROP: (u16, u16, u16) = (3, 0x5021, 0x85);
const EDIT: (u16, u16, u16) = (0x2080, 0x5081, 0x81);
const USER_DATA: i32 = -21;
#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetStockObject(i: i32) -> isize;
    fn SetDCBrushColor(dc: usize, color: u32) -> u32;
}
fn template() -> Vec<u32> {
    // Caption, system menu, sizing border, minimize and maximize.
    let mut t = Template(vec![0x440, 0xcf, 0, 0, 0, 0, 0, 424, 339, 0, 0]);
    t.string("OpenDP Controller — KD21A RGB editor");
    t.0.push(9);
    t.string("Segoe UI");
    t.control(3, [10, 9, 335, 14], "Checking device", TEXT);
    t.control(36, [350, 5, 55, 17], "Rescan", BUTTON);
    for (i, line) in KD21A.layout.lines().enumerate() {
        let f: Vec<_> = line.split('\t').collect();
        let n = |j: usize| f[j].parse::<u16>().unwrap();
        t.control(
            100 + i as u16,
            [
                10 + n(4) - 330,
                29 + (n(5) - 39) * 3 / 4,
                n(6) + 3,
                n(7) * 3 / 4 + 2,
            ],
            f[0],
            BUTTON,
        );
    }
    t.control(
        4,
        [10, 204, 145, 35],
        "Select a key to inspect its mapping.",
        TEXT,
    );
    for (i, name) in ["Effect", "Brightness", "Speed", "Direction"]
        .iter()
        .enumerate()
    {
        let y = 29 + i as u16 * 23;
        t.control(60 + i as u16, [165, y + 2, 58, 14], name, TEXT);
        t.control(10 + i as u16, [224, y, 180, 146], "", DROP);
    }
    t.control(
        14,
        [165, 123, 220, 15],
        "Colorful (multicolor)",
        (3, 0x5001, 0x80),
    );
    for (i, name) in ["Red", "Green", "Blue"].iter().enumerate() {
        let x = 165 + i as u16 * 52;
        t.control(70 + i as u16, [x, 144, 46, 12], name, TEXT);
        t.control(15 + i as u16, [x, 158, 44, 16], "", EDIT);
    }
    t.control(18, [327, 144, 77, 30], "", TEXT);
    t.control(19, [165, 181, 244, 16], "", TEXT);
    for (i, name) in ["Red", "Green", "Blue", "White", "Black"]
        .iter()
        .enumerate()
    {
        t.control(
            30 + i as u16,
            [165 + i as u16 * 49, 199, 43, 17],
            name,
            BUTTON,
        );
    }
    t.control(44, [165, 221, 75, 17], "Pick color…", BUTTON);
    t.control(35, [244, 221, 67, 17], "Reset draft", BUTTON);
    t.control(
        21,
        [10, 248, 403, 13],
        "Feature payload (hex)    •    First 16 of 64 bytes, remaining 48 bytes zero",
        TEXT,
    );
    t.control(22, [10, 263, 405, 17], "", TEXT);
    t.control(37, [315, 221, 94, 17], "Apply to numpad", BUTTON);
    t.control(
        38,
        [10, 307, 405, 30],
        "Draft only. Close the vendor app before applying.",
        TEXT,
    );
    t.control(46,[10,283,405,22],"These are draft settings. Apply replaces current lighting, including changes made with shortcuts.",TEXT);
    t.finish()
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn label(w: Window, id: i32, s: &str) {
    unsafe {
        SetDlgItemTextW(w, id, wide(s).as_ptr());
    }
}
fn text(w: Window, id: i32) -> String {
    let mut b = [0; 160];
    let n = unsafe { GetDlgItemTextW(w, id, b.as_mut_ptr(), 160) };
    String::from_utf16_lossy(&b[..n as usize])
}
fn send(w: Window, id: i32, msg: u32, v: usize) -> isize {
    unsafe { SendDlgItemMessageW(w, id, msg, v, 0) }
}
fn combo(w: Window, id: i32, items: &[&str], index: usize) {
    send(w, id, 0x14b, 0);
    for item in items {
        unsafe {
            SendDlgItemMessageW(w, id, 0x143, 0, wide(item).as_ptr() as isize);
        }
    }
    send(w, id, 0x14e, index);
}
thread_local! {
 static DRAFTS:Cell<[Settings;20]>=Cell::new(std::array::from_fn(initial));
 static VALID:Cell<bool>=const{Cell::new(false)}; static PRESENT:Cell<bool>=const{Cell::new(false)}; static BUSY:Cell<bool>=const{Cell::new(false)}; static LOADING:Cell<bool>=const{Cell::new(false)};
}
fn initial(m: usize) -> Settings {
    let mut s = Settings::initial(m);
    let map = KD21A.lighting().expect("KD21A lighting map");
    let [lo, hi] = map.brightness();
    s.brightness = s.brightness.clamp(lo, hi);
    let [lo, hi] = map.speed();
    s.speed = s.speed.clamp(lo, hi);
    s
}
fn mode(w: Window) -> usize {
    (send(w, 10, 0x147, 0) as usize).min(19)
}
fn enabled(id: i32, m: usize, s: Settings) -> bool {
    let color = !matches!(m, 0 | 6 | 8);
    match id {
        11 => m != 0,
        12 => m > 1,
        13 => matches!(m, 10 | 11),
        14 => color,
        _ => color && !s.colorful,
    }
}
fn preview(w: Window, m: usize, s: Settings) {
    for id in (11..=17).chain(30..=34) {
        unsafe {
            EnableWindow(GetDlgItem(w, id), enabled(id, m, s) as i32);
        }
    }
    let [r, g, b] = s.rgb;
    let color = if m == 0 {
        0
    } else {
        u32::from_le_bytes([r, g, b, 0])
    };
    unsafe {
        SetWindowLongPtrW(w, USER_DATA, color as isize);
        InvalidateRect(GetDlgItem(w, 18), std::ptr::null(), 1);
    }
    let hint = if m == 0 {
        "LED Off".into()
    } else if s.colorful {
        format!("Stored RGB #{r:02X}{g:02X}{b:02X}  •  Multicolor active")
    } else {
        format!("RGB #{r:02X}{g:02X}{b:02X}  •  Channels 0–255")
    };
    label(w, 19, &hint);
    unsafe {
        EnableWindow(GetDlgItem(w, 44), enabled(15, m, s) as i32);
    }
    VALID.set(true);
    update_apply(w);
    label(
        w,
        38,
        "Edits are saved locally per effect. Only Apply changes the numpad.",
    );
    let Ok(p) = KD21A.lighting().and_then(|map| map.packet(m, s)) else {
        VALID.set(false);
        update_apply(w);
        label(w, 22, "Unsupported lighting values");
        return;
    };
    label(
        w,
        22,
        &p[..16]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join("  "),
    );
}
fn load(w: Window, m: usize) {
    LOADING.set(true);
    let s = DRAFTS.get()[m];
    let map = KD21A.lighting().expect("KD21A lighting map");
    for (id, value, [lo, hi]) in [
        (11, s.brightness, map.brightness()),
        (12, s.speed, map.speed()),
    ] {
        let names: Vec<_> = (lo..=hi).map(|v| v.to_string()).collect();
        let refs: Vec<_> = names.iter().map(String::as_str).collect();
        combo(w, id, &refs, (value - lo) as usize);
    }
    let dirs: &[&str] = match m {
        10 => &["Up", "Down"],
        11 => &["Right", "Left"],
        _ => &["—"],
    };
    combo(w, 13, dirs, (s.direction % 2) as usize);
    send(w, 14, 0xf1, s.colorful as usize);
    for (i, v) in s.rgb.iter().enumerate() {
        label(w, 15 + i as i32, &v.to_string());
    }
    LOADING.set(false);
    preview(w, m, s);
}
fn edit(w: Window, id: u16) {
    let m = mode(w);
    let mut drafts = DRAFTS.get();
    let s = &mut drafts[m];
    match id {
        30..=34 => {
            s.rgb = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255; 3], [0; 3]][(id - 30) as usize]
        }
        35 => *s = initial(m),
        _ => {
            let map = KD21A.lighting().expect("KD21A lighting map");
            s.brightness = (send(w, 11, 0x147, 0) + isize::from(map.brightness()[0])) as u8;
            s.speed = (send(w, 12, 0x147, 0) + isize::from(map.speed()[0])) as u8;
            s.direction = send(w, 13, 0x147, 0) as u8 + if m == 10 { 2 } else { 0 };
            s.colorful = send(w, 14, 0xf0, 0) == 1;
            if !s.colorful {
                for i in 0..3 {
                    let Ok(v) = text(w, 15 + i).parse::<u8>() else {
                        label(w, 19, "Enter RGB values from 0 to 255.");
                        VALID.set(false);
                        update_apply(w);
                        label(
                            w,
                            38,
                            "Invalid draft. Correct the RGB values before applying.",
                        );
                        label(w, 22, "Invalid RGB — preview paused");
                        return;
                    };
                    s.rgb[i as usize] = v;
                }
            }
        }
    }
    DRAFTS.set(drafts);
    if id >= 30 || id == 14 {
        load(w, m)
    } else {
        preview(w, m, drafts[m])
    }
    if VALID.get() && !BUSY.get() {
        preferences::remember(w, m);
    }
}
type Job = std::thread::JoinHandle<std::io::Result<()>>;
thread_local! {static JOB:std::cell::RefCell<Option<Job>>=const{std::cell::RefCell::new(None)};}
fn update_apply(w: Window) {
    unsafe {
        EnableWindow(
            GetDlgItem(w, 37),
            (VALID.get() && PRESENT.get() && !BUSY.get()) as i32,
        );
    }
}
fn finish(w: Window, message: &str) {
    unsafe {
        KillTimer(w, 1);
    }
    BUSY.set(false);
    let m = mode(w);
    for id in [10, 35, 36] {
        unsafe {
            EnableWindow(GetDlgItem(w, id), 1);
        }
    }
    preview(w, m, DRAFTS.get()[m]);
    label(w, 38, message);
}
fn apply_click(w: Window) {
    if !VALID.get() || !PRESENT.get() || BUSY.get() {
        return;
    }
    let m = mode(w);
    let settings = DRAFTS.get()[m];
    if unsafe { SetTimer(w, 1, 50, 0) } == 0 {
        label(w, 38, "Could not start status timer. Nothing sent.");
        return;
    }
    BUSY.set(true);
    for id in (10..=17).chain(30..=37).chain([44]) {
        unsafe {
            EnableWindow(GetDlgItem(w, id), 0);
        }
    }
    label(w, 38, "Sending lighting settings to KD21A…");
    match std::thread::Builder::new().spawn(move || KD21A.apply(m, settings)) {
        Ok(job) => JOB.with(|j| {
            j.replace(Some(job));
        }),
        Err(e) => finish(w, &format!("Could not start lighting transfer: {e}")),
    }
}
fn poll(w: Window) {
    let job = JOB.with(|j| j.borrow_mut().take_if(|job| job.is_finished()));
    if let Some(job) = job {
        let message = match job.join() {
            Ok(Ok(())) => format!(
                "Sent {} to KD21A. Check the physical lighting.",
                EFFECTS[mode(w)]
            ),
            Ok(Err(e)) => format!("Transfer failed. Check the numpad before retrying. {e}"),
            Err(_) => "Lighting worker stopped unexpectedly.".to_string(),
        };
        finish(w, &message);
    }
}
fn scan(w: Window) {
    let result = opendp_controller::KD21A.detect();
    PRESENT.set(result.is_ok());
    update_apply(w);
    let status = match result {
        Ok(rev) => format!("Detected • USB revision {rev:04X}"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "Not detected".into(),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => "Multiple matches".into(),
        Err(_) => "Scan failed".into(),
    };
    label(w, 3, &format!("KD21A   |   {status}   |   Manual apply"));
}
extern "system" fn dialog(w: Window, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        0x113 if wp == 1 => poll(w),
        0x10 if BUSY.get() => {}
        0x10 => unsafe {
            EndDialog(w, 0);
        },
        0x110 => {
            unsafe {
                let style = GetWindowLongPtrW(w, -16);
                SetWindowLongPtrW(w, -16, style | 0xcf0000);
                SetWindowPos(w, std::ptr::null_mut(), 0, 0, 0, 0, 0x37);
            }
            #[cfg(not(test))]
            scan(w);
            combo(w, 10, &EFFECTS, 1);
            for id in 15..=17 {
                send(w, id, 0xc5, 3);
            }
            load(w, 1);
            preferences::restore(w);
        }
        0x138 if unsafe { GetDlgItem(w, 18) } as isize == lp => unsafe {
            SetDCBrushColor(wp, GetWindowLongPtrW(w, USER_DATA) as u32);
            return GetStockObject(18);
        },
        0x111 if BUSY.get() => {}
        0x111 if !LOADING.get() => match (wp as u16, wp >> 16) {
            (2, _) => unsafe {
                EndDialog(w, 0);
            },
            (36, 0) => scan(w),
            (44, 0) => preferences::pick_color(w),
            (37, 0) => apply_click(w),
            (10, 1) => load(w, mode(w)),
            (id @ 11..=13, 1) | (id @ 15..=17, 0x300) | (id @ (14 | 30..=35), 0) => edit(w, id),
            (id @ 100..=120, 0) => {
                if let Some(line) = KD21A.layout.lines().nth((id - 100) as usize) {
                    let f: Vec<_> = line.split('\t').collect();
                    label(
                        w,
                        4,
                        &format!(
                            "{}   •   Layout code {}\r\nKey {}    Lighting {}",
                            f[0], f[3], f[1], f[2]
                        ),
                    );
                }
            }
            _ => return 0,
        },
        _ => return 0,
    }
    1
}
fn run(callback: Callback) -> isize {
    let data = template();
    unsafe {
        DialogBoxIndirectParamW(
            GetModuleHandleW(std::ptr::null()),
            data.as_ptr(),
            std::ptr::null_mut(),
            callback,
            0,
        )
    }
}
fn main() {
    if run(dialog) == -1 {
        std::process::exit(1)
    }
}

#[test]
fn native_controls() {
    extern "system" fn check(w: Window, msg: u32, wp: usize, lp: isize) -> isize {
        if msg != 0x110 {
            return dialog(w, msg, wp, lp);
        }
        dialog(w, msg, wp, lp);
        let style = unsafe { GetWindowLongPtrW(w, -16) };
        let mut ok = style & 0x0b0000 == 0x0b0000
            && KD21A.layout.lines().count() == 21
            && send(w, 10, 0x146, 0) == 20;
        let choose = |m| {
            send(w, 10, 0x14e, m);
            dialog(w, 0x111, 65536 + 10, 0);
        };
        label(w, 15, "256");
        ok &= text(w, 22).starts_with("Invalid");
        label(w, 15, "64");
        ok &= text(w, 22).starts_with("01  40  FF  FF");
        choose(10);
        send(w, 13, 0x14e, 1);
        dialog(w, 0x111, 65536 + 13, 0);
        ok &= text(w, 22).contains("05  03  03  00");
        choose(1);
        ok &= text(w, 15) == "64";
        label(w, 15, "91");
        send(w, 11, 0x14e, 2);
        dialog(w, 0x111, 65536 + 11, 0);
        label(w, 15, "999");
        dialog(w, 0x111, 113, 0);
        ok &= text(w, 4).contains("69");
        choose(0);
        ok &= text(w, 22).ends_with("AA  55");
        unsafe {
            EndDialog(w, ok as isize);
        }
        1
    }
    let path = preferences::path().unwrap();
    assert!(!path.exists());
    let result = run(check);
    DRAFTS.set(std::array::from_fn(initial));
    extern "system" fn reopened(w: Window, msg: u32, wp: usize, lp: isize) -> isize {
        if msg != 0x110 {
            return dialog(w, msg, wp, lp);
        }
        dialog(w, msg, wp, lp);
        let mut ok = mode(w) == 1 && text(w, 15) == "91" && send(w, 11, 0x147, 0) == 2;
        send(w, 10, 0x14e, 10);
        dialog(w, 0x111, 65536 + 10, 0);
        ok &= send(w, 13, 0x147, 0) == 1 && send(w, 11, 0x147, 0) == 4;
        unsafe {
            EndDialog(w, ok as isize);
        }
        1
    }
    let restored = run(reopened);
    std::fs::remove_file(path).unwrap();
    assert_eq!(result, 1);
    assert_eq!(restored, 1);
}

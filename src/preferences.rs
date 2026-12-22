use opendp_controller::{
    KD21A,
    lighting::{EFFECTS, Settings},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Error, ErrorKind},
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Library {
    pub colors: [u32; 16],
    // Keep existing user data intact when updating older files.
    #[serde(rename = "presets", skip_serializing_if = "Option::is_none")]
    legacy: Option<toml::Table>,
    pub drafts: BTreeMap<String, Settings>,
}
#[cfg(test)]
pub fn path() -> io::Result<PathBuf> {
    Ok(std::env::temp_dir().join(format!("opendp-dialog-{}.toml", std::process::id())))
}
#[cfg(not(test))]
pub fn path() -> io::Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| Error::new(ErrorKind::NotFound, "Missing LOCALAPPDATA"))?;
    Ok(PathBuf::from(root)
        .join("OpenDP Controller")
        .join("kd21a.toml"))
}
impl Library {
    pub fn read(path: &Path) -> io::Result<Self> {
        let raw = match fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let lib: Self = toml::from_str(&raw).map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
        for (effect, &lighting) in &lib.drafts {
            let m = EFFECTS
                .iter()
                .position(|name| name == effect)
                .ok_or_else(|| Error::new(ErrorKind::InvalidData, "Unknown effect"))?;
            KD21A.lighting()?.packet(m, lighting)?;
        }
        Ok(lib)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let raw = toml::to_string_pretty(self).map_err(Error::other)?;
        fs::create_dir_all(path.parent().ok_or(ErrorKind::InvalidInput)?)?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, raw)?;
        fs::rename(tmp, path)
    }
}
#[test]
fn round_trip() {
    let path = std::env::temp_dir().join(format!("opendp-preferences-{}.toml", std::process::id()));
    let mut lib = Library::default();
    lib.colors[2] = 0x123456;
    for (i, name) in EFFECTS.iter().enumerate() {
        lib.drafts.insert(name.to_string(), Settings::initial(i));
    }
    lib.legacy = Some(toml::from_str("old = 'keep'").unwrap());
    lib.save(&path).unwrap();
    let mut loaded = Library::read(&path).unwrap();
    assert_eq!(loaded.colors, lib.colors);
    assert_eq!(loaded.drafts, lib.drafts);
    assert_eq!(loaded.legacy, lib.legacy);
    loaded.drafts.get_mut("Static").unwrap().brightness = 99;
    loaded.save(&path).unwrap();
    assert!(Library::read(&path).is_err());
    fs::remove_file(path).unwrap();
}
use super::{DRAFTS, Window, label, load, mode};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW,
};

pub fn restore(w: Window) {
    match path().and_then(|p| Library::read(&p)) {
        Ok(lib) => {
            let mut drafts = DRAFTS.get();
            for (i, name) in EFFECTS.iter().enumerate() {
                if let Some(&saved) = lib.drafts.get(*name) {
                    drafts[i] = saved;
                }
            }
            DRAFTS.set(drafts);
            load(w, mode(w));
        }
        Err(e) => label(w, 38, &format!("Could not restore preferences: {e}")),
    }
}
pub fn remember(w: Window, m: usize) {
    let save = || -> io::Result<()> {
        let path = path()?;
        let mut lib = Library::read(&path)?;
        lib.drafts.insert(EFFECTS[m].into(), DRAFTS.get()[m]);
        lib.save(&path)
    };
    if let Err(e) = save() {
        label(w, 38, &format!("Draft could not be saved locally: {e}"));
    }
}
pub fn pick_color(w: Window) {
    if let Err(e) = choose(w) {
        label(w, 38, &format!("Color preferences: {e}"))
    }
}
fn choose(w: Window) -> io::Result<()> {
    let path = path()?;
    let mut lib = Library::read(&path)?;
    let m = mode(w);
    let mut drafts = DRAFTS.get();
    let [r, g, b] = drafts[m].rgb;
    let mut picker = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: w,
        rgbResult: u32::from_le_bytes([r, g, b, 0]),
        lpCustColors: lib.colors.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    if unsafe { ChooseColorW(&mut picker) } != 0 {
        let [r, g, b, _] = picker.rgbResult.to_le_bytes();
        drafts[m].rgb = [r, g, b];
        DRAFTS.set(drafts);
        load(w, m);
        lib.drafts.insert(EFFECTS[m].into(), drafts[m]);
        lib.save(&path)?;
    }
    Ok(())
}

//! Everything the app says to the user, in one place and in every language.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::config::Pinned;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "th")]
    Thai,
}

impl Language {
    /// In the language itself, so it can be found from any other.
    pub const fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Thai => "ไทย",
        }
    }
}

/// The language of everything below. Set from the config.
static THAI: AtomicBool = AtomicBool::new(false);

pub fn set_language(language: Language) {
    THAI.store(language == Language::Thai, Ordering::Relaxed);
}

fn language() -> Language {
    if THAI.load(Ordering::Relaxed) {
        Language::Thai
    } else {
        Language::English
    }
}

/// One text in every language.
#[derive(Clone, Copy)]
pub struct Phrase {
    english: &'static str,
    thai: &'static str,
}

const fn phrase(english: &'static str, thai: &'static str) -> Phrase {
    Phrase { english, thai }
}

impl Phrase {
    pub fn get(self) -> &'static str {
        match language() {
            Language::English => self.english,
            Language::Thai => self.thai,
        }
    }
}

pub const APP: &str = "Tackback";

pub const MENU_PIN_NOTHING: Phrase = phrase("No window to pin", "ไม่มีหน้าต่างให้ปัก");
pub const MENU_RESTORE: Phrase = phrase("Restore all", "ดึงกลับทั้งหมด");
pub const MENU_AUTO: Phrase = phrase("Restore automatically", "ดึงกลับอัตโนมัติ");
pub const MENU_CONFIG: Phrase = phrase("Open config.toml", "เปิดไฟล์ config.toml");
pub const MENU_DUMP: Phrase = phrase("List open windows", "ดูรายการหน้าต่างที่เปิดอยู่");
pub const MENU_AUTOSTART: Phrase = phrase("Start with Windows", "เปิดพร้อม Windows");
pub const MENU_QUIT: Phrase = phrase("Quit", "ออก");

pub const TIP_PAUSED: Phrase = phrase(
    "Tackback (automatic restore is off)",
    "Tackback (หยุดดึงกลับอัตโนมัติอยู่)",
);

pub const CANNOT_PIN: Phrase = phrase(
    "This window can't be pinned. Choose the app's main window and try again",
    "ปักหน้าต่างนี้ไม่ได้ เลือกหน้าต่างหลักของแอปแล้วลองอีกครั้ง",
);
pub const NOT_ON_A_MONITOR: Phrase = phrase(
    "This window is not on any monitor, so it was not pinned",
    "หน้าต่างนี้ไม่ได้อยู่บนจอไหนเลย จึงยังไม่ได้ปัก",
);
pub const LAYOUT_MISMATCH: Phrase = phrase(
    "Nothing is pinned for these monitors yet, so nothing was moved",
    "ยังไม่มีหน้าต่างที่ปักไว้สำหรับชุดจอนี้ จึงไม่ได้ย้าย",
);
pub const NOTHING_OPEN: Phrase = phrase("No pinned app is open", "ไม่มีแอปที่ปักไว้เปิดอยู่");
pub const CONFIG_BROKEN: Phrase = phrase(
    "config.toml has a mistake. The last working settings stay in use",
    "config.toml มีจุดที่ผิด ยังใช้ค่าล่าสุดที่ถูกต้องอยู่",
);
pub const NOT_SAVED: Phrase = phrase("Could not save config.toml", "บันทึก config.toml ไม่ได้");
pub const AUTOSTART_FAILED: Phrase = phrase(
    "Could not change starting with Windows",
    "เปลี่ยนการเปิดพร้อม Windows ไม่ได้",
);

pub const ALL_IN_PLACE: Phrase = phrase("Every window is already in place", "ทุกหน้าต่างอยู่ที่เดิมแล้ว");

pub const PINNED_WINDOWS: Phrase = phrase("Pinned windows", "หน้าต่างที่ปักไว้");
pub const PIN_WINDOW: Phrase = phrase("Pin a window", "ปักหน้าต่าง");
pub const PIN: Phrase = phrase("Pin", "ปัก");
pub const PIN_AGAIN: Phrase = phrase("Update place", "จำตำแหน่งใหม่");
pub const PICK_TITLE: Phrase = phrase("Choose a window to pin", "เลือกหน้าต่างที่จะปัก");
pub const PICK_HINT: Phrase = phrase(
    "Tackback saves the place and size it has now",
    "Tackback จะจำตำแหน่งและขนาดที่หน้าต่างอยู่ตอนนี้",
);
pub const EMPTY_TITLE: Phrase = phrase("Nothing is pinned yet", "ยังไม่ได้ปักหน้าต่างไหน");
pub const EMPTY_HINT: Phrase = phrase(
    "Put a window where you want it, then pin it",
    "จัดหน้าต่างให้อยู่ตรงที่ต้องการ แล้วกดปักหน้าต่าง",
);
pub const MAXIMIZED: Phrase = phrase("Maximized", "ขยายเต็มจอ");
pub const MINIMIZED: Phrase = phrase("Minimized", "ย่อไว้");
pub const OFF_SCREEN: Phrase = phrase("Off screen", "นอกจอ");
pub const STATUS_PAUSED: Phrase = phrase("Automatic restore is off", "หยุดดึงกลับอัตโนมัติอยู่");
pub const ADVANCED: Phrase = phrase("Advanced", "ขั้นสูง");
pub const PIN_HOTKEY: Phrase = phrase("Pin shortcut", "คีย์ลัดปักหน้าต่าง");
pub const RESTORE_HOTKEY: Phrase = phrase("Restore all shortcut", "คีย์ลัดดึงกลับทั้งหมด");
pub const PRESS_KEYS: Phrase = phrase("Press the keys…", "กดคีย์ที่ต้องการ…");
pub const NO_HOTKEY: Phrase = phrase("Not set", "ไม่ได้ตั้ง");
pub const HOTKEY_INVALID: Phrase = phrase(
    "A shortcut needs Ctrl, Alt or Win",
    "คีย์ลัดต้องมี Ctrl, Alt หรือ Win อยู่ด้วย",
);
pub const HOTKEY_TWICE: Phrase = phrase(
    "The other shortcut already uses these keys",
    "คีย์ลัดนี้ใช้กับอีกปุ่มอยู่แล้ว",
);
pub const HOTKEY_TAKEN: Phrase = phrase(
    "Another app uses this shortcut. Try other keys",
    "มีแอปอื่นใช้คีย์ลัดนี้อยู่ ลองคีย์อื่น",
);
pub const DELAY: Phrase = phrase("Wait for monitors", "รอจอพร้อมก่อนดึงกลับ");
pub const DELAY_HINT: Phrase = phrase("Longer if a monitor wakes up slowly", "เพิ่มเวลาถ้าจอตื่นช้า");
pub const SECOND_CHECK: Phrase = phrase("Check a second time", "ตรวจซ้ำอีกรอบ");
pub const UNDO: Phrase = phrase("Undo", "เลิกทำ");
pub const MENU_OPEN: Phrase = phrase("Open Tackback", "เปิด Tackback");

/// Names both languages, so it can be found in the wrong one.
pub const LANGUAGE: &str = "Language / ภาษา";

pub fn status_ready(monitors: usize) -> String {
    match (language(), monitors) {
        (Language::English, 1) => "1 monitor connected, ready".into(),
        (Language::English, _) => format!("All {monitors} monitors connected, ready"),
        (Language::Thai, _) => format!("ต่อครบ {monitors} จอ พร้อมดึงกลับ"),
    }
}

pub fn status_found(monitors: usize) -> String {
    match (language(), monitors) {
        (Language::English, 1) => "1 monitor found".into(),
        (Language::English, _) => format!("{monitors} monitors found"),
        (Language::Thai, _) => format!("พบ {monitors} จอ"),
    }
}

pub fn status_mismatch(monitors: usize) -> String {
    match language() {
        Language::English => "Not the monitors you pinned on, so nothing is moved".into(),
        Language::Thai => {
            format!("ต่ออยู่ {monitors} จอ ไม่ตรงกับตอนที่ปักไว้ จึงยังไม่ย้ายหน้าต่าง")
        }
    }
}

pub fn on_monitor(number: &str) -> String {
    match language() {
        Language::English => format!("Monitor {number}"),
        Language::Thai => format!("จอ {number}"),
    }
}

pub fn seconds(milliseconds: u32) -> String {
    let seconds = f64::from(milliseconds) / 1000.0;
    match language() {
        Language::English => format!("{seconds:.1} s"),
        Language::Thai => format!("{seconds:.1} วินาที"),
    }
}

pub fn second_check_hint(milliseconds: u32) -> String {
    let seconds = f64::from(milliseconds) / 1000.0;
    match language() {
        Language::English => format!("{seconds} s after the first, in case a window moved"),
        Language::Thai => format!("{seconds} วินาทีหลังรอบแรก เผื่อหน้าต่างขยับอีก"),
    }
}

pub fn unpinned(app: &str) -> String {
    match language() {
        Language::English => format!("{app} unpinned"),
        Language::Thai => format!("เลิกปัก {app} แล้ว"),
    }
}

/// `Discord.exe` is shown as `Discord`.
pub fn app_name(exe_name: &str) -> &str {
    let stem = exe_name.len().saturating_sub(4);
    match exe_name.get(stem..) {
        Some(end) if stem > 0 && end.eq_ignore_ascii_case(".exe") => &exe_name[..stem],
        _ => exe_name,
    }
}

pub fn menu_pin(app: &str) -> String {
    match language() {
        Language::English => format!("Pin {app}"),
        Language::Thai => format!("ปัก {app}"),
    }
}

pub fn pinned(app: &str, result: Pinned) -> String {
    match (language(), result) {
        (Language::English, Pinned::Added) => format!("{app} pinned"),
        (Language::English, Pinned::Updated) => format!("New place saved for {app}"),
        (Language::Thai, Pinned::Added) => format!("ปัก {app} แล้ว"),
        (Language::Thai, Pinned::Updated) => format!("จำตำแหน่งใหม่ของ {app} แล้ว"),
    }
}

pub fn restored(windows: usize) -> String {
    match (language(), windows) {
        (Language::English, 1) => "1 window restored".into(),
        (Language::English, _) => format!("{windows} windows restored"),
        (Language::Thai, _) => format!("ดึงกลับแล้ว {windows} หน้าต่าง"),
    }
}

pub fn restored_some(windows: usize, failed: &str) -> String {
    match language() {
        Language::English => format!("{}, but {failed} could not be moved", restored(windows)),
        Language::Thai => format!("{} แต่ย้าย {failed} ไม่ได้", restored(windows)),
    }
}

pub fn needs_admin(app: &str) -> String {
    match language() {
        Language::English => format!("Can't move {app} because it runs as administrator"),
        Language::Thai => format!("ย้าย {app} ไม่ได้ เพราะแอปนี้รันแบบผู้ดูแลระบบ"),
    }
}

pub fn hotkey_taken(hotkey: &str) -> String {
    match language() {
        Language::English => {
            format!("Another app uses the shortcut {hotkey}. You can use this icon's menu instead")
        }
        Language::Thai => format!("คีย์ลัด {hotkey} มีแอปอื่นใช้อยู่ ใช้เมนูที่ไอคอนนี้แทนได้"),
    }
}

#[cfg(test)]
mod tests {
    use super::app_name;

    #[test]
    fn app_names() {
        assert_eq!(app_name("Discord.exe"), "Discord");
        assert_eq!(app_name("LINE.EXE"), "LINE");
        for odd in ["?", ".exe", "ไลน์", "a.b"] {
            assert_eq!(app_name(odd), odd);
        }
    }
}

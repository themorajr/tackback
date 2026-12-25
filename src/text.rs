//! Everything the app says to the user, in one place.

use crate::config::Pinned;

pub const APP: &str = "Tackback";

pub const MENU_PIN_NOTHING: &str = "ไม่มีหน้าต่างให้ปัก";
pub const MENU_RESTORE: &str = "ดึงกลับทั้งหมด";
pub const MENU_AUTO: &str = "ดึงกลับอัตโนมัติ";
pub const MENU_CONFIG: &str = "เปิดไฟล์ config.toml";
pub const MENU_DUMP: &str = "ดูรายการหน้าต่างที่เปิดอยู่";
pub const MENU_AUTOSTART: &str = "เปิดพร้อม Windows";
pub const MENU_QUIT: &str = "ออก";

pub const TIP_ACTIVE: &str = "Tackback";
pub const TIP_PAUSED: &str = "Tackback (หยุดดึงกลับอัตโนมัติอยู่)";

pub const CANNOT_PIN: &str = "ปักหน้าต่างนี้ไม่ได้ เลือกหน้าต่างหลักของแอปแล้วลองอีกครั้ง";
pub const NOT_ON_A_MONITOR: &str = "หน้าต่างนี้ไม่ได้อยู่บนจอไหนเลย จึงยังไม่ได้ปัก";
pub const LAYOUT_MISMATCH: &str = "ยังไม่มีหน้าต่างที่ปักไว้สำหรับชุดจอนี้ จึงไม่ได้ย้าย";
pub const NOTHING_OPEN: &str = "ไม่มีแอปที่ปักไว้เปิดอยู่";
pub const CONFIG_BROKEN: &str = "config.toml มีจุดที่ผิด ยังใช้ค่าล่าสุดที่ถูกต้องอยู่";
pub const NOT_SAVED: &str = "บันทึก config.toml ไม่ได้";
pub const AUTOSTART_FAILED: &str = "เปลี่ยนการเปิดพร้อม Windows ไม่ได้";

pub const ALL_IN_PLACE: &str = "ทุกหน้าต่างอยู่ที่เดิมแล้ว";

/// `Discord.exe` is shown as `Discord`.
pub fn app_name(exe_name: &str) -> &str {
    let stem = exe_name.len().saturating_sub(4);
    match exe_name.get(stem..) {
        Some(end) if stem > 0 && end.eq_ignore_ascii_case(".exe") => &exe_name[..stem],
        _ => exe_name,
    }
}

pub fn menu_pin(app: &str) -> String {
    format!("ปัก {app}")
}

pub fn pinned(app: &str, result: Pinned) -> String {
    match result {
        Pinned::Added => format!("ปัก {app} แล้ว"),
        Pinned::Updated => format!("จำตำแหน่งใหม่ของ {app} แล้ว"),
    }
}

pub fn restored(windows: usize) -> String {
    format!("ดึงกลับแล้ว {windows} หน้าต่าง")
}

pub fn restored_some(windows: usize, failed: &str) -> String {
    format!("ดึงกลับแล้ว {windows} หน้าต่าง แต่ย้าย {failed} ไม่ได้")
}

pub fn needs_admin(app: &str) -> String {
    format!("ย้าย {app} ไม่ได้ เพราะแอปนี้รันแบบผู้ดูแลระบบ")
}

pub fn hotkey_taken(hotkey: &str) -> String {
    format!("คีย์ลัด {hotkey} มีแอปอื่นใช้อยู่ ใช้เมนูที่ไอคอนนี้แทนได้")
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

# Changelog

The section of a version becomes the text of its GitHub Release.

## v0.1.2

Leaves LINE chats in a window of their own alone.

**To update:** choose **Quit** from the icon next to the clock, replace your `tackback.exe` with the one below, and start it again. Your pins and settings stay.

**New here?** Download `tackback.exe`, move it to a folder where it can stay, and start it. The exe is not signed, so Windows may show a blue warning the first time. Choose **More info**, then **Run anyway**. The [README](https://github.com/themorajr/tackback#readme) explains the rest.

### Fixed

- A LINE chat that you dragged out into its own window stays where you put it. Before, it could be moved to LINE's pin and resized while LINE's main window was closed to the tray.

### What has been tried

- On a Windows 11 PC with three monitors: Discord and LINE, locking until the monitors slept, and starting with Windows.
- The LINE fix has been tested with a stand-in app, not yet with LINE itself.
- **Not tried on a real PC yet:** unplugging a monitor, full sleep, and Windows 10.

Please [report anything odd](https://github.com/themorajr/tackback/issues).

---

**ภาษาไทย:** แชต LINE ที่ลากแยกออกมาเป็นหน้าต่างของตัวเองจะอยู่ตรงที่คุณวางเสมอ ไม่ถูกย้ายไปที่ที่ปัก LINE ไว้ วิธีอัปเดต: กดออกจาก Tackback ที่ไอคอนข้างนาฬิกา เอา `tackback.exe` ตัวใหม่ไปทับตัวเดิม แล้วเปิดใหม่ ตำแหน่งที่ปักไว้ยังอยู่ครบ

## v0.1.1

Fixes pinned Discord windows that stayed where they opened.

**To update:** choose **Quit** from the icon next to the clock, replace your `tackback.exe` with the one below, and start it again. Your pins and settings stay.

**New here?** Download `tackback.exe`, move it to a folder where it can stay, and start it. The exe is not signed, so Windows may show a blue warning the first time. Choose **More info**, then **Run anyway**. The [README](https://github.com/themorajr/tackback#readme) explains the rest.

### Fixed

- One pin now covers both clients that Discord can install side by side. Before, Discord stayed where it opened when the other client started than the one you had pinned. You do not have to pin again.
- A small splash screen is no longer stretched to the pinned size.

### What has been tried

- New since v0.1.0-a, on a Windows 11 PC with three monitors: Tackback starting with Windows, and the Discord fix.
- **Not tried on a real PC yet:** unplugging a monitor, full sleep, and Windows 10.

Please [report anything odd](https://github.com/themorajr/tackback/issues).

---

**ภาษาไทย:** แก้ปัญหา Discord ไม่ไปลงตรงที่ปักไว้เมื่อเครื่องมี Discord ติดตั้งอยู่สองรุ่น วิธีอัปเดต: กดออกจาก Tackback ที่ไอคอนข้างนาฬิกา เอา `tackback.exe` ตัวใหม่ไปทับตัวเดิม แล้วเปิดใหม่ ตำแหน่งที่ปักไว้ยังอยู่ครบ ไม่ต้องปักใหม่

## v0.1.0-a

The first public version, and an early one. Tackback remembers where you pinned an app window and pulls it back when Windows throws it onto the wrong monitor, for example after the monitors slept or the PC was locked.

**To start:** download `tackback.exe` below, move it to a folder where it can stay, and start it. No installer and no administrator rights. The [README](https://github.com/themorajr/tackback#readme) explains the rest.

The exe is not signed, so Windows may show a blue warning the first time. Choose **More info**, then **Run anyway**.

### What it does

- Pins a window's place, size and state with a shortcut, the icon next to the clock, or the Tackback window.
- Restores after you unlock, when monitors wake up or change, and when a pinned app opens its window.
- Changes a saved place only when you pin. Dragging or resizing a window never does.
- Keeps separate pins for each arrangement of monitors, and moves nothing when the arrangement is unknown.
- English and Thai. Choose under **Advanced**.
- Never uses the network.

### What has been tried

- On a Windows 11 PC with three monitors of different resolution and scaling, with Discord and LINE: moving between monitors, and locking until the monitors slept.
- **Not tried on a real PC yet:** unplugging a monitor, full sleep, restarting Discord or LINE, starting after a reboot, and Windows 10.

Please [report anything odd](https://github.com/themorajr/tackback/issues).

---

**ภาษาไทย:** Tackback จำตำแหน่งหน้าต่างที่คุณปักไว้ แล้วดึงกลับให้เมื่อหลุดไปจอผิดหลังจอดับหรือล็อกเครื่อง โหลด `tackback.exe` ย้ายไปไว้ในโฟลเดอร์ถาวรแล้วเปิดได้เลย เปลี่ยนเป็นภาษาไทยได้ที่ **Advanced** ถ้า Windows เตือนสีน้ำเงิน ให้กด **More info** แล้ว **Run anyway** อ่านวิธีใช้ใน [README ภาษาไทย](https://github.com/themorajr/tackback/blob/main/README.th.md)

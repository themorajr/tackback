# Changelog

The section of a version becomes the text of its GitHub Release.

## Unreleased

- One pin now covers both clients that Discord installs side by side. Before, Discord stayed where it opened when the other client started than the one you had pinned.
- A small splash screen is no longer stretched to the pinned size.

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

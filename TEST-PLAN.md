# Test plan

Run with `--debug` to see the zones, then, with a thumb resting on a band:

| # | Test | Expected |
|---|------|----------|
| 1 | Touch only the band | Nothing happens underneath |
| 2 | Thumb on the band + one-finger scroll in Edge | Normal scrolling (no zoom/pinch) |
| 3 | Thumb on the band + tap a button in File Explorer | Click registered |
| 4 | Same in an old Win32 app (classic Notepad, mmc, regedit) | **Critical point**: see below |
| 5 | Thumb on the band + touch keyboard | The keyboard stays on the active app |
| 6 | Portrait/landscape rotation | The bands move into place |
| 7 | Taskbar visible, `--bottom` active | The band stops above the taskbar |

**Critical point (test 4)**: Windows only converts the *primary pointer*,
i.e. the first finger down, into mouse input. The concern was that a tap made
while the thumb rests on a band would be ignored by old apps. Validated with
real fingers on the MiniBook X: the click goes through in regedit.

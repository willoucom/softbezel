# Checks with touch injection (InjectTouchInput) that a tap on an SoftBezel
# band does not go through, while a tap outside the bands does arrive.
#
#   cargo build --release
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\touch-inject-test.ps1
#
# Starts its own SoftBezel instance (--always): quit the running one first.
#
# Warning: injection does NOT faithfully reproduce the mouse promotion of
# real multitouch contacts (thumb resting + tap elsewhere: no click with
# injection, although it works with real fingers). Only test absorption here.

param([string]$Exe = "$PSScriptRoot\..\target\release\softbezel.exe")
$ErrorActionPreference = 'Stop'

if (Get-Process softbezel -ErrorAction SilentlyContinue) { throw "SoftBezel is already running: quit it before the test." }
if (-not (Test-Path $Exe)) { throw "Not found: $Exe (run cargo build --release)" }

Add-Type -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
using System.Threading; using System.Windows.Forms; using System.Drawing;

// "Mouse only" window under the left band: logs the clicks.
public class LogForm : Form {
  public List<string> Log = new List<string>();
  public LogForm() { FormBorderStyle = FormBorderStyle.None; StartPosition = FormStartPosition.Manual;
    Bounds = new Rectangle(0, 300, 900, 500); TopMost = true; ShowInTaskbar = false; BackColor = Color.LightBlue; }
  protected override void WndProc(ref Message m) {
    if (m.Msg == 0x0201) lock (Log) Log.Add("WM_LBUTTONDOWN");
    if (m.Msg == 0x0246) lock (Log) Log.Add("WM_POINTERDOWN");
    base.WndProc(ref m);
  }
}

public static class Inject {
  [StructLayout(LayoutKind.Sequential)] struct POINT { public int x, y; }
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] struct POINTER_INFO {
    public int pointerType; public uint pointerId; public uint frameId; public int pointerFlags;
    public IntPtr sourceDevice; public IntPtr hwndTarget; public POINT ptPixelLocation; public POINT ptHimetricLocation;
    public POINT ptPixelLocationRaw; public POINT ptHimetricLocationRaw; public uint dwTime; public uint historyCount;
    public int inputData; public uint dwKeyStates; public ulong PerformanceCount; public int ButtonChangeType; }
  [StructLayout(LayoutKind.Sequential)] struct POINTER_TOUCH_INFO {
    public POINTER_INFO pointerInfo; public int touchFlags; public int touchMask; public RECT rcContact; public RECT rcContactRaw;
    public uint orientation; public uint pressure; }
  [DllImport("user32.dll", SetLastError = true)] static extern bool InitializeTouchInjection(uint max, uint mode);
  [DllImport("user32.dll", SetLastError = true)] static extern bool InjectTouchInput(uint count, POINTER_TOUCH_INFO[] c);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);

  const int DOWN = 0x10000 | 0x2 | 0x4, MOVE = 0x20000 | 0x2 | 0x4, UP = 0x40000;
  static LogForm form;

  static void Frame(int x, int y, int flags) {
    var c = new POINTER_TOUCH_INFO[1];
    c[0].pointerInfo.pointerType = 2; c[0].pointerInfo.pointerFlags = flags;
    c[0].pointerInfo.ptPixelLocation.x = x; c[0].pointerInfo.ptPixelLocation.y = y;
    c[0].touchMask = 0x7; c[0].rcContact.l = x - 4; c[0].rcContact.r = x + 4; c[0].rcContact.t = y - 4; c[0].rcContact.b = y + 4;
    c[0].pressure = 512;
    if (!InjectTouchInput(1, c)) throw new Exception("InjectTouchInput: error " + Marshal.GetLastWin32Error());
    Thread.Sleep(16);
  }

  public static void Start() {
    SetThreadDpiAwarenessContext(new IntPtr(-4)); // physical pixels, like SoftBezel
    var ready = new ManualResetEvent(false);
    var t = new Thread(() => { SetThreadDpiAwarenessContext(new IntPtr(-4)); form = new LogForm();
      form.Shown += (s, e) => ready.Set(); Application.Run(form); });
    t.SetApartmentState(ApartmentState.STA); t.IsBackground = true; t.Start(); ready.WaitOne();
    if (!InitializeTouchInjection(1, 3)) throw new Exception("InitializeTouchInjection: error " + Marshal.GetLastWin32Error());
  }

  // Taps, then returns what the window received.
  public static string[] Tap(int x, int y) {
    lock (form.Log) form.Log.Clear();
    Frame(x, y, DOWN); for (int i = 0; i < 4; i++) Frame(x, y, MOVE); Frame(x, y, UP);
    Thread.Sleep(400);
    lock (form.Log) return form.Log.ToArray();
  }
}
'@

$eg = Start-Process $Exe -ArgumentList '--always', '--debug', '--left', '60', '--right', '60' -PassThru
try {
  [Inject]::Start()
  Start-Sleep -Milliseconds 2500          # SoftBezel's 2 s timer puts the bands back above our window
  [void][Inject]::Tap(400, 600)           # the very first injected contact is sometimes lost

  $fail = 0
  $r = [Inject]::Tap(400, 600)
  if ($r -contains 'WM_LBUTTONDOWN') { "PASS  tap outside the bands (400,600) -> click received" }
  else { "FAIL  tap outside the bands (400,600) -> received: $($r -join ', ')"; $fail++ }

  $r = [Inject]::Tap(30, 600)
  if ($r.Count -eq 0) { "PASS  tap on a band (30,600) -> nothing went through" }
  else { "FAIL  tap on a band (30,600) -> received: $($r -join ', ')"; $fail++ }

  if ($fail) { exit 1 }
} finally {
  Stop-Process -Id $eg.Id -ErrorAction SilentlyContinue
}

# Lab helper (row 1761-S1b; not product code). ASCII source. Read-only: reads the text of one process's message
# boxes by Windows' own window messages, without any screen act. For each top-level window of the process whose
# class is #32770 it prints the handle, title, iconic, visible and rectangle, then each child control's class,
# control id, rectangle and text (WM_GETTEXT through SendMessageTimeoutW, 2 s per message). It clicks nothing,
# sends no key or input, moves no window, sets no focus and ends no process.
# Usage:
#   powershell -NoProfile -File boxtext.ps1 -ProcId <pid> -Out <listing> -TextOut <text file>
#   powershell -NoProfile -File boxtext.ps1 -Mode selftest -Out <listing>
# -Out is the listing: ASCII, one line per window or control; a text is written there escaped (a backslash as \\,
# any character outside printable ASCII as \uXXXX, so a line break is \u000a) and cut at 160 characters with its
# length. -TextOut receives the whole text of the box's one Static control that holds text, as UTF-8 with no
# byte-order mark, byte for byte as Windows returned it. Neither file is ever overwritten.
# Exit: 0 exactly one box was read, and exactly one of its Static controls holds text (-TextOut written); 1 a
# result that is not that (no box, two boxes, or not exactly one Static with text; the BOXES and TEXT lines say
# which); 2 a failed read (a message that timed out or failed, an existing output file, or this script failed),
# named by a READ_FAILED or BOXTEXT_FAILED line. Exit 2 is never "no box".
# -Mode selftest starts a second PowerShell of this script in -Mode showbox, which shows one message box with
# known text by MessageBoxTimeoutW and lets it close itself after 20 s (nothing answers it); the parent reads it
# as above and compares title, text, buttons and the listing's first two lines. Exit 0 every case right, 1 a
# case wrong, 2 failed.
param([string]$Mode = 'read', [int]$ProcId = 0, [string]$Out = '', [string]$TextOut = '')
$ErrorActionPreference = 'Stop'
trap {
  $m = [string]$_.Exception.Message
  if ($m.Length -gt 200) { $m = $m.Substring(0, 200) + '...' }
  Write-Output ('BOXTEXT_FAILED ' + $_.Exception.GetType().Name + ': ' + $m)
  exit 2
}
Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class BoxText {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode, EntryPoint = "SendMessageTimeoutW")]
  static extern IntPtr SendMessageTimeoutText(IntPtr h, uint msg, IntPtr w, StringBuilder l, uint flags, uint ms, out IntPtr result);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int MessageBoxTimeoutW(IntPtr h, string text, string caption, uint type, ushort lang, uint ms);
  public class Control { public long Handle; public string Cls; public int Id; public Rect R; public string Text; }
  public class Box { public long Handle; public string Title; public bool Iconic; public bool Visible; public Rect R; public List<Control> Children = new List<Control>(); }
  public static string Failure = null;
  static string ClassOf(IntPtr h) { StringBuilder s = new StringBuilder(256); GetClassNameW(h, s, 256); return s.ToString(); }
  // The window's text by WM_GETTEXTLENGTH then WM_GETTEXT; null (and Failure set) when either message failed.
  static string TextOf(IntPtr h) {
    IntPtr length;
    if (SendMessageTimeoutW(h, 0x000E, IntPtr.Zero, IntPtr.Zero, 0x0002, 2000, out length) == IntPtr.Zero) {
      Failure = "WM_GETTEXTLENGTH failed on " + h.ToInt64() + " error " + Marshal.GetLastWin32Error(); return null;
    }
    long n = length.ToInt64();
    if (n < 0 || n > 200000) { Failure = "WM_GETTEXTLENGTH gave " + n + " on " + h.ToInt64(); return null; }
    StringBuilder s = new StringBuilder((int)n + 1);
    IntPtr copied;
    if (SendMessageTimeoutText(h, 0x000D, new IntPtr(n + 1), s, 0x0002, 2000, out copied) == IntPtr.Zero) {
      Failure = "WM_GETTEXT failed on " + h.ToInt64() + " error " + Marshal.GetLastWin32Error(); return null;
    }
    string text = s.ToString();
    if (text.Length != copied.ToInt64()) { Failure = "WM_GETTEXT copied " + copied.ToInt64() + " of " + text.Length + " on " + h.ToInt64(); return null; }
    return text;
  }
  public static List<Box> Boxes(uint pid) {
    List<IntPtr> tops = new List<IntPtr>();
    EnumProc top = delegate(IntPtr h, IntPtr l) {
      uint owner; GetWindowThreadProcessId(h, out owner);
      if (owner == pid && ClassOf(h) == "#32770") { tops.Add(h); }
      return true;
    };
    EnumWindows(top, IntPtr.Zero);
    List<Box> boxes = new List<Box>();
    foreach (IntPtr h in tops) {
      Box b = new Box();
      b.Handle = h.ToInt64(); b.Title = TextOf(h); b.Iconic = IsIconic(h); b.Visible = IsWindowVisible(h);
      GetWindowRect(h, out b.R);
      List<IntPtr> kids = new List<IntPtr>();
      EnumProc child = delegate(IntPtr k, IntPtr l) { kids.Add(k); return true; };
      EnumChildWindows(h, child, IntPtr.Zero);
      foreach (IntPtr k in kids) {
        Control c = new Control();
        c.Handle = k.ToInt64(); c.Cls = ClassOf(k); c.Id = GetDlgCtrlID(k); c.Text = TextOf(k);
        GetWindowRect(k, out c.R);
        b.Children.Add(c);
      }
      boxes.Add(b);
    }
    return boxes;
  }
  public static string Esc(string text, int cap) {
    if (text == null) { return "<unread>"; }
    StringBuilder s = new StringBuilder();
    foreach (char ch in text) {
      if (ch == '\\') { s.Append("\\\\"); }
      else if (ch >= ' ' && ch <= '~') { s.Append(ch); }
      else { s.Append("\\u" + ((int)ch).ToString("x4")); }
    }
    string all = s.ToString();
    return all.Length <= cap ? all : all.Substring(0, cap) + "... (" + text.Length + " chars)";
  }
}
"@
function Full([string]$path) { return $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($path) }
function Rect($r) { return '(' + $r.Left + ',' + $r.Top + ',' + $r.Right + ',' + $r.Bottom + ')' }
function Sha([string]$path) { return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() }

# Reads every box of $id. Returns @(lines, exit, text): exit 0, 1 or 2 as the header says; text is the one Static's.
function Read-Boxes([int]$id) {
  [BoxText]::Failure = $null
  $boxes = [BoxText]::Boxes([uint32]$id)
  # Each element is in parentheses: in PowerShell the comma binds before +, so without them the two lines join into one.
  $lines = @(('read at ' + [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fffZ') + ' pid ' + $id), ('BOXES ' + $boxes.Count))
  $text = $null
  $statics = 0
  foreach ($b in $boxes) {
    $lines += ('BOX handle=' + $b.Handle + ' title=[' + [BoxText]::Esc($b.Title, 160) + '] iconic=' + $b.Iconic +
      ' visible=' + $b.Visible + ' rect=' + (Rect $b.R) + ' children ' + $b.Children.Count)
    foreach ($c in $b.Children) {
      $chars = 'unread'
      if ($null -ne $c.Text) { $chars = [string]$c.Text.Length }
      $lines += ('CHILD class=' + $c.Cls + ' id=' + $c.Id + ' rect=' + (Rect $c.R) + ' chars=' + $chars +
        ' text=[' + [BoxText]::Esc($c.Text, 160) + ']')
      if ($boxes.Count -eq 1 -and $c.Cls -eq 'Static' -and $null -ne $c.Text -and $c.Text.Length -gt 0) {
        $statics += 1
        $text = $c.Text
      }
    }
  }
  # PowerShell stores $null in a .NET string field as "", so an empty Failure means no failure; every failure text is non-empty.
  if (-not [string]::IsNullOrEmpty([BoxText]::Failure)) {
    $lines += ('READ_FAILED ' + [BoxText]::Failure)
    return ,@($lines, 2, $null)
  }
  if ($boxes.Count -ne 1) { $lines += ('TEXT none: boxes ' + $boxes.Count); return ,@($lines, 1, $null) }
  if ($statics -ne 1) { $lines += ('TEXT none: Static controls with text ' + $statics); return ,@($lines, 1, $null) }
  return ,@($lines, 0, $text)
}

function Write-New([string]$path, [string[]]$lines) {
  if (Test-Path -LiteralPath $path) { Write-Output ('BOXTEXT_FAILED exists: ' + $path); exit 2 }
  [IO.File]::WriteAllLines($path, $lines, (New-Object Text.ASCIIEncoding))
}

$dash = [string][char]0x2014
$dots = [string][char]0x2026
$selftestTitle = 'ComplyEaze Bridge ' + $dash + ' boxtext selftest'
$selftestText = 'Line one ' + $dash + ' synthetic.' + "`n" + "`n" + 'Line three, cut ' + $dots + ' (+2 characters).' + "`n" + 'Last line \ end'

if ($Mode -eq 'showbox') {
  # MB_YESNOCANCEL 0x3, MB_DEFBUTTON2 0x100, MB_ICONWARNING 0x30; closes itself after 20 s.
  [void][BoxText]::MessageBoxTimeoutW([IntPtr]::Zero, $selftestText, $selftestTitle, 0x133, 0, 20000)
  exit 0
}
if ($Out -eq '') { Write-Output 'BOXTEXT_FAILED no -Out'; exit 2 }
$Out = Full $Out
if (Test-Path -LiteralPath $Out) { Write-Output ('BOXTEXT_FAILED exists: ' + $Out); exit 2 }

if ($Mode -eq 'read') {
  if ($ProcId -le 0 -or $TextOut -eq '') { Write-Output 'BOXTEXT_FAILED usage: -ProcId and -TextOut are needed'; exit 2 }
  $TextOut = Full $TextOut
  if (Test-Path -LiteralPath $TextOut) { Write-Output ('BOXTEXT_FAILED exists: ' + $TextOut); exit 2 }
  $read = Read-Boxes $ProcId
  $lines = $read[0]
  if ($read[1] -eq 0) {
    [IO.File]::WriteAllText($TextOut, $read[2], (New-Object Text.UTF8Encoding($false)))
    $lines += ('TEXT ' + [IO.Path]::GetFileName($TextOut) + ' chars ' + $read[2].Length + ' sha256 ' + (Sha $TextOut))
  }
  Write-New $Out $lines
  $lines
  exit $read[1]
}

if ($Mode -eq 'selftest') {
  $shell = Join-Path $PSHOME 'powershell.exe'
  $child = Start-Process -FilePath $shell -ArgumentList @('-NoProfile', '-File', ('"' + $PSCommandPath + '"'), '-Mode', 'showbox') -WindowStyle Hidden -PassThru
  $lines = @('selftest child pid ' + $child.Id)
  $read = $null
  for ($i = 0; $i -lt 20; $i++) {
    Start-Sleep -Milliseconds 500
    $try = Read-Boxes $child.Id
    if ($try[1] -ne 1) { $read = $try; break }
  }
  $wrong = 0
  if ($null -eq $read) {
    $lines += 'selftest NO_BOX within 10 s'
    $wrong = -1
  } else {
    $lines += $read[0]
    if ($read[1] -eq 2) { $wrong = -1 }
  }
  if ($wrong -eq 0) {
    $boxes = [BoxText]::Boxes([uint32]$child.Id)
    $b = $boxes[0]
    $buttons = @($b.Children | Where-Object { $_.Cls -eq 'Button' } | ForEach-Object { [string]$_.Id + '=' + $_.Text }) -join ' '
    $cases = @(
      @('title', ($b.Title -ceq $selftestTitle)),
      @('text', ($read[2] -ceq $selftestText)),
      @('buttons', ($buttons -ceq '6=&Yes 7=&No 2=Cancel')),
      @('not iconic', (-not $b.Iconic)),
      @('listing line 1', ([string]$read[0][0] -cmatch '^read at \S+ pid [0-9]+$')),
      @('listing line 2', ([string]$read[0][1] -ceq 'BOXES 1')))
    foreach ($case in $cases) {
      $word = 'WRONG'
      if ($case[1]) { $word = 'right' } else { $wrong += 1 }
      $lines += ('case ' + $case[0] + ': ' + $word)
    }
    $lines += ('buttons read ' + $buttons)
  }
  if (-not $child.WaitForExit(30000)) { $lines += 'selftest child NOT EXITED within 30 s'; if ($wrong -ge 0) { $wrong += 1 } }
  else { $lines += ('selftest child exited code ' + $child.ExitCode) }
  if ($wrong -lt 0) { $lines += 'selftest READ_FAILED'; Write-New $Out $lines; $lines; exit 2 }
  $lines += ('selftest wrong ' + $wrong)
  Write-New $Out $lines
  $lines
  if ($wrong -eq 0) { exit 0 } else { exit 1 }
}
Write-Output ('BOXTEXT_FAILED unknown -Mode ' + $Mode)
exit 2

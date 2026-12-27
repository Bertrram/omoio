using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Text;
using System.Threading;
using System.Runtime.InteropServices;
// Notes when each Omoio and each installer of it starts and ends, and which
// windows they put up, every 20 ms from the moment it is made.
public class Watch {
  delegate bool Each(IntPtr w, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder s, int n);
  public readonly List<string> Lines = new List<string>();
  public readonly List<int> InstallerExits = new List<int>();
  public int Installers;
  volatile bool stop;
  readonly DateTime from = DateTime.Now;
  readonly Dictionary<int, Process> alive = new Dictionary<int, Process>();
  readonly HashSet<int> gone = new HashSet<int>();
  readonly HashSet<string> seen = new HashSet<string>();
  void Say(DateTime at, string what) { lock (Lines) Lines.Add(string.Format("{0,8:0.00} s  {1}", (at - from).TotalSeconds, what)); }
  static bool Installer(string name) { return name.IndexOf("installer", StringComparison.OrdinalIgnoreCase) >= 0 || name.IndexOf("setup", StringComparison.OrdinalIgnoreCase) >= 0; }
  public Watch() { var t = new Thread(Run); t.IsBackground = true; t.Start(); }
  public void Stop() { stop = true; Thread.Sleep(100); }
  void Run() {
    bool first = true;
    while (!stop) {
      foreach (var p in Process.GetProcesses()) {
        if (!p.ProcessName.StartsWith("omoio", StringComparison.OrdinalIgnoreCase) || alive.ContainsKey(p.Id) || gone.Contains(p.Id)) { p.Dispose(); continue; }
        try { var h = p.Handle; } catch { }
        alive[p.Id] = p;
        DateTime at = DateTime.Now; try { at = p.StartTime; } catch { }
        if (Installer(p.ProcessName)) Installers++;
        Say(first ? DateTime.Now : at, (first ? "already running: " : "started: ") + p.ProcessName + " " + p.Id);
      }
      foreach (var id in new List<int>(alive.Keys)) {
        var p = alive[id];
        try {
          if (!p.HasExited) continue;
          // For a moment after a program ends Windows gives no time for it.
          var at = p.ExitTime; if (at < from) at = DateTime.Now;
          Say(at, "ended: " + p.ProcessName + " " + id + " with " + p.ExitCode);
          if (Installer(p.ProcessName)) lock (Lines) InstallerExits.Add(p.ExitCode);
        } catch (Exception e) { Say(DateTime.Now, "ended: " + id + " (" + e.Message + ")"); }
        alive.Remove(id); gone.Add(id);
      }
      EnumWindows((w, x) => {
        uint pid; GetWindowThreadProcessId(w, out pid);
        if (!alive.ContainsKey((int)pid) || !IsWindowVisible(w)) return true;
        var t = new StringBuilder(200); GetWindowText(w, t, 200);
        var c = new StringBuilder(200); GetClassName(w, c, 200);
        if (t.Length > 0 && seen.Add(w + t.ToString())) Say(DateTime.Now, "window of " + pid + ": '" + t + "' (" + c + ")");
        return true;
      }, IntPtr.Zero);
      first = false;
      Thread.Sleep(20);
    }
  }
}

# Starts a program and records every TCP and UDP socket of it and of the programs it starts. Needs no
# administrator rights. Rows of other programs are dropped before anything is kept.
#
# It asks Windows for the socket tables again and again, so a TCP connection that opens and ends between two
# looks is missed. For UDP, Windows lists the socket but not whom it talks to. A name lookup that goes
# through the Windows DNS service belongs to that service and is not seen here.
param(
  [Parameter(Mandatory)][string]$Exe,
  [string]$Arguments = '',
  [Parameter(Mandatory)][string]$Out,
  [int]$MaxMinutes = 30
)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Net;
using System.Runtime.InteropServices;
using System.Threading;

public static class Watch {
  [DllImport("iphlpapi.dll")] static extern uint GetExtendedTcpTable(IntPtr table, ref int size, bool order, int family, int kind, uint reserved);
  [DllImport("iphlpapi.dll")] static extern uint GetExtendedUdpTable(IntPtr table, ref int size, bool order, int family, int kind, uint reserved);
  [DllImport("kernel32.dll")] static extern IntPtr CreateToolhelp32Snapshot(uint flags, uint id);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32FirstW(IntPtr snapshot, ref Entry entry);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32NextW(IntPtr snapshot, ref Entry entry);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Entry {
    public uint Size, Usage, Id; public IntPtr Heap; public uint Module, Threads, Parent; public int Priority; public uint Flags;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string Name;
  }
  static readonly string[] States = { "", "closed", "listen", "syn-sent", "syn-received", "established", "fin-wait-1", "fin-wait-2", "close-wait", "closing", "last-ack", "time-wait", "delete" };

  public static readonly SortedDictionary<string, string> Seen = new SortedDictionary<string, string>();
  public static readonly SortedDictionary<string, int> Programs = new SortedDictionary<string, int>();
  public static readonly SortedSet<string> NetworkModules = new SortedSet<string>();
  public static long Looks; public static double LongestGapMs, Seconds;

  static void Tree(Dictionary<uint, string> mine) {
    IntPtr snapshot = CreateToolhelp32Snapshot(2, 0);
    var all = new List<Entry>(); var entry = new Entry(); entry.Size = (uint)Marshal.SizeOf(typeof(Entry));
    for (bool more = Process32FirstW(snapshot, ref entry); more; more = Process32NextW(snapshot, ref entry)) all.Add(entry);
    CloseHandle(snapshot);
    var alive = new HashSet<uint>(); foreach (var one in all) alive.Add(one.Id);
    foreach (var id in new List<uint>(mine.Keys)) if (!alive.Contains(id)) mine.Remove(id);
    for (bool grew = true; grew; ) { grew = false;
      foreach (var one in all) if (!mine.ContainsKey(one.Id) && mine.ContainsKey(one.Parent)) {
        mine[one.Id] = one.Name; int count; Programs.TryGetValue(one.Name, out count); Programs[one.Name] = count + 1; grew = true; } }
  }

  static void Table(Dictionary<uint, string> mine, bool tcp, bool six, double at) {
    int size = 0, family = six ? 23 : 2, kind = tcp ? 5 : 1;
    if (tcp) GetExtendedTcpTable(IntPtr.Zero, ref size, false, family, kind, 0); else GetExtendedUdpTable(IntPtr.Zero, ref size, false, family, kind, 0);
    size += 4096; IntPtr table = Marshal.AllocHGlobal(size);
    try {
      if ((tcp ? GetExtendedTcpTable(table, ref size, false, family, kind, 0) : GetExtendedUdpTable(table, ref size, false, family, kind, 0)) != 0) return;
      int rows = Marshal.ReadInt32(table), width = tcp ? (six ? 56 : 24) : (six ? 28 : 12);
      for (int i = 0; i < rows; i++) {
        IntPtr row = IntPtr.Add(table, 4 + i * width);
        string name; if (!mine.TryGetValue((uint)Marshal.ReadInt32(row, width - 4), out name)) continue;
        string line;
        if (tcp) {
          int state = Marshal.ReadInt32(row, six ? 48 : 0);
          string near = six ? Six(row, 0) + Port(row, 20) : Four(row, 4) + Port(row, 8), far = six ? Six(row, 24) + Port(row, 44) : Four(row, 12) + Port(row, 16);
          line = state == 2 ? name + " tcp listens on " + near : name + " tcp " + far + " (" + States[state] + ")";
        } else line = name + " udp socket at " + (six ? Six(row, 0) + Port(row, 20) : Four(row, 0) + Port(row, 4));
        if (!Seen.ContainsKey(line)) Seen[line] = at.ToString("0.0", System.Globalization.CultureInfo.InvariantCulture);
      }
    } finally { Marshal.FreeHGlobal(table); }
  }
  static string Four(IntPtr row, int at) { var b = new byte[4]; Marshal.Copy(IntPtr.Add(row, at), b, 0, 4); return new IPAddress(b).ToString(); }
  static string Six(IntPtr row, int at) { var b = new byte[16]; Marshal.Copy(IntPtr.Add(row, at), b, 0, 16); return "[" + new IPAddress(b) + "]"; }
  static string Port(IntPtr row, int at) { return ":" + ((Marshal.ReadByte(row, at) << 8) | Marshal.ReadByte(row, at + 1)); }

  public static void Run(Process app, int maxMinutes) {
    var mine = new Dictionary<uint, string>(); mine[(uint)app.Id] = app.ProcessName + ".exe"; Programs[app.ProcessName + ".exe"] = 1;
    var clock = Stopwatch.StartNew(); double last = 0, modules = 0;
    while (mine.Count > 0 && clock.Elapsed.TotalMinutes < maxMinutes) {
      double now = clock.Elapsed.TotalMilliseconds; if (Looks > 0) LongestGapMs = Math.Max(LongestGapMs, now - last); last = now; Looks++;
      Tree(mine);
      foreach (bool tcp in new[] { true, false }) foreach (bool six in new[] { false, true }) Table(mine, tcp, six, now / 1000);
      // Windows loads mswsock.dll when a program makes its first socket.
      if (now > modules) { modules = now + 1000; try { app.Refresh(); foreach (ProcessModule one in app.Modules) { string name = one.ModuleName.ToLowerInvariant(); if (name == "mswsock.dll" || name == "winhttp.dll" || name == "wininet.dll" || name == "dnsapi.dll") NetworkModules.Add(name); } } catch (Exception) { } }
      Thread.Sleep(5);
    }
    Seconds = clock.Elapsed.TotalSeconds;
  }
}
'@
$start = New-Object Diagnostics.ProcessStartInfo $Exe, $Arguments
$start.UseShellExecute = $false
$app = [Diagnostics.Process]::Start($start)
"started $($app.Id)"
[Watch]::Run($app, $MaxMinutes)
[ordered]@{
  seconds = [Math]::Round([Watch]::Seconds); looks = [Watch]::Looks; longestGapMs = [Math]::Round([Watch]::LongestGapMs)
  programs = [Watch]::Programs; modulesOfTheProgram = @([Watch]::NetworkModules)
  sockets = @([Watch]::Seen.GetEnumerator() | ForEach-Object { [ordered]@{ at = $_.Value; what = $_.Key } })
} | ConvertTo-Json -Depth 4 | Out-File -Encoding utf8 $Out

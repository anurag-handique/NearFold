//! Crashes the real Tesseract while the PDF reader runs it, and looks for a Windows crash report.
//! A control, the same program under another name without protection, must leave a dump.
//! Only for a machine that is thrown away: it makes Windows keep full dumps.
#![cfg(windows)]

mod common;

use common::*;
use nearfold_extract_pdf::{Limits, Ocr, Options, Problem};
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use std::{env, thread};

const CREATE_DEFAULT_ERROR_MODE: u32 = 0x0400_0000;

/// Starts a thread at an address that does not exist in every process of this name, once each.
const INJECT: &str = r#"
Add-Type -Namespace N -Name K -MemberDefinition @'
[DllImport("kernel32.dll", SetLastError=true)] public static extern IntPtr CreateRemoteThread(IntPtr p, IntPtr a, UIntPtr s, IntPtr start, IntPtr arg, uint flags, IntPtr id);
[DllImport("kernel32.dll")] public static extern bool GetExitCodeProcess(IntPtr p, out uint code);
'@
$seen = @{}
Write-Output ready
while ($true) {
  foreach ($p in Get-Process -Name $env:TARGET -ErrorAction SilentlyContinue) {
    if ($seen[$p.Id]) { continue }
    $seen[$p.Id] = $true
    $handle = $p.Handle
    # Until it has loaded its language data and is at work on the picture.
    while (-not $p.HasExited -and $p.WorkingSet64 -lt ([int]$env:HOLDS * 1MB)) { Start-Sleep -Milliseconds 2; $p.Refresh() }
    $mb = [int]($p.WorkingSet64 / 1MB)
    $thread = [N.K]::CreateRemoteThread($handle, 0, 0, [IntPtr]16, 0, 0, 0)
    $null = $p.WaitForExit(30000)
    $code = 0
    $null = [N.K]::GetExitCodeProcess($handle, [ref]$code)
    Write-Output ("pid {0} held {1} MB, thread {2}, exit 0x{3:X8}" -f $p.Id, $mb, ($thread -ne [IntPtr]::Zero), $code)
  }
  Start-Sleep -Milliseconds 20
}
"#;

struct Injector(Child);

impl Injector {
    fn start(target: &str, holds: u32) -> Self {
        let mut child = Command::new("pwsh")
            .args(["-NoProfile", "-Command", INJECT])
            .env("TARGET", target)
            .env("HOLDS", holds.to_string())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "ready");
        thread::spawn(move || out.lines().map_while(Result::ok).for_each(|l| println!("  {l}")));
        Self(child)
    }
}

impl Drop for Injector {
    fn drop(&mut self) {
        thread::sleep(Duration::from_secs(1));
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn files(folder: &Path, into: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => files(&entry.path(), into),
            _ => into.push(entry.path()),
        }
    }
}

fn reports() -> Vec<PathBuf> {
    let mut all = Vec::new();
    for (variable, rest) in [
        ("LOCALAPPDATA", r"Microsoft\Windows\WER"),
        ("ProgramData", r"Microsoft\Windows\WER"),
        ("LOCALAPPDATA", "CrashDumps"),
    ] {
        files(&Path::new(&env::var_os(variable).unwrap()).join(rest), &mut all);
    }
    all
}

fn about(path: &Path, program: &str) -> bool {
    let bytes = fs::read(path).unwrap_or_default();
    let narrow = String::from_utf8_lossy(&bytes).to_lowercase();
    let wide: Vec<u16> = bytes.as_chunks().0.iter().map(|p| u16::from_le_bytes(*p)).collect();
    path.to_string_lossy().to_lowercase().contains(&program[..16])
        || (path.extension().is_some_and(|e| e == "wer")
            && (narrow.contains(program) || String::from_utf16_lossy(&wide).to_lowercase().contains(program)))
}

#[test]
#[ignore = "needs Tesseract and a machine that is thrown away"]
fn real_tesseract_leaves_no_report() {
    if env::var_os("FROM_DESKTOP").is_none() {
        // The error mode that an app started from the desktop has.
        let status = Command::new(env::current_exe().unwrap())
            .args(["--ignored", "--nocapture"])
            .env("FROM_DESKTOP", "1")
            .creation_flags(CREATE_DEFAULT_ERROR_MODE)
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    assert!(env::var_os("GITHUB_ACTIONS").is_some(), "not on someone's own PC");
    let key = r"HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps";
    assert!(Command::new("reg")
        .args(["add", key, "/v", "DumpType", "/t", "REG_DWORD", "/d", "2", "/f"])
        .status()
        .unwrap()
        .success());

    let source = PathBuf::from(env::var_os("NEARFOLD_TESSERACT").unwrap());
    let data = PathBuf::from(env::var_os("NEARFOLD_TESSDATA").unwrap());
    let folder = tempfile::tempdir().unwrap();
    let worker = install(folder.path());
    let program = folder.path().join("nearfold-tesseract.exe");
    fs::copy(&source, &program).unwrap();
    let mut options = Options {
        ocr: Some(Ocr {
            program,
            data: data.clone(),
            temporary: folder.path().join("temporary"),
            languages: vec!["eng".into(), "hin".into()],
        }),
        ..Options::default()
    };
    let scan = fs::File::open(fixture("scan.pdf")).unwrap();
    let before = reports();

    println!("real Tesseract, crashed by a bad address:");
    {
        let _injector = Injector::start("nearfold-tesseract", 40);
        let (result, pages) = read_with(&worker, &scan, &options);
        assert_eq!(result, Ok(4));
        for page in &pages {
            println!("  page {}: {:?}, {} characters", page.number, page.problem, page.text.len());
        }
        assert!(pages.iter().all(|p| p.problem == Some(Problem::OcrFailed)), "a page was not crashed");
    }

    for megabytes in [24_u64, 40, 56] {
        options.limits = Limits { ocr_memory_bytes: megabytes << 20, ..Limits::default() };
        let (result, pages) = read_with(&worker, &scan, &options);
        let problems: Vec<_> = pages.iter().map(|p| p.problem).collect();
        println!("real Tesseract out of memory at {megabytes} MB: {result:?} {problems:?}");
    }

    println!("control, the same program without protection:");
    let control = folder.path().join("nearfold-control-ocr.exe");
    fs::copy(&source, &control).unwrap();
    {
        let _injector = Injector::start("nearfold-control-ocr", 0);
        let mut child = Command::new(&control)
            .args(["stdin", "stdout", "--tessdata-dir"])
            .arg(&data)
            .args(["-l", "eng"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .creation_flags(CREATE_DEFAULT_ERROR_MODE)
            .spawn()
            .unwrap();
        // Held open, so that it waits for its picture and does not end by itself. `wait` would close it.
        let stdin = child.stdin.take();
        assert!(!child.wait().unwrap().success());
        drop(stdin);
    }

    // The control crashed last, so when its dump is there, earlier ones would be too.
    let new = || reports().into_iter().filter(|p| !before.contains(p)).collect::<Vec<_>>();
    let dumped = |list: &[PathBuf]| {
        list.iter().any(|p| about(p, "nearfold-control-ocr") && p.extension().is_some_and(|e| e == "dmp"))
    };
    for _ in 0..90 {
        if dumped(&new()) {
            break;
        }
        thread::sleep(Duration::from_secs(1));
    }
    thread::sleep(Duration::from_secs(15));
    let new = new();
    println!("new report and dump files:");
    for path in &new {
        println!("  {} ({} bytes)", path.display(), fs::metadata(path).map_or(0, |m| m.len()));
    }
    println!("application event log:");
    let _ = Command::new("pwsh")
        .args(["-NoProfile", "-Command", "Get-WinEvent -LogName Application -MaxEvents 200 | Where-Object { $_.Message -match 'nearfold' } | ForEach-Object { '  {0} {1}: {2}' -f $_.Id, $_.ProviderName, (($_.Message -split \"`n\")[0..1] -join ' ') }"])
        .status();
    assert!(dumped(&new), "no dump of the control, so this proves nothing");
    let leaked: Vec<_> = new.iter().filter(|p| about(p, "nearfold-tesseract")).collect();
    assert!(leaked.is_empty(), "reports of the real Tesseract: {leaked:?}");
    println!("PASS: no report or dump of nearfold-tesseract.exe");
}

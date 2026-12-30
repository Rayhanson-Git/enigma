//! acceptance/night_program.yaml: scheduling the night (NP-30 to NP-34). The real launchctl, systemctl and schtasks
//! are never run: the plans are compared as values, and the command gets a stub that logs its arguments.
use enigma_mcp::schedule::{NightJob, NightPlan, System, night_plan};
use std::path::{Path, PathBuf};

fn text<'p>(plan: &'p NightPlan, name: &str) -> &'p str {
    plan.files.iter().find(|(path, _)| path.file_name().unwrap().to_string_lossy() == name).map(|(_, text)| text.as_str()).unwrap_or_else(|| panic!("no file {name}"))
}

fn words(cmd: &[String]) -> Vec<&str> {
    cmd.iter().map(String::as_str).collect()
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

fn job<'a>(home: &'a str, program: &'a str, vault: &'a str, at: (u32, u32), run: &'a [String], morning: &'a [String]) -> NightJob<'a> {
    NightJob { home: Path::new(home), program: Path::new(program), vault: Path::new(vault), at, run, morning }
}

#[test]
fn schedule_night_np_30() {
    let (run, morning) = (strings(&["--max-moves", "5", "--home", "/n h"]), strings(&["--home", "/n h"]));
    let plan = night_plan(System::Mac, &job("/homes/h", "/opt/bin/enigma-night", "/data/A & B vault", (3, 30), &run, &morning));
    assert_eq!(plan.files.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(), [PathBuf::from("/homes/h/Library/LaunchAgents/com.enigma.night.plist"), PathBuf::from("/homes/h/Library/LaunchAgents/com.enigma.morning.plist")]);
    let night = text(&plan, "com.enigma.night.plist");
    for part in [
        "<key>Label</key><string>com.enigma.night</string>",
        "    <string>/opt/bin/enigma-night</string>\n    <string>run</string>\n    <string>/data/A &amp; B vault</string>\n    <string>--max-moves</string>\n    <string>5</string>\n    <string>--home</string>\n    <string>/n h</string>\n  </array>",
        "<key>Hour</key><integer>3</integer><key>Minute</key><integer>30</integer>",
        "<key>StandardOutPath</key><string>/homes/h/.enigma-mcp/night-task.log</string>",
        "<key>StandardErrorPath</key><string>/homes/h/.enigma-mcp/night-task.log</string>",
        "<key>PATH</key><string>/homes/h/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin</string>",
    ] {
        assert!(night.contains(part), "{part}\n{night}");
    }
    let check = text(&plan, "com.enigma.morning.plist");
    for part in ["<string>com.enigma.morning</string>", "    <string>morning</string>\n    <string>/data/A &amp; B vault</string>\n    <string>--home</string>\n    <string>/n h</string>\n  </array>", "<key>Hour</key><integer>5</integer><key>Minute</key><integer>5</integer>"] {
        assert!(check.contains(part), "{part}\n{check}");
    }
    assert_eq!(plan.load.len(), 2);
    // the file is compared as a path: worked out on Windows, the plan joins its folders with a backslash
    assert_eq!((plan.load[0][1].as_str(), Path::new(&plan.load[0][3]), plan.load[0].len()), ("bootstrap", Path::new("/homes/h/Library/LaunchAgents/com.enigma.night.plist"), 4));
    assert!(plan.load[0][2].starts_with("gui/") && plan.unload[0][2] == format!("{}/com.enigma.night", plan.load[0][2]) && plan.unload[1][2].ends_with("/com.enigma.morning"));
    assert_eq!((plan.unload[0][1].as_str(), plan.unload.len()), ("bootout", 2));
    let late = night_plan(System::Mac, &job("/h", "/n", "/v", (23, 10), &[], &[]));
    assert!(text(&late, "com.enigma.morning.plist").contains("<key>Hour</key><integer>0</integer><key>Minute</key><integer>45</integer>"));
    // the system's own reader takes both files as property lists
    #[cfg(target_os = "macos")]
    for (path, text) in &plan.files {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(path.file_name().unwrap());
        std::fs::write(&file, text).unwrap();
        let o = std::process::Command::new("/usr/bin/plutil").arg("-lint").arg(&file).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    }
}

#[test]
fn schedule_night_np_31() {
    let (run, morning) = (strings(&["--alert", "/opt/a$b\\c"]), strings(&["--alert", "/opt/a$b\\c"]));
    let plan = night_plan(System::Linux, &job("/homes/h", "/opt/my bin/enigma-night", "/data/50% \"done\"", (3, 30), &run, &morning));
    let names: Vec<String> = plan.files.iter().map(|(p, _)| p.strip_prefix("/homes/h/.config/systemd/user").unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["enigma-night.service", "enigma-night.timer", "enigma-morning.service", "enigma-morning.timer"]);
    let service = text(&plan, "enigma-night.service");
    assert!(service.contains("Type=oneshot\n") && service.contains("Environment=\"PATH=/homes/h/.local/bin:/usr/local/bin:/usr/bin:/bin\"\n"), "{service}");
    assert!(service.contains("ExecStart=\"/opt/my bin/enigma-night\" \"run\" \"/data/50%% \\\"done\\\"\" \"--alert\" \"/opt/a$$b\\\\c\"\n"), "{service}");
    assert!(text(&plan, "enigma-morning.service").contains("\" \"morning\" \"/data/50%% \\\"done\\\"\" \"--alert\" \"/opt/a$$b\\\\c\"\n"));
    let timer = text(&plan, "enigma-night.timer");
    assert!(timer.contains("OnCalendar=*-*-* 03:30:00\n") && timer.contains("Persistent=true\n") && timer.contains("WantedBy=timers.target\n"), "{timer}");
    let check = text(&plan, "enigma-morning.timer");
    assert!(check.contains("OnCalendar=*-*-* 05:05:00\n") && !check.contains("Persistent"), "{check}");
    let odd = night_plan(System::Linux, &job("/homes/h%x$y", "/n", "/v", (3, 30), &[], &[]));
    assert!(text(&odd, "enigma-night.service").contains("Environment=\"PATH=/homes/h%%x$y/.local/bin:/usr/local/bin:/usr/bin:/bin\"\n"));
    assert_eq!(plan.load.iter().map(|c| words(c)[1..].to_vec()).collect::<Vec<_>>(), [vec!["--user", "daemon-reload"], vec!["--user", "enable", "--now", "enigma-night.timer", "enigma-morning.timer"]]);
    assert_eq!(plan.unload.iter().map(|c| words(c)[1..].to_vec()).collect::<Vec<_>>(), [vec!["--user", "disable", "--now", "enigma-night.timer", "enigma-morning.timer"]]);
}

#[test]
fn schedule_night_np_32() {
    let (run, morning) = (strings(&["--home", r"D:\Night Home", "--max-moves", "5", "--root", r"E:\Snap Shots\"]), strings(&["--home", r"D:\Night Home"]));
    let plan = night_plan(System::Windows, &job(r"C:\Users\h", r"C:\Program Files\Enigma\enigma-night.exe", r"D:\My Vault", (3, 30), &run, &morning));
    assert!(plan.files.is_empty());
    assert_eq!(words(&plan.load[0])[1..], ["/Create", "/TN", "Enigma night", "/SC", "DAILY", "/ST", "03:30", "/TR", r#""C:\Program Files\Enigma\enigma-night.exe" run "D:\My Vault" --home "D:\Night Home" --max-moves 5 --root "E:\Snap Shots\\""#, "/F"]);
    assert_eq!(words(&plan.load[1])[1..], ["/Create", "/TN", "Enigma morning check", "/SC", "DAILY", "/ST", "05:05", "/TR", r#""C:\Program Files\Enigma\enigma-night.exe" morning "D:\My Vault" --home "D:\Night Home""#, "/F"]);
    assert_eq!(plan.unload.iter().map(|c| words(c)[1..].to_vec()).collect::<Vec<_>>(), [vec!["/Delete", "/TN", "Enigma night", "/F"], vec!["/Delete", "/TN", "Enigma morning check", "/F"]]);
    let root = night_plan(System::Windows, &job(r"C:\Users\h", r"C:\e\enigma-night.exe", "D:\\", (3, 30), &[], &[]));
    assert_eq!(root.load[0][9], r#""C:\e\enigma-night.exe" run "D:\\""#);
}

#[cfg(unix)]
mod command {
    use super::*;
    use std::process::{Command, Output};
    use tempfile::TempDir;

    const SYSTEMS: [(&str, System); 3] = [("macos", System::Mac), ("linux", System::Linux), ("windows", System::Windows)];

    struct S(TempDir, &'static str, System);

    impl S {
        fn new((name, system): (&'static str, System)) -> S {
            let d = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(d.path().join("home")).unwrap();
            std::fs::create_dir_all(d.path().join("vault")).unwrap();
            let stub = d.path().join("scheduler");
            let p = |name: &str| d.path().join(name).display().to_string();
            std::fs::write(&stub, format!("#!/bin/sh\necho \"$*\" >> '{}'\nexit $(cat '{}' 2>/dev/null || echo 0)\n", p("calls"), p("exit-code"))).unwrap();
            std::fs::set_permissions(&stub, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            S(d, name, system)
        }
        fn home(&self) -> PathBuf {
            self.0.path().join("home")
        }
        fn vault(&self) -> String {
            self.0.path().join("vault").to_string_lossy().into_owned()
        }
        fn fail_with(&self, code: i32) {
            std::fs::write(self.0.path().join("exit-code"), code.to_string()).unwrap();
        }
        fn go(&self, args: &[&str]) -> Output {
            let mut c = Command::new(env!("CARGO_BIN_EXE_enigma-mcp"));
            for (k, _) in std::env::vars().filter(|(k, _)| k.starts_with("ENIGMA_")) {
                c.env_remove(k);
            }
            let stub = self.0.path().join("scheduler");
            c.arg("schedule").args(args).env("HOME", self.home()).env("ENIGMA_SCHEDULE_AS", self.1);
            c.env("ENIGMA_LAUNCHCTL", &stub).env("ENIGMA_SYSTEMCTL", &stub).env("ENIGMA_SCHTASKS", &stub).output().unwrap()
        }
        /// The scheduler refuses this one word and does the rest.
        fn refuse(&self, word: &str) {
            let calls = self.0.path().join("calls");
            std::fs::write(self.0.path().join("scheduler"), format!("#!/bin/sh\necho \"$*\" >> '{}'\n[ \"$1\" != {word} ] || {{ echo 'Access is denied.' >&2; exit 1; }}\n", calls.display())).unwrap();
        }
        fn calls(&self) -> Vec<String> {
            std::fs::read_to_string(self.0.path().join("calls")).map(|t| t.lines().map(String::from).collect()).unwrap_or_default()
        }
        fn plan(&self, at: (u32, u32), run: &[String], morning: &[String]) -> NightPlan {
            let night = Path::new(env!("CARGO_BIN_EXE_enigma-mcp")).canonicalize().unwrap().with_file_name("enigma-night");
            night_plan(self.2, &NightJob { home: &self.home(), program: &night, vault: &self.0.path().join("vault").canonicalize().unwrap(), at, run, morning })
        }
        /// The plan's files as they are on disk: their text, or nothing.
        fn written(&self, plan: &NightPlan) -> Vec<Option<String>> {
            plan.files.iter().map(|(path, _)| std::fs::read_to_string(path).ok()).collect()
        }
    }

    fn said(cmds: &[Vec<String>]) -> Vec<String> {
        cmds.iter().map(|c| c[1..].join(" ")).collect()
    }

    fn texts(plan: &NightPlan) -> Vec<Option<String>> {
        plan.files.iter().map(|(_, text)| Some(text.clone())).collect()
    }

    fn out(o: &Output) -> String {
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    fn err(o: &Output) -> String {
        String::from_utf8_lossy(&o.stderr).into_owned()
    }

    #[test]
    fn schedule_night_np_33() {
        for system in SYSTEMS {
            let s = S::new(system);
            let (vault, files) = (s.vault(), system.1 != System::Windows);
            let (plan, later, last) = (s.plan((3, 30), &[], &[]), s.plan((4, 0), &[], &[]), s.plan((5, 0), &[], &[]));
            let o = s.go(&["print", "--job", "night", &vault]);
            assert_eq!(o.status.code(), Some(0), "{} {}", system.0, err(&o));
            for (path, text) in &plan.files {
                assert!(out(&o).contains(text.as_str()) && out(&o).contains(&format!("# would write {}", path.display())), "{}", out(&o));
            }
            assert_eq!(out(&o).lines().filter(|l| l.starts_with("# would run: ")).count(), plan.load.len(), "{}", out(&o));
            assert!(files || (out(&o).contains("/Create /TN 'Enigma night' /SC DAILY /ST 03:30 /TR ") && out(&o).contains("/Create /TN 'Enigma morning check' /SC DAILY /ST 05:05 /TR ")), "{}", out(&o));
            assert!(s.calls().is_empty() && s.written(&plan).iter().all(Option::is_none));
            // install writes the plan's files and runs its load commands
            let o = s.go(&["install", "--job", "night", &vault]);
            assert_eq!(o.status.code(), Some(0), "{} {}", system.0, err(&o));
            assert!(out(&o).contains("scheduled: the night at 03:30, the morning check at 05:05\n"), "{}", out(&o));
            assert_eq!(out(&o).contains("loginctl enable-linger"), system.1 == System::Linux);
            let mut calls = said(&plan.load);
            assert_eq!((s.written(&plan), s.calls()), (texts(&plan), calls.clone()), "{}", system.0);
            // again: nothing to do where there are files; a task is made again
            let o = s.go(&["install", "--job", "night", &vault]);
            assert_eq!((o.status.code(), out(&o).starts_with("already installed: ")), (Some(0), files));
            calls.extend(if files { vec![] } else { said(&plan.load) });
            assert_eq!(s.calls(), calls);
            // another time needs --force where there are files
            let o = s.go(&["install", "--job", "night", &vault, "--at", "04:00"]);
            assert_eq!(o.status.code(), Some(if files { 2 } else { 0 }));
            assert_eq!(err(&o).contains("exists and differs from what this command would install; re-run with --force to replace it"), files);
            calls.extend(if files { vec![] } else { said(&later.load) });
            assert_eq!((s.written(&plan), s.calls()), (texts(&plan), calls.clone()));
            let o = s.go(&["install", "--job", "night", &vault, "--at", "04:00", "--force"]);
            assert_eq!(o.status.code(), Some(0), "{}", err(&o));
            calls.extend(if files { said(&plan.unload) } else { vec![] });
            calls.extend(said(&later.load));
            assert_eq!((s.written(&later), s.calls()), (texts(&later), calls));
            // a load that fails leaves nothing behind, so the next plain install starts clean
            s.fail_with(5);
            let o = s.go(&["install", "--job", "night", &vault, "--at", "05:00", "--force"]);
            assert_eq!(o.status.code(), Some(1));
            assert!(err(&o).contains("failed (exit 5)") && err(&o).contains("the night is not scheduled"), "{}", err(&o));
            assert!(s.written(&last).iter().chain(&s.written(&later)).all(Option::is_none), "{}", system.0);
            assert!(s.calls().ends_with(&said(&last.unload)), "what was loaded is unloaded again: {:?}", s.calls());
            s.fail_with(0);
            let before = s.calls().len();
            let o = s.go(&["install", "--job", "night", &vault, "--at", "05:00"]);
            assert_eq!(o.status.code(), Some(0), "{}", err(&o));
            assert_eq!((s.written(&last), &s.calls()[before..]), (texts(&last), &said(&last.load)[..]));
            // one file of several by hand: not an install, so no --force is asked for
            if let Some((path, _)) = last.files.last() {
                std::fs::remove_file(path).unwrap();
                let o = s.go(&["install", "--job", "night", &vault, "--at", "05:00"]);
                assert_eq!((o.status.code(), s.written(&last)), (Some(0), texts(&last)), "{}", err(&o));
            }
            // uninstall: a dry run changes nothing; then it unloads and removes
            let before = s.calls().len();
            let o = s.go(&["uninstall", "--job", "night", "--dry-run"]);
            assert_eq!((o.status.code(), s.calls().len(), s.written(&last)), (Some(0), before, texts(&last)));
            assert_eq!(out(&o).lines().filter(|l| l.starts_with("# would remove ")).count(), last.files.len(), "{}", out(&o));
            let o = s.go(&["uninstall", "--job", "night"]);
            assert_eq!(o.status.code(), Some(0), "{}", err(&o));
            let reload = if system.1 == System::Linux { vec!["--user daemon-reload".to_string()] } else { vec![] };
            assert_eq!(&s.calls()[before..], &[said(&last.unload), reload].concat()[..]);
            assert!(s.written(&last).iter().all(Option::is_none) && last.files.iter().all(|(p, _)| out(&o).contains(&format!("removed: {}\n", p.display()))), "{}", out(&o));
            let before = s.calls().len();
            let o = s.go(&["uninstall", "--job", "night"]);
            assert_eq!(o.status.code(), Some(0));
            assert_eq!((out(&o) == "not installed: night\n", s.calls().len() == before), (files, files), "{}", system.0);
        }
    }

    #[test]
    fn schedule_night_np_34() {
        let s = S::new(SYSTEMS[1]);
        let vault = s.vault();
        for at in ["3:30", "24:00", "12:60", "+3:30", "noon"] {
            assert_eq!(s.go(&["install", "--job", "night", &vault, "--at", at]).status.code(), Some(2), "{at}");
        }
        let o = s.go(&["install", "--job", "night", &vault, "--", "--no-such"]);
        assert!(o.status.code() == Some(2) && err(&o).contains("--no-such"), "{}", err(&o));
        for option in ["--root", "--bin", "--alert", "--home", "--lock", "--snapshot-home", "--state-dir"] {
            let o = s.go(&["install", "--job", "night", &vault, "--", option, "some/where"]);
            assert!(o.status.code() == Some(2) && err(&o).contains(&format!("{option} must be a full path")), "{}", err(&o));
        }
        let o = s.go(&["install", "--job", "night", &vault, "--", "--root=backups"]);
        assert!(o.status.code() == Some(2) && err(&o).contains("--root must be a full path"), "{}", err(&o));
        assert_eq!(s.go(&["install", "--job", "night", &vault, "--", "--keep", "1", "--keep", "2"]).status.code(), Some(2));
        let o = s.go(&["install", "--job", "night", &vault, "--", "--alert", "/opt/a\nb"]);
        assert!(o.status.code() == Some(2) && err(&o).contains("control character"), "{}", err(&o));
        for job in ["librarian", "index"] {
            assert_eq!(s.go(&["install", "--job", job, &vault, "--at", "04:00"]).status.code(), Some(2));
            assert_eq!(s.go(&["install", "--job", job, &vault, "--", "--keep", "3"]).status.code(), Some(2));
        }
        // the check reads the sweep's stamp, written before the steps, so it does not wait for longer steps
        for (extra, at) in [(vec![], "05:05"), (vec!["--", "--no-hear"], "05:05"), (vec!["--", "--hear-minutes=45", "--minutes=120"], "05:05")] {
            let o = s.go(&[vec!["print", "--job", "night", &vault], extra].concat());
            assert!(o.status.code() == Some(0) && out(&o).contains(&format!("OnCalendar=*-*-* {at}:00\n")), "{at}: {}{}", out(&o), err(&o));
        }
        // enigma-night must stand beside enigma-mcp
        let alone = s.0.path().join("alone");
        std::fs::create_dir_all(&alone).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_enigma-mcp"), alone.join("enigma-mcp")).unwrap();
        let o = Command::new(alone.join("enigma-mcp")).args(["schedule", "print", "--job", "night", &vault]).env("HOME", s.home()).env("ENIGMA_SCHEDULE_AS", "linux").output().unwrap();
        assert!(o.status.code() == Some(2) && err(&o).contains("is not there; the night job needs enigma-night beside enigma-mcp"), "{}", err(&o));
        assert!(s.calls().is_empty() && s.written(&s.plan((3, 30), &[], &[])).iter().all(Option::is_none));
        // the night's entry takes every argument, the morning check's those it knows
        let state = s.0.path().join("state").to_string_lossy().into_owned();
        let plan = s.plan((3, 30), &strings(&["--state-dir", &state, "--max-moves", "2"]), &strings(&["--state-dir", &state]));
        let o = s.go(&["print", "--job", "night", &vault, "--", "--state-dir", &state, "--max-moves", "2"]);
        assert_eq!(o.status.code(), Some(0), "{}", err(&o));
        assert!(plan.files.iter().all(|(_, text)| out(&o).contains(text.as_str())), "{}", out(&o));
        assert!(err(&o).contains("no Librarian sweep has run on this vault yet; the night's sweep will refuse until you run"), "{}", err(&o));
        assert!(err(&o).contains("--confirm-first-run --max-moves 0\""), "{}", err(&o));
        // macOS: one job that sweeps
        let s = S::new(SYSTEMS[0]);
        let agents = s.home().join("Library/LaunchAgents");
        std::fs::create_dir_all(&agents).unwrap();
        for other in ["librarian", "index"] {
            std::fs::write(agents.join(format!("com.enigma.{other}.plist")), "x").unwrap();
            let o = s.go(&["install", "--job", "night", &vault]);
            assert!(o.status.code() == Some(2) && err(&o).contains(&format!("com.enigma.{other} is already installed")) && err(&o).contains("the night job includes the sweep"), "{}", err(&o));
            std::fs::remove_file(agents.join(format!("com.enigma.{other}.plist"))).unwrap();
        }
        assert_eq!(s.go(&["install", "--job", "night", &vault]).status.code(), Some(0));
        let o = s.go(&["install", "--job", "librarian", &vault]);
        assert!(o.status.code() == Some(2) && err(&o).contains("com.enigma.night is already installed"), "{}", err(&o));
        // Windows: what a task's command cannot hold
        let s = S::new(SYSTEMS[2]);
        let o = s.go(&["install", "--job", "night", &vault, "--", "--alert", "/opt/a\"b"]);
        assert!(o.status.code() == Some(2) && err(&o).contains("double quote"), "{}", err(&o));
        let o = s.go(&["install", "--job", "night", &vault, "--", "--alert", "/opt/%APPDATA%/x"]);
        assert!(o.status.code() == Some(2) && err(&o).contains("percent sign"), "{}", err(&o));
        let o = s.go(&["install", "--job", "night", &vault, "--", "--home", &format!("/{}", "n".repeat(300))]);
        assert!(o.status.code() == Some(2) && err(&o).contains("261"), "{}", err(&o));
        assert!(s.calls().is_empty());
    }

    #[test]
    fn schedule_night_np_58() {
        // 37 §4: a task that Windows does not let go of is still scheduled, and the command says so
        let s = S::new(SYSTEMS[2]);
        s.refuse("/Delete");
        let o = s.go(&["uninstall", "--job", "night"]);
        assert_eq!(o.status.code(), Some(1), "{}", err(&o));
        assert_eq!(err(&o).matches("Access is denied.; the task is still scheduled").count(), 2, "{}", err(&o));
        // a task that is not there is no failure
        let s = S::new(SYSTEMS[2]);
        s.fail_with(1);
        let o = s.go(&["uninstall", "--job", "night"]);
        assert!(o.status.code() == Some(0) && err(&o).contains("it was probably not scheduled"), "{}", err(&o));
    }

    #[test]
    fn schedule_night_np_64() {
        for system in SYSTEMS {
            let s = S::new(system);
            let o = s.go(&["install", "--job", "night", &s.vault(), "--", "--keep", "0"]);
            assert_eq!(o.status.code(), Some(2), "{}: {}{}", system.0, out(&o), err(&o));
            assert!(err(&o).contains("--keep must be a whole number above 0"), "{}", err(&o));
            assert!(s.calls().is_empty() && s.written(&s.plan((3, 30), &[], &[])).iter().all(Option::is_none));
        }
    }
}

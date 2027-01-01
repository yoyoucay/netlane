//! End-to-end scenarios from docs/testing.md that need no window, game or administrator rights.
//! None of them changes the settings of the machine.
#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output, Stdio},
};

/// One user with an empty game list, removed at the end of the scenario.
struct User {
    home: PathBuf,
}

impl User {
    fn new(scenario: &str) -> Self {
        let home =
            std::env::temp_dir().join(format!("netlane-e2e-{scenario}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        Self { home }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_netlane"))
            .args(args)
            .env("XDG_CONFIG_HOME", &self.home)
            .env("APPDATA", &self.home)
            .env_remove("NETLANE_PROFILES")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn succeeds(&self, args: &[&str]) -> String {
        let output = self.run(args);
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {error}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Returns what the user reads about the wrong input.
    fn is_refused(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        String::from_utf8(output.stderr).unwrap()
    }
}

impl Drop for User {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

#[test]
fn c1_add_find_and_remove_a_game() {
    let user = User::new("c1");
    // This test program stands in for a game that is open.
    let exe = std::env::current_exe().unwrap();
    let exe = exe.file_name().unwrap().to_str().unwrap();

    assert!(
        user.succeeds(&["add", exe, "My Game 2"])
            .contains("my-game-2")
    );
    let games = user.succeeds(&["games"]);
    let line = games.lines().find(|l| l.contains("My Game 2")).unwrap();
    assert!(line.ends_with("running"), "{line}");

    assert!(
        user.is_refused(&["add", exe, "My Game 2"])
            .contains("already")
    );
    user.succeeds(&["forget", "my-game-2"]);
    assert!(!user.succeeds(&["games"]).contains("My Game 2"));
}

#[test]
fn c2_wrong_input_is_explained() {
    let user = User::new("c2");
    assert!(
        user.is_refused(&["add", "a'; calc", "Bad"])
            .contains("file name")
    );
    assert!(
        user.is_refused(&["forget", "poe2"])
            .contains("not a game you added")
    );
    let unknown = user.is_refused(&["--game", "nope", "servers"]);
    assert!(unknown.contains("cs2"), "{unknown}");
    let no_list = user.is_refused(&["--process", "x.exe", "servers"]);
    assert!(no_list.contains("no server list"), "{no_list}");
}

#[test]
fn c3_broken_game_list_names_the_file() {
    let user = User::new("c3");
    let dir = user.home.join("netlane");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("games.toml"), "[[game]\n").unwrap();
    assert!(user.is_refused(&["games"]).contains("games.toml"));
}

#[test]
fn c10_apps_lists_what_programs_take() {
    let user = User::new("c10");
    let list = user.succeeds(&["apps"]);
    assert!(list.starts_with("Processor "), "{list}");
    let programs = list.split("PROGRAM").nth(1).unwrap();
    assert!(programs.lines().count() > 2, "{list}");
    assert!(programs.contains("MB"), "{list}");
}

#[test]
fn c9_report_names_no_user_and_no_address() {
    let user = User::new("c9");
    let report = user.succeeds(&["report"]);
    assert!(report.starts_with(concat!("netlane ", env!("CARGO_PKG_VERSION"))));
    for part in [
        "System: ",
        "Game: ",
        "Graphics card: ",
        "Last games: none",
        "Last crash: none",
    ] {
        assert!(report.contains(part), "{part} is missing in {report}");
    }

    // The error names the file, which is in a folder with the name of the user.
    let dir = user.home.join("netlane");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(dir.join("sessions.jsonl")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_netlane"))
        .arg("report")
        .env("XDG_CONFIG_HOME", &user.home)
        .env("APPDATA", &user.home)
        .env("HOME", &user.home)
        .env("USERPROFILE", &user.home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("(your folder)"), "{report}");
    assert!(!report.contains(user.home.to_str().unwrap()), "{report}");
}

#[test]
fn c4_test_gives_a_verdict() {
    let user = User::new("c4");
    let report = user.succeeds(&["diagnose", "--target", "127.0.0.1", "--seconds", "5"]);
    assert!(report.contains("127.0.0.1"), "{report}");
    assert!(report.contains("Your connection looks good"), "{report}");
}

#[test]
fn c5_monitor_records_and_never_overwrites() {
    let user = User::new("c5");
    let file = user.home.join("samples.csv");
    let file = file.to_str().unwrap();
    let args = [
        "monitor",
        "--target",
        "127.0.0.1",
        "--plain",
        "--seconds",
        "4",
        "--csv",
        file,
    ];
    user.succeeds(&args);
    let samples = fs::read_to_string(file).unwrap();
    assert!(samples.lines().count() > 2, "{samples}");

    assert!(!user.run(&args).status.success());
    assert_eq!(fs::read_to_string(file).unwrap(), samples);
}

#[test]
fn c6_network_mode_keeps_the_original() {
    let user = User::new("c6");
    // A made-up game, because netlane rightly refuses while the real one is open.
    let games = user.home.join("games-with-mode.toml");
    fs::write(
        &games,
        r#"[[game]]
id = "e2e"
name = "End to end"
processes = ["netlane-no-such-game.exe"]
[game.net_mode]
documents_path = "none.ini"
key = "networking_type"
values = ["auto", "predictive"]
"#,
    )
    .unwrap();
    let config = user.home.join("game.ini");
    let original = "[NETWORKING]\r\nnetworking_type=auto\r\n";
    fs::write(&config, original).unwrap();
    let mode = |value| {
        [
            "--profiles",
            games.to_str().unwrap(),
            "--game",
            "e2e",
            "netmode",
            value,
            "--config",
            config.to_str().unwrap(),
        ]
    };

    user.succeeds(&mode("predictive"));
    assert!(
        fs::read_to_string(&config)
            .unwrap()
            .contains("=predictive\r\n")
    );
    let backup = user.home.join("game.ini.netlane.bak");
    assert_eq!(fs::read_to_string(backup).unwrap(), original);

    user.is_refused(&mode("warp"));
}

#[test]
fn c8_history_is_told_in_words() {
    let user = User::new("c8");
    assert!(user.succeeds(&["history"]).contains("Nothing here yet"));
    let dir = user.home.join("netlane");
    fs::create_dir_all(&dir).unwrap();
    let game = |name: &str, lags: &str| {
        format!(
            r#"{{"game":"{name}","start":1800000000,"seconds":4350,"ping":3.0,"to_server":true,"lost_percent":0.0,"lags":{lags},"hottest":61.0}}"#
        )
    };
    let text = [
        game("Old Game", "[0,0,0]").as_bytes(),
        b"nonsense",
        b"\xff\xfe\x00",
        game("New Game", "[0,2,1]").as_bytes(),
    ]
    .join(&b'\n');
    fs::write(dir.join("sessions.jsonl"), text).unwrap();
    let history = user.succeeds(&["history"]);
    let lines: Vec<&str> = history.lines().collect();
    assert_eq!(lines.len(), 2, "{history}");
    assert!(
        lines[0].contains("New Game, 1 h 12 min. Your ping was 3 ms."),
        "{history}"
    );
    assert!(lines[0].contains("lagged 3 times, mostly because of your internet"));
    assert!(lines[1].contains("Old Game") && lines[1].contains("didn't lag"));
}

/// Without `--apply` this only prints. The plan is the same one that the window shows.
#[cfg(windows)]
#[test]
fn c7_tuning_plan_changes_nothing() {
    let user = User::new("c7");
    let plan = user.succeeds(&["--game", "cs2", "tune", "--cap", "steam.exe=2"]);
    assert!(
        plan.contains("cs2.exe") && plan.contains("Nothing changed yet"),
        "{plan}"
    );
    let own = user.is_refused(&["--game", "cs2", "tune", "--cap", "cs2.exe=2"]);
    assert!(own.contains("throttle the game itself"), "{own}");
}

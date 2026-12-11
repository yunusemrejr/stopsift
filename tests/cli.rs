use std::fs;
use std::process::Command;

#[test]
fn demo_and_bad_inputs() {
    let dir = std::env::temp_dir().join(format!("stopsift-cli-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let exe = env!("CARGO_BIN_EXE_stopsift");
    let run = |args: &[&str]| {
        Command::new(exe)
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    let demo = run(&["demo", "--no-open", "--timeline", "states.csv"]);
    assert_eq!(demo.status.code(), Some(1));
    let spans = fs::read_to_string(dir.join("states.csv")).unwrap();
    assert!(spans.contains(",1200,\"no data\""));
    let seconds: f64 = spans
        .lines()
        .skip(1)
        .map(|s| s.split(',').nth(2).unwrap().parse::<f64>().unwrap())
        .sum();
    assert_eq!(seconds, 259200.);
    assert_eq!(
        run(&["stopsift-demo.csv", "--timeline", "x", "--out", "./x"])
            .status
            .code(),
        Some(2)
    );
    assert!(!dir.join("x").exists());
    let text = String::from_utf8(demo.stdout).unwrap();
    assert!(
        text.contains("37 micro-stops")
            && text.contains("Long stops: 3")
            && text.contains("one cycle takes 14.0 s")
    );
    assert!(
        text.contains("Cycle time 15.99 s at 2024-01-02 12:00:00")
            && text.contains("2024-01-02 13:00:00")
    );
    let html = fs::read_to_string(dir.join("stopsift-demo.stopsift.html")).unwrap();
    assert!(html.contains("Stop analysis of stopsift-demo.csv"));
    assert!(html.contains("Yunus Emre Vurgun &amp; Fable 5.2"));
    let a = run(&["stopsift-demo.csv", "--json"]);
    let b = run(&["stopsift-demo.csv", "--json"]);
    assert_eq!(a.status.code(), Some(1));
    assert_eq!(a.stdout, b.stdout);
    let json = String::from_utf8(a.stdout).unwrap();
    assert!(
        json.starts_with('{')
            && json.ends_with("}\n")
            && json.contains("\"micro_stops\":37")
            && json.contains("\"long_stops\":3")
    );
    for (file, bytes) in [
        ("empty.csv", b"".as_slice()),
        ("header.csv", b"time,value\n".as_slice()),
        ("binary.csv", b"\0\x01\0\x02\0".as_slice()),
    ] {
        fs::write(dir.join(file), bytes).unwrap();
        let out = run(&[file]);
        assert_eq!(out.status.code(), Some(2));
        assert!(!out.stderr.is_empty());
    }
    let out = run(&["stopsift-demo.csv", "--signal", "missing"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not found"));
    // Planted running share: 166050 running seconds of 258000 seconds with data.
    let share: f64 = json
        .split("\"running_share\":")
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .and_then(|number| number.parse().ok())
        .unwrap();
    assert!(
        (share - 100.0 * 166050.0 / 258000.0).abs() < 0.5,
        "running share {share}"
    );
    assert!(json.contains("\"no_data_seconds\":1200"));
    let rows = |count: usize, value: &dyn Fn(usize) -> f64| {
        let mut text = String::from("time,current\n");
        for i in 0..count {
            text.push_str(&format!("{i},{}\n", value(i)));
        }
        text
    };
    fs::write(dir.join("flat.csv"), rows(500, &|_| 3.0)).unwrap();
    fs::write(dir.join("short.csv"), rows(10, &|i| i as f64)).unwrap();
    let out = run(&["flat.csv"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("flat"));
    let out = run(&["short.csv"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("at least 20 samples, found 10"));
    let out = run(&["stopsift-demo.csv", "--states", "7"]);
    assert_eq!(out.status.code(), Some(2));
    let out = run(&["--version"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("Yunus Emre Vurgun & Fable 5.2"));
    fs::remove_dir_all(dir).unwrap();
}

mod analyze;
mod demo;
mod ffi;
mod render;

use analyze::{duration_text, Analysis, Options};
use plantbench::launch::{self, LaunchMode};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const HELP: &str = "stopsift: finds when a machine ran, idled or stood still, and where the short stops are, from one signal.

Usage:
  stopsift FILE [options]     analyse a CSV file with a timestamp column and a signal column
  stopsift demo [options]     write stopsift-demo.csv (synthetic, with a known answer) and analyse it
  stopsift                    guided mode: drag a file onto the window, or type demo

Options:
  --signal NAME       column to analyse when the file has several signals
  --micro 5m          stops shorter than this are micro-stops (default 5m; units s, m, h)
  --min-dwell 3s      a state that lasts less than this joins its neighbour (default 3s)
  --min-shutdown 1h   time switched off that makes a pause a shutdown, not a stop (default 1h)
  --states auto|2|3|4 number of machine states; auto lets the data decide (default auto)
  --timeline FILE     write every state interval, including gaps, as CSV
  --export FILE       write every stop to a CSV file: start, end, seconds, state, kind
  --out FILE          write the HTML report here (default: next to the input, FILE.stopsift.html)
  --json              print the results as JSON and nothing else
  --no-open           do not open the report in the browser
  --version           print the version and the credit
  --help              print this text

Exit codes: 0 ran and found nothing to act on, 1 ran and found stops or a changed cycle time, 2 could not run.";

fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn duration(s: &str) -> Result<f64, String> {
    let (n, m) = if let Some(x) = s.strip_suffix('s') {
        (x, 1.0)
    } else if let Some(x) = s.strip_suffix('m') {
        (x, 60.0)
    } else if let Some(x) = s.strip_suffix('h') {
        (x, 3600.0)
    } else {
        return Err(format!("Expected duration such as 5m or 3s, found '{s}'."));
    };
    let n: f64 = n.parse().map_err(|_| format!("Invalid duration '{s}'."))?;
    if !n.is_finite() || n <= 0.0 || !(n * m).is_finite() {
        return Err(format!("Expected a positive finite duration, found '{s}'."));
    }
    Ok(n * m)
}

struct Settings {
    input: String,
    signal: Option<String>,
    micro: f64,
    dwell: f64,
    min_shutdown: f64,
    states: i32,
    json: bool,
    no_open: bool,
    export: Option<PathBuf>,
    timeline: Option<PathBuf>,
    out: Option<PathBuf>,
}

/// `Ok(None)` means the arguments asked for text only (help, version) and it was printed.
fn parse(args: &[String]) -> Result<Option<Settings>, String> {
    let mut s = Settings {
        input: String::new(),
        signal: None,
        micro: 300.0,
        dwell: 3.0,
        min_shutdown: 3600.0,
        states: 0,
        json: false,
        no_open: false,
        export: None,
        timeline: None,
        out: None,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(None);
            }
            "--version" | "-V" => {
                print!(
                    "{}",
                    launch::about(
                        "stopsift",
                        env!("CARGO_PKG_VERSION"),
                        "Finds machine stops from one signal."
                    )
                );
                return Ok(None);
            }
            "--json" => s.json = true,
            "--no-open" => s.no_open = true,
            "--signal" | "--micro" | "--min-dwell" | "--min-shutdown" | "--states" | "--export"
            | "--timeline" | "--out" => {
                i += 1;
                let value = args
                    .get(i)
                    .filter(|s| !s.starts_with("--"))
                    .ok_or_else(|| format!("Expected a value after {arg}."))?;
                match arg {
                    "--signal" => s.signal = Some(value.clone()),
                    "--micro" => s.micro = duration(value)?,
                    "--min-dwell" => s.dwell = duration(value)?,
                    "--min-shutdown" => s.min_shutdown = duration(value)?,
                    "--timeline" => s.timeline = Some(PathBuf::from(value)),
                    "--export" => s.export = Some(PathBuf::from(value)),
                    "--out" => s.out = Some(PathBuf::from(value)),
                    _ => {
                        s.states = match value.as_str() {
                            "auto" => 0,
                            "2" => 2,
                            "3" => 3,
                            "4" => 4,
                            _ => {
                                return Err(format!(
                                    "Expected --states auto, 2, 3 or 4; found '{value}'."
                                ))
                            }
                        }
                    }
                }
            }
            _ if arg.starts_with('-') => {
                return Err(format!("Unknown option '{arg}'. Use --help."));
            }
            _ => {
                if !s.input.is_empty() {
                    return Err("Expected one input file.".into());
                }
                s.input = arg.to_string();
            }
        }
        i += 1;
    }
    if s.input.is_empty() {
        return Err("Expected a CSV file or demo. Use --help.".into());
    }
    Ok(Some(s))
}

/// Lists the signals of a file and asks which one to use.
fn ask_signal(names: &[String]) -> Result<String, String> {
    println!("This file has {} signals:", names.len());
    for (i, name) in names.iter().enumerate() {
        println!("  {}  {name}", i + 1);
    }
    print!("Which one? Type its number or name: ");
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    let answer = line.trim();
    if let Ok(n) = answer.parse::<usize>() {
        if (1..=names.len()).contains(&n) {
            return Ok(names[n - 1].clone());
        }
    }
    names
        .iter()
        .find(|name| name.eq_ignore_ascii_case(answer))
        .cloned()
        .ok_or_else(|| {
            format!(
                "Expected a number from 1 to {} or one of: {}. Found '{answer}'.",
                names.len(),
                names.join(", ")
            )
        })
}

fn report_path(input: &Path) -> PathBuf {
    let stem = input
        .file_stem()
        .map_or_else(|| "stopsift".into(), |s| s.to_string_lossy().into_owned());
    input.with_file_name(format!("{stem}.stopsift.html"))
}

fn export_timeline(a: &Analysis, to: &Path) -> Result<(), String> {
    let write = || -> std::io::Result<()> {
        use plantbench::table::format_timestamp;
        let mut file = std::io::BufWriter::new(std::fs::File::create(to)?);
        writeln!(file, "start,end,seconds,state")?;
        for span in &a.spans {
            writeln!(
                file,
                "{},{},{},\"{}\"",
                format_timestamp(span.start),
                format_timestamp(span.end),
                span.end - span.start,
                span.state.replace('"', "\"\"")
            )?;
        }
        file.flush()
    };
    write().map_err(|e| format!("Cannot write {}: {e}", to.display()))
}

fn export_stops(a: &Analysis, to: &Path) -> Result<(), String> {
    let mut f = std::io::BufWriter::new(
        std::fs::File::create(to).map_err(|e| format!("Cannot write {}: {e}", to.display()))?,
    );
    let io = |e: std::io::Error| e.to_string();
    writeln!(f, "start,end,seconds,state,kind").map_err(io)?;
    for s in &a.stops {
        writeln!(
            f,
            "{},{},{:.3},\"{}\",{}",
            plantbench::table::format_timestamp(s.start),
            plantbench::table::format_timestamp(s.end),
            s.end - s.start,
            s.state.replace('"', "\"\""),
            if s.micro { "micro" } else { "long" }
        )
        .map_err(io)?;
    }
    f.flush().map_err(io)
}

fn print_json(a: &Analysis) {
    let ts = plantbench::table::format_timestamp;
    let levels = a
        .levels
        .iter()
        .map(|(n, v)| format!("{{\"state\":{},\"level\":{v}}}", quoted(n)))
        .collect::<Vec<_>>()
        .join(",");
    let stops = a
        .stops
        .iter()
        .map(|s| {
            format!(
                "{{\"start\":{},\"end\":{},\"seconds\":{},\"state\":{},\"kind\":{}}}",
                quoted(&ts(s.start)),
                quoted(&ts(s.end)),
                s.end - s.start,
                quoted(&s.state),
                quoted(if s.micro { "micro" } else { "long" })
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let hours = a
        .hours
        .iter()
        .map(|h| {
            format!(
                "{{\"start\":{},\"cycle\":{},\"flagged\":{}}}",
                quoted(&ts(h.start)),
                h.cycle,
                h.flagged
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    println!(
        "{{\"signal\":{},\"unit\":{},\"running_share\":{},\"no_data_seconds\":{},\"micro_stops\":{},\"long_stops\":{},\"median_cycle\":{},\"forced_states_close\":{},\"levels\":[{}],\"stops\":[{}],\"hours\":[{}]}}",
        quoted(&a.signal),
        quoted(&a.unit),
        a.running_share,
        a.no_data,
        a.micro_count(),
        a.long_count(),
        a.median_cycle.map_or_else(|| "null".into(), |v| v.to_string()),
        a.forced_close,
        levels,
        stops,
        hours
    );
}

fn print_summary(a: &Analysis, report: Option<&Path>) {
    println!("{}", a.verdict());
    println!(
        "Long stops: {}. No data: {}. Planned breaks are not known to the tool, so the running share is not a full OEE figure.",
        a.long_count(),
        duration_text(a.no_data)
    );
    println!("\nState     Level");
    for (name, level) in &a.levels {
        println!("{name:<9} {level:.3} {}", a.unit);
    }
    for h in a.hours.iter().filter(|h| h.flagged) {
        println!(
            "Cycle time {:.2} s at {} differs by more than 5% from the median.",
            h.cycle,
            plantbench::table::format_timestamp(h.start)
        );
    }
    if a.forced_close {
        println!("Warning: two of the forced states have levels close together.");
    }
    if let Some(path) = report {
        println!("\nReport: {}", path.display());
    }
}

fn run(guided: bool) -> Result<i32, String> {
    let mut args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if guided {
        let intro = launch::about(
            "stopsift",
            env!("CARGO_PKG_VERSION"),
            "Finds when a machine ran, idled or stood still, and where the short stops are, from one signal.",
        );
        match launch::resolve_input(["stopsift"], &intro) {
            LaunchMode::Demo => args.push("demo".into()),
            LaunchMode::Guided(Some(p)) | LaunchMode::Path(p) => {
                args.push(p.to_string_lossy().into_owned())
            }
            LaunchMode::Guided(None) => return Ok(0),
            LaunchMode::Error(e) => return Err(e),
        }
    }
    let Some(mut settings) = parse(&args)? else {
        return Ok(0);
    };
    let path = if settings.input == "demo" {
        let p = PathBuf::from("stopsift-demo.csv");
        demo::write(&p)?;
        p
    } else {
        PathBuf::from(&settings.input)
    };
    let target = settings
        .out
        .or_else(|| (!settings.json).then(|| report_path(&path)));
    let outputs: Vec<_> = [
        target.as_deref(),
        settings.export.as_deref(),
        settings.timeline.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect();
    plantbench::output::check_paths(&[&path], &outputs)?;
    let table =
        plantbench::table::read_series(&path, &Default::default()).map_err(|e| e.to_string())?;
    let rows = table.len();
    if guided && settings.signal.is_none() && settings.input != "demo" {
        let names: Vec<_> = table.names().into_iter().map(String::from).collect();
        if names.len() > 1 {
            settings.signal = Some(ask_signal(&names)?);
        }
    }
    let options = Options {
        signal: settings.signal.as_deref(),
        micro: settings.micro,
        dwell: settings.dwell,
        min_shutdown: settings.min_shutdown,
        states: settings.states,
    };
    let a = analyze::run(table, &options)?;
    if let Some(to) = &settings.export {
        export_stops(&a, to)?;
    }
    if let Some(to) = &settings.timeline {
        export_timeline(&a, to)?;
    }
    if let Some(target) = &target {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs() as f64);
        render::write(&render::build(&a, &path, rows, now), target)?;
    }
    if settings.json {
        print_json(&a);
    } else {
        print_summary(&a, target.as_deref());
    }
    if let Some(target) = &target {
        if !settings.json && launch::should_open_browser(settings.no_open) {
            if let Err(e) = launch::open_in_browser(target) {
                eprintln!("Could not open the report: {e}");
            }
        }
    }
    Ok(if a.stops.is_empty() && a.flagged_hours() == 0 {
        0
    } else {
        1
    })
}

fn main() {
    let guided = std::env::args_os().len() == 1;
    let code = match run(guided) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            2
        }
    };
    if guided {
        launch::pause_before_exit();
    }
    std::process::exit(code);
}

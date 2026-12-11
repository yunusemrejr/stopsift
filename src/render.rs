use crate::analyze::{duration_text, Analysis};
use plantbench::report::{
    Bar, BarChart, Block, Cell, Chart, Finding, LineChart, LineSeries, Marker, Report, Section,
    Severity, Span, StateSpan, StateTimeline, Table, TimelineRow, XAxis,
};
use plantbench::table::format_timestamp;
use std::path::Path;

fn clock(seconds: f64) -> String {
    format_timestamp(seconds)
}

fn hour_of_day(seconds: f64) -> usize {
    ((seconds.rem_euclid(86400.0)) / 3600.0) as usize
}

pub fn build(a: &Analysis, input: &Path, rows: usize, generated: f64) -> Report {
    let file = input
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let hash = plantbench::launch::sha256_hex(input).unwrap_or_default();
    let unit = if a.unit.is_empty() {
        a.signal.clone()
    } else {
        a.unit.clone()
    };
    let attention = if a.micro_count() > 0 || a.long_count() > 0 {
        Severity::Note
    } else {
        Severity::Normal
    };
    let mut report = Report::new("stopsift", env!("CARGO_PKG_VERSION"))
        .title(&format!("Stop analysis of {file}"))
        .meta("Input", &file)
        .meta(
            "Period",
            &format!("{} to {} ({rows} rows)", clock(a.first), clock(a.last)),
        )
        .meta("Generated (UTC)", &clock(generated))
        .meta("SHA-256", hash.get(..12).unwrap_or(""))
        .verdict(attention, &a.verdict());

    report = report.check(&format!(
        "Compare the running level of {} with a known production interval.",
        a.signal
    ));
    if let Some(hour) = &a.worst {
        report = report.check(&format!(
            "Check the shift log for planned pauses in the hour starting {}.",
            clock(hour.start)
        ));
    }
    if a.no_data > 0.0 {
        report = report.check(&format!(
            "Account for {} without readings separately from machine stops.",
            duration_text(a.no_data)
        ));
    }
    report = report.finding(timeline_finding(a));
    if let Some(finding) = worst_hour_finding(a, &unit) {
        report = report.finding(finding);
    }
    if !a.stops.is_empty() {
        report = report.finding(per_hour_finding(a));
    }
    report = report.finding(cycle_finding(a));

    report = report
        .section(stops_section(a))
        .section(levels_section(a, &unit))
        .section(method_section(a))
        .section(Section {
            title: "What the tool cannot know".into(),
            blocks: vec![Block::Text(
                "Planned breaks and the reasons for a stop are not in the signal, so the running share is not a full OEE figure and a long pause may be a lunch break rather than a fault.".into(),
            )],
        });
    for (term, meaning) in [
        ("Running share", "Time the machine was producing divided by the time the file has data for."),
        ("State", "A typical level of the signal: off, idle or running. The tool learns the levels from the file and names them by height."),
        ("Micro-stop", "A pause between two running periods that is shorter than the micro-stop limit."),
        ("Long stop", "A pause between two running periods that lasts at least as long as the micro-stop limit."),
        ("Shutdown", "A pause that includes at least the shutdown time in the off state, such as a night. It is not counted as a stop."),
        ("Cycle time", "The time after which the signal repeats itself while the machine is running, found with autocorrelation: how well the signal matches a copy of itself shifted in time."),
        ("OEE", "Overall equipment effectiveness: availability, speed and quality together. This tool sees only the running time."),
        ("Hidden Markov model", "A way to estimate which state a machine is in from a noisy signal, knowing that states tend to last for a while."),
    ] {
        report = report.glossary(term, meaning);
    }
    report
}

fn timeline_finding(a: &Analysis) -> Finding {
    let spans = a
        .spans
        .iter()
        .map(|s| StateSpan {
            x0: s.start,
            x1: s.end,
            state: s.state.clone(),
            ..Default::default()
        })
        .collect();
    let markers = a
        .stops
        .iter()
        .filter(|s| !s.micro)
        .map(|s| Marker {
            x: s.start,
            label: "long stop".into(),
            severity: Severity::Note,
        })
        .collect();
    let mut facts = vec![
        (
            "Running share".to_string(),
            format!(
                "{:.1}% of {}",
                a.running_share,
                duration_text(a.data_seconds)
            ),
        ),
        ("Long stops".into(), a.long_count().to_string()),
    ];
    if a.no_data > 0.0 {
        facts.push((
            "No data (left out of the share)".into(),
            duration_text(a.no_data),
        ));
    }
    Finding {
        severity: Severity::Normal,
        title: format!("The machine ran {:.1}% of the time with data", a.running_share),
        facts,
        meaning: "Each colour is a state the tool learned from the signal. The share counts only the time the file has data for. Time when nobody planned to run, such as breaks, is not known to the tool, so a low share is a question to ask, not yet a verdict.".into(),
        charts: vec![Chart::Timeline(StateTimeline {
            title: "State of the machine over the whole recording".into(),
            x_axis: XAxis::Time,
            rows: vec![TimelineRow {
                label: "State".into(),
                spans,
            }],
            markers,
        })],
    }
}

fn worst_hour_finding(a: &Analysis, unit: &str) -> Option<Finding> {
    let worst = a.worst.as_ref()?;
    let spans: Vec<Span> = a
        .stops
        .iter()
        .filter(|s| s.end > worst.start && s.start < worst.start + 3600.0)
        .map(|s| Span {
            x0: s.start.max(worst.start),
            x1: s.end.min(worst.start + 3600.0),
            label: s.state.clone(),
            severity: Severity::Note,
        })
        .collect();
    let in_hour = spans.len();
    let lost: f64 = spans.iter().map(|s| s.x1 - s.x0).sum();
    Some(Finding {
        severity: Severity::Normal,
        title: format!(
            "{} micro-stops cost {} in total; the worst hour lost {}",
            a.micro_count(),
            duration_text(a.micro_seconds()),
            duration_text(lost)
        ),
        facts: vec![
            ("Worst hour".into(), format!("{} UTC", clock(worst.start))),
            ("Stops in that hour".into(), in_hour.to_string()),
            ("Micro-stops in the file".into(), a.micro_count().to_string()),
        ],
        meaning: "The line is the signal after light smoothing; the shaded bands are the stops the tool found, and the thin lines are the levels it learned for each state. Short stops are rarely written down, yet together they take real production time. Look at what happens on the machine at these times.".into(),
        charts: vec![Chart::Line(LineChart {
            title: "Signal in the hour with the most lost time".into(),
            y_label: unit.into(),
            x_axis: XAxis::Time,
            series: vec![LineSeries {
                name: a.signal.clone(),
                x: worst.time.clone(),
                y: worst.value.clone(),
                ..Default::default()
            }],
            spans,
            levels: a.levels.iter().map(|(n, v)| (*v, n.clone())).collect(),
            ..Default::default()
        })],
    })
}

fn per_hour_finding(a: &Analysis) -> Finding {
    let mut count = [0usize; 24];
    let mut lost = [0.0f64; 24];
    for s in &a.stops {
        let h = hour_of_day(s.start);
        count[h] += 1;
        lost[h] += s.end - s.start;
    }
    let busiest = (0..24)
        .max_by_key(|&h| (count[h], std::cmp::Reverse(h)))
        .unwrap_or(0);
    Finding {
        severity: Severity::Normal,
        title: format!(
            "Most stops start between {busiest:02}:00 and {:02}:00",
            (busiest + 1) % 24
        ),
        facts: vec![
            ("Stops in that hour of day".into(), count[busiest].to_string()),
            ("Time they cost".into(), duration_text(lost[busiest])),
            ("All stops".into(), a.stops.len().to_string()),
        ],
        meaning: "Each bar counts the stops that began in that hour of the day, over every day in the file. A tall bar points to a time of day, a shift or a product change worth checking.".into(),
        charts: vec![Chart::Bars(BarChart {
            title: "Stops by hour of day".into(),
            value_label: "stops".into(),
            bars: (0..24)
                .map(|h| Bar {
                    label: format!("{h:02}"),
                    value: count[h] as f64,
                    ..Default::default()
                })
                .collect(),
        })],
    }
}

fn cycle_finding(a: &Analysis) -> Finding {
    let Some(median) = a.median_cycle else {
        return Finding {
            severity: Severity::Normal,
            title: "The signal shows no repeating cycle".into(),
            facts: vec![("Running periods checked".into(), "none with a clear repeat".into())],
            meaning: "While the machine ran, the signal did not repeat itself clearly enough to measure a cycle. That is normal for work that is not repetitive.".into(),
            charts: Vec::new(),
        };
    };
    let flagged = a.flagged_hours();
    let markers = a
        .hours
        .iter()
        .filter(|h| h.flagged)
        .map(|h| Marker {
            x: h.start,
            label: format!("{:.1} s", h.cycle),
            severity: Severity::Warning,
        })
        .collect();
    Finding {
        severity: Severity::Normal,
        title: if flagged > 0 {
            format!("One cycle takes {median:.1} s, and {flagged} hours differ by more than 5%")
        } else {
            format!("One cycle takes {median:.1} s and stays steady")
        },
        facts: vec![
            ("Median cycle time".into(), format!("{median:.2} s")),
            ("Hours measured".into(), a.hours.len().to_string()),
            ("Hours more than 5% off".into(), flagged.to_string()),
        ],
        meaning: "The cycle time is how long the machine takes to repeat one working movement. It is measured separately for each hour of running. An hour that is more than 5% away from the median is marked: a slower cycle means fewer parts for the same running time.".into(),
        charts: vec![Chart::Line(LineChart {
            title: "Cycle time by hour".into(),
            y_label: "seconds".into(),
            x_axis: XAxis::Time,
            series: vec![LineSeries {
                name: "Cycle time".into(),
                x: a.hours.iter().map(|h| h.start).collect(),
                y: a.hours.iter().map(|h| h.cycle).collect(),
                ..Default::default()
            }],
            markers,
            levels: vec![(median, "median".into())],
            ..Default::default()
        })],
    }
}

fn stops_section(a: &Analysis) -> Section {
    let mut longest: Vec<&crate::analyze::Stop> = a.stops.iter().collect();
    longest.sort_by(|x, y| {
        (y.end - y.start)
            .total_cmp(&(x.end - x.start))
            .then(x.start.total_cmp(&y.start))
    });
    let rows = longest
        .iter()
        .take(12)
        .map(|s| {
            vec![
                Cell::Text(clock(s.start)),
                Cell::Text(duration_text(s.end - s.start)),
                Cell::Text(s.state.clone()),
                if s.micro {
                    Cell::Text("micro-stop".into())
                } else {
                    Cell::Mark(Severity::Note, "long stop".into())
                },
            ]
        })
        .collect();
    let mut count = [0usize; 24];
    let mut lost = [0.0f64; 24];
    for s in &a.stops {
        let h = hour_of_day(s.start);
        count[h] += 1;
        lost[h] += s.end - s.start;
    }
    let mut busy: Vec<usize> = (0..24).filter(|&h| count[h] > 0).collect();
    busy.sort_by_key(|&h| (std::cmp::Reverse(count[h]), h));
    let frequent = busy
        .iter()
        .take(6)
        .map(|&h| {
            vec![
                Cell::Text(format!("{h:02}:00")),
                Cell::Num(count[h] as f64, 0),
                Cell::Text(duration_text(lost[h])),
            ]
        })
        .collect();
    Section {
        title: "Stops".into(),
        blocks: vec![
            Block::Text(format!(
                "{} stops in total: {} micro-stops ({}) and {} long stops. Time switched off for {} or more is a shutdown and is not listed.",
                a.stops.len(),
                a.micro_count(),
                duration_text(a.micro_seconds()),
                a.long_count(),
                duration_text(a.min_shutdown),
            )),
            Block::Table(Table {
                headers: vec!["Start (UTC)".into(), "Length".into(), "State".into(), "Kind".into()],
                rows,
            }),
            Block::Table(Table {
                headers: vec!["Hour".into(), "Stops".into(), "Lost".into()],
                rows: frequent,
            }),
        ],
    }
}

fn levels_section(a: &Analysis, unit: &str) -> Section {
    let mut seconds = std::collections::HashMap::<&str, f64>::new();
    for s in &a.spans {
        *seconds.entry(s.state.as_str()).or_default() += s.end - s.start;
    }
    let rows = a
        .levels
        .iter()
        .map(|(name, level)| {
            let share = seconds.get(name.as_str()).copied().unwrap_or(0.0);
            vec![
                Cell::Text(name.clone()),
                Cell::Num(*level, 3),
                Cell::Text(unit.into()),
                Cell::Num(100.0 * share / a.data_seconds, 1),
            ]
        })
        .collect();
    Section {
        title: "Levels the tool learned".into(),
        blocks: vec![
            Block::Text("States are named by height: the lowest level is off, the highest is running. Check that these levels fit what you know of the machine.".into()),
            Block::Table(Table {
                headers: vec!["State".into(), "Level".into(), "Unit".into(), "Share of time with data (%)".into()],
                rows,
            }),
        ],
    }
}

fn method_section(a: &Analysis) -> Section {
    Section {
        title: "How this was worked out".into(),
        blocks: vec![
            Block::Text("The signal was resampled to its usual step and lightly smoothed. A hidden Markov model with two to four states was fitted, and the number of states was chosen by BIC. Levels closer than a tenth of the signal's range count as one state. Each stretch between gaps in the data was then decoded on its own, and a state that lasted less than the minimum dwell was joined to its neighbour. Cycle time comes from the autocorrelation of the running signal, one hour at a time.".into()),
            Block::Facts(vec![
                ("Signal".into(), a.signal.clone()),
                ("Sampling step".into(), format!("{} s", a.step)),
                ("Number of states".into(), format!("{} (by BIC: {})", a.levels.len(), a.states_by_bic)),
                ("Micro-stop limit".into(), duration_text(a.micro_limit)),
                ("Minimum dwell".into(), duration_text(a.dwell)),
                ("Shutdown time".into(), duration_text(a.min_shutdown)),
            ]),
        ],
    }
}

pub fn write(report: &Report, path: &Path) -> Result<(), String> {
    report
        .write(path)
        .map_err(|e| format!("Cannot write the report {}: {e}", path.display()))
}

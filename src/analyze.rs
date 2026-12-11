use crate::ffi;
use plantbench::table::Table;

/// Settings of one analysis, all in seconds except the state count.
pub struct Options<'a> {
    pub signal: Option<&'a str>,
    pub micro: f64,
    pub dwell: f64,
    pub min_shutdown: f64,
    /// 0 chooses the number of states by BIC; 2 to 4 forces it.
    pub states: i32,
}

pub struct Stop {
    pub start: f64,
    pub end: f64,
    pub state: String,
    pub micro: bool,
}
pub struct Hour {
    pub start: f64,
    pub cycle: f64,
    pub flagged: bool,
}
/// The coloured stretches of the whole recording, "no data" included.
pub struct Span {
    pub start: f64,
    pub end: f64,
    pub state: String,
}
/// The hour that lost the most time to stops, with its signal.
pub struct WorstHour {
    pub start: f64,
    pub time: Vec<f64>,
    pub value: Vec<f64>,
}
pub struct Analysis {
    pub signal: String,
    pub unit: String,
    pub step: f64,
    pub first: f64,
    pub last: f64,
    pub micro_limit: f64,
    pub min_shutdown: f64,
    pub dwell: f64,
    pub levels: Vec<(String, f64)>,
    pub states_by_bic: usize,
    pub running_share: f64,
    pub data_seconds: f64,
    pub no_data: f64,
    pub stops: Vec<Stop>,
    pub hours: Vec<Hour>,
    pub spans: Vec<Span>,
    pub worst: Option<WorstHour>,
    pub median_cycle: Option<f64>,
    pub forced_close: bool,
}

fn median(xs: &mut [f64]) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    xs.sort_by(f64::total_cmp);
    let m = xs.len() / 2;
    Some(if xs.len() % 2 == 0 {
        (xs[m - 1] + xs[m]) * 0.5
    } else {
        xs[m]
    })
}

/// Length of time in the words a technician says: "1 h 11 min", "4 min 30 s", "12 s".
pub fn duration_text(seconds: f64) -> String {
    let total = seconds.round().max(0.0) as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 && m == 0 {
        format!("{h} h")
    } else if h > 0 {
        format!("{h} h {m} min")
    } else if m > 0 {
        if s > 0 {
            format!("{m} min {s} s")
        } else {
            format!("{m} min")
        }
    } else {
        format!("{s} s")
    }
}

impl Analysis {
    pub fn micro_count(&self) -> usize {
        self.stops.iter().filter(|s| s.micro).count()
    }
    pub fn long_count(&self) -> usize {
        self.stops.len() - self.micro_count()
    }
    pub fn micro_seconds(&self) -> f64 {
        self.stops
            .iter()
            .filter(|s| s.micro)
            .map(|s| s.end - s.start)
            .sum()
    }
    /// The one sentence that opens the terminal summary and the report.
    pub fn verdict(&self) -> String {
        let cycle = self.median_cycle.map_or_else(
            || "the signal shows no repeating cycle".to_string(),
            |c| format!("one cycle takes {c:.1} s"),
        );
        format!(
            "The machine ran {:.1}% of the time with data. {} micro-stops (shorter than {}) cost {} in total; {cycle}.",
            self.running_share,
            self.micro_count(),
            duration_text(self.micro_limit),
            duration_text(self.micro_seconds()),
        )
    }
    pub fn flagged_hours(&self) -> usize {
        self.hours.iter().filter(|h| h.flagged).count()
    }
}

pub fn run(mut table: Table, options: &Options) -> Result<Analysis, String> {
    if table.len() < 20 {
        return Err(format!(
            "Expected at least 20 samples, found {}.",
            table.len()
        ));
    }
    let name = match options.signal {
        Some(s) => table
            .column(s)
            .ok_or_else(|| {
                format!(
                    "Signal '{s}' not found. Available: {}.",
                    table.names().join(", ")
                )
            })?
            .name
            .clone(),
        None if table.series.len() == 1 => table.series[0].name.clone(),
        None => {
            return Err(format!(
                "Expected one signal; choose one with --signal. Available: {}.",
                table.names().join(", ")
            ))
        }
    };
    let step = table
        .median_step()
        .ok_or("Could not determine a sampling interval.")?;
    // Resampling every column can multiply memory use on a wide export.
    table.series.retain(|s| s.name == name);
    let grid = table.resample(step).map_err(|e| e.to_string())?;
    drop(table);
    let series = grid
        .column(&name)
        .ok_or("Signal disappeared while resampling.")?;
    let mut filtered = series.values.clone();
    let mut segments = Vec::new();
    let mut i = 0;
    while i < filtered.len() {
        if !filtered[i].is_finite() {
            i += 1;
            continue;
        }
        let start = i;
        while i < filtered.len() && filtered[i].is_finite() {
            i += 1;
        }
        let end = i;
        for (j, out) in filtered.iter_mut().enumerate().take(end).skip(start) {
            let lo = j.saturating_sub(2).max(start);
            let hi = (j + 3).min(end);
            let mut window = [0.0; 5];
            let cells = &mut window[..hi - lo];
            cells.copy_from_slice(&series.values[lo..hi]);
            *out = median(cells).unwrap();
        }
        segments.push((start, end));
    }
    let samples: Vec<f64> = filtered.iter().copied().filter(|v| v.is_finite()).collect();
    if samples.len() < 20 {
        return Err(format!(
            "Expected at least 20 valid samples, found {}.",
            samples.len()
        ));
    }
    let (model, info) = ffi::fit(&samples, options.states)?;
    let mut order: Vec<usize> = (0..model.states).collect();
    order.sort_by(|&a, &b| model.mean[a].total_cmp(&model.mean[b]));
    let names: Vec<String> = order
        .iter()
        .enumerate()
        .map(|(rank, _)| {
            if rank == 0 {
                "off"
            } else if rank + 1 == model.states && model.states == 4 {
                "running, heavy load"
            } else if rank + 1 == model.states || (model.states == 4 && rank == 2) {
                "running"
            } else {
                "idle"
            }
            .to_string()
        })
        .collect();
    let mut rank = vec![0; model.states];
    for (r, &s) in order.iter().enumerate() {
        rank[s] = r;
    }
    let is_run = |s: usize| rank[s] + 1 == model.states || (model.states == 4 && rank[s] == 2);
    let mut states = vec![None; filtered.len()];
    let min_samples = (options.dwell / step).ceil().max(1.0) as usize;
    for &(a, b) in &segments {
        let decoded = ffi::decode(&model, &filtered[a..b], min_samples)?;
        for (j, &s) in decoded.iter().enumerate() {
            states[a + j] = Some(s as usize);
        }
    }
    let running = states.iter().filter(|s| s.is_some_and(is_run)).count();
    let mut stops = Vec::new();
    let mut by_hour = std::collections::BTreeMap::<i64, (f64, usize)>::new();
    for &(a, b) in &segments {
        let mut j = a;
        while j < b {
            let start = j;
            let running_now = is_run(states[j].unwrap());
            while j < b && is_run(states[j].unwrap()) == running_now {
                j += 1;
            }
            if !running_now && start > a && j < b {
                let mut counts = vec![0usize; model.states];
                for s in &states[start..j] {
                    counts[rank[s.unwrap()]] += 1;
                }
                // Time switched off for long enough is a shutdown, not a stop.
                if counts[0] as f64 * step >= options.min_shutdown {
                    continue;
                }
                let dominant = (0..model.states).max_by_key(|&r| counts[r]).unwrap_or(0);
                let seconds = (j - start) as f64 * step;
                stops.push(Stop {
                    start: grid.time[start],
                    end: grid.time[j],
                    state: names[dominant].clone(),
                    micro: seconds < options.micro,
                });
            }
            if running_now {
                let mut p = start;
                while p < j {
                    let hour = (grid.time[p] / 3600.0).floor() as i64;
                    let mut end = p + 1;
                    while end < j && (grid.time[end] / 3600.0).floor() as i64 == hour {
                        end += 1;
                    }
                    if let Some(c) = ffi::cycle(&filtered[p..end], step) {
                        let (weighted, count) = by_hour.entry(hour).or_default();
                        *weighted += c * (end - p) as f64;
                        *count += end - p;
                    }
                    p = end;
                }
            }
        }
    }
    let mut hours: Vec<Hour> = by_hour
        .into_iter()
        .map(|(h, (weighted, count))| {
            let cycle = weighted / count as f64;
            Hour {
                start: h as f64 * 3600.0,
                cycle,
                flagged: false,
            }
        })
        .collect();
    let med = median(&mut hours.iter().map(|h| h.cycle).collect::<Vec<_>>());
    if let Some(m) = med {
        for h in &mut hours {
            h.flagged = (h.cycle - m).abs() > 0.05 * m;
        }
    }
    let levels = order
        .iter()
        .enumerate()
        .map(|(r, &s)| (names[r].clone(), model.mean[s]))
        .collect();
    let spans = state_spans(&grid.time, &states, &names, &rank, step);
    let worst = worst_hour(&stops, &grid.time, &filtered);
    let data_seconds = samples.len() as f64 * step;
    Ok(Analysis {
        signal: name,
        unit: series.unit.clone(),
        step,
        first: grid.time[0],
        last: grid.time[grid.time.len() - 1] + step,
        micro_limit: options.micro,
        min_shutdown: options.min_shutdown,
        dwell: options.dwell,
        levels,
        states_by_bic: info.bic_states,
        running_share: 100.0 * running as f64 / samples.len() as f64,
        data_seconds,
        no_data: (filtered.len() - samples.len()) as f64 * step,
        stops,
        hours,
        spans,
        worst,
        median_cycle: med,
        forced_close: info.forced_states_close != 0,
    })
}

fn state_spans(
    time: &[f64],
    states: &[Option<usize>],
    names: &[String],
    rank: &[usize],
    step: f64,
) -> Vec<Span> {
    let label = |s: &Option<usize>| match s {
        Some(s) => names[rank[*s]].as_str(),
        None => "no data",
    };
    let mut spans = Vec::new();
    let mut i = 0;
    while i < states.len() {
        let start = i;
        let current = label(&states[i]);
        while i < states.len() && label(&states[i]) == current {
            i += 1;
        }
        let end = if i < time.len() {
            time[i]
        } else {
            time[time.len() - 1] + step
        };
        spans.push(Span {
            start: time[start],
            end,
            state: current.to_string(),
        });
    }
    spans
}

fn worst_hour(stops: &[Stop], time: &[f64], value: &[f64]) -> Option<WorstHour> {
    let mut lost = std::collections::BTreeMap::<i64, f64>::new();
    for s in stops {
        let hour = (s.start / 3600.0).floor() as i64;
        let boundary = (hour as f64 + 1.0) * 3600.0;
        *lost.entry(hour).or_default() += s.end.min(boundary) - s.start;
        if s.end > boundary {
            // A full hour is the largest possible loss. For a multi-hour
            // stop only its earliest full hour can win the tie-break.
            *lost.entry(hour.saturating_add(1)).or_default() += (s.end - boundary).min(3600.0);
        }
    }
    let (hour, _) = lost
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))?;
    let (t0, t1) = (hour as f64 * 3600.0, (hour as f64 + 1.0) * 3600.0);
    let mut picked = WorstHour {
        start: t0,
        time: Vec::new(),
        value: Vec::new(),
    };
    for (t, v) in time.iter().zip(value) {
        if *t >= t0 && *t < t1 && v.is_finite() {
            picked.time.push(*t);
            picked.value.push(*v);
        }
    }
    Some(picked)
}

#[test]
fn worst_hour_uses_overlap_and_earliest_tie() {
    let stop = |start, end| Stop {
        start,
        end,
        state: "idle".into(),
        micro: false,
    };
    let pick = |s: &[Stop]| worst_hour(s, &[], &[]).unwrap().start;
    assert_eq!(pick(&[stop(3590., 3800.)]), 3600.);
    assert_eq!(pick(&[stop(3500., 3700.)]), 0.);
    assert_eq!(pick(&[stop(3590., 15_000.)]), 3600.);
    assert_eq!(pick(&[stop(3500., 3650.), stop(4000., 4100.)]), 3600.);
}

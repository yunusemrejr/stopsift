# stopsift

Measure machine runtime, micro-stops and cycle time from a single signal such as motor current. See where time disappeared and keep recording gaps separate from downtime.

<picture>
  <source media="(max-width: 600px)" srcset="docs/overview-mobile.svg">
  <img src="docs/overview.svg" alt="Synthetic demo. Duration of each of 37 short stops in sequence across three days.">
</picture>

[**Demo HTML**](https://github.com/yunusemrejr/stopsift/raw/refs/heads/main/docs/demo.html) · [Shift summary](docs/shift-summary.txt)

[Quick start](#quick-start) · [Demo findings](#demo-findings) · [Report](#what-you-get) · [Input and options](#use-it-on-your-own-data) · [Method](#how-it-works) · [Limitations](#what-it-cannot-do) · [Tests](https://github.com/yunusemrejr/stopsift/actions/workflows/ci.yml)

## Quick start

**From source · 0.3.0**  Use Rust 1.82+ with C and C++ compilers. Run the demo in a fresh folder. All analysis stays on your machine.

```sh
cargo install --git https://github.com/yunusemrejr/stopsift --locked
stopsift demo --timeline states.csv --export stops.csv --no-open
```

The tool returns exit code `1` when it finds something to review. A run error returns `2`.

Use `states.csv` to reconstruct a shift and `stops.csv` for individual interruptions. When a stop crosses the hour, the worst-hour calculation counts only the time inside each hour.

<details>
<summary>Ready-made binaries for Windows, macOS and Linux</summary>

[Download a release](https://github.com/yunusemrejr/stopsift/releases/latest) and verify the file against `SHA256SUMS`. The binaries are unsigned. Build from source for the 0.3.0 report features if the latest binary is older. With 0.1.0, start with `stopsift demo`.

| Platform | Builds | Installer |
| --- | --- | --- |
| Windows | x64, ARM64 | [PowerShell](install.ps1) |
| macOS | Intel, Apple Silicon | [Shell](install.sh) |
| Linux | x64, ARM64, ARMv7 | [Shell](install.sh) |

The installers fetch the latest published release and check its checksum. Set `PLANTBENCH_ARCH` to choose a supported architecture explicitly.

</details>

## Demo findings

### What counts as lost time?

Check the state timeline against the shift log. The demo separates three kinds of interruption.

| Observation | Time accounting |
| --- | --- |
| 37 short stops | 71 min of downtime |
| 3 long stops | 7 min each. Check for planned breaks. |
| No readings on 2 January from 20:00 to 20:20 | Exclude 20 min from observed time. |

Compare the 64.4% running share with the periods that have data. A scheduled pause and an unplanned stop can have the same current trace.

## What you get

![The stopsift report for the demo file](docs/report.png)

Save **Demo HTML** as a file and open it in a browser. **Report index** jumps to the evidence. Under a line or scatter plot, **Inspect values** shows the extremes and counts missing samples. **Save table as CSV** exports the displayed rows.

Use **Save summary** for a plain-text handover. It includes a blank review checklist. To keep your marks, print with **Review checklist** open.

<details>
<summary>Reproduce the standard demo and inspect its results</summary>

Run the default demo in a fresh directory.

```
stopsift demo
```

The demo writes `stopsift-demo.csv`: three days of a made-up motor current, one reading per second. The machine is off at night near 0.1 A, idles near 2 A and runs near 11 A with a ripple that repeats every 14 seconds. During the days there are 37 short stops of 8 seconds to 4 minutes and three longer stops of 7 minutes, and one stretch of two hours where the cycle is 16 seconds. A gap of 20 minutes has no data. stopsift should find all of this, and it does:

```
The machine ran 64.4% of the time with data. 37 micro-stops (shorter than 5 min) cost 1 h 11 min in total; one cycle takes 14.0 s.
Long stops: 3. No data: 20 min. Planned breaks are not known to the tool, so the running share is not a full OEE figure.

State     Level
off       0.099 A
idle      2.003 A
running   11.000 A
Cycle time 15.99 s at 2024-01-02 12:00:00 differs by more than 5% from the median.
Cycle time 16.01 s at 2024-01-02 13:00:00 differs by more than 5% from the median.
```

The report opens in your browser. It is also saved as `stopsift-demo.stopsift.html`.

</details>

## Use it on your own data

You need a CSV file with a timestamp column and one column with the signal, for example the current in amperes. Most data loggers and historians can export this. Several signal columns are fine; you then choose one.

```
timestamp,current [A]
2024-01-01 08:00:00,10.8
2024-01-01 08:00:01,11.3
2024-01-01 08:00:02,11.1
```

Run `stopsift yourfile.csv`, or drag the file onto the program. With no arguments, stopsift asks for a file and, when the file has several signals, asks which one to use. The report is written next to your file as `yourfile.stopsift.html`.

| Option | Meaning |
| --- | --- |
| `--signal NAME` | Which column to analyse |
| `--micro 5m` | Stops shorter than this are micro-stops (default 5 minutes) |
| `--min-dwell 3s` | A state shorter than this joins its neighbour (default 3 seconds) |
| `--min-shutdown 1h` | Time switched off that makes a pause a shutdown, such as a night (default 1 hour) |
| `--states auto\|2\|3\|4` | Number of machine states; auto lets the data decide |
| `--export stops.csv` | Write every stop to a file: start, end, seconds, state, kind |
| `--out FILE` | Where to write the report |
| `--timeline states.csv` | Export the complete sequence of state intervals, including periods without data. |
| `--json` | Print the results as JSON and nothing else |
| `--no-open` | Do not open the report in the browser |

Exit code 0 means there was nothing to act on, 1 means stops or a changed cycle time were found, 2 means the tool could not run and says why.

## How to read the result

- **Running share** is the time the machine produced divided by the time the file has data for. A gap in the data is left out of both.
- **Micro-stops** are pauses between two running periods that are shorter than your limit. Their total is the time you could win back by finding their cause. Look at the hour of day when they cluster: a shift change, a material feed, a tool change.
- **Cycle time** is how long one working movement takes. A flagged hour is more than 5% away from the median; check what was different then, such as material, tool wear or a changed setting.
- **Levels** are what the tool thinks "off", "idle" and "running" look like in your signal. Compare them with what you know of the machine. If they do not fit, the other numbers do not either.

## How it works

stopsift first smooths the signal a little and treats a long hole in the data as "no data". It then fits a hidden Markov model with two, three and four states. A hidden Markov model is a way to guess which state a machine is in from a noisy signal, knowing that a machine tends to stay in a state for a while. It starts from the signal's typical levels and improves its guess step by step, and the Bayesian information criterion picks the number of states that explains the signal without being more complicated than needed. Two levels closer than a tenth of the signal's range count as one state, because a machine that ripples while it runs is still doing one thing. Every stretch of data is then decoded into the most probable sequence of states, and very short blips are joined to their neighbours. A stop is a pause between two running periods. The cycle time comes from the autocorrelation of the running signal, which asks by how much time the signal must be shifted to look like itself again. The exact steps, constants and limits are in [docs/how-it-works.md](docs/how-it-works.md).

## What it cannot do

- It does not know planned breaks. A lunch break shorter than one hour is listed as a stop, so the running share is not a full OEE figure.
- It does not know why a machine stopped. It shows when.
- It needs a signal that really differs between the states. If idle and running draw the same current, they cannot be told apart.
- A file with a constant signal, or with fewer than 20 readings, is refused with a message.
- A signal without a repeating movement has no cycle time. The report says so.
- It is built for one machine per file. Several machines on one signal give a muddled picture.

## Can I trust it?

- It runs offline, sends nothing anywhere and never writes to a plant device.
- The same input gives the same output. The only value that changes between two runs is the time of the run in the report.
- Release files carry SHA-256 checksums and build provenance.
- The code is small enough to read: the application is Rust, the streaming state estimator is C in `core/`, and the learning code is C++ in `ml/`.
- Tests include the demo with its planted answer (37 micro-stops, 3 long stops, a cycle of 14 s with two slow hours at 16 s, a gap of 20 minutes), a check of the decoder against all possible state sequences for short signals, hostile inputs (empty, one sample, constant, not a number, infinite), and memory-safety checks of the C and C++ code with AddressSanitizer and UndefinedBehaviorSanitizer.
- Not tested: real plant data from your site, and Windows and macOS builds of the C and C++ code. Reports of wrong results are welcome as issues.

## Related software

- Machine monitoring and OEE systems from automation vendors count stops, usually from a PLC connection or from operator input. stopsift needs neither, only a signal, and it does not know the reasons.
- [hmmlearn](https://github.com/hmmlearn/hmmlearn) is a Python library for hidden Markov models. It fits the same kind of model, but you write the program around it, and it does not know about stops, gaps or cycle times.

## Build from source

```
git clone https://github.com/yunusemrejr/stopsift
cd stopsift && cargo build --release --locked
```

You need Rust 1.82 or newer and a C and a C++ compiler. The program is `target/release/stopsift`.

## Continue with Plantbench

- [stepdrift](https://github.com/yunusemrejr/stepdrift) · Find the step behind a longer cycle.
- [tripsleuth](https://github.com/yunusemrejr/tripsleuth) · Rank early changes before a shutdown.
- [All ten tools](https://github.com/yunusemrejr/plantbench#the-tools) · Choose a tool by the data you have.

## Licence and credits

MIT. Do what you want with it. Made by Yunus Emre Vurgun & Fable 5.2.

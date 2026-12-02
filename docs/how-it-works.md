# How stopsift works

A current signal can show when a machine is off, waiting or producing. Stopsift groups similar signal levels and looks at how the signal changes over time. A repeating rise and fall during production can reveal a cycle. A pause between producing periods is a stop. These are estimates: check the learned levels against the machine. A scheduled break and an unplanned stop can look alike, so the running share is not a complete overall equipment effectiveness (OEE) figure.

A hidden Markov model is a way to estimate an unseen operating state from a measured signal while allowing states to persist or change. Here each state has a typical level and a spread around that level. The lowest level is called off, the highest running, and levels between them idle; with four states the top one is called running, heavy load and the one below it running. These names describe the signal levels, not a verified cause.

Two levels closer than a tenth of the signal's range are treated as one state, because a machine that ripples while it runs is still doing one thing. The range ignores the lowest and highest half percent of readings. When a state count is forced with `--states`, the levels are not combined and a warning appears if two are close.

## The steps in order

1. **Reading.** `plantbench::table::read_series` reads the CSV. The sampling step is the median gap between timestamps. The file is placed on an even grid of that step; a grid step with no reading is a gap. Gaps are the state "no data": they are left out of every ratio, and each stretch between gaps is processed separately, so samples are never joined across a gap.
2. **Smoothing.** A median filter of 5 samples runs inside each stretch (shorter at the stretch ends).
3. **Fitting.** All stretches together give the samples to fit, at most 200,000 of them, evenly spaced. For K = 2, 3 and 4 states:
   - The starting levels come from one-dimensional k-means. The sorted samples are split where the squared error falls most, until K groups exist, then at most 50 k-means updates run, stopping when no mean moves by more than 1e-8 times the range.
   - The starting probabilities are uniform, and each state stays in itself with probability 0.98, the rest shared between the other states.
   - Baum-Welch (the expectation-maximisation method for hidden Markov models) runs in log probability, for at most 100 updates or until the log-likelihood changes by less than 1e-5. Means and variances are updated from the posterior state weights, with variances computed around the previous mean to limit rounding error, and floored at (0.001 × range)². The model that is returned is the one after the last update, and its likelihood is computed from those parameters.
   - The Bayesian information criterion, BIC = −2 × log-likelihood + (K² + 2K − 1) × log(sample count), scores each K. The lowest BIC gives the first choice. `--states 2|3|4` uses that K instead.
4. **Separation rule.** While two neighbouring levels are closer than 10% of the range, the closest pair is merged: their start weights are the smoothed state weights from the last Baum-Welch pass, the merged level and variance are the weighted combination, transition rows and columns are added, and the smaller model is refitted from that start. This goes on until no pair is close; it can end at one state, which is reported as "one state only: nothing to separate".
5. **Decoding.** The Viterbi algorithm finds the most probable state sequence of each stretch, in log probability. A run shorter than `--min-dwell` (default 3 s) is joined to the previous state, or to the next one at the start of a stretch.
6. **Naming.** Lowest level off, highest running, between them idle. Each level is printed so the names can be checked.
7. **Stops.** In each stretch, a period that is not running and lies between two running periods is a stop, with its start, length and the state that covers most of it. It is a micro-stop if shorter than `--micro` (default 5 min), otherwise a long stop. A period that holds at least `--min-shutdown` (default 1 h) of the state off is a shutdown, for example a night, and is not listed.
8. **Running share** is the number of running samples divided by the number of samples with data.
9. **Cycle time.** Each running stretch is cut at the clock hour. For each piece the straight-line trend is removed and the autocorrelation is computed for delays up to 600 s or half the piece, whichever is shorter. The first local maximum above 0.3 gives the cycle time, refined by a three-point parabola. The cycle time of an hour is the average of its pieces weighted by length. The median over all hours is the reported cycle time, and an hour more than 5% away from it is flagged. If no piece shows a peak, the signal shows no repeating cycle.

## Exit codes and files

Exit code 0 means nothing to act on, 1 means stops or a changed cycle time were found, 2 means the tool could not run. The HTML report is written next to the input as `<name>.stopsift.html`; `--export` writes every stop as CSV with start, end, seconds, state and kind.

## The kernels

`core/stopsift_core.c` is the streaming estimator: `sift_filter_push` takes one sample and returns the current state and its probability, with no allocation. `ml/stopsift_ml.cpp` holds `sift_fit`, `sift_decode`, `sift_merge_dwell` and `sift_cycle` behind a plain C interface. Both return status codes: 0 ok, 1 invalid input, 2 numeric failure, 3 one state only. `sift_fit` reports the BIC of the model it chose (of the forced model when `--states` is given), the range, the number of states chosen by BIC, the final number, and whether forced states are close.

## Limits

A signal may not distinguish idle from off or running from heavy load. The separation rule can reduce the state count to one. Short or flat input cannot support a fit and is refused with a message. A periodic signal can produce a misleading cycle peak; noisy or non-repeating production can produce none. A pause that lasts less than the shutdown time but is planned, such as a lunch break, is listed as a stop. Fitting uses the samples of all stretches together and does not model the length of a gap. A streaming estimate can differ from full-sequence decoding because it cannot revise earlier states. Non-finite samples are rejected at the interface, and long files are fitted on an even subsample, so memory stays bounded.

## References

- L. R. Rabiner, "A Tutorial on Hidden Markov Models and Selected Applications in Speech Recognition," Proceedings of the IEEE, 1989.
- G. Schwarz, "Estimating the Dimension of a Model," Annals of Statistics, 1978.

Yunus Emre Vurgun & Fable 5.2

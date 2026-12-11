## Changes in 0.2.0

Export machine state intervals and apportion downtime across hour boundaries.

Use `states.csv` to reconstruct a shift and `stops.csv` for individual interruptions. When a stop crosses the hour, the worst-hour calculation counts only the time inside each hour.

Reports now include section links and a responsive layout. The installers recognise Apple Silicon under Rosetta and Windows on ARM under emulation.

## Download

| System | File |
| --- | --- |
| Windows (Intel/AMD) | `stopsift-windows-x64.exe` |
| Windows (ARM) | `stopsift-windows-arm64.exe` |
| macOS (Apple Silicon) | `stopsift-macos-arm64.tar.gz` |
| macOS (Intel) | `stopsift-macos-x64.tar.gz` |
| Linux (Intel/AMD, any distribution) | `stopsift-linux-x64.tar.gz` |
| Linux (ARM 64-bit, any distribution) | `stopsift-linux-arm64.tar.gz` |
| Linux (ARM 32-bit, e.g. older Raspberry Pi and gateways) | `stopsift-linux-armv7.tar.gz` |

`SHA256SUMS` lists the checksum of every file. Each file also carries a build
provenance attestation: `gh attestation verify <file> --repo yunusemrejr/stopsift`.

Install and first steps: see the [README](https://github.com/yunusemrejr/stopsift#readme).

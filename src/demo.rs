use std::io::{BufWriter, Write};
use std::path::Path;
pub fn write(path: &Path) -> Result<(), String> {
    let file =
        std::fs::File::create(path).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    let mut out = BufWriter::new(file);
    writeln!(out, "timestamp,current [A]").map_err(|e| e.to_string())?;
    let mut seed = 73u64;
    for t in 0..259200usize {
        if (86400 + 20 * 3600..86400 + 20 * 3600 + 1200).contains(&t) {
            continue;
        }
        let d = t / 86400;
        let h = t % 86400;
        let mut level = if h < 7 * 3600 {
            0
        } else if h < 8 * 3600 {
            1
        } else {
            2
        };
        for j in 0..if d == 0 { 13 } else { 12 } {
            let start = 8 * 3600 + 900 + j * 4000;
            let length = if j == 12 { 240 } else { 8 + j * 19 };
            if (start..start + length).contains(&h) {
                level = 1;
            }
        }
        if (8 * 3600 + 2800..8 * 3600 + 3220).contains(&h) {
            level = 1;
        }
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let noise = ((seed >> 32) as u32 as f64 / u32::MAX as f64 - 0.5) * 0.6;
        let period = if d == 1 && (12 * 3600..14 * 3600).contains(&h) {
            16.0
        } else {
            14.0
        };
        let value = match level {
            0 => 0.1,
            1 => 2.0,
            _ => 11.0 + 0.5 * (std::f64::consts::TAU * t as f64 / period).sin(),
        } + noise;
        writeln!(
            out,
            "{},{value:.6}",
            plantbench::table::format_timestamp(1704067200.0 + t as f64)
        )
        .map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())
}

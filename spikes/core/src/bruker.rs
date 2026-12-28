//! Processed Bruker 2D data (2rr, procs, proc2s). Format knowledge from nmrglue (BSD-3-Clause, J. J. Helmus) and real files.
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn param(text: &str, key: &str) -> Option<f64> {
    let tag = format!("##${key}=");
    text.lines()
        .find_map(|l| l.strip_prefix(&tag))
        .and_then(|v| v.trim().parse().ok())
}

/// Accept the experiment folder, its pdata folder, a single procno, or any file inside.
fn find_procno(p: &Path) -> Result<PathBuf, String> {
    let dir = if p.is_file() {
        p.parent().unwrap_or(p)
    } else {
        p
    };
    for c in [dir.to_path_buf(), dir.join("pdata/1"), dir.join("1")] {
        if c.join("2rr").is_file() {
            return Ok(c);
        }
    }
    // One level down: a dataset folder that holds numbered experiments.
    let mut subs: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .collect();
    subs.sort();
    subs.iter()
        .map(|s| s.join("pdata/1"))
        .find(|c| c.join("2rr").is_file())
        .ok_or_else(|| format!("no processed 2D spectrum (2rr) in {}", dir.display()))
}

/// Returns the metadata and all levels of a max-abs mip pyramid as f32, finest first, tightly packed.
pub fn open2d(path: &str) -> Result<(Value, &'static [u8]), String> {
    let t0 = Instant::now();
    let dir = find_procno(Path::new(path))?;
    let text = |n: &str| {
        fs::read(dir.join(n))
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|e| format!("{n}: {e}"))
    };
    let (p2, p1) = (text("procs")?, text("proc2s")?);
    let need = |t: &str, k: &str| param(t, k).ok_or_else(|| format!("{k} missing"));
    let (nx, ny) = (need(&p2, "SI")? as usize, need(&p1, "SI")? as usize);
    let tile = |v: Option<f64>, n: usize| {
        v.map(|v| v as usize)
            .filter(|v| *v > 0 && *v <= n)
            .unwrap_or(n)
    };
    let (tx, ty) = (tile(param(&p2, "XDIM"), nx), tile(param(&p1, "XDIM"), ny));
    let raw = fs::read(dir.join("2rr")).map_err(|e| format!("2rr: {e}"))?;
    if !nx.is_power_of_two()
        || !ny.is_power_of_two()
        || nx > 16384
        || ny > 16384
        || raw.len() != nx * ny * 4
        || nx % tx != 0
        || ny % ty != 0
    {
        return Err(format!(
            "unexpected layout: {nx} x {ny} points, tiles {tx} x {ty}, {} bytes",
            raw.len()
        ));
    }
    if param(&p2, "DTYPP").unwrap_or(0.0) != 0.0 {
        return Err("only integer data in this spike".into());
    }
    let big = param(&p2, "BYTORDP") == Some(1.0);
    let scale = 2f64.powi(param(&p2, "NC_proc").unwrap_or(0.0) as i32) as f32;
    let mut lvl = vec![0f32; nx * ny];
    let mut src = raw.chunks_exact(4);
    for y0 in (0..ny).step_by(ty) {
        for x0 in (0..nx).step_by(tx) {
            for y in y0..y0 + ty {
                for v in &mut lvl[y * nx + x0..y * nx + x0 + tx] {
                    let b: [u8; 4] = src.next().unwrap().try_into().unwrap();
                    *v = (if big {
                        i32::from_be_bytes(b)
                    } else {
                        i32::from_le_bytes(b)
                    }) as f32
                        * scale;
                }
            }
        }
    }
    let read_ms = t0.elapsed().as_secs_f64() * 1e3;
    // Noise from the median of absolute values on a sparse sample.
    let mut sample: Vec<f32> = lvl.iter().step_by(37).map(|v| v.abs()).collect();
    let mid = sample.len() / 2;
    let noise = *sample.select_nth_unstable_by(mid, f32::total_cmp).1 * 1.4826;
    let (min, max) = lvl
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));

    let mut all: Vec<f32> = Vec::with_capacity(nx * ny * 4 / 3 + 16);
    let mut dims = vec![[nx, ny]];
    all.extend_from_slice(&lvl);
    let (mut w, mut h) = (nx, ny);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let (fx, fy) = (w / nw, h / nh);
        let mut next = vec![0f32; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let mut best = 0f32;
                for yy in 0..fy {
                    for xx in 0..fx {
                        let v = lvl[(y * fy + yy) * w + x * fx + xx];
                        if v.abs() > best.abs() {
                            best = v;
                        }
                    }
                }
                next[y * nw + x] = best;
            }
        }
        all.extend_from_slice(&next);
        dims.push([nw, nh]);
        (lvl, w, h) = (next, nw, nh);
    }
    let axis = |t: &str, n: usize| {
        let (sf, sw, off) = (
            param(t, "SF").unwrap_or(1.0),
            param(t, "SW_p").unwrap_or(1.0),
            param(t, "OFFSET").unwrap_or(0.0),
        );
        let nuc = t
            .lines()
            .find_map(|l| l.strip_prefix("##$AXNUC="))
            .map(|v| v.trim().trim_matches(['<', '>']).to_owned());
        json!({"n": n, "sf": sf, "offsetPpm": off, "widthPpm": sw / sf, "nucleus": nuc})
    };
    let meta = json!({
        "path": dir.display().to_string(), "x": axis(&p2, nx), "y": axis(&p1, ny), "levels": dims,
        "noise": noise, "min": min, "max": max, "readMs": read_ms, "totalMs": t0.elapsed().as_secs_f64() * 1e3,
    });
    let boxed: &'static mut [f32] = Box::leak(all.into_boxed_slice()); // spike only: leaked per opened spectrum
    let bytes = unsafe { std::slice::from_raw_parts(boxed.as_ptr().cast::<u8>(), boxed.len() * 4) };
    Ok((meta, bytes))
}

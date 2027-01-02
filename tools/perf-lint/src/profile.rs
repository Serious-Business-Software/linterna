#[test]
fn regression_budget() {
    assert!(regressed("p95_us", 100., 120.));
    assert!(!regressed("p95_us", 100., 104.));
    assert!(regressed("draws", 1., 2.));
}

use serde_json::Value;
use std::{collections::BTreeMap, fs};
type Rows = BTreeMap<String, Value>;
fn read(path: &str) -> Result<Rows, String> {
    parse(&fs::read_to_string(path).map_err(|e| e.to_string())?)
}
fn parse(text: &str) -> Result<Rows, String> {
    let mut rows = Rows::new();
    let mut lines = text.lines().peekable();
    let quality = lines.peek()
        == Some(&"width,poses,angle,tick,triangles,changed_pixels,mae_rgb,max_channel_delta");
    if quality {
        lines.next();
    }
    for line in lines {
        let v: Value = if quality {
            let fields = line.split(',').collect::<Vec<_>>();
            let [w, p, a, t, tri, changed, mae, peak] = fields.as_slice() else {
                return Err("malformed quality row".into());
            };
            let number = |v: &str| v.parse::<u64>().map_err(|e| e.to_string());
            let error = mae.parse::<f64>().map_err(|e| e.to_string())?;
            if !error.is_finite() || error < 0. {
                return Err("invalid image error".into());
            }
            serde_json::json!({"scene":format!("quality-{w}-{p}-{a}-{t}"),"triangles":number(tri)?,"changed_pixels":number(changed)?,"mae_rgb":error,"peak":number(peak)?})
        } else {
            serde_json::from_str(line).map_err(|e| e.to_string())?
        };
        let name = v["scene"].as_str().ok_or("missing scene")?.to_owned();
        if name.is_empty() {
            return Err("empty scene name".into());
        }
        for (key, value) in v.as_object().ok_or("expected profile object")? {
            if !matches!(key.as_str(), "scene" | "image" | "breaks")
                && !value.as_f64().is_some_and(|v| v >= 0.)
            {
                return Err(format!("{name}: expected nonnegative metric {key}"));
            }
        }
        if rows.insert(name, v).is_some() {
            return Err("duplicate scene".into());
        }
    }
    if rows.is_empty() {
        return Err("empty profile".into());
    }
    Ok(rows)
}
fn regressed(k: &str, b: f64, a: f64) -> bool {
    let tolerance = match k {
        "p50_us" | "p95_us" | "p99_us" | "allocations" | "wait_us" | "pack_us" => 0.1,
        _ => 0.,
    };
    a > b * (1. + tolerance)
}
#[derive(Default)]
pub struct Profile {
    pub failed: bool,
    weights: BTreeMap<String, u8>,
}
impl Profile {
    pub fn load(path: &str, baseline: Option<&str>) -> Result<Self, String> {
        let rows = read(path)?;
        let mut p = Self::default();
        if let Some(path) = baseline {
            let old = read(path)?;
            for (name, b) in old {
                let a = rows
                    .get(&name)
                    .ok_or_else(|| format!("missing scene {name}"))?;
                if !same_sampling(a, &b) {
                    return Err(format!("{name}: incompatible sample or warmup counts"));
                }
                for k in ["actors", "poses", "visible", "image", "width", "height"] {
                    if a[k] != b[k] {
                        p.failed = true;
                        eprintln!("{name}: changed {k} {} -> {}", b[k], a[k]);
                    }
                }
                for k in [
                    "draws",
                    "triangles",
                    "upload_bytes",
                    "allocations",
                    "p50_us",
                    "p95_us",
                    "p99_us",
                    "wait_us",
                    "pack_us",
                    "evaluations",
                    "changed_pixels",
                    "mae_rgb",
                    "peak",
                    "evictions",
                    "prepared_hidden",
                    "transforms",
                ] {
                    if let Some(before) = b[k].as_f64() {
                        let after = a[k]
                            .as_f64()
                            .ok_or_else(|| format!("{name}: missing {k}"))?;
                        if regressed(k, before, after) {
                            p.failed = true;
                            eprintln!("{name}: regression {k} {before} -> {after}");
                        }
                    }
                }
            }
        }
        let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (name, r) in rows {
            if r.get("changed_pixels").is_some() {
                if r["changed_pixels"].as_u64().is_some_and(|v| v > 0) {
                    eprintln!(
                        "{name}: {} changed pixels, peak {}",
                        r["changed_pixels"], r["peak"]
                    );
                }
                continue;
            }
            if let (Some(count), Some(pack)) = (r["actors"].as_u64(), r["pack_us"].as_f64())
                && count > 0
            {
                let class = if r["visible"] == 0 {
                    "hidden"
                } else {
                    "visible"
                };
                let pose = if r["actors"] == r["poses"] {
                    "independent"
                } else {
                    "shared"
                };
                groups.entry((class, pose)).or_default().push((count, pack));
            }
            let n = |k: &str| r[k].as_f64().unwrap_or(0.);
            let div = |k: &str, d: &str| n(k) / n(d).max(1.);
            let mut warn = |rule: &str, metric: f64| {
                let bonus = if metric >= 2. { 6 } else { 4 };
                p.weights
                    .entry(rule.into())
                    .and_modify(|v| *v = bonus.max(*v))
                    .or_insert(bonus);
                eprintln!("  {rule}: {metric:.3}");
            };
            eprintln!(
                "{name}: {:.3} draws/visible, {:.1} instances/draw, {:.2} triangles/pixel, {:.2} evaluations/pose, {:.2} transforms/bone, {:.1} bytes/changed actor, {:.1}% cache hits, {} evictions, {} allocations, {:.0} us wait, {:.0}/{:.0}/{:.0} us p50/p95/p99, batch breaks {}",
                div("draws", "visible"),
                div("visible", "draws"),
                n("triangles") / (n("width") * n("height")).max(1.),
                div("evaluations", "poses"),
                div("transforms", "bones"),
                div("upload_bytes", "changed"),
                100. * n("hits") / (n("hits") + n("misses")).max(1.),
                n("evictions"),
                n("allocations"),
                n("wait_us"),
                n("p50_us"),
                n("p95_us"),
                n("p99_us"),
                r["breaks"]
            );
            if div("wait_us", "p50_us") > 0.5 {
                warn("gpu-roundtrip", div("wait_us", "p50_us"));
            }
            if n("prepared_hidden") > 0. {
                warn("late-culling", div("prepared_hidden", "actors"));
            }
            if n("draws") > 1. && n("visible") > 1. {
                warn("batch-break", div("draws", "visible"));
            }
            if div("evaluations", "poses") > 1. {
                warn("redundant-skinning", div("evaluations", "poses"));
                warn("duplicate-palette", div("evaluations", "poses"));
            }
            if n("evictions") > 0. {
                warn("cache-thrashing", n("evictions"));
            }
            if n("triangles") > n("width") * n("height") * 4. {
                warn(
                    "missing-lod",
                    n("triangles") / (n("width") * n("height")).max(1.),
                );
            }
            if div("transforms", "bones") > 1. {
                warn("hierarchy-rewalk", div("transforms", "bones"));
            }
            if div("p99_us", "p50_us") > 1.5 {
                eprintln!("  high frame-time variance");
            }
            if n("upload_bytes") > 0. && n("changed") == 0. {
                warn("oversized-upload", n("upload_bytes"));
            }
        }
        for ((view, poses), mut points) in groups {
            points.sort_by_key(|v| v.0);
            for pair in points.windows(2) {
                let [(a, t), (b, u)] = [pair[0], pair[1]];
                if a < b && t > 0. && u / (b as f64) > 1.25 * t / (a as f64) {
                    eprintln!(
                        "scaling warning {view}/{poses} {a} to {b}: packing cost per actor rose {:.1}%",
                        100. * (u * a as f64 / (t * b as f64) - 1.)
                    );
                }
            }
        }
        Ok(p)
    }
    pub fn boost(&self, path: &str, f: &super::Finding) -> u8 {
        if (path.ends_with("/readback.rs") && f.rule == "gpu-roundtrip")
            || path.ends_with("/d3/rigged.rs")
            || path.ends_with("/d3/skin.rs")
            || path.ends_with("/d3/crowd.rs")
        {
            self.weights.get(f.rule).copied().unwrap_or(0)
        } else {
            0
        }
    }
}

#[test]
fn malformed_profiles_cannot_pass_silently() {
    for s in [
        "",
        r#"{"scene":"a","draws":-1}"#,
        r#"{"scene":"a","p50_us":"bad"}"#,
        "{\"scene\":\"a\"}\n{\"scene\":\"a\"}",
    ] {
        assert!(parse(s).is_err());
    }
}

#[test]
fn quality_budget_tracks_each_view() {
    let rows=parse("width,poses,angle,tick,triangles,changed_pixels,mae_rgb,max_channel_delta\n8,8,35,1,2000,2,0.003,12").unwrap();
    assert_eq!(rows["quality-8-8-35-1"]["peak"], 12);
    assert!(regressed("changed_pixels", 0., 1.));
}

// Original crowd profiles predate these fields and always used 8 + 41.
fn same_sampling(a: &Value, b: &Value) -> bool {
    [("samples", 41), ("warmups", 8)]
        .into_iter()
        .all(|(k, legacy)| {
            let count = |r: &Value| r.get(k).map_or(Some(legacy), Value::as_u64);
            count(a).is_some() && count(a) == count(b)
        })
}

#[test]
fn compare_like_capture_windows() {
    use serde_json::json;
    let legacy = json!({});
    let short = json!({"samples":41,"warmups":8});
    let long = json!({"samples":401,"warmups":24});
    assert!(same_sampling(&short, &legacy));
    assert!(same_sampling(&long, &long));
    assert!(!same_sampling(&long, &legacy));
    assert!(!same_sampling(&short, &long));
    assert!(!same_sampling(&short, &json!({"warmups":24})));
}

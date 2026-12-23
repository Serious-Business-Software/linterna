use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
struct DepSpec {
    key: String,
    package: String,
    optional: bool,
    default_features: bool,
    features: Vec<String>,
}

#[derive(Debug, Clone)]
struct Manifest {
    name: String,
    features: BTreeMap<String, Vec<String>>,
    deps: Vec<DepSpec>,
}

fn strip_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    for (idx, ch) in line.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' && in_double {
            escape = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '#' && !in_single && !in_double {
            return &line[..idx];
        }
    }
    line
}

fn parse_string_array(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or("");
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in inner.chars() {
        match quote {
            Some(q) if ch == q => {
                items.push(std::mem::take(&mut cur));
                quote = None;
            }
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None => {}
        }
    }
    items
}

fn extract_inline_field<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = body;
    while let Some(pos) = rest.find(key) {
        let after = &rest[pos + key.len()..];
        let before_ok =
            pos == 0 || matches!(rest.as_bytes()[pos - 1], b'{' | b',' | b' ' | b'\t' | b'\n');
        if before_ok {
            let trimmed = after.trim_start();
            if let Some(val) = trimmed.strip_prefix('=') {
                return Some(val.trim_start());
            }
        }
        rest = after;
    }
    None
}

fn parse_quoted_value(after_eq: &str) -> Option<String> {
    let s = after_eq.trim_start();
    let q = s.chars().next().filter(|&c| c == '"' || c == '\'')?;
    let end = s[1..].find(q)?;
    Some(s[1..1 + end].to_string())
}

fn parse_array_value(after_eq: &str) -> Vec<String> {
    let s = after_eq.trim_start();
    let Some(end) = s.find(']') else {
        return Vec::new();
    };
    parse_string_array(&s[..=end])
}

fn parse_bool_value(after_eq: &str) -> Option<bool> {
    let s = after_eq.trim_start();
    if s.starts_with("true") {
        Some(true)
    } else if s.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn parse_dep(key: &str, rhs: &str) -> DepSpec {
    let rhs = rhs.trim();
    if !rhs.starts_with('{') {
        return DepSpec {
            key: key.to_string(),
            package: key.to_string(),
            optional: false,
            default_features: true,
            features: Vec::new(),
        };
    }
    let package = extract_inline_field(rhs, "package")
        .and_then(parse_quoted_value)
        .unwrap_or_else(|| key.to_string());
    let optional = extract_inline_field(rhs, "optional")
        .and_then(parse_bool_value)
        .unwrap_or(false);
    let default_features = extract_inline_field(rhs, "default-features")
        .and_then(parse_bool_value)
        .unwrap_or(true);
    let features = extract_inline_field(rhs, "features")
        .map(parse_array_value)
        .unwrap_or_default();
    DepSpec {
        key: key.to_string(),
        package,
        optional,
        default_features,
        features,
    }
}

fn join_logical_lines(text: &str) -> Vec<(String, Vec<String>)> {
    let mut sections: Vec<(String, Vec<String>)> = Vec::new();
    let mut current_section = String::new();
    let mut current_lines: Vec<String> = Vec::new();
    let mut pending = String::new();
    let mut bracket_depth: i32 = 0;
    let mut brace_depth: i32 = 0;

    for raw_line in text.lines() {
        let clean = strip_comment(raw_line).trim();
        if clean.is_empty() {
            continue;
        }
        if bracket_depth == 0 && brace_depth == 0 && clean.starts_with('[') && clean.ends_with(']')
        {
            if !current_lines.is_empty() || !current_section.is_empty() {
                sections.push((
                    std::mem::take(&mut current_section),
                    std::mem::take(&mut current_lines),
                ));
            }
            current_section = clean.to_string();
            continue;
        }
        if !pending.is_empty() {
            pending.push(' ');
        }
        pending.push_str(clean);
        for ch in clean.chars() {
            match ch {
                '[' => bracket_depth += 1,
                ']' => bracket_depth -= 1,
                '{' => brace_depth += 1,
                '}' => brace_depth -= 1,
                _ => {}
            }
        }
        if bracket_depth <= 0 && brace_depth <= 0 {
            bracket_depth = 0;
            brace_depth = 0;
            current_lines.push(std::mem::take(&mut pending));
        }
    }
    if !current_lines.is_empty() || !current_section.is_empty() {
        sections.push((current_section, current_lines));
    }
    sections
}

fn is_normal_dep_section(section: &str) -> bool {
    section == "[dependencies]"
        || (section.starts_with("[target.") && section.ends_with(".dependencies]"))
}

fn parse_manifest(path: &Path) -> Manifest {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut name = String::new();
    let mut features = BTreeMap::new();
    let mut deps = Vec::new();

    for (section, lines) in join_logical_lines(&text) {
        if section == "[package]" {
            for line in lines {
                if let Some((k, v)) = line.split_once('=')
                    && k.trim() == "name"
                    && let Some(parsed) = parse_quoted_value(v)
                {
                    name = parsed;
                }
            }
        } else if section == "[features]" {
            for line in lines {
                if let Some((k, v)) = line.split_once('=') {
                    features.insert(k.trim().to_string(), parse_string_array(v));
                }
            }
        } else if is_normal_dep_section(&section) {
            for line in lines {
                if let Some((k, v)) = line.split_once('=') {
                    deps.push(parse_dep(k.trim(), v));
                }
            }
        }
    }

    assert!(
        !name.is_empty(),
        "missing package name in {}",
        path.display()
    );
    Manifest {
        name,
        features,
        deps,
    }
}

fn load_workspace_manifests(root: &Path) -> BTreeMap<String, Manifest> {
    let mut out = BTreeMap::new();
    let crates_dir = root.join("crates");
    for entry in fs::read_dir(&crates_dir).expect("read crates/") {
        let entry = entry.expect("crates entry");
        let manifest = entry.path().join("Cargo.toml");
        if manifest.is_file() {
            let parsed = parse_manifest(&manifest);
            out.insert(parsed.name.clone(), parsed);
        }
    }
    out
}

fn activate_crate(
    manifests: &BTreeMap<String, Manifest>,
    enabled: &mut BTreeMap<String, BTreeSet<String>>,
    crate_name: &str,
    default_features: bool,
    extra: &[String],
) -> bool {
    let mut changed = false;
    let first_activation = !enabled.contains_key(crate_name);
    let entry = enabled.entry(crate_name.to_string()).or_default();
    if first_activation {
        changed = true;
    }
    if default_features
        && manifests
            .get(crate_name)
            .is_some_and(|m| m.features.contains_key("default"))
        && entry.insert("default".to_string())
    {
        changed = true;
    }
    for feat in extra {
        if entry.insert(feat.clone()) {
            changed = true;
        }
    }
    changed
}

fn resolve_features(
    manifests: &BTreeMap<String, Manifest>,
    root_crate: &str,
    root_default_features: bool,
    extra_features: &[&str],
) -> BTreeMap<String, BTreeSet<String>> {
    let mut enabled: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let extra: Vec<String> = extra_features.iter().map(|s| (*s).to_string()).collect();
    activate_crate(
        manifests,
        &mut enabled,
        root_crate,
        root_default_features,
        &extra,
    );

    loop {
        let mut changed = false;
        let snapshot: Vec<(String, Vec<String>)> = enabled
            .iter()
            .map(|(k, v)| (k.clone(), v.iter().cloned().collect()))
            .collect();

        for (crate_name, active_feats) in snapshot {
            let Some(manifest) = manifests.get(&crate_name) else {
                continue;
            };
            let mut active_dep_keys: BTreeSet<String> = manifest
                .deps
                .iter()
                .filter(|d| !d.optional)
                .map(|d| d.key.clone())
                .collect();

            for feat in &active_feats {
                if let Some(edges) = manifest.features.get(feat) {
                    for edge in edges {
                        if let Some(dep_key) = edge.strip_prefix("dep:") {
                            active_dep_keys.insert(dep_key.to_string());
                        } else if let Some((dep_key, sub)) = edge.split_once('/')
                            && !dep_key.ends_with('?')
                        {
                            active_dep_keys.insert(dep_key.to_string());
                            for dep in manifest.deps.iter().filter(|d| d.key == dep_key) {
                                changed |= activate_crate(
                                    manifests,
                                    &mut enabled,
                                    &dep.package,
                                    false,
                                    &[sub.to_string()],
                                );
                            }
                        } else if !edge.contains('/') {
                            changed |= activate_crate(
                                manifests,
                                &mut enabled,
                                &crate_name,
                                false,
                                std::slice::from_ref(edge),
                            );
                        }
                    }
                } else if manifest.deps.iter().any(|d| d.optional && d.key == *feat) {
                    active_dep_keys.insert(feat.clone());
                }
            }

            for feat in &active_feats {
                if let Some(edges) = manifest.features.get(feat) {
                    for edge in edges {
                        if let Some((dep_key, sub)) = edge.split_once("?/")
                            && active_dep_keys.contains(dep_key)
                        {
                            for dep in manifest.deps.iter().filter(|d| d.key == dep_key) {
                                changed |= activate_crate(
                                    manifests,
                                    &mut enabled,
                                    &dep.package,
                                    false,
                                    &[sub.to_string()],
                                );
                            }
                        }
                    }
                }
            }

            for dep in manifest
                .deps
                .iter()
                .filter(|d| active_dep_keys.contains(&d.key))
            {
                changed |= activate_crate(
                    manifests,
                    &mut enabled,
                    &dep.package,
                    dep.default_features,
                    &dep.features,
                );
            }
        }

        if !changed {
            break;
        }
    }
    enabled
}

fn has_d3_feature(resolved: &BTreeMap<String, BTreeSet<String>>, krate: &str) -> bool {
    resolved
        .get(krate)
        .is_some_and(|feats| feats.contains("d3"))
}

fn has_forbidden_3d(resolved: &BTreeMap<String, BTreeSet<String>>) -> bool {
    resolved.contains_key("scene3d")
        || resolved.contains_key("assets3d")
        || has_d3_feature(resolved, "render")
        || has_d3_feature(resolved, "render_core")
        || has_d3_feature(resolved, "runtime")
        || has_d3_feature(resolved, "linterna")
        || has_d3_feature(resolved, "web")
}

#[test]
fn d3_crates_and_features_stay_opt_in() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    let manifests = load_workspace_manifests(root);

    for krate in ["linterna", "web", "runtime", "render", "render_core"] {
        let resolved = resolve_features(&manifests, krate, true, &[]);
        assert!(
            !has_forbidden_3d(&resolved),
            "{krate} default features/dependencies must not enable d3, scene3d, or assets3d: {resolved:?}"
        );
    }

    let linterna_d3_edges = manifests["linterna"]
        .features
        .get("d3")
        .expect("linterna must declare a d3 feature");
    assert!(
        linterna_d3_edges.iter().any(|e| e == "runtime?/d3"),
        "linterna.d3 must forward runtime?/d3, got {linterna_d3_edges:?}"
    );
    let linterna_d3_no_window = resolve_features(&manifests, "linterna", false, &["d3"]);
    assert!(
        !linterna_d3_no_window.contains_key("runtime")
            && !has_d3_feature(&linterna_d3_no_window, "render"),
        "linterna --no-default-features --features d3 must keep optional runtime/render off: {linterna_d3_no_window:?}"
    );

    let linterna_window_d3 = resolve_features(&manifests, "linterna", false, &["window", "d3"]);
    for target in ["linterna", "runtime", "render", "render_core"] {
        assert!(
            has_d3_feature(&linterna_window_d3, target),
            "linterna window+d3 must transitively enable {target}/d3: {linterna_window_d3:?}"
        );
    }

    let linterna_default_d3 = resolve_features(&manifests, "linterna", true, &["d3"]);
    assert!(
        has_d3_feature(&linterna_default_d3, "render"),
        "linterna default+d3 must transitively enable render/d3: {linterna_default_d3:?}"
    );

    assert!(
        manifests["web"].features.contains_key("d3"),
        "web must declare an opt-in d3 feature"
    );
    let web_d3 = resolve_features(&manifests, "web", true, &["d3"]);
    for target in ["web", "runtime", "render", "render_core"] {
        assert!(
            has_d3_feature(&web_d3, target),
            "web + d3 must transitively enable {target}/d3: {web_d3:?}"
        );
    }
}

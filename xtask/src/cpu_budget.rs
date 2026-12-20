//! Resolves and applies the local CPU budget for child commands spawned by
//! `xtask` (`cargo`, `cargo-about`, `cargo-deny`, test binaries).
//!
//! Mirrors PwrAgent's `machine-cpu-budgets` file contract
//! (`<pwragentRoot>/runtime/machine-cpu-budgets/<profile>.json`):
//! - In CI (`CI` set to anything other than `""`, `"0"`, `"false"`), no cap is
//!   imposed so CI runners keep their full capacity.
//! - Outside CI, precedence is:
//!   1. `PWRAGENT_CPU_BUDGET` (explicit positive integer)
//!   2. Active PwrAgent grant matching `PWRAGENT_THREAD_ID` (and optional
//!      `PWRAGENT_BACKEND`), or deepest matching directory under `directories`
//!      when `PWRAGENT_THREAD_ID` is unset
//!   3. Local fallback of [`DEFAULT_LOCAL_CPU_BUDGET`] (`4`), capped to host
//!      logical CPUs.
//!
//! Explicit caller overrides on individual env vars (`CARGO_BUILD_JOBS`,
//! `RUST_TEST_THREADS`, `RAYON_NUM_THREADS`, `TOKIO_WORKER_THREADS`) are always
//! preserved.

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Component, Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Deserialize;

/// Default local CPU cap outside CI when neither `PWRAGENT_CPU_BUDGET` nor an
/// active PwrAgent machine-CPU grant matches.
pub(crate) const DEFAULT_LOCAL_CPU_BUDGET: usize = 4;

/// Environment variables `xtask` populates when unset so Cargo, test runners,
/// Rayon tools (`cargo-about`, `cargo-deny`), and Tokio test runtimes all stay
/// within the resolved CPU budget.
pub(crate) const BUDGET_ENV_KEYS: [&str; 4] = [
    "CARGO_BUILD_JOBS",
    "RUST_TEST_THREADS",
    "RAYON_NUM_THREADS",
    "TOKIO_WORKER_THREADS",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BudgetSource {
    Env,
    ThreadCheckout,
    DirectoryCheckout,
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedBudget {
    pub(crate) units: usize,
    pub(crate) source: BudgetSource,
}

#[derive(Debug, Deserialize)]
struct BudgetSnapshotFile {
    version: u32,
    #[serde(default)]
    grants: Vec<RawBudgetGrant>,
}

#[derive(Debug, Deserialize)]
struct RawBudgetGrant {
    #[serde(rename = "allocationId", default)]
    allocation_id: String,
    units: Option<serde_json::Value>,
    #[serde(rename = "deadlineAt")]
    deadline_at: Option<u64>,
    #[serde(default)]
    backend: String,
    #[serde(rename = "threadId", default)]
    thread_id: String,
    #[serde(default)]
    directories: Vec<String>,
}

#[derive(Debug, Clone)]
struct ActiveGrant {
    allocation_id: String,
    units: usize,
    deadline_at: u64,
    backend: String,
    thread_id: String,
    directories: Vec<String>,
}

/// Resolves the active local CPU budget for `workspace_root` using the current
/// process environment and system clock.
pub(crate) fn resolve_current(workspace_root: &Path) -> Option<ResolvedBudget> {
    let env_map: BTreeMap<String, String> = env::vars().collect();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0);
    let host_cpus = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    resolve_with(workspace_root, &env_map, now_ms, None, host_cpus)
}

/// Applies `budget` to `command`, setting only the [`BUDGET_ENV_KEYS`] that are
/// not already set to a non-empty value in the current process environment.
pub(crate) fn apply_to_command(command: &mut Command, budget: Option<&ResolvedBudget>) {
    let env_map: BTreeMap<String, String> = env::vars().collect();
    for (key, value) in env_overrides(budget, &env_map) {
        command.env(key, value);
    }
}

/// Computes the exact `(key, value)` environment overrides to apply for
/// `budget`, preserving any non-empty variable already set in `base_env`.
pub(crate) fn env_overrides(
    budget: Option<&ResolvedBudget>,
    base_env: &BTreeMap<String, String>,
) -> Vec<(&'static str, String)> {
    let Some(budget) = budget else {
        return Vec::new();
    };
    if budget.units == 0 {
        return Vec::new();
    }
    let value = budget.units.to_string();
    BUDGET_ENV_KEYS
        .into_iter()
        .filter(|key| base_env.get(*key).is_none_or(|v| v.trim().is_empty()))
        .map(|key| (key, value.clone()))
        .collect()
}

pub(crate) fn resolve_with(
    cwd: &Path,
    env_map: &BTreeMap<String, String>,
    now_ms: u64,
    budget_dir_override: Option<&Path>,
    host_cpus: usize,
) -> Option<ResolvedBudget> {
    if is_ci(env_map) {
        return None;
    }

    if let Some(units) = env_map
        .get("PWRAGENT_CPU_BUDGET")
        .and_then(|v| parse_positive_int(v))
    {
        return Some(ResolvedBudget {
            units,
            source: BudgetSource::Env,
        });
    }

    let budget_dir = budget_dir_override.map(Path::to_path_buf).or_else(|| {
        pwragent_root(env_map).map(|root| root.join("runtime").join("machine-cpu-budgets"))
    });

    if let Some(dir) = budget_dir {
        let grants = read_active_grants(&dir, now_ms);
        if !grants.is_empty() {
            let thread_id = env_map
                .get("PWRAGENT_THREAD_ID")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let backend = env_map
                .get("PWRAGENT_BACKEND")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());

            if let Some(tid) = thread_id {
                let matched: Vec<&ActiveGrant> = grants
                    .iter()
                    .filter(|g| g.thread_id == tid && backend.is_none_or(|b| g.backend == b))
                    .collect();
                if let Some(limiting) = select_limiting_grant(&matched) {
                    return Some(ResolvedBudget {
                        units: limiting.units,
                        source: BudgetSource::ThreadCheckout,
                    });
                }
            } else {
                let normalized_cwd = normalize_dir(cwd);
                let mut best_depth: Option<usize> = None;
                let mut best_matches: Vec<&ActiveGrant> = Vec::new();
                for grant in &grants {
                    let grant_best = grant
                        .directories
                        .iter()
                        .filter_map(|dir| {
                            directory_match_depth(&normalized_cwd, &normalize_dir(Path::new(dir)))
                        })
                        .max();
                    let Some(depth) = grant_best else {
                        continue;
                    };
                    match best_depth {
                        None => {
                            best_depth = Some(depth);
                            best_matches.push(grant);
                        }
                        Some(current) if depth > current => {
                            best_depth = Some(depth);
                            best_matches.clear();
                            best_matches.push(grant);
                        }
                        Some(current) if depth == current => {
                            best_matches.push(grant);
                        }
                        Some(_) => {}
                    }
                }
                if let Some(limiting) = select_limiting_grant(&best_matches) {
                    return Some(ResolvedBudget {
                        units: limiting.units,
                        source: BudgetSource::DirectoryCheckout,
                    });
                }
            }
        }
    }

    let capped_default = DEFAULT_LOCAL_CPU_BUDGET.min(host_cpus.max(1));
    Some(ResolvedBudget {
        units: capped_default,
        source: BudgetSource::Default,
    })
}

fn is_ci(env_map: &BTreeMap<String, String>) -> bool {
    env_map.get("CI").is_some_and(|raw| {
        let lower = raw.trim().to_ascii_lowercase();
        !lower.is_empty() && lower != "0" && lower != "false"
    })
}

fn parse_positive_int(raw: &str) -> Option<usize> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || !trimmed.bytes().all(|b| b.is_ascii_digit())
        || trimmed.starts_with('0')
    {
        return None;
    }
    trimmed.parse::<usize>().ok().filter(|&n| n >= 1)
}

fn parse_json_positive_int(value: &serde_json::Value) -> Option<usize> {
    match value {
        serde_json::Value::Number(num) => num
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n >= 1),
        serde_json::Value::String(s) => parse_positive_int(s),
        _ => None,
    }
}

fn pwragent_root(env_map: &BTreeMap<String, String>) -> Option<PathBuf> {
    if let Some(explicit) = env_map
        .get("PWRAGENT_HOME")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        return Some(PathBuf::from(explicit));
    }
    home_dir(env_map).map(|home| home.join(".pwragent"))
}

fn home_dir(env_map: &BTreeMap<String, String>) -> Option<PathBuf> {
    if let Some(home) = env_map.get("HOME").filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(home));
    }
    if let Some(profile) = env_map.get("USERPROFILE").filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(profile));
    }
    match (env_map.get("HOMEDRIVE"), env_map.get("HOMEPATH")) {
        (Some(drive), Some(path)) if !drive.is_empty() && !path.is_empty() => {
            Some(PathBuf::from(format!("{drive}{path}")))
        }
        _ => None,
    }
}

fn read_active_grants(budget_dir: &Path, now_ms: u64) -> Vec<ActiveGrant> {
    let Ok(entries) = fs::read_dir(budget_dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();

    let mut active = Vec::new();
    for file in files {
        let Ok(contents) = fs::read_to_string(&file) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<BudgetSnapshotFile>(&contents) else {
            continue;
        };
        if parsed.version != 1 {
            continue;
        }
        for grant in parsed.grants {
            let Some(units) = grant.units.as_ref().and_then(parse_json_positive_int) else {
                continue;
            };
            let Some(deadline_at) = grant.deadline_at else {
                continue;
            };
            if deadline_at <= now_ms {
                continue;
            }
            let directories = grant
                .directories
                .into_iter()
                .filter(|d| !d.trim().is_empty())
                .collect();
            active.push(ActiveGrant {
                allocation_id: grant.allocation_id,
                units,
                deadline_at,
                backend: grant.backend,
                thread_id: grant.thread_id,
                directories,
            });
        }
    }
    active
}

fn select_limiting_grant<'a>(grants: &[&'a ActiveGrant]) -> Option<&'a ActiveGrant> {
    grants.iter().copied().min_by(|left, right| {
        left.units
            .cmp(&right.units)
            .then_with(|| left.deadline_at.cmp(&right.deadline_at))
            .then_with(|| left.allocation_id.cmp(&right.allocation_id))
    })
}

fn normalize_dir(path: &Path) -> PathBuf {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| lexical_normalize(path));
    if cfg!(windows) {
        PathBuf::from(resolved.to_string_lossy().to_ascii_lowercase())
    } else {
        resolved
    }
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn directory_match_depth(cwd_normalized: &Path, grant_dir_normalized: &Path) -> Option<usize> {
    cwd_normalized
        .strip_prefix(grant_dir_normalized)
        .ok()
        .map(|_| grant_dir_normalized.as_os_str().len())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use tempfile::TempDir;

    use super::*;

    fn write_snapshot(dir: &Path, name: &str, json: &str) {
        fs::write(dir.join(name), json).unwrap();
    }

    fn env_of(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    /// Regression test for the uncapped `cargo-about` Rayon spike: without an
    /// active checkout or explicit env overrides, `xtask` must populate all
    /// four thread-pool env vars (including `RAYON_NUM_THREADS` for
    /// `cargo-about`/`cargo-deny`) to the 4-CPU local fallback.
    #[test]
    fn defaults_to_four_cpus_and_caps_rayon_and_tokio_when_unset() {
        let tmp = TempDir::new().unwrap();
        let env = env_of(&[]);
        let budget = resolve_with(tmp.path(), &env, 1_000, Some(tmp.path()), 18).unwrap();
        assert_eq!(
            budget,
            ResolvedBudget {
                units: 4,
                source: BudgetSource::Default,
            }
        );
        let overrides: BTreeMap<_, _> = env_overrides(Some(&budget), &env).into_iter().collect();
        assert_eq!(
            overrides.get("CARGO_BUILD_JOBS").map(String::as_str),
            Some("4")
        );
        assert_eq!(
            overrides.get("RUST_TEST_THREADS").map(String::as_str),
            Some("4")
        );
        assert_eq!(
            overrides.get("RAYON_NUM_THREADS").map(String::as_str),
            Some("4")
        );
        assert_eq!(
            overrides.get("TOKIO_WORKER_THREADS").map(String::as_str),
            Some("4")
        );
    }

    #[test]
    fn ci_disables_automatic_local_cap_unless_falsy() {
        let tmp = TempDir::new().unwrap();
        for truthy in ["true", "1", "yes", "TRUE"] {
            assert_eq!(
                resolve_with(
                    tmp.path(),
                    &env_of(&[("CI", truthy)]),
                    1_000,
                    Some(tmp.path()),
                    18
                ),
                None,
                "CI={truthy} should skip local capping"
            );
        }
        for falsy in ["", "0", "false", "FALSE", "  false  "] {
            let resolved = resolve_with(
                tmp.path(),
                &env_of(&[("CI", falsy)]),
                1_000,
                Some(tmp.path()),
                18,
            );
            assert_eq!(
                resolved,
                Some(ResolvedBudget {
                    units: 4,
                    source: BudgetSource::Default,
                }),
                "CI={falsy:?} should still cap locally"
            );
        }
    }

    #[test]
    fn directory_matching_picks_deepest_prefix_and_rejects_sibling_prefix() {
        let tmp = TempDir::new().unwrap();
        let work_root = tmp.path().join("work");
        let repo = work_root.join("PwrRoute");
        let sibling = work_root.join("PwrRoute-other");
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&sibling).unwrap();

        let budgets = tmp.path().join("budgets");
        fs::create_dir_all(&budgets).unwrap();
        write_snapshot(
            &budgets,
            "default.json",
            &serde_json::json!({
                "version": 1,
                "grants": [
                    {
                        "allocationId": "alloc-parent",
                        "units": 12,
                        "deadlineAt": 5_000,
                        "backend": "codex",
                        "threadId": "t-parent",
                        "directories": [work_root]
                    },
                    {
                        "allocationId": "alloc-repo",
                        "units": 8,
                        "deadlineAt": 5_000,
                        "backend": "acp:antigravity",
                        "threadId": "t-repo",
                        "directories": [repo]
                    }
                ]
            })
            .to_string(),
        );

        let env = env_of(&[]);
        // Inside PwrRoute: deepest match is `repo` (8 units), not `work_root` (12).
        assert_eq!(
            resolve_with(&repo, &env, 1_000, Some(&budgets), 18),
            Some(ResolvedBudget {
                units: 8,
                source: BudgetSource::DirectoryCheckout,
            })
        );
        // Inside PwrRoute-other: must NOT match `repo` by string prefix; falls back to `work_root` (12).
        assert_eq!(
            resolve_with(&sibling, &env, 1_000, Some(&budgets), 18),
            Some(ResolvedBudget {
                units: 12,
                source: BudgetSource::DirectoryCheckout,
            })
        );
    }

    #[test]
    fn thread_match_beats_directory_and_ignores_expired_or_malformed_files() {
        let tmp = TempDir::new().unwrap();
        let budgets = tmp.path().join("budgets");
        fs::create_dir_all(&budgets).unwrap();
        write_snapshot(&budgets, "00-corrupt.json", "{not json");
        write_snapshot(
            &budgets,
            "01-wrong-version.json",
            r#"{"version": 2, "grants": [{"allocationId": "a", "units": 1, "deadlineAt": 99999, "threadId": "t1"}]}"#,
        );
        write_snapshot(
            &budgets,
            "02-default.json",
            &serde_json::json!({
                "version": 1,
                "grants": [
                    {
                        "allocationId": "expired",
                        "units": 2,
                        "deadlineAt": 1_000,
                        "backend": "codex",
                        "threadId": "t1",
                        "directories": [tmp.path()]
                    },
                    {
                        "allocationId": "active-a",
                        "units": 8,
                        "deadlineAt": 9_000,
                        "backend": "codex",
                        "threadId": "t1",
                        "directories": []
                    },
                    {
                        "allocationId": "active-b",
                        "units": 6,
                        "deadlineAt": 9_000,
                        "backend": "codex",
                        "threadId": "t1",
                        "directories": []
                    }
                ]
            })
            .to_string(),
        );

        let env = env_of(&[("PWRAGENT_THREAD_ID", "t1"), ("PWRAGENT_BACKEND", "codex")]);
        // Expired grant at deadline == now (1000) is ignored; min(8, 6) = 6 wins.
        assert_eq!(
            resolve_with(tmp.path(), &env, 1_000, Some(&budgets), 18),
            Some(ResolvedBudget {
                units: 6,
                source: BudgetSource::ThreadCheckout,
            })
        );
        // Once all grants expire, falls back cleanly to default 4.
        assert_eq!(
            resolve_with(tmp.path(), &env, 10_000, Some(&budgets), 18),
            Some(ResolvedBudget {
                units: 4,
                source: BudgetSource::Default,
            })
        );
    }

    proptest! {
        /// Property: explicit `PWRAGENT_CPU_BUDGET` always wins outside CI,
        /// regardless of host CPU count or active grant files.
        #[test]
        fn explicit_env_budget_always_overrides_grants_and_default(
            explicit in 1usize..=64,
            grant_units in 1usize..=32,
            host_cpus in 1usize..=64,
        ) {
            let tmp = TempDir::new().unwrap();
            let budgets = tmp.path().join("budgets");
            fs::create_dir_all(&budgets).unwrap();
            write_snapshot(
                &budgets,
                "default.json",
                &serde_json::json!({
                    "version": 1,
                    "grants": [{
                        "allocationId": "a1",
                        "units": grant_units,
                        "deadlineAt": 9_999,
                        "directories": [tmp.path()]
                    }]
                }).to_string(),
            );
            let env = env_of(&[("PWRAGENT_CPU_BUDGET", &explicit.to_string())]);
            let resolved = resolve_with(tmp.path(), &env, 1_000, Some(&budgets), host_cpus).unwrap();
            prop_assert_eq!(resolved, ResolvedBudget { units: explicit, source: BudgetSource::Env });
        }

        /// Property: when multiple active grants match the same thread, the
        /// resolved budget is always the minimum `units` among active grants
        /// (never exceeding any active grant and never picking expired ones).
        #[test]
        fn limiting_grant_is_always_minimum_active_units(
            grants in prop::collection::vec((1usize..=32, 0u64..=20_000), 1..=8),
            now_ms in 0u64..=15_000,
            host_cpus in 1usize..=32,
        ) {
            let tmp = TempDir::new().unwrap();
            let budgets = tmp.path().join("budgets");
            fs::create_dir_all(&budgets).unwrap();
            let json_grants: Vec<_> = grants
                .iter()
                .enumerate()
                .map(|(idx, (units, deadline))| serde_json::json!({
                    "allocationId": format!("alloc-{idx}"),
                    "units": units,
                    "deadlineAt": deadline,
                    "backend": "codex",
                    "threadId": "thread-prop",
                    "directories": []
                }))
                .collect();
            write_snapshot(
                &budgets,
                "default.json",
                &serde_json::json!({ "version": 1, "grants": json_grants }).to_string(),
            );

            let env = env_of(&[("PWRAGENT_THREAD_ID", "thread-prop")]);
            let resolved = resolve_with(tmp.path(), &env, now_ms, Some(&budgets), host_cpus).unwrap();
            let expected_min = grants
                .iter()
                .filter(|(_, deadline)| *deadline > now_ms)
                .map(|(units, _)| *units)
                .min();

            match expected_min {
                Some(min_units) => {
                    prop_assert_eq!(resolved.source, BudgetSource::ThreadCheckout);
                    prop_assert_eq!(resolved.units, min_units);
                }
                None => {
                    prop_assert_eq!(resolved.source, BudgetSource::Default);
                    prop_assert_eq!(resolved.units, DEFAULT_LOCAL_CPU_BUDGET.min(host_cpus));
                }
            }
        }

        /// Property: `env_overrides` never clobbers a caller-provided non-empty
        /// env var and always populates every missing/blank key in
        /// `BUDGET_ENV_KEYS` with `budget.units`.
        #[test]
        fn env_overrides_preserve_explicit_vars_and_fill_missing_ones(
            units in 1usize..=32,
            mask in 0u8..16u8,
        ) {
            let mut base = BTreeMap::new();
            for (idx, key) in BUDGET_ENV_KEYS.iter().enumerate() {
                if (mask & (1 << idx)) != 0 {
                    base.insert((*key).to_owned(), format!("{}", idx + 99));
                }
            }
            let budget = ResolvedBudget { units, source: BudgetSource::Default };
            let overrides: BTreeMap<_, _> = env_overrides(Some(&budget), &base).into_iter().collect();
            let expected = units.to_string();
            for (idx, key) in BUDGET_ENV_KEYS.iter().enumerate() {
                if (mask & (1 << idx)) != 0 {
                    prop_assert!(!overrides.contains_key(key));
                } else {
                    prop_assert_eq!(overrides.get(key).map(String::as_str), Some(expected.as_str()));
                }
            }
        }
    }
}

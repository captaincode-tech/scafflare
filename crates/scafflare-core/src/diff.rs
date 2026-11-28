//! Local diff inspection for managed files relative to `.scafflare/base/`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::blobs::{content_hash, normalize_eol, read_blob};
use crate::error::{Result, ScafflareError};
use crate::plan::unified_diff_bytes;
use crate::recipe::validate_relative_path;
use crate::reconcile::unresolved_conflicts;
use crate::state::load_state;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    Modified,
    Missing,
    Conflicted,
    NoBase,
    Binary,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub recipes: Vec<String>,
    pub kind: DiffKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unified_diff: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct DiffSummary {
    pub modified: usize,
    pub missing: usize,
    pub conflicted: usize,
    pub no_base: usize,
    pub binary: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectDiff {
    pub project_name: String,
    pub entries: Vec<FileDiff>,
    pub summary: DiffSummary,
}

impl ProjectDiff {
    pub fn has_differences(&self) -> bool {
        !self.entries.is_empty()
    }
}

/// Compare managed files on disk against their recorded merge base in `.scafflare/base/`.
///
/// When `filters` is non-empty, each filter may match an exact managed file path or a
/// directory prefix; unknown filters fail with `ScafflareError::InvalidInput`.
pub fn project_diff(root: &Path, filters: &[PathBuf]) -> Result<ProjectDiff> {
    let state = load_state(root)?;
    let normalized_filters = normalize_filters(filters)?;
    for (raw, filter) in &normalized_filters {
        if !filter.is_empty()
            && !state
                .managed_files
                .keys()
                .any(|managed_path| matches_filter(managed_path, filter))
        {
            return Err(ScafflareError::InvalidInput(format!(
                "no managed file matches `{raw}`"
            )));
        }
    }

    let unresolved: BTreeSet<String> = unresolved_conflicts(root, &state.managed_files)
        .into_iter()
        .collect();
    let mut entries = Vec::new();
    let mut summary = DiffSummary::default();

    for (path, managed) in &state.managed_files {
        if !normalized_filters.is_empty()
            && !normalized_filters
                .iter()
                .any(|(_, filter)| filter.is_empty() || matches_filter(path, filter))
        {
            continue;
        }

        let base_bytes = managed
            .base
            .as_deref()
            .and_then(|hash| read_blob(root, hash));
        let disk_path = root.join(path);
        let disk_bytes = match fs::read(&disk_path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(ScafflareError::io(&disk_path, error)),
        };

        let is_conflicted = unresolved.contains(path);
        let entry = match (is_conflicted, disk_bytes, base_bytes) {
            (true, Some(disk), Some(base)) => {
                let normalized_disk = normalize_eol(&disk);
                let normalized_base = normalize_eol(&base);
                summary.conflicted += 1;
                Some(FileDiff {
                    path: path.clone(),
                    recipes: managed.recipes.clone(),
                    kind: DiffKind::Conflicted,
                    unified_diff: unified_diff_bytes(
                        Path::new(path),
                        &normalized_base,
                        &normalized_disk,
                    ),
                })
            }
            (true, Some(_), None) | (true, None, _) => {
                summary.conflicted += 1;
                Some(FileDiff {
                    path: path.clone(),
                    recipes: managed.recipes.clone(),
                    kind: DiffKind::Conflicted,
                    unified_diff: None,
                })
            }
            (false, None, Some(base)) => {
                summary.missing += 1;
                Some(FileDiff {
                    path: path.clone(),
                    recipes: managed.recipes.clone(),
                    kind: DiffKind::Missing,
                    unified_diff: unified_diff_bytes(Path::new(path), &normalize_eol(&base), b""),
                })
            }
            (false, None, None) => {
                summary.missing += 1;
                Some(FileDiff {
                    path: path.clone(),
                    recipes: managed.recipes.clone(),
                    kind: DiffKind::Missing,
                    unified_diff: None,
                })
            }
            (false, Some(_), None) => {
                summary.no_base += 1;
                Some(FileDiff {
                    path: path.clone(),
                    recipes: managed.recipes.clone(),
                    kind: DiffKind::NoBase,
                    unified_diff: None,
                })
            }
            (false, Some(disk), Some(base)) => {
                let base_hash = managed
                    .base
                    .as_deref()
                    .expect("read_blob requires a valid base hash");
                if content_hash(&disk) == base_hash {
                    None
                } else {
                    let normalized_disk = normalize_eol(&disk);
                    let normalized_base = normalize_eol(&base);
                    match unified_diff_bytes(Path::new(path), &normalized_base, &normalized_disk) {
                        Some(patch) => {
                            summary.modified += 1;
                            Some(FileDiff {
                                path: path.clone(),
                                recipes: managed.recipes.clone(),
                                kind: DiffKind::Modified,
                                unified_diff: Some(patch),
                            })
                        }
                        None => {
                            summary.binary += 1;
                            Some(FileDiff {
                                path: path.clone(),
                                recipes: managed.recipes.clone(),
                                kind: DiffKind::Binary,
                                unified_diff: None,
                            })
                        }
                    }
                }
            }
        };

        if let Some(entry) = entry {
            entries.push(entry);
        }
    }

    Ok(ProjectDiff {
        project_name: state.project_name,
        entries,
        summary,
    })
}

fn normalize_filters(filters: &[PathBuf]) -> Result<Vec<(String, String)>> {
    let mut normalized = Vec::with_capacity(filters.len());
    for filter in filters {
        let raw = filter.to_string_lossy().to_string();
        validate_relative_path("diff", &raw)?;
        let mut trimmed = raw.as_str();
        while let Some(rest) = trimmed.strip_prefix("./") {
            trimmed = rest;
        }
        trimmed = trimmed.trim_end_matches('/');
        let clean = if trimmed == "." {
            String::new()
        } else {
            trimmed.to_owned()
        };
        normalized.push((raw, clean));
    }
    Ok(normalized)
}

fn matches_filter(path: &str, filter: &str) -> bool {
    path == filter
        || path
            .strip_prefix(filter)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use serde_json::Value;

    use super::*;
    use crate::blobs::{blob_relative, BASE_DIR};
    use crate::reconcile::sidecar_path;
    use crate::registry::BundledRegistry;
    use crate::state::{lockfile_path, serialize_state, ManagedFile, ProjectState};
    use crate::{commit, preview_init, GenerationRequest};

    fn init_sample_project(root: &Path) {
        let registry = BundledRegistry::new();
        let request = GenerationRequest {
            project_name: "diff-demo".to_owned(),
            recipes: vec![
                "node".to_owned(),
                "typescript".to_owned(),
                "express".to_owned(),
                "architecture-minimal".to_owned(),
            ],
            variables: BTreeMap::from([
                (
                    "project_name".to_owned(),
                    Value::String("diff-demo".to_owned()),
                ),
                (
                    "project_slug".to_owned(),
                    Value::String("diff-demo".to_owned()),
                ),
                (
                    "project_pascal".to_owned(),
                    Value::String("DiffDemo".to_owned()),
                ),
                ("framework".to_owned(), Value::String("express".to_owned())),
                (
                    "architecture".to_owned(),
                    Value::String("minimal".to_owned()),
                ),
                ("database".to_owned(), Value::String("none".to_owned())),
            ]),
            capabilities: BTreeSet::from(["node_runtime".to_owned(), "npm".to_owned()]),
        };
        let preview = preview_init(root, &registry, request).unwrap();
        commit(root, &preview.plan).unwrap();
    }

    #[test]
    fn clean_project_and_crlf_line_endings_produce_empty_diff() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("diff-demo");
        init_sample_project(&root);

        let clean = project_diff(&root, &[]).unwrap();
        assert!(!clean.has_differences());
        assert!(clean.entries.is_empty());

        let server_path = root.join("src/server.ts");
        let lf = fs::read_to_string(&server_path)
            .unwrap()
            .replace("\r\n", "\n");
        fs::write(&server_path, lf.replace('\n', "\r\n")).unwrap();

        let crlf_diff = project_diff(&root, &[]).unwrap();
        assert!(!crlf_diff.has_differences());
    }

    #[test]
    fn detects_modified_missing_binary_no_base_and_conflicted_files() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();

        let base_text = b"line1\nline2\n";
        let base_hash = content_hash(base_text);
        let bin_base = b"text-base\n";
        let bin_hash = content_hash(bin_base);
        let missing_base = b"gone\n";
        let missing_hash = content_hash(missing_base);
        let conflict_base = b"base\n";
        let conflict_hash = content_hash(conflict_base);

        fs::create_dir_all(root.join(BASE_DIR)).unwrap();
        fs::write(root.join(blob_relative(&base_hash)), base_text).unwrap();
        fs::write(root.join(blob_relative(&bin_hash)), bin_base).unwrap();
        fs::write(root.join(blob_relative(&missing_hash)), missing_base).unwrap();
        fs::write(root.join(blob_relative(&conflict_hash)), conflict_base).unwrap();

        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/app.ts"), b"line1\nline2-edited\n").unwrap();
        fs::write(root.join("src/bin.dat"), [0xff, 0x00, 0xfe]).unwrap();
        fs::write(root.join("src/legacy.txt"), b"v1\n").unwrap();
        fs::write(
            root.join("src/conflict.txt"),
            b"<<<<<<< ours\nmine\n=======\ntheirs\n>>>>>>> theirs\n",
        )
        .unwrap();
        fs::write(root.join("src/json-conflict.json"), b"{}\n").unwrap();
        fs::write(
            root.join(sidecar_path(Path::new("src/json-conflict.json"))),
            b"{\"a\":1}\n",
        )
        .unwrap();

        let mut state = ProjectState::new("demo".to_owned(), BTreeMap::new());
        state.managed_files.insert(
            "src/app.ts".to_owned(),
            ManagedFile {
                recipes: vec!["app".to_owned()],
                sha256: base_hash.clone(),
                base: Some(base_hash),
            },
        );
        state.managed_files.insert(
            "src/bin.dat".to_owned(),
            ManagedFile {
                recipes: vec!["app".to_owned()],
                sha256: bin_hash.clone(),
                base: Some(bin_hash),
            },
        );
        state.managed_files.insert(
            "src/missing.ts".to_owned(),
            ManagedFile {
                recipes: vec!["app".to_owned()],
                sha256: missing_hash.clone(),
                base: Some(missing_hash),
            },
        );
        state.managed_files.insert(
            "src/legacy.txt".to_owned(),
            ManagedFile {
                recipes: vec!["app".to_owned()],
                sha256: content_hash(b"v1\n"),
                base: None,
            },
        );
        state.managed_files.insert(
            "src/conflict.txt".to_owned(),
            ManagedFile {
                recipes: vec!["app".to_owned()],
                sha256: conflict_hash.clone(),
                base: Some(conflict_hash),
            },
        );
        state.managed_files.insert(
            "src/json-conflict.json".to_owned(),
            ManagedFile {
                recipes: vec!["app".to_owned()],
                sha256: content_hash(b"{}\n"),
                base: None,
            },
        );
        fs::write(lockfile_path(root), serialize_state(&state).unwrap()).unwrap();

        let diff = project_diff(root, &[]).unwrap();
        assert!(diff.has_differences());
        assert_eq!(diff.summary.modified, 1);
        assert_eq!(diff.summary.binary, 1);
        assert_eq!(diff.summary.missing, 1);
        assert_eq!(diff.summary.no_base, 1);
        assert_eq!(diff.summary.conflicted, 2);

        let by_path: BTreeMap<&str, &FileDiff> = diff
            .entries
            .iter()
            .map(|entry| (entry.path.as_str(), entry))
            .collect();
        assert_eq!(by_path["src/app.ts"].kind, DiffKind::Modified);
        assert!(by_path["src/app.ts"]
            .unified_diff
            .as_deref()
            .unwrap()
            .contains("+line2-edited"));
        assert_eq!(by_path["src/bin.dat"].kind, DiffKind::Binary);
        assert_eq!(by_path["src/missing.ts"].kind, DiffKind::Missing);
        assert!(by_path["src/missing.ts"]
            .unified_diff
            .as_deref()
            .unwrap()
            .contains("-gone"));
        assert_eq!(by_path["src/legacy.txt"].kind, DiffKind::NoBase);
        assert_eq!(by_path["src/conflict.txt"].kind, DiffKind::Conflicted);
        assert_eq!(by_path["src/json-conflict.json"].kind, DiffKind::Conflicted);
    }

    #[test]
    fn corrupt_or_missing_blob_degrades_to_no_base() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("diff-demo");
        init_sample_project(&root);

        let state = load_state(&root).unwrap();
        let base_hash = state.managed_files["README.md"].base.as_ref().unwrap();
        fs::write(root.join(blob_relative(base_hash)), b"tampered").unwrap();

        let diff = project_diff(&root, &[PathBuf::from("README.md")]).unwrap();
        assert_eq!(diff.entries.len(), 1);
        assert_eq!(diff.entries[0].kind, DiffKind::NoBase);
    }

    #[test]
    fn filters_exact_file_directory_dot_prefix_and_rejects_unsafe_or_unknown() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("diff-demo");
        init_sample_project(&root);

        fs::write(root.join("src/server.ts"), "edited server\n").unwrap();
        fs::write(root.join("README.md"), "edited readme\n").unwrap();

        let src_only = project_diff(&root, &[PathBuf::from("src/")]).unwrap();
        assert_eq!(src_only.entries.len(), 1);
        assert_eq!(src_only.entries[0].path, "src/server.ts");

        let dot_prefix = project_diff(&root, &[PathBuf::from("./README.md")]).unwrap();
        assert_eq!(dot_prefix.entries.len(), 1);
        assert_eq!(dot_prefix.entries[0].path, "README.md");

        let dot_all = project_diff(&root, &[PathBuf::from(".")]).unwrap();
        assert_eq!(dot_all.entries.len(), 2);

        // Existing clean managed file returns an empty diff rather than an error.
        let clean_single = project_diff(&root, &[PathBuf::from("package.json")]).unwrap();
        assert!(!clean_single.has_differences());

        assert!(matches!(
            project_diff(&root, &[PathBuf::from("src/does-not-exist.ts")]),
            Err(ScafflareError::InvalidInput(_))
        ));
        assert!(matches!(
            project_diff(&root, &[PathBuf::from("../escape")]),
            Err(ScafflareError::UnsafePath { .. })
        ));
    }

    mod properties {
        use std::collections::BTreeMap;

        use proptest::prelude::*;

        use super::super::*;
        use crate::blobs::{blob_relative, BASE_DIR};
        use crate::state::{lockfile_path, serialize_state, ManagedFile, ProjectState};

        proptest! {
            #[test]
            fn modified_text_diff_is_consistent_with_summary(
                base in "[a-z\u{0600}-\u{06FF} \n]{1,60}",
                disk in "[a-z\u{0600}-\u{06FF} \n]{1,60}",
            ) {
                let temporary = tempfile::tempdir().unwrap();
                let root = temporary.path();
                let base_norm = normalize_eol(base.as_bytes());
                let base_hash = content_hash(&base_norm);
                fs::create_dir_all(root.join(BASE_DIR)).unwrap();
                fs::write(root.join(blob_relative(&base_hash)), &base_norm).unwrap();
                fs::write(root.join("note.txt"), disk.as_bytes()).unwrap();

                let mut state = ProjectState::new("prop".to_owned(), BTreeMap::new());
                state.managed_files.insert(
                    "note.txt".to_owned(),
                    ManagedFile {
                        recipes: vec!["app".to_owned()],
                        sha256: base_hash.clone(),
                        base: Some(base_hash.clone()),
                    },
                );
                fs::write(lockfile_path(root), serialize_state(&state).unwrap()).unwrap();

                let diff = project_diff(root, &[]).unwrap();
                if content_hash(disk.as_bytes()) == base_hash {
                    prop_assert!(!diff.has_differences());
                    prop_assert_eq!(diff.summary.modified, 0);
                } else {
                    prop_assert!(diff.has_differences());
                    prop_assert_eq!(diff.summary.modified, 1);
                    prop_assert!(diff.entries[0].unified_diff.is_some());
                }
            }
        }
    }
}

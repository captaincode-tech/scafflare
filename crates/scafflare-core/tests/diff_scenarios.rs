//! Integration scenarios for `project_diff` and `recipe_info` across full lifecycles.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use scafflare_core::error::ScafflareError;
use scafflare_core::registry::{
    BundledRegistry, CompositeRegistry, RecipeRegistry, RegistrySource,
};
use scafflare_core::{
    commit, preview_add, preview_init, preview_remove, preview_upgrade, project_diff, recipe_info,
    ConflictMode, DiffKind, GenerationRequest, UpgradeOptions,
};
use serde_json::Value;

fn write_recipe_v(registry: &Path, version: &str, body: &str) {
    let dir = registry.join("app");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("templates")).unwrap();
    fs::write(dir.join("templates/main.jinja"), format!("{body}\n")).unwrap();
    fs::write(
        dir.join("templates/pkg.jinja"),
        if version == "0.1.0" {
            r#"{"name":"app","version":"0.1.0"}"#
        } else {
            r#"{"name":"app","version":"0.2.0","scripts":{"lint":"biome"}}"#
        },
    )
    .unwrap();
    fs::write(
        dir.join("recipe.yaml"),
        format!(
            "schema_version: 1\nmetadata:\n  name: app\n  version: {version}\n  description: scenario app\nfiles:\n  - source: templates/main.jinja\n    destination: src/main.txt\n    strategy: create\n  - source: templates/pkg.jinja\n    destination: package.json\n    strategy: merge_json\n"
        ),
    )
    .unwrap();
}

#[test]
fn diff_tracks_edits_and_resets_after_clean_upgrade_to_new_base() {
    let temporary = tempfile::tempdir().unwrap();
    let registry_dir = temporary.path().join("registry");
    let root = temporary.path().join("proj");
    write_recipe_v(&registry_dir, "0.1.0", "one\ntwo\nthree\nfour\nfive");
    let registry = CompositeRegistry::new(vec![registry_dir.clone()]);

    let init = preview_init(
        &root,
        &registry,
        GenerationRequest {
            project_name: "proj".to_owned(),
            recipes: vec!["app".to_owned()],
            variables: BTreeMap::new(),
            capabilities: BTreeSet::new(),
        },
    )
    .unwrap();
    commit(&root, &init.plan).unwrap();

    assert!(!project_diff(&root, &[]).unwrap().has_differences());

    // Edit both text and JSON files locally.
    fs::write(root.join("src/main.txt"), "ONE\ntwo\nthree\nfour\nfive\n").unwrap();
    fs::write(
        root.join("package.json"),
        "{\n  \"name\": \"app\",\n  \"version\": \"0.1.0\",\n  \"scripts\": {\n    \"test\": \"vitest\"\n  }\n}\n",
    )
    .unwrap();

    let before_upgrade = project_diff(&root, &[]).unwrap();
    assert_eq!(before_upgrade.summary.modified, 2);

    // Upgrade to v2 where template edits line 5 and adds `scripts.lint`.
    write_recipe_v(&registry_dir, "0.2.0", "one\ntwo\nthree\nfour\nFIVE");
    let up = preview_upgrade(&root, &registry, BTreeSet::new(), UpgradeOptions::default()).unwrap();
    commit(&root, &up.preview.plan).unwrap();

    // Local edits survive AND diff still reflects divergence from the *new* v0.2.0 base.
    let after_upgrade = project_diff(&root, &[]).unwrap();
    assert_eq!(after_upgrade.summary.modified, 2);
    let main_entry = after_upgrade
        .entries
        .iter()
        .find(|e| e.path == "src/main.txt")
        .unwrap();
    let patch = main_entry.unified_diff.as_deref().unwrap();
    assert!(patch.contains("-one"));
    assert!(patch.contains("+ONE"));
    assert!(!patch.contains("+FIVE"));
}

#[test]
fn add_edit_diff_and_conservative_remove_lifecycle() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("demo");
    let registry = BundledRegistry::new();
    let init = preview_init(
        &root,
        &registry,
        GenerationRequest {
            project_name: "demo".to_owned(),
            recipes: vec![
                "node".to_owned(),
                "typescript".to_owned(),
                "architecture-minimal".to_owned(),
            ],
            variables: BTreeMap::from([
                ("project_name".to_owned(), Value::String("demo".to_owned())),
                ("project_slug".to_owned(), Value::String("demo".to_owned())),
                (
                    "project_pascal".to_owned(),
                    Value::String("Demo".to_owned()),
                ),
                ("framework".to_owned(), Value::String("none".to_owned())),
                (
                    "architecture".to_owned(),
                    Value::String("minimal".to_owned()),
                ),
                ("database".to_owned(), Value::String("none".to_owned())),
            ]),
            capabilities: BTreeSet::from(["node_runtime".to_owned(), "npm".to_owned()]),
        },
    )
    .unwrap();
    commit(&root, &init.plan).unwrap();

    let added = preview_add(
        &root,
        &registry,
        vec!["pino".to_owned()],
        BTreeSet::from(["node_runtime".to_owned(), "npm".to_owned()]),
    )
    .unwrap();
    commit(&root, &added.plan).unwrap();

    fs::write(root.join("src/logger.ts"), "// custom logger\n").unwrap();
    let filtered = project_diff(&root, &[PathBuf::from("src/logger.ts")]).unwrap();
    assert_eq!(filtered.entries.len(), 1);
    assert_eq!(filtered.entries[0].kind, DiffKind::Modified);

    let (remove_plan, _) = preview_remove(
        &root,
        &registry,
        "pino",
        BTreeSet::from(["node_runtime".to_owned(), "npm".to_owned()]),
    )
    .unwrap();
    commit(&root, &remove_plan).unwrap();
    assert!(root.join("src/logger.ts").is_file());

    // After removal, `src/logger.ts` is no longer managed so diffing it fails cleanly.
    assert!(matches!(
        project_diff(&root, &[PathBuf::from("src/logger.ts")]),
        Err(ScafflareError::InvalidInput(_))
    ));
}

#[test]
fn v1_example_project_reports_no_base_cleanly() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/clean-express-todo");
    let diff = project_diff(&example, &[]).unwrap();
    assert!(diff.has_differences());
    assert!(diff.summary.no_base > 0);
    assert!(diff
        .entries
        .iter()
        .all(|entry| matches!(entry.kind, DiffKind::NoBase | DiffKind::Missing)));
}

#[test]
fn recipe_info_covers_all_official_recipes_and_filesystem_overrides() {
    let bundled = BundledRegistry::new();
    for name in bundled.list().unwrap() {
        let info = recipe_info(&bundled, &name).unwrap();
        assert_eq!(info.name, name);
        assert_eq!(info.source, RegistrySource::Bundled);
        assert!(!info.description.is_empty());
    }

    let temporary = tempfile::tempdir().unwrap();
    let override_dir = temporary.path().join("pino");
    fs::create_dir_all(&override_dir).unwrap();
    fs::write(
        override_dir.join("recipe.yaml"),
        "schema_version: 1\nmetadata:\n  name: pino\n  version: 9.9.9\n  description: custom pino\n",
    )
    .unwrap();

    let composite = CompositeRegistry::new(vec![temporary.path().to_path_buf()]);
    let pino_info = recipe_info(&composite, "pino").unwrap();
    assert_eq!(pino_info.source, RegistrySource::Filesystem);
    assert_eq!(pino_info.version.to_string(), "9.9.9");

    let hono_info = recipe_info(&composite, "hono").unwrap();
    assert_eq!(hono_info.source, RegistrySource::Bundled);

    // Ensure `ConflictMode` remains usable for callers verifying exports.
    let _ = ConflictMode::Abort;
}

mod common;

use std::fs;

use predicates::prelude::*;
use serde_json::Value;

#[test]
fn diff_reports_clean_then_modified_filtered_missing_and_exit_code() {
    let temporary = tempfile::tempdir().unwrap();
    common::init_combo(
        temporary.path(),
        "app",
        &["framework=express", "architecture=minimal", "database=none"],
    );
    let root = temporary.path().join("app");

    common::scafflare()
        .args(["diff", "--exit-code", "--directory"])
        .arg(&root)
        .assert()
        .success()
        .stdout(predicate::str::contains("no local changes"));

    fs::write(root.join("src/server.ts"), "// custom edit\n").unwrap();
    fs::remove_file(root.join("README.md")).unwrap();

    // Unfiltered diff shows both modified and missing with exit code 2 on `--exit-code`.
    common::scafflare()
        .args(["diff", "--exit-code", "--directory"])
        .arg(&root)
        .assert()
        .code(2)
        .stdout(
            predicate::str::contains("--- a/src/server.ts")
                .and(predicate::str::contains("+// custom edit"))
                .and(predicate::str::contains("--- a/README.md")),
        );

    // Directory filter limits output to `src/`.
    let filtered = common::scafflare()
        .args(["--json", "diff", "src/", "--directory"])
        .arg(&root)
        .output()
        .unwrap();
    assert!(filtered.status.success());
    let value: Value = serde_json::from_slice(&filtered.stdout).unwrap();
    assert_eq!(value["has_differences"], true);
    assert_eq!(value["summary"]["modified"], 1);
    assert_eq!(value["summary"]["missing"], 0);
    assert_eq!(value["entries"][0]["path"], "src/server.ts");
    assert_eq!(value["entries"][0]["kind"], "modified");
}

#[test]
fn diff_rejects_unmanaged_project_unsafe_path_and_unknown_filter() {
    let temporary = tempfile::tempdir().unwrap();
    common::scafflare()
        .args(["diff", "--directory"])
        .arg(temporary.path())
        .assert()
        .failure();

    common::init_combo(
        temporary.path(),
        "app",
        &["framework=none", "architecture=minimal", "database=none"],
    );
    let root = temporary.path().join("app");

    common::scafflare()
        .args(["diff", "../secret", "--directory"])
        .arg(&root)
        .assert()
        .failure()
        .stderr(predicate::str::contains("unsafe path"));

    common::scafflare()
        .args(["diff", "src/does-not-exist.ts", "--directory"])
        .arg(&root)
        .assert()
        .failure()
        .stderr(predicate::str::contains("no managed file matches"));
}

#[test]
fn info_and_list_verbose_display_recipe_details_and_override_source() {
    common::scafflare()
        .args(["info", "express"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("express")
                .and(predicate::str::contains("source: bundled"))
                .and(predicate::str::contains("depends_on: typescript"))
                .and(predicate::str::contains("src/server.ts")),
        );

    let json_out = common::scafflare()
        .args(["--json", "info", "node"])
        .output()
        .unwrap();
    assert!(json_out.status.success());
    let info: Value = serde_json::from_slice(&json_out.stdout).unwrap();
    assert_eq!(info["name"], "node");
    assert_eq!(info["source"], "bundled");
    assert_eq!(info["wizard_entrypoint"], true);
    assert!(info["prompts"].as_array().unwrap().len() >= 3);

    // Custom `--recipe-root` override shows `filesystem` source.
    let temporary = tempfile::tempdir().unwrap();
    let custom = temporary.path().join("express");
    fs::create_dir_all(&custom).unwrap();
    fs::write(
        custom.join("recipe.yaml"),
        "schema_version: 1\nmetadata:\n  name: express\n  version: 0.9.0\n  description: custom express override\n",
    )
    .unwrap();
    let override_out = common::scafflare()
        .arg("--recipe-root")
        .arg(temporary.path())
        .args(["--json", "info", "express"])
        .output()
        .unwrap();
    assert!(override_out.status.success());
    let override_info: Value = serde_json::from_slice(&override_out.stdout).unwrap();
    assert_eq!(override_info["source"], "filesystem");
    assert_eq!(override_info["version"], "0.9.0");

    // Unknown recipe fails cleanly.
    common::scafflare()
        .args(["info", "nonexistent-recipe"])
        .assert()
        .failure();

    // `list --verbose` shows versions and `[entrypoint]`.
    common::scafflare()
        .args(["list", "--verbose"])
        .assert()
        .success()
        .stdout(predicate::str::contains("[entrypoint]").and(predicate::str::contains("node")));

    // `list --json` stays backward-compatible while adding `version`.
    let list_json = common::scafflare()
        .args(["--json", "list"])
        .output()
        .unwrap();
    assert!(list_json.status.success());
    let entries: Value = serde_json::from_slice(&list_json.stdout).unwrap();
    let node = entries
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "node")
        .unwrap();
    assert!(node["version"].is_string());
    assert_eq!(node["entrypoint"], true);
}

#[test]
fn init_and_add_support_dry_run_and_diff_without_touching_disk() {
    let temporary = tempfile::tempdir().unwrap();
    let target = temporary.path().join("preview-app");

    // `init --dry-run --diff` creates nothing on disk.
    common::scafflare()
        .args(["init", "preview-app", "--directory"])
        .arg(temporary.path())
        .args([
            "--non-interactive",
            "--dry-run",
            "--diff",
            "--set",
            "framework=hono",
            "--set",
            "architecture=minimal",
            "--set",
            "database=none",
        ])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("+++ b/package.json")
                .and(predicate::str::contains("dry run: nothing was written")),
        );
    assert!(!target.exists());

    // `init --json --dry-run` works without `--yes` and emits `dry_run: true`.
    let init_json = common::scafflare()
        .args(["--json", "init", "preview-app", "--directory"])
        .arg(temporary.path())
        .args([
            "--non-interactive",
            "--dry-run",
            "--set",
            "framework=none",
            "--set",
            "architecture=minimal",
            "--set",
            "database=none",
        ])
        .output()
        .unwrap();
    assert!(init_json.status.success());
    let init_val: Value = serde_json::from_slice(&init_json.stdout).unwrap();
    assert_eq!(init_val["ok"], true);
    assert_eq!(init_val["dry_run"], true);
    assert!(!target.exists());

    // Now actually initialize the project and test `add --dry-run --diff`.
    common::init_combo(
        temporary.path(),
        "real-app",
        &["framework=none", "architecture=minimal", "database=none"],
    );
    let root = temporary.path().join("real-app");
    let before = common::full_tree_hash(&root);

    common::scafflare()
        .args(["add", "pino", "--dry-run", "--diff", "--directory"])
        .arg(&root)
        .assert()
        .success()
        .stdout(
            predicate::str::contains("+++ b/src/logger.ts")
                .and(predicate::str::contains("dry run: nothing was written")),
        );
    assert_eq!(common::full_tree_hash(&root), before);

    let add_json = common::scafflare()
        .args(["--json", "add", "pino", "--dry-run", "--directory"])
        .arg(&root)
        .output()
        .unwrap();
    assert!(add_json.status.success());
    let add_val: Value = serde_json::from_slice(&add_json.stdout).unwrap();
    assert_eq!(add_val["ok"], true);
    assert_eq!(add_val["dry_run"], true);
    assert_eq!(common::full_tree_hash(&root), before);

    // Conflicting `add --dry-run` reports exit 2 and writes nothing.
    fs::write(root.join("src/logger.ts"), "user logger\n").unwrap();
    let before_conflict = common::full_tree_hash(&root);
    common::scafflare()
        .args(["add", "pino", "--dry-run", "--directory"])
        .arg(&root)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("src/logger.ts"));
    assert_eq!(common::full_tree_hash(&root), before_conflict);
}

#[test]
fn completions_generates_scripts_for_all_supported_shells() {
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let output = common::scafflare()
            .args(["completions", shell])
            .output()
            .unwrap();
        assert!(output.status.success(), "completions failed for {shell}");
        let script = String::from_utf8(output.stdout).unwrap();
        assert!(
            script.contains("scafflare"),
            "completions for {shell} did not mention scafflare"
        );
    }
}

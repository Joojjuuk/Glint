use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Exports `source` with Glint and runs the .luau in Lune with the mock. Returns (code, stdout, stderr).
/// `tag` separates each test's temp directory (they run in parallel in the same process).
fn export_and_run(source: &str, tag: &str) -> (Option<i32>, String, String) {
    let lune_ok = Command::new("lune").arg("--version").output().map(|o| o.status.success());
    assert!(
        matches!(lune_ok, Ok(true)),
        "lune 0.10.5 is not on PATH; the Luau test needs it"
    );

    let tmp: PathBuf = std::env::temp_dir().join(format!("glint-export-luau-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("could not create temp directory");

    let glint_file = tmp.join("a.glint");
    let luau_file = tmp.join("x.luau");
    fs::write(&glint_file, source).expect("could not write the copy");

    let export = Command::new(env!("CARGO_BIN_EXE_glint"))
        .arg("export")
        .arg(&glint_file)
        .arg("--luau")
        .arg(&luau_file)
        .output()
        .expect("could not run glint");
    assert_eq!(export.status.code(), Some(0), "export failed:\n{}", String::from_utf8_lossy(&export.stderr));

    let run = Command::new("lune")
        .arg("run")
        .arg(root().join("tests/luau/mock.luau"))
        .arg(&luau_file)
        .output()
        .expect("could not run lune");
    let _ = fs::remove_dir_all(&tmp);
    (
        run.status.code(),
        String::from_utf8_lossy(&run.stdout).into_owned(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
    )
}

/// Value of the fact `key=value` in the mock's output.
fn fact(output: &str, key: &str) -> String {
    output
        .lines()
        .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
        .map(str::to_string)
        .unwrap_or_else(|| panic!("missing `{key}` in the output:\n{output}"))
}

#[test]
fn exported_luau_runs_in_lune_and_fires_emits_per_mark() {
    // Copy of slash_m0 with a timeline: two marks (0 and 0.3) go through the mock.
    let mut source = fs::read_to_string(root().join("examples/slash_m0.glint")).expect("no slash_m0");
    source.push_str(
        "\nper hit {\n  timeline {\n    0.00  emit core 1, emit shadow 1, emit wind 4, emit sparks 30\n  }\n}\n",
    );
    let (code, output, lune_errors) = export_and_run(&source, "slash");

    assert_eq!(code, Some(0), "lune exited with an error:\n{lune_errors}\n{output}");
    assert!(lune_errors.trim().is_empty(), "lune wrote to stderr:\n{lune_errors}");

    assert_eq!(fact(&output, "error"), "none", "the exported Luau failed:\n{output}");
    assert_eq!(fact(&output, "emit.core"), "2", "output:\n{output}");
    assert_eq!(fact(&output, "emit.sparks"), "60", "output:\n{output}");
    let destroyed: u32 = fact(&output, "destroyed").parse().expect("destroyed is not a number");
    assert!(destroyed > 0, "the automatic cleanup destroyed nothing:\n{output}");
}

#[test]
fn milestone2_exported_runs_in_lune_and_destroys_all() {
    let source = fs::read_to_string(root().join("examples/milestone2.glint")).expect("no milestone2");
    let (code, output, lune_errors) = export_and_run(&source, "milestone2");

    assert_eq!(code, Some(0), "lune exited with an error:\n{lune_errors}\n{output}");
    assert!(lune_errors.trim().is_empty(), "lune wrote to stderr:\n{lune_errors}");

    assert_eq!(fact(&output, "error"), "none", "the exported Luau failed:\n{output}");
    // milestone2.glint declares 10 objects: Part, 2 Attachment, SpecialMesh, Decal, Beam, Trail, Highlight and 2 screen effects.
    assert_eq!(fact(&output, "created"), "10", "output:\n{output}");
    // Nothing stays alive after the automatic cleanup: Parts, Highlight and screen effects included.
    assert_eq!(fact(&output, "destroyed"), "10", "output:\n{output}");
    assert_eq!(fact(&output, "alive"), "0", "output:\n{output}");
}

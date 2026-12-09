use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Exports `source` with Glint and runs the .luau in Lune with the mock. Returns (code, stdout, stderr).
/// `tag` separates each test's temp directory (they run in parallel in the same process).
fn export_and_run(source: &str, assets: &str, tag: &str) -> (Option<i32>, String, String) {
    export_and_run_with(source, assets, tag, &[])
}

/// Same, with arguments for the mock (after the .luau path): `args[0]` is the yaw of the `root` anchor.
fn export_and_run_with(source: &str, assets: &str, tag: &str, args: &[&str]) -> (Option<i32>, String, String) {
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
    fs::write(tmp.join("assets.txt"), assets).expect("could not write assets.txt");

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
        .args(args)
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
    let (code, output, lune_errors) = export_and_run(&source, "", "slash");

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
    let (code, output, lune_errors) = export_and_run(&source, "", "milestone2");

    assert_eq!(code, Some(0), "lune exited with an error:\n{lune_errors}\n{output}");
    assert!(lune_errors.trim().is_empty(), "lune wrote to stderr:\n{lune_errors}");

    assert_eq!(fact(&output, "error"), "none", "the exported Luau failed:\n{output}");
    // milestone2.glint declares 10 objects: Part, 2 Attachment, SpecialMesh, Decal, Beam, Trail, Highlight and 2 screen effects.
    assert_eq!(fact(&output, "created"), "10", "output:\n{output}");
    // Nothing stays alive after the automatic cleanup: Parts, Highlight and screen effects included.
    assert_eq!(fact(&output, "destroyed"), "10", "output:\n{output}");
    assert_eq!(fact(&output, "alive"), "0", "output:\n{output}");
}

#[test]
fn mesh_part_runs_in_lune_from_the_template_and_is_destroyed() {
    let source = "effect solid\nmesh wave = ring(radius = 1, thickness = 0.2)\n\
        MeshPart w on root at (0, 2, 0) { Mesh = wave, Material = Neon, Color = #7FD4FF, Size = (2, 0.5, 2), Transparency = 0 }\n\
        per hit {\n  timeline {\n    0.00  tween w.Size (2, 0.5, 2) -> (4, 0.5, 4) 0.4\n  }\n}\n";
    let (code, output, lune_errors) = export_and_run(source, "wave = rbxassetid://123\n", "mesh");

    assert_eq!(code, Some(0), "lune exited with an error:\n{lune_errors}\n{output}");
    assert!(lune_errors.trim().is_empty(), "lune wrote to stderr:\n{lune_errors}");

    assert_eq!(fact(&output, "error"), "none", "the exported Luau failed:\n{output}");
    // preload asked LoadAsset for the id in assets.txt and kept the MeshPart as the template named by the id.
    assert_eq!(fact(&output, "loaded"), "123", "output:\n{output}");
    assert_eq!(fact(&output, "glintmeshes"), "123:MeshPart", "output:\n{output}");
    // The clone got the .glint props and the tween (Size 2 -> 4), then play destroyed it.
    assert_eq!(fact(&output, "mesh.w.Size"), "Vector3(4,0.5,4)", "output:\n{output}");
    assert_eq!(fact(&output, "mesh.w.Material"), "Material.Neon", "output:\n{output}");
    assert_eq!(fact(&output, "mesh.w.Color"), "Color3(127,212,255)", "output:\n{output}");
    assert_eq!(fact(&output, "mesh.w.Anchored"), "true", "output:\n{output}");
    assert_eq!(fact(&output, "mesh.w.CanCollide"), "false", "output:\n{output}");
    assert_eq!(fact(&output, "mesh.w.CanQuery"), "false", "output:\n{output}");
    assert_eq!(fact(&output, "mesh.w.destroyed"), "true", "output:\n{output}");
    // Alive after the cleanup: the GlintMeshes folder and its template. The clone is gone.
    assert_eq!(fact(&output, "alive"), "2", "output:\n{output}");
}

#[test]
fn mesh_without_id_refuses_the_export_with_the_upload_hint() {
    let tmp = std::env::temp_dir().join(format!("glint-export-noid-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("could not create temp directory");
    let glint_file = tmp.join("a.glint");
    fs::write(&glint_file, "effect solid\nmesh wave = ring()\nMeshPart w on root { Mesh = wave }\n")
        .expect("could not write the copy");

    let export = Command::new(env!("CARGO_BIN_EXE_glint"))
        .arg("export")
        .arg(&glint_file)
        .arg("--luau")
        .arg(tmp.join("x.luau"))
        .output()
        .expect("could not run glint");
    let _ = fs::remove_dir_all(&tmp);
    let text = format!("{}{}", String::from_utf8_lossy(&export.stdout), String::from_utf8_lossy(&export.stderr));
    assert_ne!(export.status.code(), Some(0), "export should fail:\n{text}");
    assert!(text.contains("mesh `wave` has no id: run glint assets upload"), "{text}");
}

#[test]
fn tweens_on_mesh_part_and_part_end_at_their_values() {
    // Four props tweened on the MeshPart and two on the Part; the mock applies each tween's final value at play.
    let source = "effect solid\nmesh wave = ring(radius = 1, thickness = 0.2)\n\
        MeshPart w on root at (0, 2, 0) { Mesh = wave, Size = (2, 0.5, 2), Transparency = 1, Color = #000000 }\n\
        Part p on root at (0, 1, 0) { Size = (1, 1, 1), Transparency = 1 }\n\
        per hit {\n  timeline {\n\
        0.00  tween w.Transparency 1 -> 0 0.4\n\
        0.00  tween w.Color #000000 -> #FF0000 0.4\n\
        0.00  tween w.Orientation (0, 0, 0) -> (0, 90, 0) 0.4\n\
        0.00  tween p.Size (1, 1, 1) -> (3, 1, 3) 0.4\n\
        0.00  tween p.Transparency 1 -> 0 0.4\n\
        }\n}\n";
    let (code, output, lune_errors) = export_and_run(source, "wave = rbxassetid://123\n", "tweens");

    assert_eq!(code, Some(0), "lune exited with an error:\n{lune_errors}\n{output}");
    assert!(lune_errors.trim().is_empty(), "lune wrote to stderr:\n{lune_errors}");

    assert_eq!(fact(&output, "error"), "none", "the exported Luau failed:\n{output}");
    // Each event runs once per mark (0 and 0.3): 5 events = 10 tweens.
    assert_eq!(fact(&output, "tweens"), "10", "output:\n{output}");
    assert_eq!(fact(&output, "mesh.w.Transparency"), "0", "output:\n{output}");
    assert_eq!(fact(&output, "mesh.w.Color"), "Color3(255,0,0)", "output:\n{output}");
    // The Part turns from its anchor (identity here): (0, 90, 0) turns its -Z look to -X.
    assert_eq!(fact(&output, "mesh.w.LookVector"), "Vector3(-1,0,0)", "output:\n{output}");
    assert_eq!(fact(&output, "part.p.Size"), "Vector3(3,1,3)", "output:\n{output}");
    assert_eq!(fact(&output, "part.p.Transparency"), "0", "output:\n{output}");
    assert_eq!(fact(&output, "mesh.w.destroyed"), "true", "output:\n{output}");
    assert_eq!(fact(&output, "part.p.destroyed"), "true", "output:\n{output}");
    assert_eq!(fact(&output, "alive"), "2", "output:\n{output}");
}

#[test]
fn pivot_turns_from_a_turned_anchor() {
    // The anchor `root` is turned 90 degrees in Y. The pivot's Orientation is relative to it: (0, -90, 0) -> (0, 90, 0)
    // ends at 90 + 90 = 180 in the world, so the Attachment (0, 0, -13.5) in it lands at (0, 2, 13.5).
    // Turned in the world instead, it would be at (-13.5, 2, 0).
    let source = "effect sweep\nPart pivot on root at (0, 2, 0) { Transparency = 1 }\nAttachment a in pivot { Position = (0, 0, -13.5) }\n\
        per hit {\n  timeline {\n    0.00  tween pivot.Orientation (0, -90, 0) -> (0, 90, 0) 0.2 Linear\n  }\n}\n";
    let (code, output, lune_errors) = export_and_run_with(source, "", "turned", &["90"]);

    assert_eq!(code, Some(0), "lune exited with an error:\n{lune_errors}\n{output}");
    assert!(lune_errors.trim().is_empty(), "lune wrote to stderr:\n{lune_errors}");

    assert_eq!(fact(&output, "error"), "none", "the exported Luau failed:\n{output}");
    assert_eq!(fact(&output, "attachment.a.world"), "Vector3(0,2,13.5)", "output:\n{output}");
}

#[test]
fn mesh_without_template_warns_skips_the_object_and_the_effect_still_runs() {
    // Asset 404 comes back without a MeshPart, so GlintMeshes gets no template and cloneMesh returns nil.
    let source = "effect solid\nmesh wave = ring(radius = 1, thickness = 0.2)\n\
        MeshPart w on root at (0, 2, 0) { Mesh = wave, Size = (2, 0.5, 2) }\n\
        Part p on root at (0, 1, 0) { Size = (1, 1, 1), Transparency = 1 }\n\
        per hit {\n  timeline {\n\
        0.00  tween w.Size (2, 0.5, 2) -> (4, 0.5, 4) 0.4\n\
        0.00  set w.Transparency = 0.5\n\
        0.00  tween p.Transparency 1 -> 0 0.4\n\
        }\n}\n";
    let (code, output, lune_errors) = export_and_run(source, "wave = rbxassetid://404\n", "notemplate");

    assert_eq!(code, Some(0), "lune exited with an error:\n{lune_errors}\n{output}");
    // Lune prints warn to stdout as `[WARN]` and the message: the two warns say what is missing.
    assert!(output.contains("glint: asset 404 has no MeshPart"), "output:\n{output}");
    assert!(output.contains("glint: mesh 404 is not in GlintMeshes"), "output:\n{output}");

    // No error from the actions on the skipped MeshPart: its tween and its set are ignored, the Part's tween runs.
    assert_eq!(fact(&output, "error"), "none", "the exported Luau failed:\n{output}");
    assert_eq!(fact(&output, "glintmeshes"), "", "output:\n{output}");
    // The Part's tween runs once per mark (2); the MeshPart's tween is not counted.
    assert_eq!(fact(&output, "tweens"), "2", "output:\n{output}");
    assert_eq!(fact(&output, "part.p.Transparency"), "0", "output:\n{output}");
    assert!(!output.contains("mesh.w."), "the skipped MeshPart must not exist:\n{output}");
}

#[test]
fn shake_moves_the_camera_on_the_client_and_disconnects_at_the_end() {
    let source = "effect quake\nAttachment a on root\nper hit {\n  timeline {\n    0.05 shake 0.2 0.2 0.5\n  }\n}\n";
    let (code, output, lune_errors) = export_and_run(source, "", "shake-client");

    assert_eq!(code, Some(0), "lune exited with an error:\n{lune_errors}\n{output}");
    assert!(lune_errors.trim().is_empty(), "lune wrote to stderr:\n{lune_errors}");

    assert_eq!(fact(&output, "error"), "none", "the exported Luau failed:\n{output}");
    // One RenderStepped connection per mark (2), and the fades (0.7 s) moved the camera in some frames.
    assert_eq!(fact(&output, "shake.connects"), "2", "output:\n{output}");
    let frames: u32 = fact(&output, "shake.frames").parse().expect("frames is not a number");
    assert!(frames > 0, "the camera never moved:\n{output}");
    // The shake ended before the play did, so every connection is disconnected.
    assert_eq!(fact(&output, "shake.connected"), "0", "output:\n{output}");
}

#[test]
fn shake_does_nothing_on_the_server() {
    let source = "effect quake\nAttachment a on root\nper hit {\n  timeline {\n    0.05 shake 0.2 0.2 0.5\n  }\n}\n";
    let (code, output, lune_errors) = export_and_run_with(source, "", "shake-server", &["0", "server"]);

    assert_eq!(code, Some(0), "lune exited with an error:\n{lune_errors}\n{output}");
    assert_eq!(fact(&output, "error"), "none", "the exported Luau failed:\n{output}");
    assert_eq!(fact(&output, "shake.connects"), "0", "output:\n{output}");
    assert_eq!(fact(&output, "shake.frames"), "0", "output:\n{output}");
}

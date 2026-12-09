use rbx_dom_weak::types::{Ref, Variant};
use rbx_dom_weak::{Instance, InstanceBuilder, WeakDom};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn glint(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_glint"))
        .args(args)
        .output()
        .expect("could not run glint")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn code(o: &Output) -> i32 {
    o.status.code().expect("process has no exit code")
}

#[test]
fn check_clean_file_exits_0_without_output() {
    let o = glint(&["check", "examples/slash_m0.glint"]);
    assert_eq!(code(&o), 0);
    assert_eq!(stdout(&o), "");
}

#[test]
fn check_file_with_errors_exits_1_and_points_at_all() {
    let o = glint(&["check", "examples/errors_m0.glint"]);
    assert_eq!(code(&o), 1);
    let s = stdout(&o);
    for part in ["SpreadAngle", "VelocitySpread", "Grid5x5", "LightInfluence", "Rate", "Fix:"] {
        assert!(s.contains(part), "missing `{part}` in the output:\n{s}");
    }
}

#[test]
fn check_unreadable_file_exits_2() {
    let o = glint(&["check", "missing.glint"]);
    assert_eq!(code(&o), 2);
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
}

#[test]
fn spec_topic_particle() {
    let o = glint(&["spec", "--topic", "particle"]);
    assert_eq!(code(&o), 0);
    let s = stdout(&o);
    for part in ["FlipbookSizeX", "Grid4x4", "Position", "source: Roblox 0.741.19"] {
        assert!(s.contains(part), "missing `{part}` in the output:\n{s}");
    }
    let rate = s
        .lines()
        .find(|l| l.starts_with("Rate:"))
        .expect("no Rate line");
    assert!(rate.contains("[..400]"), "Rate line: {rate}");
    assert!(s.chars().count() < 5000, "spec with {} characters", s.chars().count());
}

#[test]
fn spec_general() {
    let o = glint(&["spec"]);
    assert_eq!(code(&o), 0);
    let s = stdout(&o);
    assert!(s.starts_with("source: "), "first line: {s}");
    assert!(s.contains("effect"));
    assert!(s.contains('~'));
}

#[test]
fn no_args_exits_2() {
    let o = glint(&[]);
    assert_eq!(code(&o), 2);
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
}

#[test]
fn unknown_command_exits_2() {
    let o = glint(&["unknown"]);
    assert_eq!(code(&o), 2);
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
}

/// Temporary directory of the test itself, empty.
fn scratch_dir(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("glint-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn path_str(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn config_creation_off_disables_recipes_and_style_warnings() {
    let dir = scratch_dir("config-creation");
    // One style warning (anime + FlipbookBlendFrames) and, outside it, one error and two common warnings.
    let source = dir.join("anime.glint");
    std::fs::write(
        &source,
        "effect x\n  style anime\nAttachment a on root\n\
         layer c: ParticleEmitter in a { FlipbookBlendFrames = true, Rate = 500 }\n\
         layer d: ParticleEmitter in a { Zzz = 1, Lifetime = 0 }\n",
    )
    .unwrap();

    let o = glint_in(&dir, &["config"]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("creation = on"), "{}", stdout(&o));
    let check_without_config = glint_in(&dir, &["check", path_str(&source)]);

    let o = glint_in(&dir, &["config", "creation", "off"]);
    assert_eq!(code(&o), 0);
    assert_eq!(std::fs::read_to_string(dir.join(".glint/config")).unwrap(), "creation = off\n");

    let o = glint_in(&dir, &["create", "recipe", "slash"]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("Creation disabled (glint config creation on to enable)"), "{}", stdout(&o));
    assert!(!stdout(&o).contains("# recipe: slash"));

    // Invalid arguments also exit 0 with Creation off.
    for args in [&["create", "foo"][..], &["create", "recipe"], &["create"]] {
        let o = glint_in(&dir, args);
        assert_eq!(code(&o), 0, "{args:?}");
        assert!(stdout(&o).contains("Creation disabled (glint config creation on to enable)"), "{}", stdout(&o));
    }

    let o = glint_in(&dir, &["spec", "--topic", "creation"]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("Creation disabled (glint config creation on to enable)"), "{}", stdout(&o));

    let off = glint_in(&dir, &["check", path_str(&source)]);
    assert_eq!(code(&off), 1, "{}", stdout(&off));
    let out_off = stdout(&off);
    assert!(!out_off.contains("style anime"), "{out_off}");
    assert!(out_off.contains("Rate = 500 out of"), "{out_off}");
    assert!(out_off.contains("Rate above 100/s"), "{out_off}");
    assert!(out_off.contains("Zzz"), "{out_off}");
    assert!(out_off.contains("Lifetime 0 emits nothing"), "{out_off}");

    let o = glint_in(&dir, &["config", "creation", "on"]);
    assert_eq!(code(&o), 0);

    let o = glint_in(&dir, &["create", "foo"]);
    assert_eq!(code(&o), 2);

    let o = glint_in(&dir, &["create", "recipe", "slash"]);
    assert_eq!(code(&o), 0);
    assert!(stdout(&o).contains("# recipe: slash"), "{}", stdout(&o));

    // On, the output is the off one plus the style warning; the other findings are the same in both modes.
    let on = glint_in(&dir, &["check", path_str(&source)]);
    assert_eq!(code(&on), 1, "{}", stdout(&on));
    let out_on = stdout(&on);
    assert!(out_on.contains("style anime"), "{out_on}");
    let without_style: Vec<&str> = out_on.lines().filter(|l| !l.contains("style anime")).collect();
    assert_eq!(without_style, out_off.lines().collect::<Vec<_>>());
    assert_eq!(stdout(&check_without_config), out_on);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_builds_sheet_with_out_and_validates() {
    let dir = scratch_dir("tex-ok");
    let source = dir.join("t.glint");
    std::fs::write(
        &source,
        "tex t 128 grid 2x2\n\
         shape a = arc(r = 0.3, width = 0.08 -> 0.02, taper = both) | sweep(angle = 0 -> 90)\n\
         out body = a\n",
    )
    .unwrap();
    let out = dir.join("out");
    let o = glint(&["tex", path_str(&source), "--out", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    let s = stdout(&o);
    assert!(s.contains("shape change"), "{s}");

    let png = out.join("t_body.png");
    assert!(png.exists(), "missing {}", png.display());

    // The sheet that `glint tex` wrote also passes `glint tex validate`.
    let o = glint(&["tex", "validate", path_str(&png), "--grid", "2x2"]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    assert!(stdout(&o).contains("shape change"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_magic_circle_exits_0_and_passes_validator() {
    let dir = scratch_dir("tex-magic-circle");
    let out = dir.join("out");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("creation/textures/magic_circle.glint");
    let o = glint(&["tex", path_str(&source), "--out", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    assert!(stdout(&o).contains("shape change"), "{}", stdout(&o));
    // A single output, with the whole circle (rings, star and rays combined with max).
    assert!(out.join("magic_circle_body.png").exists());
    assert!(!out.join("magic_circle_outer.png").exists());
    assert!(!out.join("magic_circle_inner.png").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_out_color_exits_0_without_tinted_error() {
    let dir = scratch_dir("tex-color");
    let source = dir.join("t.glint");
    std::fs::write(
        &source,
        "tex t 128 grid 1x1\n\
         shape a = circle(r = 0.2)\n\
         out body = color(blur(a, 6px), #00FF00@0, #FFFF00@1)\n",
    )
    .unwrap();
    let out = dir.join("out");
    let o = glint(&["tex", path_str(&source), "--out", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    assert!(!stdout(&o).contains("tinted"), "{}", stdout(&o));
    assert!(out.join("t_body.png").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_with_syntax_error_exits_1() {
    let dir = scratch_dir("tex-error");
    let source = dir.join("bad.glint");
    std::fs::write(&source, "tex t 128 grid 2x2\nshape a = arc(r = 0.3\nout body = a\n").unwrap();
    let o = glint(&["tex", path_str(&source), "--out", path_str(&dir.join("out"))]);
    assert_eq!(code(&o), 1);
    assert!(stdout(&o).contains("ERROR"), "{}", stdout(&o));
    assert!(!dir.join("out").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_without_file_exits_2() {
    let o = glint(&["tex"]);
    assert_eq!(code(&o), 2);
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
}

#[test]
fn tex_validate_png_30x30_exits_1() {
    let dir = scratch_dir("tex-validate");
    let png = dir.join("wheat.png");
    let file = std::fs::File::create(&png).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 30, 30);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&vec![255u8; 30 * 30 * 4]).unwrap();

    // 30 does not divide into 4x4 whole frames: grid error.
    let o = glint(&["tex", "validate", path_str(&png), "--grid", "4x4"]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("ERROR"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_validate_frame_finding_does_not_repeat_number() {
    let dir = scratch_dir("tex-frame");
    let png = dir.join("edge.png");
    // 64x64 in 2x2: pixel (1, 1) in frame 1 (the first), 1 px from the edge.
    let mut rgba = vec![0u8; 64 * 64 * 4];
    let i = (1 * 64 + 1) * 4;
    rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
    let file = std::fs::File::create(&png).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 64, 64);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();

    let o = glint(&["tex", "validate", path_str(&png), "--grid", "2x2"]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    let s = stdout(&o);
    assert!(s.contains("frame 1 touches the edge"), "{s}");
    assert!(!s.contains("frame 1: frame 1"), "number repeated:\n{s}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_link_refuses_undeclared_texture() {
    let dir = scratch_dir("assets-undeclared");
    let source = dir.join("effect.glint");
    std::fs::write(&source, "effect test\ntexture cut = tex/cut.glint\n").unwrap();

    let o = glint(&["assets", "link", path_str(&source), "fire.glow", "123"]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("fire"), "{}", stdout(&o));
    assert!(!dir.join("assets.txt").exists());

    let o = glint(&["assets", "link", path_str(&source), "cut.glow", "123"]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    assert_eq!(stdout(&o).trim(), "linked: cut.glow = rbxassetid://123");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_link_does_not_overwrite_non_utf8_assets() {
    let dir = scratch_dir("assets-latin1");
    let source = dir.join("effect.glint");
    std::fs::write(&source, "effect test\ntexture cut = tex/cut.glint\n").unwrap();
    let original: &[u8] = b"# latin1 comment \xe7\xe3o\ncut.glow = rbxassetid://9\nwind = rbxassetid://5\n";
    std::fs::write(dir.join("assets.txt"), original).unwrap();

    let o = glint(&["assets", "link", path_str(&source), "cut.glow", "123"]);
    assert_ne!(code(&o), 0, "{}", stdout(&o));
    assert_eq!(std::fs::read(dir.join("assets.txt")).unwrap(), original);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_link_refuses_key_with_junk_in_layer() {
    let dir = scratch_dir("assets-bad-key");
    let source = dir.join("effect.glint");
    std::fs::write(&source, "effect test\ntexture cut = tex/cut.glint\n").unwrap();

    // the base texture (`cut`) is valid, but the layer cannot carry `=`, a space or a line break
    for bad in ["cut.a=b", "cut.x y", "cut.x\ny"] {
        let o = glint(&["assets", "link", path_str(&source), bad, "5"]);
        assert_eq!(code(&o), 2, "{bad:?}: {}", stdout(&o));
        assert!(!dir.join("assets.txt").exists(), "wrote with {bad:?}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_slash_m0_makes_preview_and_numbers() {
    let dir = scratch_dir("run-slash");
    let out = dir.join("out");
    let o = glint(&["run", "examples/slash_m0.glint", "--out", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    for file in ["sheet.png", "dense.png", "preview.gif"] {
        assert!(out.join(file).exists(), "missing {file}");
    }
    assert!(stdout(&o).contains("peak"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_missing_texture_exits_1() {
    let dir = scratch_dir("run-missing");
    let source = dir.join("effect.glint");
    std::fs::write(
        &source,
        "effect x\ntexture x = missing.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = x }\n",
    )
    .unwrap();
    let o = glint(&["run", path_str(&source), "--out", path_str(&dir.join("out"))]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("texture `x`: file"), "{}", stdout(&o));
    assert!(stdout(&o).contains("does not exist"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_ref_with_layer_and_missing_layer() {
    let dir = scratch_dir("run-layer");
    std::fs::write(
        dir.join("t.glint"),
        "tex t 128 grid 2x2\n\
         shape a = arc(r = 0.3, width = 0.08 -> 0.02, taper = both) | sweep(angle = 0 -> 90)\n\
         out body = a\n\
         out glow = blur(a, 1px) * 0.6\n",
    )
    .unwrap();
    let effect_with = |layer: &str| {
        format!(
            "effect x\ntexture t = t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a {{ Texture = t.{layer} }}\n"
        )
    };

    std::fs::write(dir.join("ok.glint"), effect_with("glow")).unwrap();
    let o = glint(&["run", path_str(&dir.join("ok.glint")), "--out", path_str(&dir.join("out"))]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    assert!(dir.join("out").join("tex").join("t_glow.png").exists());

    std::fs::write(dir.join("bad.glint"), effect_with("none")).unwrap();
    let o = glint(&["run", path_str(&dir.join("bad.glint")), "--out", path_str(&dir.join("out2"))]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("layer `none` does not exist"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_invalid_dur_exits_2() {
    for d in ["inf", "nan", "-1", "0"] {
        let o = glint(&["run", "examples/slash_m0.glint", "--out",
            std::env::temp_dir().join("glint_dur_inv").to_str().unwrap(), "--dur", d]);
        assert_eq!(code(&o), 2, "--dur {d}: {}", stdout(&o));
    }
}

#[test]
fn run_track_moves_arm_and_makes_coverage() {
    let dir = scratch_dir("run-track");
    let out = dir.join("out");
    let o = glint(&[
        "run",
        "examples/trail_arm.glint",
        "--out",
        path_str(&out),
        "--track",
        "examples/arm_track.csv",
    ]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    // Without the track, the hand stays still and the Trail records nothing; the peak only shows if it moved.
    let said = stdout(&o);
    let peak = said.split("peak ").nth(1).and_then(|r| r.split('%').next()).and_then(|n| n.trim().parse::<f64>().ok());
    assert!(peak.is_some_and(|p| p > 0.0), "{said}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_dark_background_and_camera_exits_0() {
    let dir = scratch_dir("run-camera");
    let out = dir.join("out");
    let o = glint(&["run", "examples/slash.glint", "--background", "dark", "--camera", "0,3,8:0,1.5,-3:60", "--out", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_bad_camera_or_background_exits_2() {
    for args in [["--camera", "1,2"], ["--camera", "1,2,3:0,0,0:abc"], ["--camera", "1,2,3:0,0,0:60:9"], ["--camera", "1,1,1:1,1,1"], ["--background", "blue"]] {
        let o = glint(&["run", "examples/slash.glint", args[0], args[1]]);
        assert_eq!(code(&o), 2, "{args:?}: {}", stdout(&o));
    }
}

/// Runs glint with `dir` as the current directory (that is where `.glint/` lives, the fingerprint store).
/// The Creation is the repository's (GLINT_CREATION), so the `.glint/config` in `dir` decides on its own.
fn glint_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_glint"))
        .current_dir(dir)
        .env("GLINT_CREATION",Path::new(env!("CARGO_MANIFEST_DIR")).join("creation"))
        .args(args)
        .output()
        .expect("could not run glint")
}

/// Path of a file in the repository.
fn from_repo(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// Copy of the anime slash under another name. The textures become absolute paths, because the copy does not live in `examples/`.
fn copy_of_slash(dir: &Path, name: &str) -> PathBuf {
    let tex = slash_path(&from_repo("examples/tex"));
    let source = std::fs::read_to_string(from_repo("examples/slash.glint"))
        .unwrap()
        .replace("effect slash_blue", &format!("effect {name}"))
        .replace("= tex/", &format!("= {tex}/"));
    let path = dir.join(format!("{name}.glint"));
    std::fs::write(&path, source).unwrap();
    path
}

fn slash_path(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

#[test]
fn run_writes_fingerprint_and_warns_copy_before_summary() {
    let dir = scratch_dir("uniqueness-copy");
    let o = glint_in(&dir, &["run", path_str(&from_repo("examples/slash.glint")), "--out", "s1"]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    let store = std::fs::read_to_string(dir.join(".glint").join("fingerprints.json")).expect("writes fingerprints.json");
    assert!(store.contains("\"slash_blue\": {\"silhouette\": \""), "{store}");

    // Same effect, other name: the fingerprint is identical, so 100%.
    let copy = copy_of_slash(&dir, "slash_copy");
    let o = glint_in(&dir, &["run", path_str(&copy), "--out", "s2"]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    let s = stdout(&o);
    let warning = "WARNING uniqueness: looks 100% like \"slash_blue\" from the same project";
    assert!(s.contains(warning), "{s}");
    assert!(s.find(warning) < s.find("---"), "warning after the summary:\n{s}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn slash_anime_vs_realistic_no_uniqueness_warning() {
    let dir = scratch_dir("uniqueness-styles");
    let o = glint_in(&dir, &["run", path_str(&from_repo("examples/slash.glint")), "--out", "anime"]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    let o = glint_in(&dir, &["run", path_str(&from_repo("creation/recipes/slash_realistic.glint")), "--out", "realistic"]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    assert!(!stdout(&o).contains("WARNING uniqueness"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cost_warns_too_many_lights_without_blocking() {
    let dir = scratch_dir("cost-lights");
    let mut source = String::from("effect lights\nAttachment a on root\n");
    for k in 0..5 {
        source.push_str(&format!("PointLight l{k} in a {{ Brightness = 1 }}\n"));
    }
    let file = dir.join("lights.glint");
    std::fs::write(&file, source).unwrap();
    let o = glint_in(&dir, &["run", path_str(&file), "--out", "out"]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    assert!(stdout(&o).contains("WARNING cost: 5 PointLight"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn create_recipe_with_style_prints_starter() {
    let o = glint(&["create", "recipe", "slash", "--style", "anime"]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("starter"), "{s}");
    assert!(s.contains("effect slash_blue"), "{s}");
}

#[test]
fn create_recipe_unknown_style_lists_existing() {
    let o = glint(&["create", "recipe", "slash", "--style", "pixel"]);
    assert_eq!(code(&o), 1);
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(err.contains("anime") && err.contains("realistic"), "{err}");
}

#[test]
fn create_spec_topic_lists_principles_and_recipes() {
    let o = glint(&["spec", "--topic", "creation"]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("peak-in-first-quarter"), "{s}");
    assert!(s.contains("slash"), "{s}");
}

#[test]
fn create_missing_folder_exits_1() {
    let o = Command::new(env!("CARGO_BIN_EXE_glint"))
        .args(["create", "principle", "peak-in-first-quarter"])
        .env("GLINT_CREATION", "folder_that_does_not_exist_glint")
        .output()
        .expect("could not run glint");
    assert_eq!(code(&o), 1);
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(err.contains("Creation disabled or not found"), "{err}");
}

fn write_rgba(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn read_rgba(path: &Path) -> (usize, usize, Vec<u8>) {
    let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (info.width as usize, info.height as usize, buf)
}

/// Square frame: gray `g` inside a 4 px margin, transparent outside.
fn gray_frame(side: u32, g: u8) -> Vec<u8> {
    let mut v = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let inside = (4..side - 4).contains(&x) && (4..side - 4).contains(&y);
            v.extend(if inside { [g, g, g, 255] } else { [0, 0, 0, 0] });
        }
    }
    v
}

/// 32x32 frame with its own shape (square, disc, cross, triangle), gray `g`. Different shapes so the
/// sheet passes the shape change check. The shapes are symmetric around the center (15,5), with a 4 px
/// margin on all four edges.
fn shape_frame(k: usize, g: u8) -> Vec<u8> {
    let inside = |x: i32, y: i32| {
        // Folded coordinates: the frame center is at 0 and the step is 2 px.
        let (dx, dy) = (2 * x - 31, 2 * y - 31);
        match k {
            0 => (4..28).contains(&x) && (4..28).contains(&y),
            1 => dx * dx + dy * dy <= 529,
            2 => (dx.abs() <= 8 && (4..28).contains(&y)) || (dy.abs() <= 8 && (4..28).contains(&x)),
            _ => (4..28).contains(&y) && dx.abs() <= y - 3,
        }
    };
    let mut v = Vec::new();
    for y in 0..32 {
        for x in 0..32 {
            v.extend(if inside(x, y) { [g, g, g, 255] } else { [0, 0, 0, 0] });
        }
    }
    v
}

#[test]
fn tex_import_2x2_grid_in_row_order() {
    let dir = scratch_dir("tex-import-grid");
    let mut names = Vec::new();
    for k in 0..4usize {
        let p = dir.join(format!("q{k}.png"));
        write_rgba(&p, 32, 32, &shape_frame(k, 40 + 50 * k as u8));
        names.push(path_str(&p).to_string());
    }
    let out = dir.join("sheet.png");
    let mut args = vec!["tex", "import", path_str(&out), "--grid", "2x2"];
    args.extend(names.iter().map(String::as_str));
    let o = glint(&args);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));

    let (w, h, rgba) = read_rgba(&out);
    assert_eq!((w, h), (64, 64));
    let pixel = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };
    for k in 0..4usize {
        let (ox, oy) = ((k % 2) * 32, (k / 2) * 32);
        let g = 40 + 50 * k as u8;
        assert_eq!(pixel(ox + 16, oy + 16), [g, g, g, 255], "frame {}", k + 1);
        assert_eq!(pixel(ox, oy)[3], 0, "corner of frame {} should be transparent", k + 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_import_black_white_recovers_alpha_and_color() {
    let dir = scratch_dir("tex-import-bw");
    let black = dir.join("b.png");
    let white = dir.join("w.png");
    // Red pixel with alpha 0.5: over black (0.5,0,0), over white (1,0.5,0.5).
    write_rgba(&black, 1, 1, &[128, 0, 0, 255]);
    write_rgba(&white, 1, 1, &[255, 128, 128, 255]);
    let out = dir.join("sheet.png");
    let o = glint(&[
        "tex", "import", path_str(&out), "--grid", "1x1", "--black", path_str(&black), "--white", path_str(&white),
    ]);
    // A visible red pixel trips the validator's moderation rule (Error): the sheet exits with code 1
    // even with the right alpha and color. So the assertion is 1, not 0.
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("moderate"), "{}", stdout(&o));

    let (_, _, rgba) = read_rgba(&out);
    let alpha = rgba[3] as f32 / 255.0;
    assert!((alpha - 0.5).abs() <= 0.01, "alpha {alpha}");
    for (c, expected) in [(0, 1.0f32), (1, 0.0), (2, 0.0)] {
        let color = rgba[c] as f32 / 255.0;
        assert!((color - expected).abs() <= 0.02, "channel {c}: {color}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_import_sheet_with_error_exits_1() {
    let dir = scratch_dir("tex-import-error");
    let mut names = Vec::new();
    for k in 0..4 {
        let p = dir.join(format!("q{k}.png"));
        // Four frames with the same shape: the written sheet has an Error (it does not change shape).
        write_rgba(&p, 32, 32, &gray_frame(32, 100));
        names.push(path_str(&p).to_string());
    }
    let out = dir.join("sheet.png");
    let mut args = vec!["tex", "import", path_str(&out), "--grid", "2x2"];
    args.extend(names.iter().map(String::as_str));
    let o = glint(&args);
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("not shape"), "{}", stdout(&o));
    assert!(out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_import_extra_frames_exits_2() {
    let dir = scratch_dir("tex-import-excess");
    let mut names = Vec::new();
    for k in 0..5u8 {
        let p = dir.join(format!("q{k}.png"));
        write_rgba(&p, 32, 32, &gray_frame(32, 100));
        names.push(path_str(&p).to_string());
    }
    let out = dir.join("sheet.png");
    let mut args = vec!["tex", "import", path_str(&out), "--grid", "2x2"];
    args.extend(names.iter().map(String::as_str));
    let o = glint(&args);
    assert_eq!(code(&o), 2, "{}", stdout(&o));
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Slash in a temporary folder, with the three textures linked to ids (`assets link`), like --luau.
fn slash_with_ids(dir: &Path) -> PathBuf {
    let path = copy_of_slash(dir, "slash_rbx");
    for (tex, id) in [("cut", "1001"), ("wind", "1002"), ("spec", "1003")] {
        let o = glint(&["assets", "link", path_str(&path), tex, id]);
        assert_eq!(code(&o), 0, "{}", stdout(&o));
    }
    path
}

/// Reads the .rbxmx back with rbx_xml (the same reader the test uses to check the round trip).
fn read_rbxmx(p: &Path) -> WeakDom {
    let f = std::fs::File::open(p).expect("export wrote the .rbxmx");
    rbx_xml::from_reader_default(f).expect("the .rbxmx reads back")
}

/// Value of an instance prop (the database indexes by Ustr).
fn prop<'a>(i: &'a Instance, name: &str) -> Option<&'a Variant> {
    i.properties.get(&rbx_dom_weak::ustr(name))
}

/// Instance by class and name, at any level of the file.
fn find_inst<'a>(dom: &'a WeakDom, class: &str, name: &str) -> &'a Instance {
    dom.descendants()
        .find(|i| i.class.as_str() == class && i.name == name)
        .unwrap_or_else(|| panic!("missing {class} `{name}` in the .rbxmx"))
}

#[test]
fn export_rbxmx_slash_round_trips_with_emitter_light_and_module() {
    let dir = scratch_dir("rbxmx-slash");
    let glint_file = slash_with_ids(&dir);
    let out = dir.join("slash.rbxmx");
    let o = glint(&["export", path_str(&glint_file), "--rbxmx", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));

    let dom = read_rbxmx(&out);
    let core = find_inst(&dom, "ParticleEmitter", "core");
    assert_eq!(prop(core, "Rate"), Some(&Variant::Float32(0.0)));
    let Some(Variant::NumberRange(life)) = prop(core, "Lifetime") else {
        panic!("Lifetime of core is not NumberRange: {:?}", prop(core, "Lifetime"));
    };
    assert!((life.min - 0.25).abs() < 1e-6 && (life.max - 0.3).abs() < 1e-6, "{life:?}");

    let flash = find_inst(&dom, "PointLight", "flash");
    assert_eq!(prop(flash, "Range"), Some(&Variant::Float32(10.0)));
    // Color3 (blue.2 = #7FD4FF) and Enum read back with the database type.
    let Some(Variant::Color3(color)) = prop(flash, "Color") else {
        panic!("Color of flash is not Color3: {:?}", prop(flash, "Color"));
    };
    assert!((color.r - 127.0 / 255.0).abs() < 1e-3 && (color.g - 212.0 / 255.0).abs() < 1e-3 && color.b > 0.99, "{color:?}");
    let orient = rbx_reflection_database::get_bundled()
        .enums
        .get("ParticleOrientation")
        .and_then(|e| e.items.get("VelocityPerpendicular"))
        .copied()
        .expect("database item");
    assert_eq!(prop(core, "Orientation"), Some(&Variant::Enum(rbx_dom_weak::types::Enum::from_u32(orient))));

    // Attachment `center` writes CFrame with `at (0, 1.5, -3)`: Position does not survive the .rbxmx.
    let center = find_inst(&dom, "Attachment", "center");
    let Some(Variant::CFrame(cf)) = prop(center, "CFrame") else {
        panic!("CFrame of center is not CFrame: {:?}", prop(center, "CFrame"));
    };
    let p = cf.position;
    assert!(p.x.abs() < 1e-6 && (p.y - 1.5).abs() < 1e-6 && (p.z + 3.0).abs() < 1e-6, "{p:?}");

    let module = find_inst(&dom, "ModuleScript", "Effect");
    let Some(Variant::String(source)) = prop(module, "Source") else {
        panic!("Source of Effect is not text");
    };
    assert!(source.contains("function M.play"), "{source}");

    // Anchor used by the effect (root, where the center is): an invisible, anchored Part, inside Model.
    let anchor = find_inst(&dom, "Part", "Anchor_root");
    assert_eq!(prop(anchor, "Transparency"), Some(&Variant::Float32(1.0)));
    assert_eq!(prop(anchor, "Anchored"), Some(&Variant::Bool(true)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_rbxmx_milestone2_beam_points_to_hand_attachment() {
    let dir = scratch_dir("rbxmx-milestone2");
    let out = dir.join("milestone2.rbxmx");
    let o = glint(&["export", path_str(&from_repo("examples/milestone2.glint")), "--rbxmx", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));

    let dom = read_rbxmx(&out);
    let beam = find_inst(&dom, "Beam", "beam");
    let Some(Variant::Ref(a0)) = prop(beam, "Attachment0") else {
        panic!("Attachment0 of beam is not Ref: {:?}", prop(beam, "Attachment0"));
    };
    let target = dom.get_by_ref(*a0).expect("the Ref points to an instance in the file");
    assert_eq!((target.class.as_str(), target.name.as_str()), ("Attachment", "hand"));

    // ColorSequence [0:#FFFFFF, 1:#7FD4FF] read back: two points, the last with the right blue.
    let Some(Variant::ColorSequence(cs)) = prop(beam, "Color") else {
        panic!("Color of beam is not ColorSequence: {:?}", prop(beam, "Color"));
    };
    assert_eq!(cs.keypoints.len(), 2);
    let end = cs.keypoints[1].color;
    assert!((cs.keypoints[1].time - 1.0).abs() < 1e-6, "{:?}", cs.keypoints[1].time);
    assert!((end.r - 127.0 / 255.0).abs() < 1e-3 && (end.g - 212.0 / 255.0).abs() < 1e-3, "{end:?}");

    // Part `center` at `at (0, 1.5, -3)` as CFrame, like the Attachment.
    let center = find_inst(&dom, "Part", "center");
    let Some(Variant::CFrame(cf)) = prop(center, "CFrame") else {
        panic!("CFrame of the Part is not CFrame: {:?}", prop(center, "CFrame"));
    };
    assert!((cf.position.y - 1.5).abs() < 1e-6 && (cf.position.z + 3.0).abs() < 1e-6, "{:?}", cf.position);

    // Screen effect stays in the Camera folder, inside Model.
    find_inst(&dom, "Folder", "Camera");
    find_inst(&dom, "ColorCorrectionEffect", "color");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_rbxmx_texture_without_id_exits_1_and_writes_nothing() {
    let dir = scratch_dir("rbxmx-no-id");
    let glint_file = copy_of_slash(&dir, "no_id");
    let out = dir.join("no_id.rbxmx");
    let o = glint(&["export", path_str(&glint_file), "--rbxmx", path_str(&out)]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("texture `cut` has no id: run glint assets link"), "{}", stdout(&o));
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Line of the .glint that starts with `prefix`.
fn line_of<'a>(source: &'a str, prefix: &str) -> &'a str {
    source.lines().find(|l| l.starts_with(prefix)).unwrap_or_else(|| panic!("missing `{prefix}`:\n{source}"))
}

#[test]
fn import_milestone2_round_trips_with_clean_check_and_non_default_props() {
    let dir = scratch_dir("import-milestone2");
    let rbxmx = dir.join("milestone2.rbxmx");
    let o = glint(&["export", path_str(&from_repo("examples/milestone2.glint")), "--rbxmx", path_str(&rbxmx)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    let out = dir.join("milestone2_back.glint");
    let o = glint(&["import", path_str(&rbxmx), "-o", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let warning = String::from_utf8_lossy(&o.stderr);
    assert!(
        warning.contains("texture rbxassetid://1: no file for the preview; link a texture with glint assets link"),
        "{warning}"
    );

    let c = glint(&["check", path_str(&out)]);
    assert_eq!(code(&c), 0, "{}", stdout(&c));
    assert!(!stdout(&c).contains("ERROR"), "{}", stdout(&c));

    let source = std::fs::read_to_string(&out).unwrap();
    assert!(source.starts_with("effect milestone2\nstyle free\n"), "{source}");
    assert!(source.contains("# timeline: see ModuleScript Effect (not imported)"), "{source}");
    assert!(!source.contains("Anchor_"), "{source}");
    // Anchors come from the Anchor_ Parts (hand, weapon.tip, root) or become world, with the position.
    assert!(line_of(&source, "Attachment hand").starts_with("Attachment hand on hand at (0, 0, 0)"), "{source}");
    assert!(line_of(&source, "Attachment tip").starts_with("Attachment tip on weapon.tip at"), "{source}");
    assert!(line_of(&source, "Part center").starts_with("Part center on world at (0, 1.5, -3)"), "{source}");
    // Non-default props come back; the ones equal to the database default (Segments, Scale, Bloom's Size...) do not.
    let beam = line_of(&source, "Beam beam in hand");
    for part in ["Width0 = 0.2", "Color = [0:#FFFFFF, 1:#7FD4FF]", "Transparency = [0:0, 1:0.5]", "Attachment1 = tip"] {
        assert!(beam.contains(part), "{beam}");
    }
    assert!(!beam.contains("Segments") && !beam.contains("LightInfluence"), "{beam}");
    assert_eq!(line_of(&source, "Highlight focus"), "Highlight focus on target", "{source}");
    let color = line_of(&source, "ColorCorrectionEffect color on camera");
    for part in ["Brightness = 0.05", "Contrast = 0.1", "Saturation = 0.1"] {
        assert!(color.contains(part), "{color}");
    }
    let bloom = line_of(&source, "BloomEffect glow on camera");
    assert!(bloom.contains("Intensity = 0.5") && bloom.contains("Threshold = 0.9"), "{bloom}");
    assert!(line_of(&source, "SpecialMesh sphere in center").contains("MeshType = Sphere"), "{source}");
    assert!(line_of(&source, "Decal mark in center").contains("Texture = rbxassetid://1"), "{source}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_unknown_class_becomes_comment_and_warning() {
    let dir = scratch_dir("import-unknown");
    let rbxmx = dir.join("x.rbxmx");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let root = dom.root_ref();
    let folder = dom.insert(root, InstanceBuilder::new("Folder").with_name("x"));
    let model = dom.insert(folder, InstanceBuilder::new("Folder").with_name("Model"));
    let anchor = dom.insert(model, InstanceBuilder::new("Part").with_name("Anchor_root"));
    dom.insert(anchor, InstanceBuilder::new("Sound").with_name("steps"));
    let mut f = std::fs::File::create(&rbxmx).unwrap();
    rbx_xml::to_writer_default(&mut f, &dom, &[folder]).unwrap();
    drop(f);

    let out = dir.join("x.glint");
    let o = glint(&["import", path_str(&rbxmx), "-o", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let source = std::fs::read_to_string(&out).unwrap();
    assert!(source.starts_with("effect x\n"), "{source}");
    assert!(source.contains("# skipped: Sound steps\n"), "{source}");
    let warning = String::from_utf8_lossy(&o.stderr);
    assert!(warning.contains("class Sound is not accepted by Glint; steps was left out"), "{warning}");
    let c = glint(&["check", path_str(&out)]);
    assert_eq!(code(&c), 0, "{}", stdout(&c));
    assert!(!stdout(&c).contains("ERROR"), "{}", stdout(&c));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_name_with_space_refuses_without_writing() {
    let dir = scratch_dir("import-invalid-name");
    let rbxmx = dir.join("milestone2.rbxmx");
    let o = glint(&["export", path_str(&from_repo("examples/milestone2.glint")), "--rbxmx", path_str(&rbxmx)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    // Renames the Attachment `hand` to `hand full` in the model.
    let mut dom = rbx_xml::from_reader_default(std::fs::File::open(&rbxmx).unwrap()).unwrap();
    let hand_ref = dom.descendants().find(|i| i.name == "hand").unwrap().referent();
    dom.get_by_ref_mut(hand_ref).unwrap().name = "hand full".to_string();
    let mut f = std::fs::File::create(&rbxmx).unwrap();
    rbx_xml::to_writer_default(&mut f, &dom, dom.root().children()).unwrap();
    drop(f);

    let out = dir.join("back.glint");
    let o = glint(&["import", path_str(&rbxmx), "-o", path_str(&out)]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("Attachment `hand full` is not an identifier"), "{err}");
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_particle_on_anchor_gets_support_attachment() {
    let dir = scratch_dir("import-anchor-particle");
    let rbxmx = dir.join("x.rbxmx");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let root = dom.root_ref();
    let folder = dom.insert(root, InstanceBuilder::new("Folder").with_name("x"));
    let anchor = dom.insert(folder, InstanceBuilder::new("Part").with_name("Anchor_root"));
    // Emitter directly on the anchor Part gets a support Attachment in the same place (the warning says so).
    dom.insert(anchor, InstanceBuilder::new("ParticleEmitter").with_name("smoke"));
    let tip = dom.insert(anchor, InstanceBuilder::new("Attachment").with_name("tip"));
    dom.insert(tip, InstanceBuilder::new("ParticleEmitter").with_name("glow"));
    let mut f = std::fs::File::create(&rbxmx).unwrap();
    rbx_xml::to_writer_default(&mut f, &dom, &[folder]).unwrap();
    drop(f);

    let out = dir.join("x.glint");
    let o = glint(&["import", path_str(&rbxmx), "-o", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let warning = String::from_utf8_lossy(&o.stderr);
    assert!(
        warning.contains("ParticleEmitter smoke: parent Anchor_root is not an Attachment; Attachment smoke_point created for it"),
        "{warning}"
    );

    let source = std::fs::read_to_string(&out).unwrap();
    assert_eq!(line_of(&source, "Attachment smoke_point"), "Attachment smoke_point on root at (0, 0, 0)", "{source}");
    assert_eq!(line_of(&source, "layer smoke:"), "layer smoke: ParticleEmitter in smoke_point", "{source}");
    assert!(line_of(&source, "Attachment tip").starts_with("Attachment tip on root at"), "{source}");
    assert!(line_of(&source, "layer glow:").starts_with("layer glow: ParticleEmitter in tip"), "{source}");

    let c = glint(&["check", path_str(&out)]);
    assert_eq!(code(&c), 0, "{}", stdout(&c));
    assert!(!stdout(&c).contains("ERROR"), "{}", stdout(&c));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Writes a .rbxmx with `dom` (already built) and returns the path.
fn write_rbxmx(dir: &Path, dom: &WeakDom, folders: &[Ref]) -> PathBuf {
    let path = dir.join("x.rbxmx");
    let mut f = std::fs::File::create(&path).unwrap();
    rbx_xml::to_writer_default(&mut f, dom, folders).unwrap();
    path
}

/// Runs `import -o` and checks that the written .glint has no Error in check. Returns the text.
fn import_clean(rbxmx: &Path, out: &Path) -> String {
    let o = glint(&["import", path_str(rbxmx), "-o", path_str(out)]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let c = glint(&["check", path_str(out)]);
    assert!(!stdout(&c).contains("ERROR"), "{}", stdout(&c));
    std::fs::read_to_string(out).unwrap()
}

#[test]
fn import_ignored_object_child_also_left_out() {
    let dir = scratch_dir("import-ignored-child");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let root = dom.root_ref();
    let folder = dom.insert(root, InstanceBuilder::new("Folder").with_name("x"));
    // Model is not a Folder: the Part is left out, and the SpecialMesh inside it cannot point to the Part.
    let model = dom.insert(folder, InstanceBuilder::new("Model").with_name("Model"));
    let center = dom.insert(model, InstanceBuilder::new("Part").with_name("center"));
    dom.insert(center, InstanceBuilder::new("SpecialMesh").with_name("sphere"));
    let rbxmx = write_rbxmx(&dir, &dom, &[folder]);

    let out = dir.join("x.glint");
    let source = import_clean(&rbxmx, &out);
    assert!(source.contains("# skipped: Part center\n"), "{source}");
    assert!(source.contains("# skipped: SpecialMesh sphere\n"), "{source}");
    assert!(!source.contains("in center"), "{source}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_anchor_outside_list_left_out_with_warning() {
    let dir = scratch_dir("import-anchor-outside");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let root = dom.root_ref();
    let folder = dom.insert(root, InstanceBuilder::new("Folder").with_name("x"));
    let anchor = dom.insert(folder, InstanceBuilder::new("Part").with_name("Anchor_foo"));
    dom.insert(anchor, InstanceBuilder::new("Attachment").with_name("a"));
    let rbxmx = write_rbxmx(&dir, &dom, &[folder]);

    let out = dir.join("x.glint");
    let o = glint(&["import", path_str(&rbxmx), "-o", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let warning = String::from_utf8_lossy(&o.stderr);
    assert!(warning.contains("Anchor_foo is not a Glint anchor"), "{warning}");
    let source = std::fs::read_to_string(&out).unwrap();
    assert!(source.contains("# skipped: Attachment a\n"), "{source}");
    assert!(!source.contains("on foo"), "{source}");
    let c = glint(&["check", path_str(&out)]);
    assert_eq!(code(&c), 0, "{}", stdout(&c));
    assert!(!stdout(&c).contains("ERROR"), "{}", stdout(&c));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_particle_on_part_gets_attachment_in_part_place() {
    let dir = scratch_dir("import-particle-part");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let root = dom.root_ref();
    let folder = dom.insert(root, InstanceBuilder::new("Folder").with_name("x"));
    let model = dom.insert(folder, InstanceBuilder::new("Folder").with_name("Model"));
    let p = dom.insert(model, InstanceBuilder::new("Part").with_name("p"));
    dom.insert(p, InstanceBuilder::new("ParticleEmitter").with_name("e"));
    let rbxmx = write_rbxmx(&dir, &dom, &[folder]);

    let out = dir.join("x.glint");
    let source = import_clean(&rbxmx, &out);
    assert_eq!(line_of(&source, "Attachment e_point"), "Attachment e_point on world at (0, 0, 0)", "{source}");
    assert_eq!(line_of(&source, "layer e:"), "layer e: ParticleEmitter in e_point", "{source}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_beam_with_left_out_attachment_refuses() {
    let dir = scratch_dir("import-beam-refuse");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let root = dom.root_ref();
    let folder = dom.insert(root, InstanceBuilder::new("Folder").with_name("x"));
    // The Attachment `a` is in a Model (left out); its Beam points to `a` and cannot be valid.
    let model = dom.insert(folder, InstanceBuilder::new("Model").with_name("Model"));
    let a = dom.insert(model, InstanceBuilder::new("Attachment").with_name("a"));
    let p = dom.insert(folder, InstanceBuilder::new("Part").with_name("p"));
    dom.insert(
        p,
        InstanceBuilder::new("Beam")
            .with_name("b")
            .with_property("Attachment0", Variant::Ref(a))
            .with_property("Attachment1", Variant::Ref(a)),
    );
    let rbxmx = write_rbxmx(&dir, &dom, &[folder]);

    let out = dir.join("x.glint");
    let o = glint(&["import", path_str(&rbxmx), "-o", path_str(&out)]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("Beam b without Attachment0"), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Minimal upload project: one effect with the texture `cut` (a sheet, `body`) in its own folder.
fn upload_project(name: &str) -> PathBuf {
    let dir = scratch_dir(name);
    std::fs::create_dir_all(dir.join("tex")).unwrap();
    std::fs::write(
        dir.join("tex").join("cut.glint"),
        "tex cut 128 grid 2x2\nshape a = arc(r = 0.3, width = 0.08 -> 0.02, taper = both) | sweep(angle = 0 -> 90)\nout body = a\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("effect.glint"),
        "effect test\ntexture cut = tex/cut.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = cut }\n",
    )
    .unwrap();
    dir
}

/// `glint assets upload` with a clean credentials environment; `envs` sets what the test wants.
fn upload_in(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_glint"));
    c.current_dir(dir)
        .env_remove("ROBLOX_API_KEY")
        .env_remove("ROBLOX_CREATOR_ID")
        .env_remove("GLINT_API_BASE")
        .arg("assets")
        .arg("upload")
        .args(args);
    for (k, v) in envs {
        c.env(k, v);
    }
    c.output().expect("could not run glint")
}

/// Minimal HTTP server: the creation POST answers an operation, and its GET answers done, with a new id
/// on each GET (987, 988, ...). Serves two connections per send (POST and GET), then closes.
/// With `dump`, the body of each creation POST is written there (the last one wins).
fn fake_server(sends: usize, dump: Option<PathBuf>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut ids = 986u32;
        for stream in listener.incoming().take(2 * sends) {
            let mut s = stream.unwrap();
            let mut reader = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let method = line.split_whitespace().next().unwrap_or("").to_string();
            let mut size = 0usize;
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if h.trim_end().is_empty() {
                    break;
                }
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                    size = v.trim().parse().unwrap();
                }
            }
            let mut request_body = vec![0u8; size];
            reader.read_exact(&mut request_body).unwrap();
            let response = if method == "POST" {
                if let Some(path) = &dump {
                    std::fs::write(path, &request_body).unwrap();
                }
                r#"{"path":"operations/abc"}"#.to_string()
            } else {
                ids += 1;
                format!(r#"{{"done":true,"response":{{"assetId":"{ids}","moderationResult":{{"moderationState":"Approved"}}}}}}"#)
            };
            write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()
            )
            .unwrap();
        }
    });
    base
}

#[test]
fn assets_upload_sends_waits_and_links_id() {
    let dir = upload_project("assets-upload-net");
    let base = fake_server(1, None);
    let o = upload_in(
        &dir,
        &["effect.glint"],
        &[("ROBLOX_API_KEY", "test"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", &base)],
    );
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("cut: rbxassetid://987 (moderation: Approved)"), "{}", stdout(&o));
    let ids = std::fs::read_to_string(dir.join("assets.txt")).unwrap();
    assert!(ids.contains("cut = rbxassetid://987"), "{ids}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_upload_dry_run_no_network_or_key() {
    let dir = upload_project("assets-upload-dry");
    // Port 9 (discard) does not answer: if --dry-run tried the network, it would fail.
    let o = upload_in(
        &dir,
        &["effect.glint", "--dry-run"],
        &[("ROBLOX_API_KEY", "secret-xq7"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", "http://127.0.0.1:9")],
    );
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("would upload:") && s.contains("as `test_cut_body` (key cut)"), "{s}");
    let all = format!("{s}{}", String::from_utf8_lossy(&o.stderr));
    assert!(!all.contains("secret-xq7"), "{all}");
    assert!(!dir.join("assets.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_upload_without_key_exits_1_and_names_it() {
    let dir = upload_project("assets-upload-no-key");
    let o = upload_in(&dir, &["effect.glint", "--dry-run"], &[("ROBLOX_CREATOR_ID", "1")]);
    assert_eq!(code(&o), 1, "{}", stdout(&o));
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(err.contains("ROBLOX_API_KEY") && !err.contains("ROBLOX_CREATOR_ID"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_upload_sheet_with_error_is_not_uploaded() {
    let dir = scratch_dir("assets-upload-error");
    std::fs::create_dir_all(dir.join("tex")).unwrap();
    // Radius 0.5 touches the edge of each frame: a margin Error on the sheet (the texture still reads fine).
    std::fs::write(
        dir.join("tex").join("cut.glint"),
        "tex cut 128 grid 2x2\nshape a = arc(r = 0.5, width = 0.3 -> 0.3, taper = both) | sweep(angle = 0 -> 90)\nout body = a\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("effect.glint"),
        "effect test\ntexture cut = tex/cut.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = cut }\n",
    )
    .unwrap();
    // Port that just closed: if the filter had let the sheet through, curl would fail.
    let closed = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", l.local_addr().unwrap())
    };
    let o = upload_in(
        &dir,
        &["effect.glint"],
        &[("ROBLOX_API_KEY", "test"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", &closed)],
    );
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("NOT UPLOADED  cut"), "{s}");
    assert!(!s.contains("rbxassetid"), "{s}");
    assert!(!dir.join("assets.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Effect with the texture `cut` (used by a layer) and the mesh `wave` (used by a MeshPart), in one folder.
fn texture_and_mesh_project(name: &str) -> PathBuf {
    let dir = upload_project(name);
    std::fs::write(
        dir.join("effect.glint"),
        "effect test\ntexture cut = tex/cut.glint\nmesh wave = ring(radius = 1)\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = cut }\nMeshPart w on root at (0, 2, -5) { Mesh = wave, Material = Neon, Color = #7FD4FF, Size = (4, 0.8, 4), Transparency = 0 }\n",
    )
    .unwrap();
    dir
}

fn has_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn assets_upload_mesh_sends_model_and_links_id() {
    let dir = texture_and_mesh_project("assets-upload-mesh");
    let dump = dir.join("post.bin");
    let base = fake_server(1, Some(dump.clone()));
    let o = upload_in(
        &dir,
        &["effect.glint", "--only", "wave"],
        &[("ROBLOX_API_KEY", "test"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", &base)],
    );
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("wave: rbxassetid://987 (moderation: Approved)"), "{}", stdout(&o));
    assert!(!stdout(&o).contains("cut"), "--only wave must not send the texture: {}", stdout(&o));
    let ids = std::fs::read_to_string(dir.join("assets.txt")).unwrap();
    assert!(ids.contains("wave = rbxassetid://987") && !ids.contains("cut ="), "{ids}");
    let body = std::fs::read(&dump).unwrap();
    assert!(has_bytes(&body, br#""assetType":"Model""#), "{}", String::from_utf8_lossy(&body));
    assert!(has_bytes(&body, b"Content-Type: model/gltf-binary\r\n\r\nglTF"), "{}", String::from_utf8_lossy(&body));
    let glb = std::fs::read(dir.join(".glint").join("meshes").join("wave.glb")).unwrap();
    assert!(glb.starts_with(b"glTF"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_upload_dry_run_lists_mesh_and_only_picks_one() {
    let dir = texture_and_mesh_project("assets-upload-mesh-dry");
    let creds = [("ROBLOX_API_KEY", "test"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", "http://127.0.0.1:9")];
    let all = upload_in(&dir, &["effect.glint", "--dry-run"], &creds);
    assert_eq!(code(&all), 0, "{}{}", stdout(&all), String::from_utf8_lossy(&all.stderr));
    assert!(stdout(&all).contains("would upload: wave (mesh)"), "{}", stdout(&all));
    assert!(stdout(&all).contains("as `test_cut_body` (key cut)"), "{}", stdout(&all));
    let mesh = upload_in(&dir, &["effect.glint", "--dry-run", "--only", "wave"], &creds);
    assert_eq!(code(&mesh), 0, "{}", stdout(&mesh));
    assert!(stdout(&mesh).contains("would upload: wave (mesh)") && !stdout(&mesh).contains("test_cut_body"), "{}", stdout(&mesh));
    let tex = upload_in(&dir, &["effect.glint", "--dry-run", "--only", "cut"], &creds);
    assert_eq!(code(&tex), 0, "{}", stdout(&tex));
    assert!(stdout(&tex).contains("test_cut_body") && !stdout(&tex).contains("(mesh)"), "{}", stdout(&tex));
    assert!(!dir.join("assets.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_upload_mesh_bad_name_writes_nothing_and_exits_1() {
    let dir = scratch_dir("assets-upload-mesh-name");
    // The name would escape `.glint/meshes` if it became a path: it must be refused before any file is written.
    std::fs::write(
        dir.join("effect.glint"),
        "effect test\nmesh ..\\..\\evil = ring(radius = 1)\nAttachment a on root\nMeshPart w on root at (0, 2, -5) { Mesh = ..\\..\\evil, Material = Neon, Size = (4, 0.8, 4) }\n",
    )
    .unwrap();
    let base = "http://127.0.0.1:9";
    let creds = [("ROBLOX_API_KEY", "test"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", base)];
    for args in [&["effect.glint"][..], &["effect.glint", "--dry-run"][..]] {
        let o = upload_in(&dir, args, &creds);
        assert_eq!(code(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
        assert!(stdout(&o).contains("invalid mesh name"), "{}", stdout(&o));
        assert!(!stdout(&o).contains("would upload"), "{}", stdout(&o));
    }
    assert!(!dir.join("evil.glb").exists());
    assert!(!dir.join(".glint").join("evil.glb").exists());
    let meshes = dir.join(".glint").join("meshes");
    assert!(!meshes.exists() || std::fs::read_dir(&meshes).unwrap().next().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_upload_png_texture_not_uploaded_exits_1() {
    let dir = upload_project("assets-upload-png");
    std::fs::write(
        dir.join("effect.glint"),
        "effect test\ntexture x = thing.png\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = x }\n",
    )
    .unwrap();
    // Port that just closed: if the texture reached the network, curl would fail.
    let closed = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", l.local_addr().unwrap())
    };
    let o = upload_in(
        &dir,
        &["effect.glint"],
        &[("ROBLOX_API_KEY", "secret-key-xyz"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", &closed)],
    );
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("NOT UPLOADED  x"), "{s}");
    let all = format!("{s}{}", String::from_utf8_lossy(&o.stderr));
    assert!(!all.contains("secret-key-xyz"), "{all}");
    assert!(!dir.join("assets.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_upload_unreadable_env_does_not_break_with_env_vars() {
    let dir = upload_project("assets-upload-env-latin1");
    std::fs::write(dir.join(".env"), &[0xffu8, 0xfe]).unwrap();
    let o = upload_in(
        &dir,
        &["effect.glint", "--dry-run"],
        &[("ROBLOX_API_KEY", "secret-key-xyz"), ("ROBLOX_CREATOR_ID", "1")],
    );
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let all = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(!all.contains("secret-key-xyz"), "{all}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_upload_reads_env_when_variable_missing() {
    let dir = upload_project("assets-upload-env");
    std::fs::write(dir.join(".env"), "ROBLOX_API_KEY=secret-key-xyz\nROBLOX_CREATOR_ID=1\n").unwrap();
    let o = upload_in(&dir, &["effect.glint", "--dry-run"], &[]);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("would upload:"), "{}", stdout(&o));
    let all = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(!all.contains("secret-key-xyz"), "{all}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Texture `t` with two sheets (body, glow). Layer `c` uses `t`; variant `d` uses `t.glow`.
fn effect_two_layers(dir: &Path) {
    std::fs::create_dir_all(dir.join("tex")).unwrap();
    std::fs::write(
        dir.join("tex").join("t.glint"),
        "tex t 128 grid 2x2\nshape a = arc(r = 0.3, width = 0.08 -> 0.02, taper = both) | sweep(angle = 0 -> 90)\nout body = a\nout glow = a\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("effect.glint"),
        "effect test\ntexture t = tex/t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = t }\nlayer d: variant c { Texture = t.glow }\n",
    )
    .unwrap();
}

#[test]
fn assets_upload_sends_each_used_layer_and_links_key() {
    let dir = scratch_dir("assets-upload-layers");
    effect_two_layers(&dir);
    let creds = [("ROBLOX_API_KEY", "test"), ("ROBLOX_CREATOR_ID", "1")];
    let dry = upload_in(&dir, &["effect.glint", "--dry-run"], &creds);
    assert_eq!(code(&dry), 0, "{}{}", stdout(&dry), String::from_utf8_lossy(&dry.stderr));
    let s = stdout(&dry);
    assert!(s.contains("as `test_t_body` (key t)") && s.contains("as `test_t_glow` (key t.glow)"), "{s}");
    assert!(!dir.join("assets.txt").exists());

    // Two sends: `t` takes the first id (987) and `t.glow` the second (988).
    let base = fake_server(2, None);
    let mut envs = creds.to_vec();
    envs.push(("GLINT_API_BASE", base.as_str()));
    let o = upload_in(&dir, &["effect.glint"], &envs);
    assert_eq!(code(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let ids = std::fs::read_to_string(dir.join("assets.txt")).unwrap();
    assert!(ids.contains("t = rbxassetid://987") && ids.contains("t.glow = rbxassetid://988"), "{ids}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_rbxmx_layer_texture_in_layer_and_variant() {
    let dir = scratch_dir("rbxmx-layers");
    effect_two_layers(&dir);
    let effect_file = dir.join("effect.glint");
    for (key, id) in [("t", "1001"), ("t.glow", "1002")] {
        let o = glint(&["assets", "link", path_str(&effect_file), key, id]);
        assert_eq!(code(&o), 0, "{}", stdout(&o));
    }
    let out = dir.join("effect.rbxmx");
    let o = glint(&["export", path_str(&effect_file), "--rbxmx", path_str(&out)]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));

    let dom = read_rbxmx(&out);
    let layer = find_inst(&dom, "ParticleEmitter", "c");
    let variant = find_inst(&dom, "ParticleEmitter", "d");
    // ParticleEmitter.Texture is written as TextureContent in the .rbxmx (the database serialization name).
    let tex_layer = format!("{:?}", prop(layer, "TextureContent"));
    let tex_variant = format!("{:?}", prop(variant, "TextureContent"));
    assert!(tex_layer.contains("rbxassetid://1001") && !tex_layer.contains("1002"), "{tex_layer}");
    assert!(tex_variant.contains("rbxassetid://1002"), "{tex_variant}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_rbxmx_missing_layer_exits_1_and_writes_nothing() {
    // `t` has an id, but `t.none` is not a layer of `t`: without its own id, it cannot fall back to the id of `t`.
    let dir = scratch_dir("rbxmx-missing-layer");
    effect_two_layers(&dir);
    let effect_file = dir.join("effect.glint");
    let o = glint(&["assets", "link", path_str(&effect_file), "t", "1001"]);
    assert_eq!(code(&o), 0, "{}", stdout(&o));
    for source in [
        "effect test\ntexture t = tex/t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = t.none }\n",
        "effect test\ntexture t = tex/t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = t }\nlayer d: variant c { Texture = t.none }\n",
    ] {
        std::fs::write(&effect_file, source).unwrap();
        let out = dir.join("effect.rbxmx");
        let o = glint(&["export", path_str(&effect_file), "--rbxmx", path_str(&out)]);
        assert_ne!(code(&o), 0, "{}", stdout(&o));
        assert!(stdout(&o).contains("texture `t.none` has no id"), "{}", stdout(&o));
        assert!(!stdout(&o).contains("1001") && !out.exists());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_upload_missing_layer_not_sent_exits_1() {
    let dir = scratch_dir("assets-upload-missing-layer");
    effect_two_layers(&dir);
    std::fs::write(
        dir.join("effect.glint"),
        "effect test\ntexture t = tex/t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = t.none }\n",
    )
    .unwrap();
    // Closed port: if any sheet reached the network, curl would fail with its own message.
    let closed = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", l.local_addr().unwrap())
    };
    let o = upload_in(
        &dir,
        &["effect.glint"],
        &[("ROBLOX_API_KEY", "test"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", &closed)],
    );
    assert_eq!(code(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("NOT UPLOADED  t.none"), "{}", stdout(&o));
    assert!(!String::from_utf8_lossy(&o.stderr).contains("curl"), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!dir.join("assets.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn arc_with_replicated_layer_passes_check_and_run() {
    let dir = scratch_dir("arc-fire");
    let path = dir.join("fire_arc.glint");
    std::fs::write(
        &path,
        "effect fire_arc
Attachment tube[4] on root along arc(c = (0, 1, -3), r = 2, from = -90, to = 90, plane = XY)

layer fire: ParticleEmitter in tube[*] {
  Rate = 0, Speed = 0.001, Lifetime = 0.25..0.3
  Size = [0:6, 1:8.5], Transparency = [0:0, 0.7:0, 1:1]
  Color = #FFFFFF, LightEmission = 1, LightInfluence = 0, Brightness = 6
}

timeline {
  0.00  emit fire 2 sweep 0.02
}
",
    )
    .unwrap();
    let c = glint_in(&dir, &["check", path_str(&path)]);
    assert_eq!(code(&c), 0, "{}", stdout(&c));
    let out = dir.join("out");
    let r = glint_in(&dir, &["run", path_str(&path), "--out", path_str(&out)]);
    assert_eq!(code(&r), 0, "{}", stdout(&r));
    let _ = std::fs::remove_dir_all(&dir);
}

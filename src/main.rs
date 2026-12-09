mod assets;
mod check;
mod creation;
mod drawing;
mod schema;
mod export;
mod format;
mod fingerprint;
mod import;
mod image;
mod mcp;
mod mesh;
mod preview;
mod reference;
mod render;
mod sim;
mod texture;
mod track;
mod validate;
mod value;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use schema::Type;

const USAGE: &str = "usage: glint check <file>
       glint spec [--topic particle|creation]
       glint run <effect.glint> [--out <folder>] [--dur <s>] [--track <t.csv>] [--ref <name>]
                                [--background light|dark] [--camera <px,py,pz>:<ax,ay,az>[:fov]]
       glint tex <file.glint> [--out <folder>]
       glint tex validate <file.png> --grid <c>x<r> [--no-tint]
       glint tex import <out.png> --grid <c>x<r> (<frame.png>... | --black <black.png>... --white <white.png>...)
       glint assets link <file.glint> <texture[.layer]> <id>
       glint assets upload <effect.glint> [--only <texture>] [--dry-run]
       glint ref add <name> <video> [--range a-b]
       glint ref list
       glint ref show <name>
       glint export <effect.glint> --luau <out.luau>
       glint export <effect.glint> --rbxmx <out.rbxmx>
       glint import <model.rbxmx> [-o <out.glint>]
       glint mcp                        (MCP server over stdio)
       glint create recipe <type> [--style <style>]
       glint create principle <id>
       glint create style <name>
       glint config [creation on|off]
  (the creation folder is GLINT_CREATION, if set, else creation/)
";

/// Textures ready by key: `name` (first out or the PNG), `name.out` or the `name` of a PNG.
type Map = HashMap<String, image::Image>;

const SPEC_FORMAT: &str = "\
Format (milestone 0):
  effect <name>
  Attachment <name> on <anchor> [at (x,y,z)] [{ Prop = value, ... }]
  layer <role>: ParticleEmitter in <attachment> { Prop = value, ... }
  <Class> <name> in <parent> { ... }
Anchors: root, hand, weapon.base, weapon.tip, target, world
Types:
  NumberRange     0.3..0.4
  NumberSequence  [0:3, 0.4:6~1, 1:7]   (~ = envelope)
  ColorSequence   [0:#FFFFFF, 1:#B48CFF]
  Color3          #B48CFF
  Vector3         (0, 2.5, -4.5)
  Enum            by item name (e.g. Grid4x4)
Sequences: 2 to 20 points; starts at 0; ends at 1.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let parts: Vec<&str> = args.iter().map(String::as_str).collect();
    let code = match parts.as_slice() {
        ["check", file] => check_file(file),
        ["spec"] => {
            print!("{}{SPEC_FORMAT}", header());
            0
        }
        ["spec", "--topic", "particle"] => {
            print!("{}", spec_particle());
            0
        }
        ["spec", "--topic", "creation"] => creation::spec(),
        ["create", rest @ ..] => creation::execute(rest),
        ["config", rest @ ..] => creation::config(rest),
        ["tex", "validate", rest @ ..] => validate_png(rest),
        ["tex", "import", rest @ ..] => import_tex(rest),
        ["tex", rest @ ..] => generate_tex(rest),
        ["assets", "link", rest @ ..] => link_asset(rest),
        ["assets", "upload", rest @ ..] => assets::upload(rest),
        ["ref", rest @ ..] => ref_cmd(rest),
        ["export", file, "--luau", out] => export_luau(file, out),
        ["export", file, "--rbxmx", out] => export_rbxmx(file, out),
        ["import", file] => import_rbxmx(file, None),
        ["import", file, "-o", out] => import_rbxmx(file, Some(out)),
        ["run", rest @ ..] => run(rest),
        ["mcp"] => mcp::serve(),
        _ => {
            eprint!("{USAGE}");
            2
        }
    };
    std::process::exit(code);
}

/// Prints the findings of the file. 0 = clean or warnings only, 1 = has error, 2 = unreadable.
fn check_file(path: &str) -> i32 {
    let source = match std::fs::read_to_string(path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: could not read {path}: {e}");
            return 2;
        }
    };
    let msgs = check::check(&source);
    if msgs.is_empty() {
        return 0;
    }
    print!("{}", check::format(path, &msgs));
    if msgs.iter().any(|m| m.level == check::Level::Error) { 1 } else { 0 }
}

/// `glint tex <file.glint> [--out <folder>]`: reads, draws, saves one sheet per `out` and validates.
/// 0 = no Error, 1 = error in the file or in some sheet, 2 = usage or unreadable file.
fn generate_tex(args: &[&str]) -> i32 {
    let (file, out) = match args {
        [f] => (*f, ".glint/tex"),
        [f, "--out", folder] => (*f, *folder),
        _ => {
            eprint!("{USAGE}");
            return 2;
        }
    };
    let source = match std::fs::read_to_string(file) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: could not read {file}: {e}");
            return 2;
        }
    };
    let tex = match texture::parse(&source) {
        Ok(t) => t,
        Err(errs) => {
            for (line, msg) in errs {
                println!("ERROR  {file}:{line}  {msg}");
            }
            return 1;
        }
    };
    let sheets = match drawing::draw(&tex) {
        Ok(f) => f,
        Err(msg) => {
            println!("ERROR  {file}  {msg}");
            return 1;
        }
    };
    let mut error = false;
    for (name, img) in &sheets {
        let png = Path::new(out).join(format!("{}_{name}.png", tex.name));
        if let Err(e) = image::save_png(img, &png) {
            eprintln!("glint: {e}");
            return 2;
        }
        let label = png.display().to_string();
        let findings = validate::validate(img, tex.columns, tex.rows, tex.tinted(name));
        error |= print_findings(&label, &findings);
        let change = validate::shape_change(img, tex.columns, tex.rows);
        println!("sheet: {label} · shape change {change:.2}");
    }
    if error { 1 } else { 0 }
}

/// `glint run <effect.glint> [--out <folder>] [--dur <s>] [--ref <name>]`: check, textures, preview and numbers.
/// 0 = ok, 1 = Error in the effect, in a texture or in a sheet, or missing reference,
/// 2 = usage or unreadable file.
fn run(args: &[&str]) -> i32 {
    let Some((&file, rest)) = args.split_first() else {
        eprint!("{USAGE}");
        return 2;
    };
    let Some((out, dur, track_csv, ref_name, framing)) = run_options(rest) else {
        eprint!("{USAGE}");
        return 2;
    };
    // The reference is read before the simulation: a wrong name fails without spending the preview.
    let ref_loaded = match ref_name.map(load_ref).transpose() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("glint: {e}");
            return 1;
        }
    };
    let source = match std::fs::read_to_string(file) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: could not read {file}: {e}");
            return 2;
        }
    };
    let msgs = check::check(&source);
    if !msgs.is_empty() {
        print!("{}", check::format(file, &msgs));
    }
    if msgs.iter().any(|m| m.level == check::Level::Error) {
        return 1;
    }
    let effect = match format::parse(&source) {
        Ok(e) => e,
        Err(errs) => {
            for e in errs {
                println!("ERROR  {file}:{}  {}", e.line, e.msg);
            }
            return 1;
        }
    };

    let folder = out.map(PathBuf::from).unwrap_or_else(|| Path::new(".glint").join(&effect.name));
    let base = Path::new(file).parent().unwrap_or(Path::new(""));
    let mut map: Map = HashMap::new();
    let mut fingerprints_tex = Vec::new();
    let mut error = false;
    for t in &effect.textures {
        let path = base.join(&t.path);
        if !path.exists() {
            println!("ERROR  {file}:{}  texture `{}`: file {} does not exist", t.line, t.name, path.display());
            return 1;
        }
        if t.path.ends_with(".glint") {
            match texture_glint(&path, &t.name, &folder, &mut map, &mut fingerprints_tex) {
                Ok(found) => error |= found,
                Err(code) => return code,
            }
        } else if t.path.ends_with(".png") {
            match image::open_png(&path) {
                Ok(img) => {
                    map.insert(t.name.clone(), img);
                }
                Err(e) => {
                    println!("ERROR  {file}:{}  texture `{}`: {e}", t.line, t.name);
                    return 1;
                }
            }
        } else {
            println!("ERROR  {file}:{}  texture `{}`: use .glint or .png", t.line, t.name);
            return 1;
        }
    }
    if error {
        return 1;
    }

    // The sim only reads `Texture` as a declared name or quoted text. Here each reference becomes
    // quoted text with the map key (`cut` or `cut.glow`).
    let mut fx = effect.clone();
    for o in fx.objects.iter_mut().filter(|o| o.class_name == "ParticleEmitter") {
        for p in o.props.iter_mut().filter(|p| p.name == "Texture") {
            let key = p.value.trim().to_string();
            let name = key.split('.').next().unwrap_or("");
            if !effect.textures.iter().any(|t| t.name == name) {
                continue;
            }
            if !map.contains_key(&key) {
                let layer = key.split_once('.').map_or("", |(_, c)| c);
                println!("ERROR  {file}:{}  texture `{key}`: layer `{layer}` does not exist in `{name}`", p.line);
                return 1;
            }
            p.value = format!("\"{key}\"");
        }
    }

    // The track enters the timeline before the default duration is computed, so it covers its end.
    if let Some(path) = track_csv {
        let source_track = match std::fs::read_to_string(path) {
            Ok(f) => f,
            Err(e) => {
                println!("ERROR  {path}  could not read the track: {e}");
                return 1;
            }
        };
        match track::parse(&source_track) {
            Ok(moves) => sim::with_track(&mut fx, &moves),
            Err((line, msg)) => {
                let place = if line == 0 { path.to_string() } else { format!("{path}:{line}") };
                println!("ERROR  {place}  {msg}");
                return 1;
            }
        }
    }

    let dur = dur.unwrap_or_else(|| {
        if fx.timeline.is_empty() {
            return 1.0;
        }
        let last = fx.timeline.iter().map(|e| e.t).fold(f64::MIN, f64::max);
        if !last.is_finite() {
            return 1.0;
        }
        (last + 0.8).max(1.0)
    });
    // ponytail: fixed 30 s cap (900 frames of 640x360); VFX effects stay far below it.
    if dur > 30.0 {
        eprintln!("ERROR  preview duration {dur:.1} s exceeds the 30 s cap");
        return 1;
    }
    let s = preview::simulate(&fx, &map, dur, 30.0, 640, 360, framing);

    // Sheet: up to 24 frames, evenly spaced. Dense: all frames of the first 0.3 s.
    let n = s.frames.len();
    let sheet_idx: Vec<usize> =
        if n <= 24 { (0..n).collect() } else { (0..24).map(|k| k * (n - 1) / 23).collect() };
    let dense_idx: Vec<usize> = (0..n).filter(|&i| s.times[i] < 0.3 - 1e-9).collect();
    let sheet_file = folder.join("sheet.png");
    let dense_file = folder.join("dense.png");
    let gif_file = folder.join("preview.gif");
    let save = || -> Result<(), String> {
        image::save_png(&preview::sheet(&sub(&s, &sheet_idx), 6, 0.5), &sheet_file)?;
        image::save_png(&preview::sheet(&sub(&s, &dense_idx), 5, 0.5), &dense_file)?;
        preview::gif(&s, &gif_file, 30.0)
    };
    if let Err(e) = save() {
        eprintln!("glint: {e}");
        return 2;
    }

    let current = fingerprint::from_effect(&s);
    let warnings = match fingerprint::register(Path::new(fingerprint::FILE), &effect.name, current, fingerprints_tex) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("glint: {e}");
            return 2;
        }
    };
    let peak_live = s.live.iter().copied().max().unwrap_or(0);
    for warning in warnings.iter().chain(&fingerprint::cost(&fx, peak_live)) {
        println!("{warning}");
    }
    println!("---");
    println!("preview: {} · {} · {}", sheet_file.display(), dense_file.display(), gif_file.display());
    println!("effect: {}", preview::numbers(&s));
    if let Some((ref_frames, ref_rgb)) = &ref_loaded {
        let name = ref_name.unwrap_or_default();
        if let Err(e) = compare_ref(name, &effect.name, &s, ref_frames, ref_rgb, &folder) {
            eprintln!("glint: {e}");
            return 2;
        }
    }
    0
}

/// Reads `.glint/refs/<name>.json` and decodes the video again: the JSON only has the measurements, not the pixels.
/// Returns the measured frames and the RGB, in the same order.
fn load_ref(name: &str) -> Result<(Vec<reference::RefFrame>, Vec<Vec<u8>>), String> {
    if !ref_name_valid(name) {
        return Err(format!("invalid reference name `{name}`"));
    }
    let path = ref_path(name, ".json");
    if !path.exists() {
        return Err(format!("reference `{name}` does not exist (create it with `glint ref add {name} <video>`)"));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let (_, _, frames) = reference::read_json(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let (video, range) = reference::origin(&text)?;
    let rgb = decode(&video, range)?;
    Ok((frames, rgb))
}

/// `--ref`: measures the preview with the reference's metrics, aligns by the first peak, prints the table
/// and writes `<folder>/<effect>_vs_<name>.png` (reference on top, preview below).
fn compare_ref(
    name: &str,
    effect: &str,
    s: &preview::PreviewOutput,
    ref_frames: &[reference::RefFrame],
    ref_rgb: &[Vec<u8>],
    folder: &Path,
) -> Result<(), String> {
    if s.frames.is_empty() {
        return Err("no frames in the preview to compare".into());
    }
    let fps = 30.0;
    let measured = preview::measure(s, fps);
    let (ev_ref, ev_preview) = (reference::events_of(ref_frames, reference::FPS), reference::events_of(&measured, fps));
    // Preview delayed by `offset`: its peak falls on the peak of the reference's first event.
    let offset = match (ev_ref.first(), ev_preview.first()) {
        (Some(a), Some(b)) => {
            let (pr, pp) = (reference::decimal_comma(a.peak, 2), reference::decimal_comma(b.peak, 2));
            println!("alignment: reference peak {pr} s · preview peak {pp} s");
            a.peak - b.peak
        }
        _ => {
            println!("alignment: no event in one of the two; preview without offset");
            0.0
        }
    };
    print!("{}", reference::format_table(&reference::compare(ref_frames, &measured, reference::FPS)));

    let n = ref_frames.len().min(ref_rgb.len());
    let frames: Vec<(f64, &[u8])> = reference::instants(&ev_ref, n, reference::FPS)
        .into_iter()
        // `t` in the JSON is the time in the video; events and preview count from the start of the range.
        .map(|i| (ref_frames[i].t - ref_frames[0].t, ref_rgb[i].as_slice()))
        .collect();
    let path = folder.join(format!("{effect}_vs_{name}.png"));
    image::save_png(&reference::side_by_side(&frames, s, offset), &path)?;
    println!("side by side: {}", path.display());
    Ok(())
}

/// `--out <folder>`, `--dur <s>`, `--track <t.csv>`, `--ref <name>`, `--background light|dark` and
/// `--camera <px,py,pz>:<ax,ay,az>[:fov]`, in any order. None = wrong usage.
fn run_options<'a>(args: &[&'a str]) -> Option<(Option<&'a str>, Option<f64>, Option<&'a str>, Option<&'a str>, preview::Framing)> {
    let (mut out, mut dur, mut track, mut ref_name) = (None, None, None, None);
    let mut framing = preview::Framing::default();
    let mut it = args.iter();
    while let Some(&flag) = it.next() {
        let value = *it.next()?;
        match flag {
            "--out" => out = Some(value),
            "--dur" => {
                dur = Some(value.parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.)?)
            }
            "--track" => track = Some(value),
            "--ref" => ref_name = Some(value),
            "--background" => {
                framing.dark = match value {
                    "light" => false,
                    "dark" => true,
                    _ => return None,
                }
            }
            "--camera" => framing = preview::Framing { dark: framing.dark, ..parse_camera(value)? },
            _ => return None,
        }
    }
    Some((out, dur, track, ref_name, framing))
}

/// `<px,py,pz>:<ax,ay,az>[:fov]`: camera position, target and vertical fov (default 70). None = malformed.
/// A camera with no direction (target at its own position or on a vertical line) is also malformed.
fn parse_camera(value: &str) -> Option<preview::Framing> {
    fn parse_point(s: &str) -> Option<[f64; 3]> {
        let v = s.split(',').map(|x| x.parse::<f64>().ok().filter(|x| x.is_finite())).collect::<Option<Vec<f64>>>()?;
        <[f64; 3]>::try_from(v).ok()
    }
    let mut parts = value.split(':');
    let pos = parse_point(parts.next()?)?;
    let target = parse_point(parts.next()?)?;
    let mut framing = preview::Framing { pos, target, ..preview::Framing::default() };
    if let Some(fov) = parts.next() {
        framing.fov_y = fov.parse::<f64>().ok().filter(|f| *f > 0. && *f < 180.)?;
    }
    if parts.next().is_some() || (pos[0] == target[0] && pos[2] == target[2]) {
        return None;
    }
    Some(framing)
}

/// Reads and draws a `.glint` texture: saves one sheet per out in `<folder>/tex/` and puts `name.out`
/// in the map; `name` points to the first out. Each sheet also goes to `fingerprints` (the uniqueness
/// fingerprint). Ok(true) = some sheet has Error; Err(code) = ends `run` with that code (already printed).
fn texture_glint(
    path: &Path,
    name: &str,
    folder: &Path,
    map: &mut Map,
    fingerprints: &mut Vec<(String, fingerprint::Entry)>,
) -> Result<bool, i32> {
    let source = std::fs::read_to_string(path).map_err(|e| {
        println!("ERROR  {}  texture `{name}`: {e}", path.display());
        1
    })?;
    // Canonical path: the same file, seen from different folders, has the same origin.
    let origin = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()).display().to_string();
    let tex = texture::parse(&source).map_err(|errs| {
        for (line, msg) in errs {
            println!("ERROR  {}:{line}  {msg}", path.display());
        }
        1
    })?;
    let sheets = drawing::draw(&tex).map_err(|msg| {
        println!("ERROR  {}  {msg}", path.display());
        1
    })?;
    let mut error = false;
    for (k, (out, img)) in sheets.iter().enumerate() {
        let png = folder.join("tex").join(format!("{name}_{out}.png"));
        image::save_png(img, &png).map_err(|e| {
            eprintln!("glint: {e}");
            2
        })?;
        let label = png.display().to_string();
        let findings = validate::validate(img, tex.columns, tex.rows, tex.tinted(out));
        error |= print_findings(&label, &findings);
        let change = validate::shape_change(img, tex.columns, tex.rows);
        println!("sheet: {label} · shape change {change:.2}");
        fingerprints.push((fingerprint::texture_key(&format!("{name}.{out}")), fingerprint::from_texture(img, tex.columns, tex.rows, &origin)));
        map.insert(format!("{name}.{out}"), img.clone());
        if k == 0 {
            map.insert(name.to_string(), img.clone());
        }
    }
    Ok(error)
}

/// Only the frames of `idx`, in the given order.
fn sub(s: &preview::PreviewOutput, idx: &[usize]) -> preview::PreviewOutput {
    preview::PreviewOutput {
        frames: idx.iter().map(|&i| s.frames[i].clone()).collect(),
        times: idx.iter().map(|&i| s.times[i]).collect(),
        coverage: idx.iter().map(|&i| s.coverage[i]).collect(),
        live: idx.iter().map(|&i| s.live[i]).collect(),
        peak: 0,
        peak_mask: Vec::new(),
        base: s.base.clone(),
    }
}

/// `glint tex validate <file.png> --grid <c>x<r> [--no-tint]`: checks a ready sheet.
/// 0 = no Error, 1 = there is an Error, 2 = usage or unreadable PNG.
fn validate_png(args: &[&str]) -> i32 {
    let (file, grid, tinted) = match args {
        [f, "--grid", g] => (*f, *g, true),
        [f, "--grid", g, "--no-tint"] => (*f, *g, false),
        _ => {
            eprint!("{USAGE}");
            return 2;
        }
    };
    let Some((cols, rows)) = grid_of(grid) else {
        eprint!("{USAGE}");
        return 2;
    };
    let img = match image::open_png(Path::new(file)) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("glint: {e}");
            return 2;
        }
    };
    let findings = validate::validate(&img, cols, rows, tinted);
    let error = print_findings(file, &findings);
    let change = validate::shape_change(&img, cols, rows);
    println!("sheet: {file} · shape change {change:.2}");
    if error { 1 } else { 0 }
}

/// `glint tex import <out.png> --grid <c>x<r> (<frame.png>... | --black <black.png>... --white <white.png>...)`:
/// builds the sheet in row order and runs `glint tex validate` on it.
/// 0 = no Error, 1 = there is an Error in the sheet, 2 = wrong usage or unreadable PNG.
fn import_tex(args: &[&str]) -> i32 {
    let [out, "--grid", grid, rest @ ..] = args else {
        eprint!("{USAGE}");
        return 2;
    };
    let Some((cols, rows)) = grid_of(grid) else {
        eprint!("{USAGE}");
        return 2;
    };
    let (plain, blacks, whites): (&[&str], &[&str], &[&str]) = match rest {
        ["--black", rest @ ..] => match rest.iter().position(|a| *a == "--white") {
            Some(i) if i > 0 && i + 1 < rest.len() => (&[], &rest[..i], &rest[i + 1..]),
            _ => {
                eprint!("{USAGE}");
                return 2;
            }
        },
        [_, ..] if rest.iter().all(|a| !a.starts_with("--")) => (rest, &[], &[]),
        _ => {
            eprint!("{USAGE}");
            return 2;
        }
    };
    let frames = match assemble_frames(plain, blacks, whites) {
        Ok(q) => q,
        Err(e) => {
            eprintln!("glint: {e}");
            return 2;
        }
    };
    let n = cols as usize * rows as usize;
    if frames.len() > n {
        eprintln!("glint: {} frames do not fit in the grid {grid} ({n} cells)", frames.len());
        return 2;
    }
    if frames.len() < n {
        println!("WARNING  {} frames for {n} cells: the remaining {} stay empty", frames.len(), n - frames.len());
    }
    let (fw, fh) = (frames[0].w, frames[0].h);
    let mut sheet = image::new(cols * fw, rows * fh);
    for (k, q) in frames.iter().enumerate() {
        let (ox, oy) = ((k as u32 % cols) * fw, (k as u32 / cols) * fh);
        for y in 0..q.h {
            for x in 0..q.w {
                sheet.put(ox + x, oy + y, q.px(x, y));
            }
        }
    }
    if let Err(e) = image::save_png(&sheet, Path::new(*out)) {
        eprintln!("glint: {e}");
        return 2;
    }
    validate_png(&[*out, "--grid", *grid])
}

/// Reads the frames of a mode. Plain: all at the size of the first. Black/white: converts the pairs.
fn assemble_frames(plain: &[&str], blacks: &[&str], whites: &[&str]) -> Result<Vec<image::Image>, String> {
    if blacks.is_empty() {
        let frames = load(plain)?;
        let (fw, fh) = (frames[0].w, frames[0].h);
        return Ok(frames.iter().map(|q| image::resize(q, fw, fh)).collect());
    }
    if blacks.len() != whites.len() {
        return Err(format!("{} black frames and {} white: the lists must have the same number", blacks.len(), whites.len()));
    }
    let (black_imgs, white_imgs) = (load(blacks)?, load(whites)?);
    let (w, h) = (black_imgs[0].w, black_imgs[0].h);
    if let Some(q) = black_imgs.iter().chain(white_imgs.iter()).find(|q| (q.w, q.h) != (w, h)) {
        return Err(format!("frame of {}x{} next to {w}x{h}: black and white must have the same size", q.w, q.h));
    }
    Ok(black_imgs.iter().zip(&white_imgs).map(|(p, b)| image::from_black_white(p, b)).collect())
}

fn load(paths: &[&str]) -> Result<Vec<image::Image>, String> {
    paths.iter().map(|c| image::open_png(Path::new(c))).collect()
}

/// `glint assets link <file.glint> <texture[.layer]> <id>`: writes the id to `assets.txt` next to the .glint.
/// 0 = linked, 1 = texture not declared or .glint with error, 2 = usage, invalid id or unreadable file.
fn link_asset(args: &[&str]) -> i32 {
    let &[file, texture, id] = args else {
        eprint!("{USAGE}");
        return 2;
    };
    let source = match std::fs::read_to_string(file) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: could not read {file}: {e}");
            return 2;
        }
    };
    let effect = match format::parse(&source) {
        Ok(e) => e,
        Err(errs) => {
            for e in errs {
                println!("ERROR  {file}:{}  {}", e.line, e.msg);
            }
            return 1;
        }
    };
    let base = texture.split_once('.').map_or(texture, |(b, _)| b);
    if !effect.textures.iter().any(|t| t.name == base) {
        println!("ERROR  {file}  texture `{base}` not declared");
        return 1;
    }
    let folder = Path::new(file).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let normal = match assets::normalize_id(id) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("glint: {e}");
            return 2;
        }
    };
    if let Err(e) = assets::link(folder, texture, id) {
        eprintln!("glint: {e}");
        return 2;
    }
    println!("linked: {texture} = {normal}");
    0
}

/// `glint ref add|list|show`: video fingerprint of a reference.
/// 0 = ok, 1 = ffmpeg missing or failed, video without frames or bad range, 2 = usage or unreadable file.
fn ref_cmd(args: &[&str]) -> i32 {
    match args {
        ["add", name, video] => ref_add(name, video, None),
        ["add", name, video, "--range", r] => match range_of(r) {
            Some(range) => ref_add(name, video, Some(range)),
            None => {
                eprint!("{USAGE}");
                2
            }
        },
        ["list"] => ref_list(),
        ["show", name] => ref_show(name),
        _ => {
            eprint!("{USAGE}");
            2
        }
    }
}

/// `a-b` in seconds, with 0 <= a < b.
fn range_of(s: &str) -> Option<(f64, f64)> {
    let (a, b) = s.split_once('-')?;
    let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
    (a >= 0.0 && b > a).then_some((a, b))
}

/// The name becomes a file name in .glint/refs, so only letters, numbers, `-` and `_`.
fn ref_name_valid(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn ref_path(name: &str, suffix: &str) -> PathBuf {
    Path::new(".glint/refs").join(format!("{name}{suffix}"))
}

fn ref_add(name: &str, video: &str, range: Option<(f64, f64)>) -> i32 {
    if !ref_name_valid(name) {
        eprintln!("glint: invalid reference name `{name}`: use letters, numbers, `-` and `_`");
        return 2;
    }
    let frames = match decode(video, range) {
        Ok(q) => q,
        Err(e) => {
            eprintln!("glint: {e}");
            return 1;
        }
    };
    let (w, h) = (reference::W, reference::H);
    let mut measured = reference::measure(&frames, w, h, reference::FPS);
    if let Some((a, _)) = range {
        for q in &mut measured {
            q.t += a;
        }
    }
    let json = reference::generate_json(name, video, range, reference::FPS, &measured);
    let saved = std::fs::create_dir_all(".glint/refs")
        .and_then(|_| std::fs::write(ref_path(name, ".json"), json));
    if let Err(e) = saved {
        eprintln!("glint: could not write reference {name}: {e}");
        return 2;
    }
    let masks = reference::masks(&frames, w, h);
    let sheet = reference::sheet(&frames, &masks, w, h);
    if let Err(e) = image::save_png(&sheet, &ref_path(name, "_sheet.png")) {
        eprintln!("glint: {e}");
        return 2;
    }
    println!("{}", reference::summary(name, &measured));
    0
}

fn ref_list() -> i32 {
    let Ok(entries) = std::fs::read_dir(".glint/refs") else {
        return 0;
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "json" {
                return None;
            }
            Some(path.file_stem()?.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    for name in names {
        println!("{name}");
    }
    0
}

fn ref_show(name: &str) -> i32 {
    if !ref_name_valid(name) {
        eprintln!("glint: invalid reference name `{name}`");
        return 2;
    }
    let path = ref_path(name, ".json");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("glint: could not read {}: {e}", path.display());
            return 2;
        }
    };
    match reference::read_json(&text) {
        Ok((read_name, _fps, frames)) => {
            println!("{}", reference::summary(&read_name, &frames));
            0
        }
        Err(e) => {
            eprintln!("glint: {}: {e}", path.display());
            2
        }
    }
}

/// Asks the ffmpeg on PATH for the video's frames, 256x144 RGB. Glint does not decode video by itself.
fn decode(video: &str, range: Option<(f64, f64)>) -> Result<Vec<Vec<u8>>, String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error"]);
    if let Some((a, b)) = range {
        let (a, b) = (a.to_string(), b.to_string());
        cmd.args(["-ss", a.as_str(), "-to", b.as_str()]);
    }
    cmd.args(["-i", video, "-vf", reference::FILTER, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
    let output = cmd.output().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            "ffmpeg not found on PATH; Glint uses ffmpeg only to read reference video".to_string()
        }
        _ => format!("could not run ffmpeg: {e}"),
    })?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffmpeg failed to read {video}: {}", err.trim()));
    }
    let size = reference::W * reference::H * 3;
    if output.stdout.len() % size != 0 {
        return Err(format!("ffmpeg returned {} bytes, which are not whole frames", output.stdout.len()));
    }
    let frames: Vec<Vec<u8>> = output.stdout.chunks_exact(size).map(<[u8]>::to_vec).collect();
    if frames.is_empty() {
        return Err(format!("no frames in {video} (is the range inside the video?)"));
    }
    Ok(frames)
}

/// `glint export <effect.glint> --luau <out.luau>`: check, checks the id of each texture and writes the ModuleScript.
fn export_luau(file: &str, out: &str) -> i32 {
    save_export(file, out, "luau", |e, ids, path| export::generate(e, ids, path).map(String::into_bytes))
}

/// `glint export <effect.glint> --rbxmx <out.rbxmx>`: same checks as --luau, writes the XML model.
fn export_rbxmx(file: &str, out: &str) -> i32 {
    save_export(file, out, "rbxmx", export::generate_rbxmx)
}

/// `glint import <model.rbxmx> [-o <out.glint>]`: reads the .rbxmx from the export and writes the .glint.
/// Warnings go to stderr, so without `-o` stdout is just the .glint.
/// 0 = written (with or without warning), 1 = the .rbxmx does not read, has a name that is not an identifier, or the
/// .glint would come out with an Error from check (nothing is written), 2 = unreadable or unwritable file.
fn import_rbxmx(file: &str, out: Option<&str>) -> i32 {
    let f = match std::fs::File::open(file) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: could not read {file}: {e}");
            return 2;
        }
    };
    let dom = match rbx_xml::from_reader_default(f) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("glint: {file} is not a readable .rbxmx: {e}");
            return 1;
        }
    };
    let name = Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or("effect");
    let (text, warnings) = match import::glint(&dom, name) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("glint: {file} refused: {e}");
            return 1;
        }
    };
    for warning in &warnings {
        eprintln!("warning: {warning}");
    }
    match out {
        None => {
            print!("{text}");
            0
        }
        Some(s) => {
            if let Err(e) = std::fs::write(s, text) {
                eprintln!("glint: could not write {s}: {e}");
                return 2;
            }
            println!("imported: {s}");
            0
        }
    }
}

/// Check, texture id, generate and write. `label` goes in the success output.
/// 0 = written, 1 = error in the .glint or texture without id, 2 = unreadable or unwritable file.
fn save_export(
    file: &str,
    out: &str,
    label: &str,
    generate: fn(&format::Effect, &HashMap<String, String>, &str) -> Result<Vec<u8>, Vec<(usize, String)>>,
) -> i32 {
    let source = match std::fs::read_to_string(file) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: could not read {file}: {e}");
            return 2;
        }
    };
    let msgs = check::check(&source);
    if !msgs.is_empty() {
        print!("{}", check::format(file, &msgs));
    }
    if msgs.iter().any(|m| m.level == check::Level::Error) {
        return 1;
    }
    // Without a check Error, the format reads: check already returns syntax errors as Error.
    let Ok(effect) = format::parse(&source) else {
        return 1;
    };
    let folder = Path::new(file).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let ids = assets::read(folder);
    let bytes = match generate(&effect, &ids, file) {
        Ok(t) => t,
        Err(errs) => {
            for (line, msg) in errs {
                println!("ERROR  {file}:{line}  {msg}");
            }
            return 1;
        }
    };
    if let Err(e) = std::fs::write(out, bytes) {
        eprintln!("glint: could not write {out}: {e}");
        return 2;
    }
    println!("{label}: {out}");
    0
}

/// `<c>x<r>` with c and r greater than 0.
fn grid_of(s: &str) -> Option<(u32, u32)> {
    let (cols, rows) = s.split_once('x')?;
    let (cols, rows) = (cols.parse::<u32>().ok()?, rows.parse::<u32>().ok()?);
    (cols > 0 && rows > 0).then_some((cols, rows))
}

/// Prints the findings of a sheet. Returns true if any is an Error.
fn print_findings(png: &str, findings: &[validate::Finding]) -> bool {
    let mut error = false;
    for a in findings {
        let tag = match a.severity {
            validate::Severity::Error => {
                error = true;
                "ERROR"
            }
            validate::Severity::Warning => "WARNING",
        };
        // validate.rs already writes "frame N ..." (N = index + 1) in the margin findings; for those,
        // it does not repeat the prefix. The others (e.g. "first frame empty") get "frame N: ".
        let text = match a.frame {
            Some(q) if !a.text.starts_with("frame ") => format!("frame {}: {}", q + 1, a.text),
            _ => a.text.clone(),
        };
        println!("{tag:<5} {png}  {text}");
        println!("      source: {}", a.source);
    }
    error
}

fn header() -> String {
    format!("source: {}; limits: docs create.roblox.com (2026-12-07)\n", schema::version())
}

fn spec_particle() -> String {
    let mut s = header();
    for class in ["Attachment", "ParticleEmitter"] {
        s.push_str(&format!("\n{class}\n"));
        for (name, prop) in schema::props(class) {
            s.push_str(&format!("{name}: {}", syntax(&prop.ty)));
            if let Some(l) = schema::limit(class, &name) {
                s.push_str(&format!(" [{}..{}]", fmt_opt(l.min), fmt_opt(l.max)));
            }
            s.push('\n');
        }
    }
    s
}

fn fmt_opt(v: Option<f64>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

fn syntax(ty: &Type) -> String {
    match ty {
        Type::Number => "number".into(),
        Type::Integer => "integer".into(),
        Type::Bool => "true|false".into(),
        Type::Text => "\"text\"".into(),
        Type::Content => "rbxassetid://id".into(),
        Type::Color3 => "#RRGGBB".into(),
        Type::Vector3 => "(x, y, z)".into(),
        Type::Vector2 => "(x, y)".into(),
        Type::NumberRange => "a..b".into(),
        Type::NumberSequence => "[t:v~e, ...]".into(),
        Type::ColorSequence => "[t:#RRGGBB, ...]".into(),
        Type::Enum(n) => schema::enum_items(n).join("|"),
        Type::Other(n) => format!("({n}, not accepted)"),
    }
}

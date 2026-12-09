use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::schema::{self, Type};
use crate::{check, drawing, format, image, texture, validate};

const FILE: &str = "assets.txt";
const DEFAULT_API: &str = "https://apis.roblox.com";

/// Only `NotFound` becomes `None` (missing file). Any other error, including non-UTF-8, becomes Err.
fn read_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("could not read {}: {e}", path.display())),
    }
}

/// Reads `assets.txt` in the folder. Missing file = empty map.
/// The requested signature does not allow an error to propagate: a read error (e.g. non-UTF-8) becomes a warning on stderr
/// and an empty map. `link` does not use this function and refuses those cases before writing.
pub fn read(folder: &Path) -> HashMap<String, String> {
    match read_text(&folder.join(FILE)) {
        Ok(Some(text)) => text.lines().filter_map(pair).collect(),
        Ok(None) => HashMap::new(),
        Err(e) => {
            eprintln!("glint: warning: {e}");
            HashMap::new()
        }
    }
}

/// Links `key` (`texture` or `texture.layer`) to the id: replaces the line if it exists, otherwise appends it.
/// Keeps each line's separator (CRLF stays CRLF); the lines that do not change stay byte for byte equal.
pub fn link(folder: &Path, key: &str, id: &str) -> Result<(), String> {
    validate_key(key)?;
    let id = normalize_id(id)?;
    let path = folder.join(FILE);
    let text = read_text(&path)?.unwrap_or_default();
    let new_line = format!("{key} = {id}");
    let sep = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut output = String::new();
    let mut found = false;
    for piece in text.split_inclusive('\n') {
        let (content, end) = match piece.strip_suffix("\r\n") {
            Some(c) => (c, "\r\n"),
            None => match piece.strip_suffix('\n') {
                Some(c) => (c, "\n"),
                None => (piece, ""),
            },
        };
        if matches!(pair(content), Some((k, _)) if k == key) {
            found = true;
            output.push_str(&new_line);
            output.push_str(end);
        } else {
            output.push_str(piece);
        }
    }
    if !found {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str(sep);
        }
        output.push_str(&new_line);
        output.push_str(sep);
    }
    std::fs::write(&path, output).map_err(|e| format!("could not write {}: {e}", path.display()))
}

/// Accepts `123` or `rbxassetid://123` and returns `rbxassetid://123`. Digits only.
pub fn normalize_id(id: &str) -> Result<String, String> {
    let clean = id.trim();
    let digits = clean.strip_prefix("rbxassetid://").unwrap_or(clean);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid id `{id}`: use digits or rbxassetid://<digits>"));
    }
    Ok(format!("rbxassetid://{digits}"))
}

/// Id of the exact key (`cut` or `cut.glow`). No fallback to the base name: `cut.smoke` without an id
/// must not fall back to the id of `cut`, or the layer would come out with the wrong sheet and no warning.
pub fn id_of(map: &HashMap<String, String>, key: &str) -> Option<String> {
    map.get(key).cloned()
}

/// `Texture` (or another Content prop) that points to a declared texture: `name` or `name.layer`, with at most
/// one dot. Paths, rbxassetid and quoted text do not pass. Whoever resolves the id is `id_of`.
pub fn is_texture(effect: &format::Effect, value: &str) -> bool {
    let t = value.trim();
    t.matches('.').count() <= 1 && effect.textures.iter().any(|d| d.name == key_name(t))
}

/// Part before the dot: the texture name of `name` or `name.layer`.
fn key_name(key: &str) -> &str {
    key.split_once('.').map_or(key, |(n, _)| n)
}

/// Mesh names that MeshPart `Mesh` props use, without repeats, in the order they appear.
fn used_meshes(effect: &format::Effect) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    for o in effect.objects.iter().filter(|o| o.class_name == "MeshPart") {
        for p in o.props.iter().filter(|p| p.name == "Mesh") {
            let n = p.value.trim();
            if effect.meshes.iter().any(|m| m.name == n) && !names.contains(&n) {
                names.push(n);
            }
        }
    }
    names
}

/// Largest .glb that Open Cloud accepts for a Model (20 MB, create.roblox.com/docs/cloud/guides/usage-assets).
const MAX_MODEL_BYTES: usize = 20_000_000;

/// Refuses a .glb over the Model limit, with the source of the limit in the message.
fn check_model_size(len: usize) -> Result<(), String> {
    if len > MAX_MODEL_BYTES {
        return Err(format!(
            "the .glb is {len} bytes, over the 20 MB limit for a Model (create.roblox.com/docs/cloud/guides/usage-assets)"
        ));
    }
    Ok(())
}

/// A mesh name is a file name and a key: the same rule as a key, and no dot (a dot would read as a layer).
fn validate_mesh_name(name: &str) -> Result<(), String> {
    if name.contains('.') {
        return Err(format!("invalid mesh name `{name}`: use only letters, digits and _"));
    }
    validate_key(name)
}

/// The .glb of a declared mesh: its shape with the parameters it was declared with.
fn mesh_glb(m: &format::MeshDecl) -> Result<Vec<u8>, String> {
    crate::mesh::to_glb(&crate::mesh::shape(&m.shape, &m.params)?)
}

/// Texture keys that the effect uses in Content props (layers and variants; the variant already carries the props of
/// the base), without repeats, in the order they appear.
fn used_keys(effect: &format::Effect) -> Vec<&str> {
    let mut keys: Vec<&str> = Vec::new();
    for o in &effect.objects {
        for p in &o.props {
            let content = schema::prop(&o.class_name, &p.name).is_some_and(|x| x.ty == Type::Content);
            let k = p.value.trim();
            if content && is_texture(effect, k) && !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    keys
}

/// `name` or `name.layer`; each part only letters, digits and `_`, with no space, `=` or line break.
fn validate_key(key: &str) -> Result<(), String> {
    let (name, layer) = match key.split_once('.') {
        Some((n, c)) => (n, Some(c)),
        None => (key, None),
    };
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    if !ok(name) || layer.is_some_and(|c| !ok(c)) {
        return Err(format!("invalid key `{key}`: use name or name.layer, only letters, digits and _"));
    }
    Ok(())
}

/// `key = value` line. Empty lines, `#` comments and lines without `=` return None.
fn pair(line: &str) -> Option<(String, String)> {
    let l = line.trim();
    if l.is_empty() || l.starts_with('#') {
        return None;
    }
    let (key, value) = l.split_once('=')?;
    Some((key.trim().to_string(), value.trim().to_string()))
}

/// `glint assets upload <effect.glint> [--only <texture or mesh>] [--dry-run]`.
/// Each sheet goes through the validation of `glint tex` first; a sheet with an Error is not uploaded (the rest goes on).
/// Each used mesh becomes a .glb (Model); a .glb over 20 MB is refused before it is sent.
/// 0 = uploaded everything (or --dry-run), 1 = a texture or mesh that is not uploaded (not .glint, no sheet, sheet with an
/// Error, mesh over 20 MB, mesh that fails to build), key or creator missing, send or operation failed, 2 = usage or unreadable file.
pub fn upload(args: &[&str]) -> i32 {
    let Some((file, only, dry_run)) = upload_options(args) else {
        eprint!("{}", crate::USAGE);
        return 2;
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
        Err(errors) => {
            for e in errors {
                println!("ERROR  {file}:{}  {}", e.line, e.msg);
            }
            return 1;
        }
    };
    let used = used_keys(&effect);
    let used_mesh = used_meshes(&effect);
    if let Some(t) = only {
        if !effect.textures.iter().any(|d| d.name == t) && !effect.meshes.iter().any(|m| m.name == t) {
            println!("ERROR  {file}  `{t}` not declared as a texture or mesh");
            return 1;
        }
        if !used.iter().any(|k| key_name(k) == t) && !used_mesh.contains(&t) {
            println!("ERROR  {file}  `{t}` is not used by any object");
            return 1;
        }
    }
    let (api_key, creator) = match credentials() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("glint: {e}");
            return 1;
        }
    };
    let account = Account {
        base: std::env::var("GLINT_API_BASE")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| DEFAULT_API.to_string())
            .trim_end_matches('/')
            .to_string(),
        api_key,
        creator,
    };
    let folder = Path::new(file).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let tex_dir = Path::new(".glint").join("tex");
    let mesh_dir = Path::new(".glint").join("meshes");
    for dir in [&tex_dir, &mesh_dir] {
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("glint: could not create {}: {e}", dir.display());
            return 2;
        }
    }

    // Decision: a requested texture that does not upload counts as an error (exit 1); the others go on.
    // Only what the effect uses uploads: each key (`name` or `name.layer`) becomes a sheet and a send.
    let mut error = false;
    for d in &effect.textures {
        if only.is_some_and(|s| s != d.name) {
            continue;
        }
        let keys: Vec<&str> = used.iter().copied().filter(|k| key_name(k) == d.name).collect();
        if keys.is_empty() {
            continue;
        }
        if !d.path.ends_with(".glint") {
            println!("NOT UPLOADED  {}: only .glint textures generate a sheet to upload", d.name);
            error = true;
            continue;
        }
        let path = folder.join(&d.path);
        let tex_source = match std::fs::read_to_string(&path) {
            Ok(f) => f,
            Err(e) => {
                println!("ERROR  {}  texture `{}`: {e}", path.display(), d.name);
                error = true;
                continue;
            }
        };
        let tex = match texture::parse(&tex_source) {
            Ok(t) => t,
            Err(errs) => {
                for (line, msg) in errs {
                    println!("ERROR  {}:{line}  {msg}", path.display());
                }
                error = true;
                continue;
            }
        };
        let sheets = match drawing::draw(&tex) {
            Ok(f) => f,
            Err(msg) => {
                println!("ERROR  {}  {msg}", path.display());
                error = true;
                continue;
            }
        };
        // Same names and validation as `glint tex`: all sheets are generated and checked. A sheet with an
        // Error blocks the whole texture.
        let mut has_error = false;
        let mut pngs: Vec<(String, PathBuf)> = Vec::new();
        for (out, img) in &sheets {
            let png = tex_dir.join(format!("{}_{out}.png", tex.name));
            if let Err(e) = image::save_png(img, &png) {
                eprintln!("glint: {e}");
                return 2;
            }
            let label = png.display().to_string();
            has_error |= crate::print_findings(&label, &validate::validate(img, tex.columns, tex.rows, tex.tinted(out)));
            pngs.push((out.clone(), png));
        }
        // The `name` layer with no dot is the first out.
        let Some(first) = pngs.first().map(|(o, _)| o.as_str()) else {
            println!("NOT UPLOADED  {}: the texture has no sheet", d.name);
            error = true;
            continue;
        };
        if has_error {
            println!("NOT UPLOADED  {}: the sheet has an Error (see above)", d.name);
            error = true;
            continue;
        }
        for layer_key in keys {
            let layer = layer_key.split_once('.').map_or(first, |(_, c)| c);
            let Some((_, png)) = pngs.iter().find(|(o, _)| o.as_str() == layer) else {
                println!("NOT UPLOADED  {layer_key}: texture `{}` has no layer `{layer}`", d.name);
                error = true;
                continue;
            };
            let display = format!("{}_{}_{layer}", effect.name, d.name);
            if dry_run {
                println!("would upload: {} as `{display}` (key {layer_key})", png.display());
                continue;
            }
            match send(&account, &display, png, "Image", "image/png") {
                Ok((id, state)) => {
                    if let Err(e) = link(folder, layer_key, &id) {
                        eprintln!("glint: {e}");
                        return 1;
                    }
                    println!("{layer_key}: rbxassetid://{id} (moderation: {state})");
                }
                Err(e) => {
                    eprintln!("glint: {e}");
                    return 1;
                }
            }
        }
    }

    // Meshes: the .glb is a Model; its id goes to assets.txt under the mesh name (no `.layer` keys).
    for m in &effect.meshes {
        if only.is_some_and(|s| s != m.name) || !used_mesh.contains(&m.name.as_str()) {
            continue;
        }
        // The name becomes a file name and a key: validated before any path is built or file is written.
        if let Err(msg) = validate_mesh_name(&m.name) {
            println!("ERROR  {file}:{}  mesh `{}`: {msg}", m.line, m.name);
            error = true;
            continue;
        }
        let glb = match mesh_glb(m) {
            Ok(b) => b,
            Err(msg) => {
                println!("ERROR  {file}:{}  mesh `{}`: {msg}", m.line, m.name);
                error = true;
                continue;
            }
        };
        if let Err(msg) = check_model_size(glb.len()) {
            println!("NOT UPLOADED  {}: {msg}", m.name);
            error = true;
            continue;
        }
        let path = mesh_dir.join(format!("{}.glb", m.name));
        if let Err(e) = std::fs::write(&path, &glb) {
            eprintln!("glint: could not write {}: {e}", path.display());
            return 2;
        }
        let display = format!("{}_{}", effect.name, m.name);
        if dry_run {
            println!("would upload: {} (mesh) as `{display}` (key {})", m.name, m.name);
            continue;
        }
        match send(&account, &display, &path, "Model", "model/gltf-binary") {
            Ok((id, state)) => {
                if let Err(e) = link(folder, &m.name, &id) {
                    eprintln!("glint: {e}");
                    return 1;
                }
                println!("{}: rbxassetid://{id} (moderation: {state})", m.name);
            }
            Err(e) => {
                eprintln!("glint: {e}");
                return 1;
            }
        }
    }
    if error { 1 } else { 0 }
}

/// `<effect.glint> [--only <texture>] [--dry-run]`, in any order after the file. None = wrong usage.
fn upload_options<'a>(args: &[&'a str]) -> Option<(&'a str, Option<&'a str>, bool)> {
    let (&file, rest) = args.split_first()?;
    let (mut only, mut dry_run) = (None, false);
    let mut it = rest.iter();
    while let Some(&flag) = it.next() {
        match flag {
            "--only" => only = Some(*it.next()?),
            "--dry-run" => dry_run = true,
            _ => return None,
        }
    }
    Some((file, only, dry_run))
}

/// Key and creator: environment variable first, then the `.env` in the current directory.
/// The error only says the name of what is missing; never the value.
fn credentials() -> Result<(String, String), String> {
    let from_env = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let (mut c, mut u) = (from_env("ROBLOX_API_KEY"), from_env("ROBLOX_CREATOR_ID"));
    // The .env is only read if a variable is missing: an unreadable .env does not get in the way of whoever already has both in the environment.
    if c.is_none() || u.is_none() {
        let file_text = read_text(Path::new(".env"))?.unwrap_or_default();
        let from_file = |n: &str| {
            file_text.lines().filter_map(pair).find(|(k, _)| k == n).map(|(_, v)| v).filter(|v| !v.is_empty())
        };
        c = c.or_else(|| from_file("ROBLOX_API_KEY"));
        u = u.or_else(|| from_file("ROBLOX_CREATOR_ID"));
    }
    match (c, u) {
        (Some(c), Some(u)) => Ok((c, u)),
        (c, u) => {
            let mut missing = Vec::new();
            if c.is_none() {
                missing.push("ROBLOX_API_KEY");
            }
            if u.is_none() {
                missing.push("ROBLOX_CREATOR_ID");
            }
            Err(format!("missing from the environment or .env: {}", missing.join(", ")))
        }
    }
}

struct Account {
    base: String,
    api_key: String,
    creator: String,
}

/// Creates the asset (multipart POST) and waits for the operation (1 s between checks, up to 30). Returns (id, moderation).
/// `asset_type` and `mime` are `Image` and `image/png` for a texture, `Model` and `model/gltf-binary` for a mesh.
fn send(account: &Account, display: &str, file: &Path, asset_type: &str, mime: &str) -> Result<(String, String), String> {
    let request = serde_json::json!({
        "assetType": asset_type,
        "displayName": display,
        "description": "Glint",
        "creationContext": {"creator": {"userId": account.creator}}
    })
    .to_string();
    let url = format!("{}/assets/v1/assets", account.base);
    let file = format!("fileContent=@{};type={mime}", file.display());
    let body = curl(account, &["-X", "POST", &url, "--form-string", &format!("request={request}"), "-F", &file])?;
    let v: Value = serde_json::from_str(&body).map_err(|_| no_id(&body))?;
    let op_id = v["path"]
        .as_str()
        .and_then(|p| p.strip_prefix("operations/"))
        .filter(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .ok_or_else(|| no_id(&body))?;
    let op_url = format!("{}/assets/v1/operations/{op_id}", account.base);
    for _ in 0..30 {
        std::thread::sleep(Duration::from_secs(1));
        let body = curl(account, &[&op_url])?;
        let v: Value = serde_json::from_str(&body).map_err(|_| no_id(&body))?;
        if v["done"].as_bool() == Some(true) {
            let id = v["response"]["assetId"].as_str().ok_or_else(|| no_id(&body))?;
            let state = v["response"]["moderationResult"]["moderationState"].as_str().unwrap_or("unknown");
            return Ok((id.to_string(), state.to_string()));
        }
    }
    Err(format!("operation {op_id} did not finish in 30 s"))
}

/// Runs the system `curl`, without a shell. The key goes in the header; output and errors come out without it.
fn curl(account: &Account, extra: &[&str]) -> Result<String, String> {
    let output = Command::new("curl")
        .args(["-sS", "-H"])
        .arg(format!("x-api-key:{}", account.api_key))
        .args(extra)
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "curl not found in PATH".to_string(),
            _ => format!("could not run curl: {e}"),
        })?;
    let clean = |b: &[u8]| String::from_utf8_lossy(b).replace(&account.api_key, "<hidden>");
    if !output.status.success() {
        return Err(format!("curl failed: {}", clean(&output.stderr).trim()));
    }
    Ok(clean(&output.stdout))
}

fn no_id(body: &str) -> String {
    format!("response without path/assetId: {body}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("glint-assets-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn map_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn read_without_file_is_empty() {
        let dir = folder("read-empty");
        assert!(read(&dir).is_empty());
    }

    #[test]
    fn link_creates_replaces_and_keeps() {
        let dir = folder("link");
        link(&dir, "cut", "111").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), "cut = rbxassetid://111\n");

        std::fs::write(
            dir.join(FILE),
            "# my ids\n\nwind = rbxassetid://5\ncut.glow = rbxassetid://9\n",
        )
        .unwrap();
        link(&dir, "cut.glow", "rbxassetid://222").unwrap();
        link(&dir, "fire", "333").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(FILE)).unwrap(),
            "# my ids\n\nwind = rbxassetid://5\ncut.glow = rbxassetid://222\nfire = rbxassetid://333\n"
        );

        let m = read(&dir);
        assert_eq!(m.get("wind").map(String::as_str), Some("rbxassetid://5"));
        assert_eq!(m.get("cut.glow").map(String::as_str), Some("rbxassetid://222"));
        assert_eq!(m.len(), 3);
    }

    #[test]
    fn link_invalid_id_errors_and_does_not_write() {
        let dir = folder("link-invalid");
        assert!(link(&dir, "cut", "abc").is_err());
        assert!(link(&dir, "cut", "rbxassetid://").is_err());
        assert!(link(&dir, "cut", "12 3").is_err());
        assert!(!dir.join(FILE).exists());
    }

    #[test]
    fn link_invalid_key_errors_and_does_not_write() {
        let dir = folder("link-key");
        for key in ["cut.a=b", "cut.x\ny", "cut.x y", "cut.", ".glow", "a.b.c", "", "cut=1"] {
            assert!(link(&dir, key, "123").is_err(), "accepted `{key:?}`");
        }
        assert!(!dir.join(FILE).exists());
        assert!(link(&dir, "cut_2.glow_weak", "123").is_ok());
    }

    #[test]
    fn normalizes_id() {
        assert_eq!(normalize_id("123").unwrap(), "rbxassetid://123");
        assert_eq!(normalize_id("rbxassetid://123").unwrap(), "rbxassetid://123");
        assert!(normalize_id("rbxassetid://12x").is_err());
    }

    #[test]
    fn id_exact_key_only() {
        let m = map_of(&[("cut.glow", "rbxassetid://1"), ("cut", "rbxassetid://2"), ("wind", "rbxassetid://3")]);
        assert_eq!(id_of(&m, "cut.glow").as_deref(), Some("rbxassetid://1"));
        assert_eq!(id_of(&m, "cut").as_deref(), Some("rbxassetid://2"));
        assert_eq!(id_of(&m, "wind").as_deref(), Some("rbxassetid://3"));
        // layer without id does not fall back to the base name
        assert_eq!(id_of(&m, "cut.smoke"), None);
        assert_eq!(id_of(&m, "fire"), None);
        assert_eq!(id_of(&m, "fire.light"), None);
    }

    #[test]
    fn link_non_utf8_errors_and_keeps_file() {
        let dir = folder("link-latin1");
        let original: &[u8] = b"# ids \xe7\xe3\ncut.glow = rbxassetid://9\nwind = rbxassetid://5\n";
        std::fs::write(dir.join(FILE), original).unwrap();
        assert!(link(&dir, "cut.glow", "123").is_err());
        assert_eq!(std::fs::read(dir.join(FILE)).unwrap(), original);
    }

    #[test]
    fn read_non_utf8_returns_empty_without_panic() {
        let dir = folder("read-latin1");
        std::fs::write(dir.join(FILE), b"wind = rbxassetid://5\xe7\n").unwrap();
        assert!(read(&dir).is_empty());
    }

    #[test]
    fn link_keeps_crlf() {
        let dir = folder("link-crlf");
        std::fs::write(dir.join(FILE), "# x\r\nwind = rbxassetid://5\r\n").unwrap();
        link(&dir, "fire", "1").unwrap();
        link(&dir, "wind", "7").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(FILE)).unwrap(),
            "# x\r\nwind = rbxassetid://7\r\nfire = rbxassetid://1\r\n"
        );
    }

    #[test]
    fn link_without_final_break_adds_one() {
        let dir = folder("link-no-end");
        std::fs::write(dir.join(FILE), "wind = rbxassetid://5").unwrap();
        link(&dir, "fire", "1").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(FILE)).unwrap(),
            "wind = rbxassetid://5\nfire = rbxassetid://1\n"
        );
    }

    #[test]
    fn model_size_limit_is_20_mb_with_source() {
        assert!(check_model_size(MAX_MODEL_BYTES).is_ok());
        let err = check_model_size(MAX_MODEL_BYTES + 1).unwrap_err();
        assert!(err.contains("20 MB") && err.contains("usage-assets"), "{err}");
    }

    #[test]
    fn mesh_name_rule_is_key_rule_without_dot() {
        assert!(validate_mesh_name("wave_2").is_ok());
        for bad in ["", "a.b", "../x", "..\\x", "a/b", "a b"] {
            assert!(validate_mesh_name(bad).is_err(), "{bad} should be refused");
        }
    }
}

//! Creation module: reads the data folder `creation/` and writes only `.glint/config`
//! (`glint config creation on|off`).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const DISABLED: &str = "Creation disabled or not found (creation/ folder or GLINT_CREATION)";
const DISABLED_CONFIG: &str = "Creation disabled (glint config creation on to enable)";
const CONFIG: &str = ".glint/config";

/// Is Creation enabled? Without `.glint/config` (or without the line `creation = off`), it is on.
/// A config that exists but can't be read (permission, directory, invalid UTF-8) warns on stderr and counts as on.
pub fn enabled() -> bool {
    let text = match fs::read_to_string(CONFIG) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => return true,
        Err(e) => {
            eprintln!("glint: could not read {CONFIG} ({e}); Creation enabled");
            return true;
        }
    };
    !text.lines().any(|l| l.split_once('=').is_some_and(|(k, v)| k.trim() == "creation" && v.trim() == "off"))
}

/// `glint config` (shows the state) and `glint config creation on|off` (writes `.glint/config`).
/// 0 = ok, 1 = error writing, 2 = usage.
pub fn config(args: &[&str]) -> i32 {
    match args {
        [] => {
            println!("creation = {}", if enabled() { "on" } else { "off" });
            0
        }
        ["creation", value @ ("on" | "off")] => {
            let save = fs::create_dir_all(".glint").and_then(|()| fs::write(CONFIG, format!("creation = {value}\n")));
            if let Err(e) = save {
                eprintln!("glint: could not write {CONFIG}: {e}");
                return 1;
            }
            println!("creation = {value}");
            0
        }
        _ => {
            eprint!("{}", super::USAGE);
            2
        }
    }
}

/// Creation folder: GLINT_CREATION, if set; otherwise `creation` relative to the current directory.
fn folder() -> Option<PathBuf> {
    let p = std::env::var_os("GLINT_CREATION").map_or_else(|| PathBuf::from("creation"), PathBuf::from);
    p.is_dir().then_some(p)
}

/// Runs `f` in the Creation folder. 0 = ok, 1 = folder missing or name not found.
/// With Creation disabled in the config, it only warns and exits 0.
fn with_folder(f: impl FnOnce(&Path) -> Result<String, String>) -> i32 {
    if !enabled() {
        println!("{DISABLED_CONFIG}");
        return 0;
    }
    let Some(dir) = folder() else {
        eprintln!("{DISABLED}");
        return 1;
    };
    match f(&dir) {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err(msg) => {
            eprintln!("glint: {msg}");
            1
        }
    }
}

/// `glint create recipe|principle|style ...`. 0 = ok, 1 = folder missing or name not found, 2 = usage.
/// With Creation disabled, warns and exits 0, even with invalid arguments.
pub fn execute(args: &[&str]) -> i32 {
    if !enabled() {
        println!("{DISABLED_CONFIG}");
        return 0;
    }
    match args {
        ["recipe", kind] => with_folder(|d| recipe(d, kind, None)),
        ["recipe", kind, "--style", style] => with_folder(|d| recipe(d, kind, Some(style))),
        ["principle", id] => with_folder(|d| find(d, "principles", id)),
        ["style", name] => with_folder(|d| find(d, "styles", name)),
        _ => {
            eprint!("{}", super::USAGE);
            2
        }
    }
}

/// `glint spec --topic creation`: workflow.md and the id lists.
pub fn spec() -> i32 {
    with_folder(spec_creation)
}

/// Content of `<sub>/<name>.md`. Name not found: error listing the available names in `<sub>/`.
fn find(dir: &Path, sub: &str, name: &str) -> Result<String, String> {
    let folder = dir.join(sub);
    let file = folder.join(format!("{name}.md"));
    if name.contains(['/', '\\']) || !file.is_file() {
        let available = list(&names(&folder, "md"));
        return Err(format!("`{name}` does not exist in {sub}/. Available: {available}"));
    }
    read(&file)
}

/// `recipes/<kind>.md`; with a style, then `recipes/<kind>_<style>.glint` as a starter.
fn recipe(dir: &Path, kind: &str, style: Option<&str>) -> Result<String, String> {
    let mut out = with_newline(find(dir, "recipes", kind)?);
    let Some(style) = style else {
        return Ok(out);
    };
    let recipes = dir.join("recipes");
    let name = format!("{kind}_{style}");
    let file = recipes.join(format!("{name}.glint"));
    if style.contains(['/', '\\']) || !file.is_file() {
        let prefix = format!("{kind}_");
        let styles: Vec<String> = names(&recipes, "glint")
            .iter()
            .filter_map(|n| n.strip_prefix(prefix.as_str()))
            .map(str::to_string)
            .collect();
        return Err(format!(
            "recipe `{kind}` has no style `{style}`. Available styles: {}",
            list(&styles)
        ));
    }
    out.push_str(&format!("--- starter: recipes/{name}.glint\n"));
    out.push_str(&with_newline(read(&file)?));
    Ok(out)
}

fn spec_creation(dir: &Path) -> Result<String, String> {
    let mut out = with_newline(read(&dir.join("workflow.md"))?);
    out.push_str(&format!("principles: {}\n", list(&names(&dir.join("principles"), "md"))));
    out.push_str(&format!("styles: {}\n", list(&names(&dir.join("styles"), "md"))));
    out.push_str(&format!("recipes: {}\n", list(&names(&dir.join("recipes"), "md"))));
    Ok(out)
}

/// Names without extension of the `.ext` files in `folder`, sorted. Unreadable folder = empty.
fn names(folder: &Path, ext: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some(ext) && p.is_file())
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    v.sort();
    v
}

fn list(v: &[String]) -> String {
    if v.is_empty() { "(none)".into() } else { v.join(", ") }
}

fn read(file: &Path) -> Result<String, String> {
    fs::read_to_string(file).map_err(|e| format!("could not read {}: {e}", file.display()))
}

fn with_newline(mut s: String) -> String {
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

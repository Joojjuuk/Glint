//! Reader for the texture language. Only reads: builds the AST, does not draw.

#[derive(Debug, Clone, PartialEq)]
pub enum Num {
    Fixed(f64),
    Ramp { from: f64, to: f64 },
    Life,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    N(Num),
    Word(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub name: String,
    pub args: Vec<(String, Arg)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub line: usize,
    pub name: String,
    pub form: Call,
    pub mods: Vec<Call>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Shape(String),
    Outline { shape: String, px: f64 },
    Blur { shape: String, px: f64, k: f64 },
    /// `add(a, b)`: sum of the alphas, capped at 1. Operands: shape or another add/max.
    Add(Box<Expr>, Box<Expr>),
    /// `max(a, b)`: maximum of the alphas. Operands: shape or another add/max.
    Max(Box<Expr>, Box<Expr>),
    /// `color(<expr>, #RRGGBB@pos, ...)`: the alpha of `expr` becomes a color through the ramp (2 to 8 stops,
    /// pos increasing in 0..1).
    Color { expr: Box<Expr>, ramp: Vec<(f64, [u8; 3])> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Out {
    pub line: usize,
    pub name: String,
    pub expr: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tex {
    pub name: String,
    pub size: u32,
    pub columns: u32,
    pub rows: u32,
    pub style: Option<String>,
    pub life: (f64, f64),
    pub shapes: Vec<Shape>,
    pub outs: Vec<Out>,
}

impl Tex {
    /// Whether the sheet of `out` gets the tint rule (white). A `color` sheet is colored on purpose.
    pub fn tinted(&self, out: &str) -> bool {
        self.outs.iter().find(|o| o.name == out).map_or(true, |o| !matches!(o.expr, Expr::Color { .. }))
    }
}

const FORMS: [&str; 8] = ["arc", "ring", "star", "spark", "circle", "rays", "blob", "brush"];
const MODS: [&str; 9] = ["rip", "holes", "sweep", "grow", "fade", "posterize", "mirror", "streaks", "erode"];

/// (line, message). Line 0 = error for the whole file.
type Errors = Vec<(usize, String)>;

pub fn parse(source: &str) -> Result<Tex, Errors> {
    let mut errors: Errors = Vec::new();
    let groups = group(source, &mut errors);
    if groups.is_empty() {
        errors.push((0, "header missing: the file is empty".into()));
    }

    let mut head: Option<Tex> = None;
    let mut life = (0.0, 1.0);
    let mut life_seen = false;
    let mut shapes: Vec<Shape> = Vec::new();
    // Names declared even when the line has an error: avoids cascading errors in the `out`s.
    let mut declared: Vec<String> = Vec::new();
    let mut outs: Vec<Out> = Vec::new();

    for (idx, (line, text)) in groups.iter().enumerate() {
        let line = *line;
        let (word, rest) = text
            .split_once(char::is_whitespace)
            .unwrap_or((text.as_str(), ""));
        if idx == 0 && word != "tex" {
            errors.push((line, "header missing: the first instruction is `tex <name> <size> grid <c>x<l>`".into()));
        }
        if word == "shape" {
            if let Some((name, _)) = rest.split_once('=') {
                declared.push(name.trim().to_string());
            }
        }
        let r = match word {
            "tex" if idx == 0 => header(rest).map(|t| head = Some(t)),
            "tex" => Err("`tex` can only be the first instruction".to_string()),
            "life" if life_seen => Err("`life` repeated".to_string()),
            "life" => {
                life_seen = true;
                interval(rest).map(|v| life = v)
            }
            "shape" => shape(line, rest).and_then(|s| {
                if shapes.iter().any(|x| x.name == s.name) {
                    Err(format!("shape `{}` repeated", s.name))
                } else {
                    shapes.push(s);
                    Ok(())
                }
            }),
            "out" => output(line, rest).map(|o| outs.push(o)),
            _ => Err(format!("unknown instruction `{word}`")),
        };
        if let Err(m) = r {
            errors.push((line, m));
        }
    }

    // Counts an `out` with a syntax error too: otherwise each error becomes an extra "no out".
    let has_out = groups.iter().any(|(_, t)| t.split_whitespace().next() == Some("out"));
    if !has_out {
        errors.push((0, "no `out`: the texture needs at least one layer".into()));
    }
    for o in &outs {
        for target in shapes_in_expr(&o.expr) {
            if !declared.contains(target) {
                errors.push((o.line, format!("shape `{target}` not declared")));
            }
        }
    }

    let tex = match head {
        Some(t) if errors.is_empty() => t,
        _ => {
            errors.sort_by_key(|e| e.0);
            return Err(errors);
        }
    };
    Ok(Tex { life, shapes, outs, ..tex })
}

/// Drops comments and blank lines; lines that start with `|` continue the previous shape.
fn group(source: &str, errors: &mut Errors) -> Vec<(usize, String)> {
    let mut groups: Vec<(usize, String)> = Vec::new();
    for (i, raw) in source.lines().enumerate() {
        let line = i + 1;
        let text = strip_comment(raw).trim();
        if text.is_empty() {
            continue;
        }
        match text.strip_prefix('|') {
            Some(rest) => match groups.last_mut() {
                Some((_, prev)) if prev.starts_with("shape ") => {
                    prev.push_str(" |");
                    prev.push_str(rest);
                }
                _ => errors.push((line, "line starts with `|` but does not follow a shape".into())),
            },
            None => groups.push((line, text.to_string())),
        }
    }
    groups
}

/// `#` followed by a space or the end of the line starts a comment.
fn strip_comment(line: &str) -> &str {
    let cut = line.char_indices().find(|&(i, c)| {
        c == '#' && line[i + 1..].chars().next().map_or(true, char::is_whitespace)
    });
    match cut {
        Some((i, _)) => &line[..i],
        None => line,
    }
}

fn header(rest: &str) -> Result<Tex, String> {
    const FORM: &str = "malformed header: use `tex <name> <size> grid <c>x<l> [style <style>]`";
    let t: Vec<&str> = rest.split_whitespace().collect();
    if !(t.len() == 4 || t.len() == 6) || t[2] != "grid" || (t.len() == 6 && t[4] != "style") {
        return Err(FORM.into());
    }
    if !ident(t[0]) {
        return Err(format!("invalid header: invalid texture name `{}`", t[0]));
    }
    let size: u32 = t[1].parse().map_err(|_| FORM)?;
    if size == 0 {
        return Err("invalid header: size must be greater than 0".into());
    }
    let grid = t[3]
        .split_once('x')
        .and_then(|(c, l)| Some((c.parse::<u32>().ok()?, l.parse::<u32>().ok()?)));
    let (columns, rows) = grid.filter(|&(c, l)| c > 0 && l > 0).ok_or(FORM)?;
    if size % columns != 0 || size % rows != 0 {
        return Err(format!("size {size} is not divisible by grid {columns}x{rows}"));
    }
    Ok(Tex {
        name: t[0].to_string(),
        size,
        columns,
        rows,
        style: t.get(5).map(|s| s.to_string()),
        life: (0.0, 1.0),
        shapes: Vec::new(),
        outs: Vec::new(),
    })
}

fn interval(s: &str) -> Result<(f64, f64), String> {
    let (a, b) = s
        .trim()
        .split_once("..")
        .ok_or_else(|| format!("invalid life range: `{s}` (use a..b)"))?;
    let v = (measure(a)?, measure(b)?);
    if !(0.0 <= v.0 && v.0 <= v.1 && v.1 <= 1.0) {
        return Err(format!("invalid life: `{s}` (use 0 <= a <= b <= 1)"));
    }
    Ok(v)
}

fn shape(line: usize, rest: &str) -> Result<Shape, String> {
    let (name, body) = rest
        .split_once('=')
        .ok_or("shape without `=`: use shape <name> = <form>(...)")?;
    let name = name.trim();
    if !ident(name) {
        return Err(format!("invalid shape name: `{name}`"));
    }
    let mut parts = body.split('|');
    let form = call(parts.next().unwrap_or(""))?;
    if !FORMS.contains(&form.name.as_str()) {
        return Err(known("unknown form", &form.name, &FORMS));
    }
    let mut mods = Vec::new();
    for p in parts {
        let m = call(p)?;
        if !MODS.contains(&m.name.as_str()) {
            return Err(known("unknown modifier", &m.name, &MODS));
        }
        if m.name == "erode" {
            check_erode(&m)?;
        }
        mods.push(m);
    }
    Ok(Shape { line, name: name.to_string(), form, mods })
}

/// `erode(lo, hi)` requires lo < hi over the whole life. Both are linear in `life`, so the
/// endpoints 0 and 1 are enough. Without a name, the 1st argument is `lo`, as in the drawing code.
fn check_erode(m: &Call) -> Result<(), String> {
    let value = |key: &str, default: f64, v: f64| -> Option<f64> {
        match m.args.iter().find(|(k, _)| k == key || (k.is_empty() && key == "lo")) {
            None => Some(default),
            Some((_, Arg::N(Num::Fixed(c)))) => Some(*c),
            Some((_, Arg::N(Num::Ramp { from, to }))) => Some(*from + (*to - *from) * v),
            Some((_, Arg::N(Num::Life))) => Some(v),
            Some((_, Arg::Word(_))) => None,
        }
    };
    for v in [0.0, 1.0] {
        if let (Some(lo), Some(hi)) = (value("lo", 0.2, v), value("hi", 0.5, v)) {
            if lo >= hi {
                return Err(format!("`erode`: lo ({lo}) must be less than hi ({hi}) with life = {v}"));
            }
        }
    }
    Ok(())
}

fn known(what: &str, name: &str, list: &[&str]) -> String {
    format!("{what} `{name}`; known: {}", list.join(", "))
}

fn output(line: usize, rest: &str) -> Result<Out, String> {
    let (name, expr) = rest
        .split_once('=')
        .ok_or("out without `=`: use out <layer> = <expr>")?;
    let name = name.trim();
    if !ident(name) {
        return Err(format!("invalid layer name: `{name}`"));
    }
    let expr = expr.trim();
    let expr = if expr.starts_with("color(") { colored(expr)? } else { expression(expr)? };
    Ok(Out { line, name: name.to_string(), expr })
}

/// `color(<expr>, #RRGGBB@<pos>, ...)`: 2 to 8 stops, pos in 0..1 and in increasing order.
fn colored(s: &str) -> Result<Expr, String> {
    let error = || format!("malformed color: `{s}` (use color(<expr>, #RRGGBB@<pos>, ...) with 2 to 8 stops)");
    let body = s.strip_prefix("color(").and_then(|c| c.strip_suffix(')')).ok_or_else(error)?;
    let (expr, stops) = split2(body).ok_or_else(error)?;
    let expr = Box::new(expression(expr.trim())?);
    let mut ramp: Vec<(f64, [u8; 3])> = Vec::new();
    for stop in stops.split(',') {
        let stop = stop.trim();
        let (hex, pos) = stop
            .split_once('@')
            .ok_or_else(|| format!("stop `{stop}` without position (use #RRGGBB@<pos>)"))?;
        let (hex, pos) = (hex.trim(), pos.trim());
        let color = hex_color(hex).ok_or_else(|| format!("color `{hex}` invalid (use #RRGGBB with 6 hex digits)"))?;
        let p: f64 = pos.parse().map_err(|_| format!("position `{pos}` invalid (use a number from 0 to 1)"))?;
        if !(0.0..=1.0).contains(&p) {
            return Err(format!("stop `{stop}` outside 0..1"));
        }
        if let Some(&(previous, _)) = ramp.last() {
            if p < previous {
                return Err(format!("stops out of order: @{p} comes after @{previous} (pos must increase)"));
            }
        }
        ramp.push((p, color));
    }
    if !(2..=8).contains(&ramp.len()) {
        return Err(format!("color needs 2 to 8 stops, got {}", ramp.len()));
    }
    Ok(Expr::Color { expr, ramp })
}

/// `#RRGGBB` into three bytes.
fn hex_color(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()))?;
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Names of all shapes used in an expression (nested add/max included).
fn shapes_in_expr(e: &Expr) -> Vec<&String> {
    match e {
        Expr::Shape(n) | Expr::Outline { shape: n, .. } | Expr::Blur { shape: n, .. } => vec![n],
        Expr::Add(a, b) | Expr::Max(a, b) => {
            let mut v = shapes_in_expr(a);
            v.extend(shapes_in_expr(b));
            v
        }
        Expr::Color { expr, .. } => shapes_in_expr(expr),
    }
}

/// Splits `s` at the comma of depth 0 (outside parentheses). `None` if there is none.
fn split2(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return Some((&s[..i], &s[i + 1..])),
            _ => {}
        }
    }
    None
}

fn expression(s: &str) -> Result<Expr, String> {
    let error = || {
        format!(
            "invalid expression: `{s}` (use <shape>, outline(<shape>, <N>px), blur(<shape>, <N>px) [* k], add(<a>, <b>) or max(<a>, <b>), where <a> and <b> are shapes or add/max)"
        )
    };
    let open = match s.find('(') {
        Some(a) => a,
        None if ident(s) => return Ok(Expr::Shape(s.to_string())),
        None => return Err(error()),
    };
    let name = s[..open].trim();
    if name == "add" || name == "max" {
        // The final `)` must close the opening `(`: the whole body is the two operands.
        let body = s[open + 1..].strip_suffix(')').ok_or_else(error)?;
        let (a, b) = split2(body).ok_or_else(error)?;
        if split2(b).is_some() {
            return Err(error());
        }
        let (a, b) = (operand(a.trim())?, operand(b.trim())?);
        let (a, b) = (Box::new(a), Box::new(b));
        return Ok(if name == "add" { Expr::Add(a, b) } else { Expr::Max(a, b) });
    }
    let close = s.find(')').filter(|&f| f > open).ok_or_else(error)?;
    let args: Vec<&str> = s[open + 1..close].split(',').collect();
    let rest = s[close + 1..].trim();
    if args.len() != 2 || !ident(args[0].trim()) {
        return Err(error());
    }
    let shape = args[0].trim().to_string();
    let px = positive(measure(args[1])?, s)?;
    match name {
        "outline" if rest.is_empty() => Ok(Expr::Outline { shape, px }),
        "blur" => {
            let k = match rest.strip_prefix('*') {
                Some(k) => positive(measure(k)?, s)?,
                None if rest.is_empty() => 1.0,
                None => return Err(error()),
            };
            Ok(Expr::Blur { shape, px, k })
        }
        _ => Err(error()),
    }
}

/// Operand of add/max: a shape name or another add/max. Outline/blur are not allowed.
fn operand(s: &str) -> Result<Expr, String> {
    if ident(s) {
        return Ok(Expr::Shape(s.to_string()));
    }
    if s.starts_with("add(") || s.starts_with("max(") {
        return expression(s);
    }
    Err(format!("invalid expression: `{s}` (add/max operand must be a shape or another add/max)"))
}

fn positive(v: f64, s: &str) -> Result<f64, String> {
    if v >= 0.0 {
        Ok(v)
    } else {
        Err(format!("negative value in `{s}`"))
    }
}

/// `name(arg, key = value, ...)`. An arg without a key (e.g. `sweep(0deg -> 40deg)`) gets the key "".
fn call(s: &str) -> Result<Call, String> {
    let s = s.trim();
    let error = || format!("malformed call: `{s}` (use name(args))");
    let (name, rest) = s.split_once('(').ok_or_else(error)?;
    let inner = rest.strip_suffix(')').ok_or_else(error)?;
    let name = name.trim();
    if !ident(name) {
        return Err(error());
    }
    let mut args = Vec::new();
    if !inner.trim().is_empty() {
        for part in inner.split(',') {
            let (key, v) = match part.split_once('=') {
                Some((k, v)) => (k.trim().to_string(), v),
                None => (String::new(), part),
            };
            args.push((key, value(v)?));
        }
    }
    Ok(Call { name: name.to_string(), args })
}

fn value(s: &str) -> Result<Arg, String> {
    let s = s.trim();
    if s == "life" || s.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.')) {
        return num(s).map(Arg::N);
    }
    if ident(s) {
        Ok(Arg::Word(s.to_string()))
    } else {
        Err(format!("invalid value: `{s}`"))
    }
}

fn num(s: &str) -> Result<Num, String> {
    let s = s.trim();
    if s == "life" {
        return Ok(Num::Life);
    }
    match s.split_once("->") {
        Some((a, b)) => Ok(Num::Ramp { from: measure(a)?, to: measure(b)? }),
        None => Ok(Num::Fixed(measure(s)?)),
    }
}

/// Number with an optional `deg` or `px` suffix (discarded).
fn measure(s: &str) -> Result<f64, String> {
    let s = s.trim();
    let no_suffix = s.strip_suffix("deg").or_else(|| s.strip_suffix("px")).unwrap_or(s);
    let start_ok = no_suffix.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'));
    no_suffix
        .parse::<f64>()
        .ok()
        .filter(|_| start_ok)
        .ok_or_else(|| format!("invalid number: `{s}`"))
}

fn ident(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = "\
tex cut 1024 grid 4x4 style anime           # 16 frames of 256 px
  life 0..1                                   # each frame is one instant of life
  shape arch = arc(r = 0.36, sweep = 200deg, width = 0.11 -> 0.015, taper = both)
               | rip(amount = 0.25, scale = 6, seed = 4)   # torn edge following the flow
               | holes(from = 0.55, amount = life)          # holes that \"eat\" at the end
               | sweep(0deg -> 40deg)                       # sweeps along life
  out body = arch                                           # body layer (white)
  out rim  = outline(arch, 3px)                             # rim layer
  out glow = blur(arch, 22px) * 0.6                         # glow layer
";

    fn ok(f: &str) -> Tex {
        parse(f).unwrap_or_else(|e| panic!("{e:?}"))
    }

    fn errors(f: &str) -> Errors {
        parse(f).expect_err("should be an error")
    }

    fn arg<'a>(c: &'a Call, key: &str) -> &'a Arg {
        &c.args.iter().find(|(k, _)| k == key).unwrap().1
    }

    fn bx(n: &str) -> Box<Expr> {
        Box::new(Expr::Shape(n.into()))
    }

    #[test]
    fn reads_plan_example() {
        let t = ok(EXAMPLE);
        assert_eq!((t.name.as_str(), t.size, t.columns, t.rows), ("cut", 1024, 4, 4));
        assert_eq!(t.style.as_deref(), Some("anime"));
        assert_eq!(t.life, (0.0, 1.0));

        assert_eq!(t.shapes.len(), 1);
        let s = &t.shapes[0];
        assert_eq!((s.line, s.name.as_str()), (3, "arch"));
        assert_eq!(s.form.name, "arc");
        assert_eq!(arg(&s.form, "r"), &Arg::N(Num::Fixed(0.36)));
        assert_eq!(arg(&s.form, "sweep"), &Arg::N(Num::Fixed(200.0)));
        assert_eq!(arg(&s.form, "width"), &Arg::N(Num::Ramp { from: 0.11, to: 0.015 }));
        assert_eq!(arg(&s.form, "taper"), &Arg::Word("both".into()));

        let mods: Vec<&str> = s.mods.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(mods, ["rip", "holes", "sweep"]);
        assert_eq!(arg(&s.mods[0], "amount"), &Arg::N(Num::Fixed(0.25)));
        assert_eq!(arg(&s.mods[1], "amount"), &Arg::N(Num::Life));
        assert_eq!(arg(&s.mods[1], "from"), &Arg::N(Num::Fixed(0.55)));
        assert_eq!(s.mods[2].args[0], (String::new(), Arg::N(Num::Ramp { from: 0.0, to: 40.0 })));

        assert_eq!(t.outs.len(), 3);
        assert_eq!(t.outs[0], Out { line: 7, name: "body".into(), expr: Expr::Shape("arch".into()) });
        assert_eq!(t.outs[1].expr, Expr::Outline { shape: "arch".into(), px: 3.0 });
        assert_eq!(t.outs[2].expr, Expr::Blur { shape: "arch".into(), px: 22.0, k: 0.6 });
    }

    #[test]
    fn blur_without_k_is_1() {
        let t = ok("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = blur(x, 4px)\n");
        assert_eq!(t.outs[0].expr, Expr::Blur { shape: "x".into(), px: 4.0, k: 1.0 });
    }

    #[test]
    fn unknown_form_lists_known_ones() {
        let e = errors("tex a 64 grid 1x1\nshape x = cube(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].0, 2);
        assert!(e[0].1.contains("arc, ring, star, spark"), "{}", e[0].1);
    }

    #[test]
    fn unknown_mod_is_error() {
        let e = errors("tex a 64 grid 1x1\nshape x = arc(r = 1) | melt(a = 1)\nout c = x\n");
        assert!(e.iter().any(|(l, m)| *l == 2 && m.contains("rip, holes")), "{e:?}");
    }

    #[test]
    fn out_with_missing_shape_is_error() {
        let e = errors("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = ghost\n");
        assert_eq!(e, vec![(3, "shape `ghost` not declared".to_string())]);
    }

    #[test]
    fn no_out_is_error() {
        let e = errors("tex a 64 grid 1x1\nshape x = arc(r = 1)\n");
        assert!(e.iter().any(|(_, m)| m.contains("no `out`")), "{e:?}");
    }

    #[test]
    fn size_not_divisible_by_grid_is_error() {
        let e = errors("tex a 1000 grid 3x3\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1);
        assert!(e[0].1.contains("divisible"), "{}", e[0].1);
    }

    #[test]
    fn collects_all_errors() {
        let e = errors("tex a 1000 grid 3x3\nshape x = cube(r = 1)\nout c = y\n");
        assert_eq!(e.len(), 3, "{e:?}");
    }

    #[test]
    fn zero_size_is_error() {
        let e = errors("tex a 0 grid 1x1\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 1);
        assert!(e[0].1.contains("greater than 0"), "{}", e[0].1);
    }

    #[test]
    fn invalid_texture_name_is_error() {
        let e = errors("tex a-b 64 grid 1x1\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 1);
        assert!(e[0].1.contains("texture name"), "{}", e[0].1);
    }

    #[test]
    fn life_out_of_0_1_or_inverted_is_error() {
        for (life, msg) in [("5..-3", "life"), ("-1..1", "life"), ("0..2", "life"), ("0.6..0.2", "life")] {
            let e = errors(&format!("tex a 64 grid 1x1\nlife {life}\nshape x = arc(r = 1)\nout c = x\n"));
            assert_eq!(e.len(), 1, "{life}: {e:?}");
            assert_eq!(e[0].0, 2, "{life}");
            assert!(e[0].1.contains(msg), "{life}: {}", e[0].1);
        }
    }

    #[test]
    fn valid_life_in_range_passes() {
        let t = ok("tex a 64 grid 1x1\nlife 0.2..0.8\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(t.life, (0.2, 0.8));
    }

    #[test]
    fn repeated_life_is_error() {
        let e = errors("tex a 64 grid 1x1\nlife 0..1\nlife 0..0.5\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 3);
        assert!(e[0].1.contains("repeated"), "{}", e[0].1);
    }

    #[test]
    fn negative_px_is_error() {
        for expr in ["outline(x, -3px)", "blur(x, -5px)"] {
            let e = errors(&format!("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = {expr}\n"));
            assert_eq!(e.len(), 1, "{expr}: {e:?}");
            assert_eq!(e[0].0, 3, "{expr}");
            assert!(e[0].1.contains("negative"), "{expr}: {}", e[0].1);
        }
    }

    #[test]
    fn negative_k_is_error() {
        let e = errors("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = blur(x, 4px) * -2\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 3);
        assert!(e[0].1.contains("negative"), "{}", e[0].1);
    }

    #[test]
    fn zero_px_and_k_pass() {
        let t = ok("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = blur(x, 0px) * 0\nout d = outline(x, 0px)\n");
        assert_eq!(t.outs[0].expr, Expr::Blur { shape: "x".into(), px: 0.0, k: 0.0 });
        assert_eq!(t.outs[1].expr, Expr::Outline { shape: "x".into(), px: 0.0 });
    }

    #[test]
    fn add_and_max_take_exactly_two_shapes() {
        let t = ok("tex a 64 grid 1x1\nshape x = ring(r = 1)\nshape y = circle(r = 1)\nout c = add(x, y)\nout d = max(y, x)\n");
        assert_eq!(t.outs[0].expr, Expr::Add(bx("x"), bx("y")));
        assert_eq!(t.outs[1].expr, Expr::Max(bx("y"), bx("x")));
    }

    #[test]
    fn nested_add_and_max_make_a_tree() {
        let t = ok("tex a 64 grid 1x1\nshape x = ring(r = 1)\nshape y = circle(r = 1)\nshape z = star()\nout c = max(max(x, y), add(z, x))\n");
        let expected = Expr::Max(
            Box::new(Expr::Max(bx("x"), bx("y"))),
            Box::new(Expr::Add(bx("z"), bx("x"))),
        );
        assert_eq!(t.outs[0].expr, expected);
    }

    #[test]
    fn add_max_undeclared_nested_operand_is_error() {
        let e = errors("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = max(max(x, ghost), x)\n");
        assert_eq!(e, vec![(3, "shape `ghost` not declared".to_string())]);
    }

    #[test]
    fn add_max_reject_outline_or_blur_operand() {
        let e = errors("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = max(outline(x, 2px), x)\n");
        assert!(e.iter().any(|(l, m)| *l == 3 && m.contains("invalid expression")), "{e:?}");
    }

    #[test]
    fn add_max_wrong_shape_count_is_error() {
        for expr in ["add(x)", "max(x)", "add(x, y, x)", "max(x, y, x, y)", "max()", "max(x, add(y, x, x))", "add(x, y) z)"] {
            let e = errors(&format!("tex a 64 grid 1x1\nshape x = ring(r = 1)\nshape y = circle(r = 1)\nout c = {expr}\n"));
            assert!(e.iter().any(|(l, m)| *l == 4 && m.contains("invalid expression")), "{expr}: {e:?}");
        }
    }

    #[test]
    fn max_with_undeclared_shape_is_error() {
        let e = errors("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = max(x, ghost)\n");
        assert_eq!(e, vec![(3, "shape `ghost` not declared".to_string())]);
    }

    #[test]
    fn mirror_parses_as_modifier() {
        let t = ok("tex a 64 grid 1x1\nshape x = circle(r = 0.3) | mirror(axis = y)\nout c = x\n");
        assert_eq!(t.shapes[0].mods[0].name, "mirror");
    }

    #[test]
    fn pipe_without_shape_is_error() {
        let e = errors("tex a 64 grid 1x1\nout c = x\n  | rip(amount = 1)\n");
        assert!(e.iter().any(|(l, _)| *l == 3), "{e:?}");
    }

    #[test]
    fn erode_lo_not_below_hi_is_error() {
        let e = errors("tex a 64 grid 1x1\nshape x = ring(r = 0.3) | erode(lo = 0.5, hi = 0.2)\nout c = x\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 2);
        assert!(e[0].1.contains("erode"), "{}", e[0].1);
    }

    #[test]
    fn color_reads_expr_and_ramp() {
        let t = ok("tex a 64 grid 1x1\nshape arch = arc(r = 1)\nout c = color(arch, #FF0000@0, #FFFF00@1)\n");
        assert_eq!(
            t.outs[0].expr,
            Expr::Color { expr: bx("arch"), ramp: vec![(0.0, [255, 0, 0]), (1.0, [255, 255, 0])] }
        );
        assert!(!t.tinted("c"));
    }

    #[test]
    fn color_accepts_blur_and_add_as_expr() {
        let t = ok("tex a 64 grid 1x1\nshape x = ring(r = 1)\nshape y = circle(r = 1)\nout c = color(blur(x, 4px) * 0.5, #000000@0, #FFFFFF@0.5, #FF0000@1)\nout d = color(add(x, y), #000000@0, #FFFFFF@1)\n");
        let Expr::Color { expr, ramp } = &t.outs[0].expr else { panic!("{:?}", t.outs[0]) };
        assert_eq!(**expr, Expr::Blur { shape: "x".into(), px: 4.0, k: 0.5 });
        assert_eq!(ramp.len(), 3);
        assert_eq!(t.outs[1].expr, Expr::Color { expr: Box::new(Expr::Add(bx("x"), bx("y"))), ramp: vec![(0.0, [0, 0, 0]), (1.0, [255, 255, 255])] });
    }

    #[test]
    fn color_invalid_hex_is_error() {
        for color in ["#FF00", "#GG0000", "FF0000", "#FF00000"] {
            let e = errors(&format!("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color(x, {color}@0, #FFFFFF@1)\n"));
            assert_eq!(e.len(), 1, "{color}: {e:?}");
            assert_eq!(e[0].0, 3);
            assert!(e[0].1.contains("color") && e[0].1.contains(color), "{color}: {}", e[0].1);
        }
    }

    #[test]
    fn color_pos_out_of_0_1_is_error() {
        for pos in ["1.5", "-0.1", "2"] {
            let e = errors(&format!("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color(x, #000000@0, #FFFFFF@{pos})\n"));
            assert_eq!(e.len(), 1, "{pos}: {e:?}");
            assert!(e[0].1.contains("outside 0..1"), "{pos}: {}", e[0].1);
        }
    }

    #[test]
    fn color_stops_out_of_order_is_error() {
        let e = errors("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color(x, #000000@0.7, #FFFFFF@0.3)\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].1.contains("out of order"), "{}", e[0].1);
    }

    #[test]
    fn color_outside_2_to_8_stops_is_error() {
        let one = "x, #FFFFFF@0";
        let nine = "x, #FFFFFF@0, #000000@0.1, #000000@0.2, #000000@0.3, #000000@0.4, #000000@0.5, #000000@0.6, #000000@0.7, #000000@0.8, #000000@0.9";
        for body in [one, nine] {
            let e = errors(&format!("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color({body})\n"));
            assert_eq!(e.len(), 1, "{body}: {e:?}");
            assert!(e[0].1.contains("2 to 8 stops"), "{body}: {}", e[0].1);
        }
        let e = errors("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color(x)\n");
        assert!(e[0].1.contains("malformed color"), "{e:?}");
    }
}

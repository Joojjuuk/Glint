#[derive(Debug, Clone, PartialEq)]
pub struct RawProp {
    pub line: usize,
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Parent {
    Anchor { name: String, pos: Option<String>, rot: Option<String> },
    Object(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub line: usize,
    pub class_name: String,
    pub name: String,
    pub role: Option<String>,
    pub parent: Parent,
    pub props: Vec<RawProp>,
    pub variant_of: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub line: usize,
    pub name: String,
    pub colors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextureDecl {
    pub line: usize,
    pub name: String,
    pub path: String,
}

/// `mesh <name> = <shape>(<param> = <number>, ...)`. The shape and its parameters are checked by `check`.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshDecl {
    pub line: usize,
    pub name: String,
    pub shape: String,
    pub params: Vec<(String, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Emit { obj: String, n: i64 },
    Set { obj: String, prop: String, value: String },
    Tween {
        obj: String,
        prop: String,
        from: String,
        to: String,
        dur: f64,
        style: Option<String>,
        direction: Option<String>,
    },
    /// Camera shake: amplitude in studs, rising over `fade_in` seconds and falling over `fade_out`.
    /// It has no object, so `check` validates the numbers.
    Shake { amp: f64, fade_in: f64, fade_out: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub line: usize,
    pub t: f64,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub name: String,
    pub objects: Vec<Object>,
    pub style: Option<(String, usize)>,
    pub palettes: Vec<Palette>,
    pub textures: Vec<TextureDecl>,
    pub meshes: Vec<MeshDecl>,
    pub per_hit: bool,
    pub timeline: Vec<Event>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SyntaxError {
    pub line: usize,
    pub msg: String,
}

/// Parses a .glint (milestones 0 and 1). Prop values stay as raw text.
pub fn parse(source: &str) -> Result<Effect, Vec<SyntaxError>> {
    let lines: Vec<(usize, &str)> = source
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, strip_comment(l)))
        .collect();
    let mut errors = Vec::new();
    let mut effect_name = None;
    let mut objects: Vec<Object> = Vec::new();
    let mut style: Option<(String, usize)> = None;
    let mut palettes: Vec<Palette> = Vec::new();
    let mut textures: Vec<TextureDecl> = Vec::new();
    let mut meshes: Vec<MeshDecl> = Vec::new();
    let mut per_hit = false;
    let mut timeline: Vec<Event> = Vec::new();
    let mut timeline_seen = false;
    // (arc name, N) and (replicated layer role, N), declared before the timeline.
    let mut arcs: Vec<(String, usize)> = Vec::new();
    let mut replicated: Vec<(String, usize)> = Vec::new();

    let first = lines.iter().position(|(_, l)| !l.trim().is_empty());
    if !first.map_or(false, |i| word(lines[i].1) == "effect") {
        errors.push(SyntaxError { line: 1, msg: "missing `effect <name>`".into() });
    }

    let mut i = 0;
    while i < lines.len() {
        let (line_no, raw) = lines[i];
        if raw.trim().is_empty() {
            i += 1;
            continue;
        }
        let (head, block) = match raw.find('{') {
            Some(p) => (raw[..p].trim(), Some(&raw[p + 1..])),
            None => (raw.trim(), None),
        };
        let keyword = word(head);

        if keyword == "per" || keyword == "timeline" {
            let (events, hit, next) = parse_hit(&lines, i, &mut errors, &replicated);
            if timeline_seen {
                errors.push(SyntaxError { line: line_no, msg: "only one timeline per file".into() });
            } else {
                timeline_seen = true;
                timeline = events;
                per_hit = hit;
            }
            i = next;
            continue;
        }

        // Each header becomes a list of (object, base props of a variant). A group generates N.
        let new_items: Vec<(Object, Option<Vec<RawProp>>)> = if keyword == "effect" {
            let parts: Vec<&str> = head.split_whitespace().collect();
            if first != Some(i) {
                errors.push(SyntaxError { line: line_no, msg: "`effect` must be the first statement".into() });
            } else if parts.len() == 2 {
                effect_name = Some(parts[1].to_string());
            } else {
                errors.push(SyntaxError { line: line_no, msg: "missing the name in `effect <name>`".into() });
            }
            Vec::new()
        } else if keyword == "layer" {
            match parse_layer(head) {
                Some(Layer::New(role, class_name, parent)) => match expand_parent(&arcs, &role, &parent) {
                    Ok(copies) => {
                        if parent.ends_with("[*]") {
                            replicated.push((role, copies.len()));
                        }
                        copies
                            .into_iter()
                            .map(|(name, parent)| {
                                let o = Object {
                                    line: line_no,
                                    class_name: class_name.clone(),
                                    name: name.clone(),
                                    role: Some(name),
                                    parent: Parent::Object(parent),
                                    props: Vec::new(),
                                    variant_of: None,
                                };
                                (o, None)
                            })
                            .collect()
                    }
                    Err(msg) => {
                        errors.push(SyntaxError { line: line_no, msg });
                        Vec::new()
                    }
                },
                Some(Layer::Variant(role, base, group, explicit_parent)) => {
                    let mut out = Vec::new();
                    match group.as_deref().map_or(Ok(1), |g| group_n(&arcs, g)) {
                        Err(msg) => errors.push(SyntaxError { line: line_no, msg }),
                        Ok(n) => {
                            if group.is_some() {
                                replicated.push((role.clone(), n));
                            }
                            for k in 1..=n {
                                let suffix = if group.is_some() { k.to_string() } else { String::new() };
                                let name = format!("{role}{suffix}");
                                let base_name = format!("{base}{suffix}");
                                match objects.iter().find(|x| x.name == base_name) {
                                    Some(b) => out.push((
                                        Object {
                                            line: line_no,
                                            class_name: b.class_name.clone(),
                                            name: name.clone(),
                                            role: Some(name),
                                            parent: match &group {
                                                Some(g) => Parent::Object(format!("{g}{k}")),
                                                None => explicit_parent.clone().map_or_else(|| b.parent.clone(), Parent::Object),
                                            },
                                            props: Vec::new(),
                                            variant_of: Some(base_name),
                                        },
                                        Some(b.props.clone()),
                                    )),
                                    None => errors.push(SyntaxError {
                                        line: line_no,
                                        msg: format!("variant of `{base}`: base layer not declared before"),
                                    }),
                                }
                            }
                        }
                    }
                    out
                }
                None => {
                    errors.push(SyntaxError {
                        line: line_no,
                        msg: "expected `layer <role>: <Class> in <parent>` or `layer <role>: variant <base> [in <parent>]`".into(),
                    });
                    Vec::new()
                }
            }
        } else if keyword == "style" {
            match head.split_whitespace().collect::<Vec<_>>().as_slice() {
                ["style", name] if style.is_none() => style = Some((name.to_string(), line_no)),
                ["style", _] => errors.push(SyntaxError {
                    line: line_no,
                    msg: "`style` repeated: only one per file".into(),
                }),
                _ => errors.push(SyntaxError { line: line_no, msg: "expected `style <name>`".into() }),
            }
            Vec::new()
        } else if keyword == "palette" {
            match parse_palette(head) {
                Some((name, colors)) => palettes.push(Palette { line: line_no, name, colors }),
                None => errors.push(SyntaxError {
                    line: line_no,
                    msg: "expected `palette <name> = #hex, #hex, ...`".into(),
                }),
            }
            Vec::new()
        } else if keyword == "texture" {
            match parse_texture(head) {
                Some((name, path)) => textures.push(TextureDecl { line: line_no, name, path }),
                None => errors.push(SyntaxError {
                    line: line_no,
                    msg: "expected `texture <name> = <path>`".into(),
                }),
            }
            Vec::new()
        } else if keyword == "mesh" {
            match parse_mesh(head) {
                Ok((name, shape, params)) => meshes.push(MeshDecl { line: line_no, name, shape, params }),
                Err(msg) => errors.push(SyntaxError { line: line_no, msg }),
            }
            Vec::new()
        } else if is_class(keyword) && head.contains(" along ") {
            match parse_arc(head) {
                Ok((group, parents)) => {
                    arcs.push((group.clone(), parents.len()));
                    parents
                        .into_iter()
                        .enumerate()
                        .map(|(k, parent)| {
                            let o = Object {
                                line: line_no,
                                class_name: "Attachment".into(),
                                name: format!("{group}{}", k + 1),
                                role: None,
                                parent,
                                props: Vec::new(),
                                variant_of: None,
                            };
                            (o, None)
                        })
                        .collect()
                }
                Err(msg) => {
                    errors.push(SyntaxError { line: line_no, msg });
                    Vec::new()
                }
            }
        } else if is_class(keyword) {
            match parse_object_header(head) {
                Some((class_name, name, parent)) => vec![(
                    Object {
                        line: line_no,
                        class_name,
                        name,
                        role: None,
                        parent,
                        props: Vec::new(),
                        variant_of: None,
                    },
                    None,
                )],
                None => {
                    errors.push(SyntaxError {
                        line: line_no,
                        msg: "expected `<Class> <name> in <parent>` or `<Class> <name> on <anchor> [at (x, y, z)]`"
                            .into(),
                    });
                    Vec::new()
                }
            }
        } else if keyword.is_empty() {
            errors.push(SyntaxError { line: line_no, msg: "unrecognized statement".into() });
            Vec::new()
        } else {
            errors.push(SyntaxError { line: line_no, msg: format!("`{keyword}` is not a .glint statement") });
            Vec::new()
        };

        // Always consumes the block, even if the header failed, so the props
        // are not mistaken for statements.
        let (props, next) = match block {
            Some(rest) => parse_block(&lines, i, rest, &mut errors),
            None => (Vec::new(), i + 1),
        };

        for (mut o, base) in new_items {
            if objects.iter().any(|x| x.name == o.name) {
                errors.push(SyntaxError { line: o.line, msg: format!("object `{}` repeated", o.name) });
            } else {
                o.props = match base {
                    Some(mut base) => {
                        merge(&mut base, props.clone());
                        base
                    }
                    None => props.clone(),
                };
                objects.push(o);
            }
        }
        i = next;
    }

    errors.sort_by_key(|e| e.line);
    match effect_name {
        Some(name) if errors.is_empty() => Ok(Effect {
            name,
            objects,
            style,
            palettes,
            textures,
            meshes,
            per_hit,
            timeline,
        }),
        _ => Err(errors),
    }
}

/// Override props replace the ones with the same name (value and line); new ones go at the end.
fn merge(base: &mut Vec<RawProp>, over: Vec<RawProp>) {
    for p in over {
        match base.iter_mut().find(|x| x.name == p.name) {
            Some(x) => *x = p,
            None => base.push(p),
        }
    }
}

/// Layer copies `(role, parent)`. Parent `<group>[*]` becomes `<role>1..N` over `<group>1..N`.
fn expand_parent(arcs: &[(String, usize)], role: &str, parent: &str) -> Result<Vec<(String, String)>, String> {
    match parent.strip_suffix("[*]") {
        None => Ok(vec![(role.to_string(), parent.to_string())]),
        Some(group) => {
            let n = group_n(arcs, group)?;
            Ok((1..=n).map(|k| (format!("{role}{k}"), format!("{group}{k}"))).collect())
        }
    }
}

/// N of arc `group`; error if no arc with that name was declared before.
fn group_n(arcs: &[(String, usize)], group: &str) -> Result<usize, String> {
    arcs.iter()
        .find(|(g, _)| g.as_str() == group)
        .map(|(_, n)| *n)
        .ok_or_else(|| {
            format!("group `{group}` does not exist: declare `Attachment {group}[N] on <anchor> along arc(...)` before")
        })
}

/// Cap on N in an arc: stops an external input from asking for millions of attachments.
const ARC_N_MAX: i64 = 1000;

/// `Attachment <name>[N] on <anchor> along arc(c = (x, y, z), r = R, from = A, to = B, plane = XY|XZ|YZ)`.
/// Returns the group name and the parent (anchor + pos + rot) of each of the N attachments.
/// Points include the endpoints (A and B); in the XY plane the rot points the Y axis out of the arc.
fn parse_arc(head: &str) -> Result<(String, Vec<Parent>), String> {
    const USAGE: &str = "expected `Attachment <name>[N] on <anchor> along arc(c = (x, y, z), r = R, from = A, to = B, plane = XY|XZ|YZ)`";
    let (before, rest) = head.split_once(" along ").ok_or(USAGE)?;
    let inside = rest.trim().strip_prefix("arc(").and_then(|s| s.strip_suffix(')')).ok_or(USAGE)?;
    let (name_n, anchor) = match before.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["Attachment", name_n, "on", anchor] => (*name_n, *anchor),
        _ => return Err(USAGE.into()),
    };
    let (name, n_text) = name_n
        .strip_suffix(']')
        .and_then(|s| s.split_once('['))
        .ok_or_else(|| format!("arc needs `<name>[N]`, got `{name_n}`"))?;
    let n: i64 = n_text.parse().map_err(|_| format!("N `{n_text}` is not an integer"))?;
    if n < 2 {
        return Err(format!("arc needs N >= 2, got {n}"));
    }
    if n > ARC_N_MAX {
        return Err(format!("arc accepts N up to {ARC_N_MAX}, got {n}"));
    }

    let (mut c, mut r, mut from, mut to, mut plane) = (None, None, None, None, None);
    for part in split_outside(inside, |ch| ch == ',') {
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| format!("parameter `{}` without `=` in arc", part.trim()))?;
        let v = v.trim();
        match k.trim() {
            "c" => c = Some(parse_vec3(v).ok_or_else(|| format!("c `{v}` is not (x, y, z)"))?),
            "r" => r = Some(parse_finite(v, "r")?),
            "from" => from = Some(parse_finite(v, "from")?),
            "to" => to = Some(parse_finite(v, "to")?),
            "plane" => plane = Some(v),
            other => return Err(format!("parameter `{other}` unknown in arc")),
        }
    }
    let missing = |name: &str| format!("arc missing `{name}`");
    let [cx, cy, cz] = c.ok_or_else(|| missing("c"))?;
    if ![cx, cy, cz].iter().all(|v| v.is_finite()) {
        return Err("c must be a finite number".into());
    }
    let r = r.ok_or_else(|| missing("r"))?;
    let from = from.ok_or_else(|| missing("from"))?;
    let to = to.ok_or_else(|| missing("to"))?;
    let plane = plane.ok_or_else(|| missing("plane"))?;
    if !matches!(plane, "XY" | "XZ" | "YZ") {
        return Err(format!("plane `{plane}` invalid: use XY, XZ or YZ"));
    }

    let n = n as usize;
    let mut parents = Vec::with_capacity(n);
    for k in 0..n {
        let degrees = from + (to - from) * k as f64 / (n - 1) as f64;
        if !degrees.is_finite() {
            return Err(format!("position of point {} of the arc falls outside the number range", k + 1));
        }
        let a = degrees.to_radians();
        let (x, y, z, rot) = match plane {
            "XY" => (cx + r * a.cos(), cy + r * a.sin(), cz, Some(format!("(0, 0, {})", num_text(degrees - 90.0)))),
            "XZ" => (cx + r * a.cos(), cy, cz + r * a.sin(), None),
            _ => (cx, cy + r * a.cos(), cz + r * a.sin(), None),
        };
        if ![x, y, z].iter().all(|v| v.is_finite()) {
            return Err(format!("position of point {} of the arc falls outside the number range", k + 1));
        }
        let pos = format!("({}, {}, {})", num_text(x), num_text(y), num_text(z));
        parents.push(Parent::Anchor { name: anchor.to_string(), pos: Some(pos), rot });
    }
    Ok((name.to_string(), parents))
}

/// Number for pos/rot: rounds to 1e-9 to drop noise (cos(90°) etc.) and never prints "-0".
/// Above 1e6 it does not round: `v * 1e9` would overflow to `inf` (and f64 has no digits left there).
fn num_text(v: f64) -> String {
    let r = if v.abs() < 1e6 { (v * 1e9).round() / 1e9 } else { v };
    format!("{}", r + 0.0)
}

fn parse_f64(v: &str) -> Result<f64, String> {
    v.parse().map_err(|_| format!("`{v}` is not a number"))
}

/// Number that must be finite (rejects not-a-number and `inf`, which the parser would accept).
fn parse_finite(v: &str, name: &str) -> Result<f64, String> {
    let x = parse_f64(v)?;
    if x.is_finite() {
        Ok(x)
    } else {
        Err(format!("{name} must be a finite number, got `{v}`"))
    }
}

/// `(x, y, z)` -> three numbers.
fn parse_vec3(s: &str) -> Option<[f64; 3]> {
    let v = s
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split(',')
        .map(|p| p.trim().parse::<f64>().ok())
        .collect::<Option<Vec<f64>>>()?;
    <[f64; 3]>::try_from(v).ok()
}

/// Reads `per hit { timeline { ... } }` or `timeline { ... }` starting at `i`.
/// Returns (events, per_hit, next index).
fn parse_hit(
    lines: &[(usize, &str)],
    i: usize,
    errors: &mut Vec<SyntaxError>,
    replicated: &[(String, usize)],
) -> (Vec<Event>, bool, usize) {
    let (line_no, raw) = lines[i];
    if word(raw) != "per" {
        if !header_opens(raw, "timeline") {
            errors.push(SyntaxError { line: line_no, msg: "expected `timeline {`".into() });
            return (Vec::new(), false, i + 1);
        }
        let (events, next) = parse_timeline(lines, i, errors, replicated);
        return (events, false, next);
    }
    if !header_opens(raw, "per hit") {
        errors.push(SyntaxError { line: line_no, msg: "expected `per hit {`".into() });
        return (Vec::new(), true, i + 1);
    }
    let j = next_non_empty(lines, i + 1);
    if j == lines.len() || !header_opens(lines[j].1, "timeline") {
        errors.push(SyntaxError { line: line_no, msg: "expected `timeline {` inside `per hit`".into() });
        return (Vec::new(), true, i + 1);
    }
    let (events, k) = parse_timeline(lines, j, errors, replicated);
    let m = next_non_empty(lines, k);
    if m == lines.len() {
        errors.push(SyntaxError { line: line_no, msg: "`per hit {` without `}` before the end of the file".into() });
        (events, true, m)
    } else if lines[m].1.trim() == "}" {
        (events, true, m + 1)
    } else {
        errors.push(SyntaxError { line: lines[m].0, msg: "expected `}` closing `per hit`".into() });
        (events, true, k)
    }
}

/// `true` if the line is `<name> {` and nothing else after the brace.
fn header_opens(raw: &str, name: &str) -> bool {
    match raw.find('{') {
        Some(p) => raw[..p].trim() == name && raw[p + 1..].trim().is_empty(),
        None => false,
    }
}

fn next_non_empty(lines: &[(usize, &str)], from: usize) -> usize {
    (from..lines.len()).find(|&k| !lines[k].1.trim().is_empty()).unwrap_or(lines.len())
}

/// Reads the lines of `timeline {` (index `header`) up to the lone `}`.
/// Returns the events and the index after the `}`.
fn parse_timeline(
    lines: &[(usize, &str)],
    header: usize,
    errors: &mut Vec<SyntaxError>,
    replicated: &[(String, usize)],
) -> (Vec<Event>, usize) {
    let mut events = Vec::new();
    let mut k = header + 1;
    while k < lines.len() {
        let (line_no, raw) = lines[k];
        k += 1;
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if t == "}" {
            return (events, k);
        }
        parse_timeline_line(line_no, t, &mut events, errors, replicated);
    }
    errors.push(SyntaxError { line: lines[header].0, msg: "`{` without `}` before the end of the file".into() });
    (events, k)
}

/// `<t>  <action>, <action>, ...` -> one Event per action, all with the same t.
/// An action on a replicated layer becomes one per copy (`fire` -> `fire1`..`fireN`).
/// `emit <role> N sweep D` puts copy i at time t + (i-1)*D.
fn parse_timeline_line(
    line_no: usize,
    t: &str,
    events: &mut Vec<Event>,
    errors: &mut Vec<SyntaxError>,
    replicated: &[(String, usize)],
) {
    let (time, rest) = match t.split_once(char::is_whitespace) {
        Some((a, b)) => (a, b.trim()),
        None => (t, ""),
    };
    let Ok(time) = time.parse::<f64>() else {
        errors.push(SyntaxError { line: line_no, msg: format!("time `{time}` is not a number") });
        return;
    };
    if rest.is_empty() {
        errors.push(SyntaxError { line: line_no, msg: "line has no action after the time".into() });
        return;
    }
    for part in split_outside(rest, |c| c == ',') {
        let part = part.trim();
        let (text, sweep) = match part.split_once(" sweep ") {
            Some((a, d)) if a.split_whitespace().next() == Some("emit") => (a.trim(), Some(d.trim())),
            _ => (part, None),
        };
        let action = match parse_action(text) {
            Ok(a) => a,
            Err(msg) => {
                errors.push(SyntaxError { line: line_no, msg });
                continue;
            }
        };
        let step = match sweep {
            None => 0.0,
            Some(d) => match d.parse::<f64>() {
                Ok(d) => d,
                Err(_) => {
                    errors.push(SyntaxError { line: line_no, msg: format!("sweep `{d}` is not a number") });
                    continue;
                }
            },
        };
        let Some(obj) = object_of(&action).map(str::to_string) else {
            events.push(Event { line: line_no, t: time, action });
            continue;
        };
        match replicated.iter().find(|(p, _)| *p == obj) {
            Some((_, n)) => {
                for k in 0..*n {
                    let new_name = format!("{obj}{}", k + 1);
                    let t_k = time + k as f64 * step;
                    events.push(Event { line: line_no, t: t_k, action: with_obj(&action, new_name) });
                }
            }
            None if sweep.is_some() => errors.push(SyntaxError {
                line: line_no,
                msg: format!("sweep only applies to a replicated layer: `{obj}` is not one"),
            }),
            None => events.push(Event { line: line_no, t: time, action }),
        }
    }
}

fn object_of(action: &Action) -> Option<&str> {
    match action {
        Action::Emit { obj, .. } | Action::Set { obj, .. } | Action::Tween { obj, .. } => Some(obj),
        Action::Shake { .. } => None,
    }
}

fn with_obj(action: &Action, new_name: String) -> Action {
    let mut a = action.clone();
    match &mut a {
        Action::Emit { obj, .. } | Action::Set { obj, .. } | Action::Tween { obj, .. } => *obj = new_name,
        Action::Shake { .. } => {}
    }
    a
}

fn parse_action(s: &str) -> Result<Action, String> {
    let (verb, rest) = match s.split_once(char::is_whitespace) {
        Some((a, b)) => (a, b.trim()),
        None => (s, ""),
    };
    match verb {
        "emit" => match rest.split_whitespace().collect::<Vec<_>>().as_slice() {
            [obj, n] => match n.parse::<i64>() {
                Ok(n) => Ok(Action::Emit { obj: obj.to_string(), n }),
                Err(_) => Err(format!("emit: `{n}` is not an integer")),
            },
            _ => Err("expected `emit <object> <n>`".into()),
        },
        "set" => {
            let usage = "expected `set <object>.<Prop> = <value>`";
            let Some((target, value)) = rest.split_once('=') else {
                return Err(usage.into());
            };
            match target.trim().split_once('.') {
                Some((obj, prop)) if !obj.is_empty() && !prop.is_empty() => Ok(Action::Set {
                    obj: obj.into(),
                    prop: prop.into(),
                    value: value.trim().into(),
                }),
                _ => Err(usage.into()),
            }
        }
        "tween" => parse_tween(rest),
        "shake" => parse_shake(rest),
        "" => Err("empty action".into()),
        other => Err(format!("action `{other}` unknown")),
    }
}

/// `<obj>.<Prop> <from> -> <to> <dur> [<EasingStyle> [<EasingDirection>]]`
fn parse_tween(rest: &str) -> Result<Action, String> {
    const USAGE: &str =
        "expected `tween <object>.<Prop> <from> -> <to> <dur> [<EasingStyle> [<EasingDirection>]]`";
    let parts: Vec<&str> = split_outside(rest, char::is_whitespace)
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    match parts.as_slice() {
        [target, from, "->", to, dur, extra @ ..] if extra.len() <= 2 => {
            let Some((obj, prop)) = target.split_once('.') else {
                return Err(USAGE.into());
            };
            let dur_n = dur.parse::<f64>().map_err(|_| format!("dur `{dur}` is not a number"))?;
            Ok(Action::Tween {
                obj: obj.into(),
                prop: prop.into(),
                from: from.to_string(),
                to: to.to_string(),
                dur: dur_n,
                style: extra.first().map(|s| s.to_string()),
                direction: extra.get(1).map(|s| s.to_string()),
            })
        }
        _ => Err(USAGE.into()),
    }
}

/// `shake <amp> <fade_in> <fade_out>`. The sign and finiteness are checked by `check`.
fn parse_shake(rest: &str) -> Result<Action, String> {
    const USAGE: &str = "expected `shake <amplitude> <fade_in> <fade_out>`";
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let [amp, fade_in, fade_out] = parts.as_slice() else {
        return Err(USAGE.into());
    };
    let num = |s: &str| s.parse::<f64>().map_err(|_| format!("shake: `{s}` is not a number"));
    Ok(Action::Shake { amp: num(amp)?, fade_in: num(fade_in)?, fade_out: num(fade_out)? })
}

/// Splits `s` at the separators outside `()` and `[]`. Empty parts are kept.
fn split_outside(s: &str, sep: impl Fn(char) -> bool) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth: i32 = 0;
    let mut start = 0;
    for (pos, c) in s.char_indices() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = (depth - 1).max(0),
            _ if depth == 0 && sep(c) => {
                parts.push(&s[start..pos]);
                start = pos + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

/// `palette <name> = #hex, #hex, ...`
fn parse_palette(head: &str) -> Option<(String, Vec<String>)> {
    let (name, colors) = head.strip_prefix("palette")?.split_once('=')?;
    let name = name.trim();
    let colors: Vec<String> = split_outside(colors, |c| c == ',')
        .into_iter()
        .map(|c| c.trim().to_string())
        .collect();
    if name.is_empty() || name.contains(char::is_whitespace) || colors.iter().any(|c| c.is_empty()) {
        None
    } else {
        Some((name.to_string(), colors))
    }
}

/// `texture <name> = <path>`
fn parse_texture(head: &str) -> Option<(String, String)> {
    let (name, path) = head.strip_prefix("texture")?.split_once('=')?;
    let (name, path) = (name.trim(), path.trim());
    if name.is_empty() || name.contains(char::is_whitespace) || path.is_empty() {
        None
    } else {
        Some((name.to_string(), path.to_string()))
    }
}

/// `mesh <name> = <shape>(<param> = <number>, ...)`; `ring()` with no parameters is also valid.
fn parse_mesh(head: &str) -> Result<(String, String, Vec<(String, f64)>), String> {
    const FORM: &str = "expected `mesh <name> = <shape>(<param> = <number>, ...)`";
    let (name, rhs) = head.strip_prefix("mesh").and_then(|h| h.split_once('=')).ok_or(FORM)?;
    let (shape, args) = rhs.trim().split_once('(').ok_or(FORM)?;
    let args = args.trim().strip_suffix(')').ok_or(FORM)?;
    let (name, shape) = (name.trim(), shape.trim());
    if name.is_empty() || name.contains(char::is_whitespace) || shape.is_empty() || shape.contains(char::is_whitespace) {
        return Err(FORM.into());
    }
    let mut params = Vec::new();
    if !args.trim().is_empty() {
        for arg in args.split(',') {
            let (key, value) = arg.split_once('=').ok_or(FORM)?;
            let key = key.trim();
            if key.is_empty() || key.contains(char::is_whitespace) {
                return Err(FORM.into());
            }
            params.push((key.to_string(), parse_finite(value.trim(), key)?));
        }
    }
    Ok((name.to_string(), shape.to_string(), params))
}

/// Removes `# ...` when the `#` is followed by a space, tab or end of line.
fn strip_comment(l: &str) -> &str {
    let b = l.as_bytes();
    for i in 0..b.len() {
        if b[i] == b'#' && (i + 1 == b.len() || b[i + 1] == b' ' || b[i + 1] == b'\t') {
            return &l[..i];
        }
    }
    l
}

fn word(l: &str) -> &str {
    l.split_whitespace().next().unwrap_or("")
}

fn is_class(s: &str) -> bool {
    s.chars().next().map_or(false, |c| c.is_uppercase())
}

/// `<Class> <name> in <parent>` or `<Class> <name> on <anchor> [at (x, y, z) [rot (rx, ry, rz)]]`.
/// Only the `on` form accepts `at`, and only `at` accepts `rot`; the check decides whether the class may go there.
fn parse_object_header(head: &str) -> Option<(String, String, Parent)> {
    let (rest, pos, rot) = match head.find(" at (") {
        Some(p) => {
            let start = p + 4;
            let end = start + head[start..].find(')')? + 1;
            let after = head[end..].trim_start();
            let (rot, leftover) = if after.starts_with("rot (") {
                let f = after.find(')')? + 1;
                (Some(after[4..f].to_string()), &after[f..])
            } else {
                (None, after)
            };
            (format!("{} {}", &head[..p], leftover), Some(head[start..end].to_string()), rot)
        }
        None => (head.to_string(), None, None),
    };
    match rest.split_whitespace().collect::<Vec<_>>().as_slice() {
        [class_name, name, "in", parent] if pos.is_none() => {
            Some((class_name.to_string(), name.to_string(), Parent::Object(parent.to_string())))
        }
        [class_name, name, "on", anchor] => Some((
            class_name.to_string(),
            name.to_string(),
            Parent::Anchor { name: anchor.to_string(), pos, rot },
        )),
        _ => None,
    }
}

enum Layer {
    /// (role, class, parent)
    New(String, String, String),
    /// (role, base, group without `[*]` when replicated, explicit parent of `variant ... in <parent>`; without both, inherits the base's parent)
    Variant(String, String, Option<String>, Option<String>),
}

fn parse_layer(head: &str) -> Option<Layer> {
    let rest = head.strip_prefix("layer")?.trim_start();
    let (role, body) = rest.split_once(':')?;
    let role = role.trim();
    if role.is_empty() || role.contains(char::is_whitespace) {
        return None;
    }
    match body.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["variant", base] => Some(Layer::Variant(role.to_string(), base.to_string(), None, None)),
        ["variant", base, "in", group] if group.ends_with("[*]") => Some(Layer::Variant(
            role.to_string(),
            base.to_string(),
            Some(group[..group.len() - "[*]".len()].to_string()),
            None,
        )),
        ["variant", base, "in", parent] => {
            Some(Layer::Variant(role.to_string(), base.to_string(), None, Some(parent.to_string())))
        }
        [class_name, "in", parent] if is_class(class_name) => {
            Some(Layer::New(role.to_string(), class_name.to_string(), parent.to_string()))
        }
        _ => None,
    }
}

/// Reads the body of a `{ ... }` block from `rest` (text after the `{`
/// on line `lines[start]`). Returns the props and the index of the next line.
fn parse_block(
    lines: &[(usize, &str)],
    start: usize,
    rest: &str,
    errors: &mut Vec<SyntaxError>,
) -> (Vec<RawProp>, usize) {
    let mut props = Vec::new();
    let mut text = String::new();
    let mut line: Option<usize> = None;
    let mut depth: i32 = 0;
    let mut k = start;
    let mut body = rest;
    loop {
        let line_no = lines[k].0;
        for (pos, c) in body.char_indices() {
            if depth == 0 && c == '}' {
                close_prop(&mut text, &mut line, &mut props, errors);
                if !body[pos + 1..].trim().is_empty() {
                    errors.push(SyntaxError { line: line_no, msg: "text after `}`".into() });
                }
                return (props, k + 1);
            }
            if depth == 0 && c == ',' {
                close_prop(&mut text, &mut line, &mut props, errors);
                continue;
            }
            match c {
                '[' | '(' => depth += 1,
                ']' | ')' => depth = (depth - 1).max(0),
                _ => {}
            }
            if line.is_none() && !c.is_whitespace() {
                line = Some(line_no);
            }
            text.push(c);
        }
        if depth == 0 {
            close_prop(&mut text, &mut line, &mut props, errors);
        } else {
            text.push(' ');
        }
        k += 1;
        if k == lines.len() {
            errors.push(SyntaxError {
                line: lines[start].0,
                msg: "`{` without `}` before the end of the file".into(),
            });
            return (props, k);
        }
        body = lines[k].1;
    }
}

fn close_prop(
    text: &mut String,
    line: &mut Option<usize>,
    props: &mut Vec<RawProp>,
    errors: &mut Vec<SyntaxError>,
) {
    let t = text.trim().to_string();
    text.clear();
    let l = match line.take() {
        Some(l) if !t.is_empty() => l,
        _ => return,
    };
    match t.split_once('=') {
        None => errors.push(SyntaxError { line: l, msg: format!("property `{t}` without `=`") }),
        Some((n, _)) if n.trim().is_empty() => {
            errors.push(SyntaxError { line: l, msg: "property without a name before `=`".into() })
        }
        Some((n, v)) => props.push(RawProp {
            line: l,
            name: n.trim().to_string(),
            value: v.trim().to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../examples/slash_m0.glint");

    fn prop<'a>(o: &'a Object, name: &str) -> &'a RawProp {
        o.props.iter().find(|p| p.name == name).expect("prop exists")
    }

    #[test]
    fn example_structure() {
        let e = parse(EXAMPLE).expect("valid example");
        assert_eq!(e.name, "slash_blue");
        assert_eq!(e.objects.len(), 6);
        let attachments = e.objects.iter().filter(|o| o.class_name == "Attachment").count();
        let layers = e.objects.iter().filter(|o| o.role.is_some()).count();
        assert_eq!(attachments, 2);
        assert_eq!(layers, 4);
    }

    #[test]
    fn example_center_and_core() {
        let e = parse(EXAMPLE).unwrap();
        let center = e.objects.iter().find(|o| o.name == "center").unwrap();
        assert_eq!(
            center.parent,
            Parent::Anchor { name: "root".into(), pos: Some("(0, 1.5, -3)".into()), rot: None }
        );
        let core = e.objects.iter().find(|o| o.name == "core").unwrap();
        assert_eq!(core.role.as_deref(), Some("core"));
        assert_eq!(core.class_name, "ParticleEmitter");
        assert_eq!(core.parent, Parent::Object("center".into()));
    }

    #[test]
    fn example_values_and_lines() {
        let e = parse(EXAMPLE).unwrap();
        let core = e.objects.iter().find(|o| o.name == "core").unwrap();
        let size = prop(core, "Size");
        assert_eq!(size.value, "[0:6, 0.3:8, 1:8.5]");
        assert_eq!(size.line, 12);
        assert_eq!(prop(core, "Color").value, "#FFFFFF");
        let sparks = e.objects.iter().find(|o| o.name == "sparks").unwrap();
        assert_eq!(prop(sparks, "SpreadAngle").value, "(15, 120)");
    }

    #[test]
    fn block_on_one_line() {
        let e = parse("effect x\nParticleEmitter x in a { A = 1, B = [0:1, 1:2] }").unwrap();
        let o = &e.objects[0];
        assert_eq!(o.props.len(), 2);
        assert_eq!(o.props[1].name, "B");
        assert_eq!(o.props[1].value, "[0:1, 1:2]");
    }

    #[test]
    fn empty_block() {
        let e = parse("effect x\nParticleEmitter x in a { }").unwrap();
        assert!(e.objects[0].props.is_empty());
    }

    #[test]
    fn comment_at_end_of_prop() {
        let e = parse("effect x\nParticleEmitter x in a {\n  A = 1 # text\n  B = #FFF\n}").unwrap();
        let o = &e.objects[0];
        assert_eq!(o.props.len(), 2);
        assert_eq!(o.props[0].value, "1");
        assert_eq!(o.props[1].value, "#FFF");
    }

    #[test]
    fn missing_effect() {
        let errors = parse("ParticleEmitter x in a").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 1 && e.msg.contains("missing `effect <name>`")));
    }

    #[test]
    fn unknown_statement() {
        let errors = parse("effect x\nfoo anime").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 2 && e.msg.contains("is not a .glint statement")));
    }

    #[test]
    fn repeated_style_errors_on_second() {
        let errors = parse("effect x\nstyle anime\nstyle gothic").unwrap_err();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, 3);
        assert!(errors[0].msg.contains("repeated"));
    }

    const SLASH: &str = include_str!("../examples/slash.glint");

    fn object<'a>(e: &'a Effect, name: &str) -> &'a Object {
        e.objects.iter().find(|o| o.name == name).expect("object exists")
    }

    fn tween(ev: &Event) -> (&str, &str, &str, f64, Option<&str>, Option<&str>) {
        match &ev.action {
            Action::Tween { obj, prop, from, dur, style, direction, .. } => (
                obj.as_str(),
                prop.as_str(),
                from.as_str(),
                *dur,
                style.as_deref(),
                direction.as_deref(),
            ),
            other => panic!("expected Tween, got {other:?}"),
        }
    }

    #[test]
    fn slash_header_palettes_textures() {
        let e = parse(SLASH).expect("valid slash");
        assert_eq!(e.style, Some(("anime".into(), 3)));
        assert_eq!(e.palettes.len(), 1);
        assert_eq!(e.palettes[0].name, "blue");
        assert_eq!(e.palettes[0].colors, ["#FFFFFF", "#7FD4FF", "#1E6BFF"]);
        assert_eq!(e.textures.len(), 3);
        assert_eq!(
            e.textures[0],
            TextureDecl { line: 6, name: "cut".into(), path: "tex/cut.glint".into() }
        );
        assert!(e.per_hit);
    }

    #[test]
    fn slash_variant_shadow() {
        let e = parse(SLASH).unwrap();
        let s = object(&e, "shadow");
        assert_eq!(s.class_name, "ParticleEmitter");
        assert_eq!(s.parent, Parent::Object("center".into()));
        assert_eq!(s.role.as_deref(), Some("shadow"));
        assert_eq!(s.variant_of.as_deref(), Some("core"));
        assert_eq!(prop(s, "Color").value, "#000000");
        assert_eq!(prop(s, "Texture").value, "cut");
        assert_eq!(prop(s, "Size").value, "[0:6.3, 1:8.8]");
        assert_eq!(prop(s, "ZOffset").value, "-0.2");
        assert_eq!(object(&e, "core").variant_of, None);
    }

    #[test]
    fn slash_flash_and_pointlight() {
        let e = parse(SLASH).unwrap();
        let f = object(&e, "flash");
        assert_eq!(f.class_name, "PointLight");
        assert_eq!(f.parent, Parent::Object("center".into()));
    }

    #[test]
    fn slash_timeline() {
        let e = parse(SLASH).unwrap();
        assert_eq!(e.timeline.len(), 6);
        let emits: Vec<(&str, i64)> = e.timeline[..4]
            .iter()
            .map(|ev| {
                assert_eq!(ev.t, 0.0);
                match &ev.action {
                    Action::Emit { obj, n } => (obj.as_str(), *n),
                    other => panic!("expected Emit, got {other:?}"),
                }
            })
            .collect();
        assert_eq!(emits, [("core", 1), ("shadow", 1), ("wind", 4), ("sparks", 30)]);
        assert_eq!(e.timeline[0].line, 37);
        assert_eq!(
            tween(&e.timeline[4]),
            ("flash", "Brightness", "0", 0.04, Some("Linear"), None)
        );
        assert_eq!(e.timeline[4].t, 0.0);
        assert_eq!(
            tween(&e.timeline[5]),
            ("flash", "Brightness", "5", 0.20, Some("Quad"), Some("In"))
        );
        assert_eq!(e.timeline[5].t, 0.04);
    }

    #[test]
    fn slash_m0_still_has_no_milestone_1() {
        let e = parse(EXAMPLE).unwrap();
        assert_eq!(e.style, None);
        assert!(e.palettes.is_empty() && e.textures.is_empty() && e.timeline.is_empty());
        assert!(!e.per_hit);
        assert!(e.objects.iter().all(|o| o.variant_of.is_none()));
    }

    #[test]
    fn loose_timeline_is_not_hit() {
        let e = parse("effect x\ntimeline {\n  0 emit a 1\n}").unwrap();
        assert!(!e.per_hit);
        assert_eq!(e.timeline.len(), 1);
    }

    #[test]
    fn second_timeline_errors() {
        let errors = parse("effect x\ntimeline {\n}\ntimeline {\n}").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 4 && e.msg.contains("only one timeline")));
    }

    #[test]
    fn variant_of_undeclared_base_errors() {
        let errors = parse("effect x\nlayer a: variant nothing { Rate = 0 }").unwrap_err();
        assert!(errors
            .iter()
            .any(|e| e.line == 2 && e.msg.contains("base layer not declared")));
    }

    #[test]
    fn variant_replaces_and_adds_props() {
        let e = parse("effect x\nParticleEmitter a in r { A = 1, B = 2 }\nlayer c: variant a { B = 3, C = 4 }")
            .unwrap();
        let c = object(&e, "c");
        assert_eq!(c.props.len(), 3);
        assert_eq!(prop(c, "B").value, "3");
        assert_eq!(prop(c, "B").line, 3);
        assert_eq!(prop(c, "C").value, "4");
        assert_eq!(c.class_name, "ParticleEmitter");
    }

    #[test]
    fn variant_in_replaces_parent() {
        let e = parse("effect x\nParticleEmitter a in r { A = 1 }\nlayer b: variant a in other { Rate = 0 }\nlayer c: variant a { Rate = 1 }")
            .unwrap();
        let b = object(&e, "b");
        assert_eq!(b.parent, Parent::Object("other".into()));
        assert_eq!(b.variant_of.as_deref(), Some("a"));
        assert_eq!(b.class_name, "ParticleEmitter");
        assert_eq!(prop(b, "Rate").value, "0");
        let c = object(&e, "c");
        assert_eq!(c.parent, Parent::Object("r".into()));
        assert_eq!(c.variant_of.as_deref(), Some("a"));
    }

    #[test]
    fn variant_in_replaces_anchor_parent() {
        let e = parse("effect x\nAttachment p on root\nParticleEmitter a on root { A = 1 }\nlayer b: variant a in p")
            .unwrap();
        assert_eq!(object(&e, "b").parent, Parent::Object("p".into()));
    }

    #[test]
    fn emit_non_integer_errors() {
        let errors = parse("effect x\ntimeline {\n  0 emit core 1.5\n}").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 3 && e.msg.contains("is not an integer")));
    }

    #[test]
    fn unknown_action_errors() {
        let errors = parse("effect x\ntimeline {\n  0 explode core\n}").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 3 && e.msg.contains("`explode`")));
    }

    #[test]
    fn tween_vector3_with_spaces() {
        let e = parse("effect x\ntimeline {\n  0.1 tween a.Position (0, 1, 0) -> (0, 2, 0) 0.3\n}").unwrap();
        assert_eq!(e.timeline.len(), 1);
        assert_eq!(e.timeline[0].t, 0.1);
        assert_eq!(
            tween(&e.timeline[0]),
            ("a", "Position", "(0, 1, 0)", 0.3, None, None)
        );
        match &e.timeline[0].action {
            Action::Tween { to, .. } => assert_eq!(to, "(0, 2, 0)"),
            other => panic!("expected Tween, got {other:?}"),
        }
    }

    #[test]
    fn set_and_negative_time() {
        let e = parse("effect x\ntimeline {\n  -0.1 set flash.Brightness = 2\n}").unwrap();
        assert_eq!(e.timeline[0].t, -0.1);
        assert_eq!(
            e.timeline[0].action,
            Action::Set { obj: "flash".into(), prop: "Brightness".into(), value: "2".into() }
        );
    }

    #[test]
    fn shake_parses_amplitude_and_fades() {
        let e = parse("effect x
timeline {
  0.05  shake 0.2 0.2 0.5
}").unwrap();
        assert_eq!(e.timeline[0].t, 0.05);
        assert_eq!(e.timeline[0].action, Action::Shake { amp: 0.2, fade_in: 0.2, fade_out: 0.5 });
    }

    #[test]
    fn shake_needs_three_numbers() {
        let errors = parse("effect x
timeline {
  0 shake 0.2 0.2
  0 shake 0.2 soon 0.5
}").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 3 && e.msg.contains("expected `shake")), "{errors:?}");
        assert!(errors.iter().any(|e| e.line == 4 && e.msg.contains("`soon` is not a number")), "{errors:?}");
    }

    #[test]
    fn unclosed_block_errors_on_open_line() {
        let errors = parse("effect x\nlayer a: ParticleEmitter in b {\n  A = 1\n").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 2));
    }

    #[test]
    fn prop_without_equals_errors_on_its_line() {
        let errors = parse("effect x\nParticleEmitter x in a {\n  A 1\n}").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 3 && e.msg.contains("without `=`")));
    }

    #[test]
    fn repeated_name_errors_on_second() {
        let errors = parse("effect x\nParticleEmitter x in a\nParticleEmitter x in a").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 3 && e.msg.contains("repeated")));
    }

    #[test]
    fn collects_all_errors() {
        let errors = parse("effect x\nfoo anime\nP y in a {\n  A 1\n}\nP y in a").unwrap_err();
        assert!(errors.len() >= 3);
        assert!(errors.windows(2).all(|w| w[0].line <= w[1].line));
    }

    #[test]
    fn part_on_camera_with_position() {
        let e = parse("effect x\nPart p on camera at (0, 1, 0) { Size = (1, 1, 1) }").unwrap();
        let p = object(&e, "p");
        assert_eq!(p.class_name, "Part");
        assert_eq!(p.parent, Parent::Anchor { name: "camera".into(), pos: Some("(0, 1, 0)".into()), rot: None });
        assert_eq!(prop(p, "Size").value, "(1, 1, 1)");
    }

    #[test]
    fn on_works_for_any_class() {
        let e = parse("effect x\nHighlight h on target { FillTransparency = 0.5 }").unwrap();
        let h = object(&e, "h");
        assert_eq!(h.class_name, "Highlight");
        assert_eq!(h.parent, Parent::Anchor { name: "target".into(), pos: None, rot: None });
    }

    #[test]
    fn attachment_in_part() {
        let e = parse("effect x\nPart p on root\nAttachment a in p").unwrap();
        assert_eq!(object(&e, "a").parent, Parent::Object("p".into()));
    }

    #[test]
    fn attachment_with_rot() {
        let e = parse("effect x
Attachment a on root at (1, 2, 3) rot (0, 0, 90)").unwrap();
        let a = object(&e, "a");
        assert_eq!(
            a.parent,
            Parent::Anchor { name: "root".into(), pos: Some("(1, 2, 3)".into()), rot: Some("(0, 0, 90)".into()) }
        );
    }

    #[test]
    fn rot_without_at_errors() {
        let errors = parse("effect x
Attachment a on root rot (0, 0, 90)").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 2 && e.msg.contains("expected")));
    }

    #[test]
    fn at_only_with_on() {
        let errors = parse("effect x\nBeam b in a at (0, 1, 0)").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 2 && e.msg.contains("expected `<Class> <name> in <parent>`")));
    }

    const ARC: &str = "effect x\nAttachment tube[4] on root along arc(c = (0, 1, -3), r = 2, from = -90, to = 90, plane = XY)";

    fn vector(s: &str) -> [f64; 3] {
        parse_vec3(s).expect("vector")
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    fn pos_rot(o: &Object) -> ([f64; 3], Option<[f64; 3]>) {
        match &o.parent {
            Parent::Anchor { pos, rot, .. } => (vector(pos.as_deref().unwrap()), rot.as_deref().map(vector)),
            other => panic!("expected anchor, got {other:?}"),
        }
    }

    #[test]
    fn arc_xy_positions_and_rot() {
        let e = parse(ARC).unwrap();
        let names: Vec<&str> = e.objects.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["tube1", "tube2", "tube3", "tube4"]);
        let s3 = 3f64.sqrt();
        let expected = [
            ([0.0, -1.0, -3.0], [0.0, 0.0, -180.0]),
            ([s3, 0.0, -3.0], [0.0, 0.0, -120.0]),
            ([s3, 2.0, -3.0], [0.0, 0.0, -60.0]),
            ([0.0, 3.0, -3.0], [0.0, 0.0, 0.0]),
        ];
        for (o, (pos, rot)) in e.objects.iter().zip(expected) {
            assert_eq!(o.class_name, "Attachment");
            let (p, r) = pos_rot(o);
            assert!(close(p, pos), "{} pos {p:?}", o.name);
            assert!(close(r.unwrap(), rot), "{} rot {r:?}", o.name);
        }
    }

    #[test]
    fn arc_xz_and_yz() {
        let xz = parse("effect x\nAttachment a[2] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XZ)").unwrap();
        assert!(close(pos_rot(object(&xz, "a2")).0, [0.0, 1.0, -1.0]));
        assert_eq!(pos_rot(object(&xz, "a1")).1, None);
        let yz = parse("effect x\nAttachment a[2] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = YZ)").unwrap();
        assert!(close(pos_rot(object(&yz, "a1")).0, [0.0, 3.0, -3.0]));
        assert!(close(pos_rot(object(&yz, "a2")).0, [0.0, 1.0, -1.0]));
    }

    #[test]
    fn arc_clear_errors() {
        let swapped = |txt: &str| format!("effect x\nAttachment t[3] on root along arc({txt})");
        let plane = parse(&swapped("c = (0, 1, -3), r = 2, from = 0, to = 90, plane = AB")).unwrap_err();
        assert!(plane.iter().any(|e| e.line == 2 && e.msg.contains("plane `AB` invalid")));
        let one = parse("effect x\nAttachment t[1] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XY)").unwrap_err();
        assert!(one.iter().any(|e| e.msg.contains("N >= 2")));
        let no_n = parse("effect x\nAttachment t on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XY)").unwrap_err();
        assert!(no_n.iter().any(|e| e.msg.contains("`<name>[N]`")));
        let group = parse("effect x\nlayer fire: ParticleEmitter in nothing[*] { Rate = 0 }").unwrap_err();
        assert!(group.iter().any(|e| e.line == 2 && e.msg.contains("group `nothing` does not exist")));
    }

    #[test]
    fn arc_giant_n_errors_without_allocating() {
        let giant = parse("effect x\nAttachment t[3000000000] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XY)").unwrap_err();
        assert!(giant.iter().any(|e| e.line == 2 && e.msg.contains("arc accepts N up to 1000, got 3000000000")));
        let at_cap = parse(&format!("effect x\nAttachment t[{ARC_N_MAX}] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XY)"));
        assert!(at_cap.is_ok());
    }

    #[test]
    fn arc_non_finite_value_errors_on_line() {
        let swapped = |txt: &str| format!("effect x\nAttachment t[2] on root along arc({txt})");
        let nan = parse(&swapped("c = (0, 1, -3), r = nan, from = 0, to = 90, plane = XY")).unwrap_err();
        assert!(nan.iter().any(|e| e.line == 2 && e.msg.contains("r must be a finite number")));
        let inf = parse(&swapped("c = (0, 1, -3), r = 2, from = -inf, to = 90, plane = XY")).unwrap_err();
        assert!(inf.iter().any(|e| e.line == 2 && e.msg.contains("from must be a finite number")));
        let c_nan = parse(&swapped("c = (nan, 1, -3), r = 2, from = 0, to = 90, plane = XY")).unwrap_err();
        assert!(c_nan.iter().any(|e| e.msg.contains("c must be a finite number")));
        let overflows = parse(&swapped("c = (1e308, 0, 0), r = 1e308, from = 0, to = 90, plane = XY")).unwrap_err();
        assert!(overflows.iter().any(|e| e.msg.contains("falls outside the number range")));
        // Large finite value: num_text's rounding must not produce `inf` in the text.
        let large = parse(&swapped("c = (1e300, 0, 0), r = 1, from = 0, to = 90, plane = XY")).unwrap();
        let pos = match &large.objects[0].parent {
            Parent::Anchor { pos: Some(p), .. } => p.clone(),
            other => panic!("unexpected parent: {other:?}"),
        };
        assert!(!pos.contains("inf") && !pos.to_lowercase().contains("nan"), "pos: {pos}");
        for comp in pos.trim_matches(|ch| ch == '(' || ch == ')').split(',') {
            assert!(comp.trim().parse::<f64>().unwrap().is_finite(), "component: {comp}");
        }
        // Degrees that overflow in `to - from`: error on the arc's line, not a non-finite value in the position.
        let degrees_inf = parse(&swapped("c = (0, 1, -3), r = 2, from = -1e308, to = 1e308, plane = XY")).unwrap_err();
        assert!(degrees_inf.iter().any(|e| e.line == 2 && e.msg.contains("falls outside the number range")));
    }

    #[test]
    fn replicated_layer_and_group_variant() {
        let src = format!("{ARC}\nlayer fire: ParticleEmitter in tube[*] {{ Rate = 0 }}\nlayer ember: variant fire in tube[*] {{ Rate = 5 }}");
        let e = parse(&src).unwrap();
        assert_eq!(e.objects.len(), 12);
        let f3 = object(&e, "fire3");
        assert_eq!(f3.role.as_deref(), Some("fire3"));
        assert_eq!(f3.parent, Parent::Object("tube3".into()));
        assert_eq!(f3.class_name, "ParticleEmitter");
        assert_eq!(prop(f3, "Rate").value, "0");
        let b2 = object(&e, "ember2");
        assert_eq!(b2.variant_of.as_deref(), Some("fire2"));
        assert_eq!(b2.parent, Parent::Object("tube2".into()));
        assert_eq!(prop(b2, "Rate").value, "5");
    }

    #[test]
    fn emit_with_sweep_staggers_copies() {
        let src = format!("{ARC}\nlayer fire: ParticleEmitter in tube[*] {{ Rate = 0 }}\ntimeline {{\n  0.1 emit fire 2 sweep 0.01\n}}");
        let e = parse(&src).unwrap();
        assert_eq!(e.timeline.len(), 4);
        for (k, ev) in e.timeline.iter().enumerate() {
            let expected_t = 0.1 + k as f64 * 0.01;
            assert!((ev.t - expected_t).abs() < 1e-9, "t {} in copy {}", ev.t, k + 1);
            assert_eq!(ev.action, Action::Emit { obj: format!("fire{}", k + 1), n: 2 });
        }
    }

    #[test]
    fn emit_without_sweep_and_tween_set_apply_to_all() {
        let src = format!(
            "{ARC}\nlayer fire: ParticleEmitter in tube[*] {{ Rate = 0 }}\ntimeline {{\n  0.2 emit fire 1\n  0.3 set fire.Rate = 2\n  0.3 tween fire.Size 0 -> 1 0.5\n}}"
        );
        let e = parse(&src).unwrap();
        assert_eq!(e.timeline.len(), 12);
        assert!(e.timeline[..4].iter().all(|ev| ev.t == 0.2));
        assert!(e.timeline[4..8].iter().all(|ev| ev.t == 0.3));
        match &e.timeline[8].action {
            Action::Tween { obj, prop, .. } => assert_eq!((obj.as_str(), prop.as_str()), ("fire1", "Size")),
            other => panic!("expected Tween, got {other:?}"),
        }
        assert_eq!(e.timeline[11].action, Action::Tween { obj: "fire4".into(), prop: "Size".into(), from: "0".into(), to: "1".into(), dur: 0.5, style: None, direction: None });
    }

    #[test]
    fn sweep_only_on_replicated_layer() {
        let errors = parse("effect x\nParticleEmitter core in r\ntimeline {\n  0 emit core 2 sweep 0.01\n}").unwrap_err();
        assert!(errors.iter().any(|e| e.line == 4 && e.msg.contains("sweep only applies to a replicated layer")));
    }

    #[test]
    fn mesh_declaration_is_read_with_its_line() {
        let source = "effect x\nmesh wave = ring(radius = 1, thickness = 0.2)\n\
            MeshPart w on root at (0, 2, -5) { Mesh = wave, Material = Neon, Color = #7FD4FF, Size = (4, 0.8, 4), Transparency = 0 }";
        let e = parse(source).unwrap();
        assert_eq!(
            e.meshes,
            vec![MeshDecl {
                line: 2,
                name: "wave".into(),
                shape: "ring".into(),
                params: vec![("radius".into(), 1.0), ("thickness".into(), 0.2)],
            }]
        );
        assert_eq!(e.objects[0].class_name, "MeshPart");
        assert_eq!(e.objects[0].props.len(), 5);
        assert_eq!(e.objects[0].props[0], RawProp { line: 3, name: "Mesh".into(), value: "wave".into() });
    }

    #[test]
    fn mesh_without_parameters() {
        let e = parse("effect x\nmesh ring1 = ring()").unwrap();
        assert_eq!(e.meshes[0].shape, "ring");
        assert!(e.meshes[0].params.is_empty());
    }

    #[test]
    fn mesh_malformed_errors_on_its_line() {
        for bad in ["mesh wave ring(radius = 1)", "mesh wave = ring radius", "mesh wave = ring(radius)", "mesh wave = ring(radius = abc)"] {
            let errors = parse(&format!("effect x\n{bad}")).unwrap_err();
            assert!(errors.iter().any(|e| e.line == 2), "{bad}: {errors:?}");
        }
    }
}

//! `glint mcp`: MCP server over stdio (JSON-RPC, one message per line). Each tool runs the program itself
//! with the matching command line and returns "exit: N" + stdout + stderr.
// ponytail: hand-written JSON-RPC with serde_json; switch to rmcp if we need more than tools.

use serde_json::{Value, json};
use std::io::{BufRead, Write};

/// Runs the program itself with `args` and returns "exit: N" + stdout + stderr.
fn run_cli(args: &[&str]) -> String {
    match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(args).output()) {
        Ok(out) => format!(
            "exit: {}\n{}{}",
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        Err(e) => format!("exit: -1\nglint: could not run the CLI: {e}\n"),
    }
}

fn tools() -> Value {
    let file = json!({"type": "string", "description": "Path to the .glint file"});
    let out = json!({"type": "string", "description": "Output folder (default .glint/)"});
    json!([
        {"name": "spec", "description": "Format of .glint and topics (particle, creation)",
         "inputSchema": {"type": "object", "properties": {"topic": {"type": "string"}}}},
        {"name": "run", "description": "Generates textures, checks, draws a preview and measures a .glint effect; with ref, compares it with the reference",
         "inputSchema": {"type": "object", "properties": {"file": file, "out": out,
                         "ref": {"type": "string", "description": "Name of a reference (ref add)"},
                         "background": {"type": "string", "enum": ["light", "dark"], "description": "Preview background (default light)"},
                         "camera": {"type": "string", "description": "Camera <px,py,pz>:<ax,ay,az>[:fov] (default 2.5,4,6:0,1.5,-3.5:70)"}},
                         "required": ["file"]}},
        {"name": "tex", "description": "Generates the textures (flipbooks) described in a .glint file",
         "inputSchema": {"type": "object", "properties": {"file": file, "out": out}, "required": ["file"]}},
        {"name": "ref", "description": "Video reference: add saves the fingerprint, list lists, show shows",
         "inputSchema": {"type": "object", "properties": {
             "action": {"type": "string", "enum": ["add", "list", "show"]},
             "name": {"type": "string", "description": "Reference name (letters, numbers, - and _)"},
             "video": {"type": "string", "description": "Reference video (add only)"},
             "range": {"type": "string", "description": "Interval a-b in seconds (add only)"}},
             "required": ["action"]}},
        {"name": "export", "description": "Writes the .glint effect as a Luau ModuleScript",
         "inputSchema": {"type": "object", "properties": {"file": file, "luau": {"type": "string"}},
                         "required": ["file", "luau"]}},
    ])
}

fn call(name: &str, a: &Value) -> String {
    let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (file, out) = (s("file"), s("out"));
    let with_out = |cmd: &str| {
        if out.is_empty() { run_cli(&[cmd, &file]) } else { run_cli(&[cmd, &file, "--out", &out]) }
    };
    match name {
        "spec" if s("topic").is_empty() => run_cli(&["spec"]),
        "spec" => run_cli(&["spec", "--topic", &s("topic")]),
        "run" => {
            let mut args = vec!["run", file.as_str()];
            if !out.is_empty() {
                args.extend(["--out", out.as_str()]);
            }
            let reference = s("ref");
            if !reference.is_empty() {
                args.extend(["--ref", reference.as_str()]);
            }
            let (background, camera) = (s("background"), s("camera"));
            if !background.is_empty() {
                args.extend(["--background", background.as_str()]);
            }
            if !camera.is_empty() {
                args.extend(["--camera", camera.as_str()]);
            }
            run_cli(&args)
        }
        "tex" => with_out("tex"),
        "ref" => {
            let (action, ref_name, video, range) = (s("action"), s("name"), s("video"), s("range"));
            let mut args = match action.as_str() {
                "add" => vec!["ref", "add", ref_name.as_str(), video.as_str()],
                "list" => vec!["ref", "list"],
                "show" => vec!["ref", "show", ref_name.as_str()],
                _ => return format!("exit: 2\nunknown action: `{action}` (use add, list or show)\n"),
            };
            if action == "add" && !range.is_empty() {
                args.extend(["--range", range.as_str()]);
            }
            run_cli(&args)
        }
        "export" => run_cli(&["export", &file, "--luau", &s("luau")]),
        _ => format!("exit: 2\nunknown tool: {name}\n"),
    }
}

/// Reply to a message; None for notifications.
fn respond(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let p = &msg["params"];
    let r = match msg["method"].as_str().unwrap_or("") {
        "initialize" => Ok(json!({
            "protocolVersion": p["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "glint", "version": env!("CARGO_PKG_VERSION")}
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => {
            let text = call(p["name"].as_str().unwrap_or(""), &p["arguments"]);
            let error = !text.starts_with("exit: 0");
            Ok(json!({"content": [{"type": "text", "text": text}], "isError": error}))
        }
        m => Err(json!({"code": -32601, "message": format!("unknown method: {m}")})),
    };
    Some(match r {
        Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
        Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
    })
}

/// Serves on stdin/stdout until the client closes. Always 0.
pub fn serve() -> i32 {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let resp = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => respond(&msg),
            Err(_) if line.trim().is_empty() => None,
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null,
                                  "error": {"code": -32700, "message": e.to_string()}})),
        };
        if let Some(r) = resp {
            let _ = writeln!(out, "{r}").and_then(|_| out.flush());
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_gets_no_reply_and_bad_method_errors() {
        assert!(respond(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        let r = respond(&json!({"jsonrpc": "2.0", "id": 7, "method": "xyz"})).unwrap();
        assert_eq!(r["error"]["code"], -32601);
        assert_eq!(r["id"], 7);
    }
}

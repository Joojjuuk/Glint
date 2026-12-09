use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// Sends one JSON-RPC message per line and reads the response with the same id (no parser: checks snippets).
fn read_response<R: BufRead>(reader: &mut R) -> String {
    let mut line = String::new();
    reader.read_line(&mut line).expect("read the server response");
    assert!(!line.is_empty(), "server closed the output without responding");
    line
}

#[test]
fn mcp_lists_five_tools_and_calls_spec() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_glint"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start glint mcp");
    let mut input = child.stdin.take().expect("server stdin");
    let mut output = BufReader::new(child.stdout.take().expect("server stdout"));

    writeln!(
        input,
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-11-25","capabilities":{{}},"clientInfo":{{"name":"test","version":"0"}}}}}}"#
    )
    .unwrap();
    let init = read_response(&mut output);
    assert!(init.contains(r#""id":1"#), "initialize without response: {init}");
    assert!(init.contains(r#""result""#), "initialize failed: {init}");

    writeln!(input, r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#).unwrap();
    writeln!(input, r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list"}}"#).unwrap();
    let list = read_response(&mut output);
    for name in ["spec", "run", "tex", "ref", "export"] {
        assert!(list.contains(&format!(r#""name":"{name}""#)), "missing tool {name}: {list}");
    }

    writeln!(
        input,
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"spec","arguments":{{"topic":"particle"}}}}}}"#
    )
    .unwrap();
    let call = read_response(&mut output);
    assert!(call.contains(r#""id":3"#), "tools/call without response: {call}");
    assert!(call.contains("exit: 0"), "spec particle did not return exit: 0: {call}");
    assert!(call.contains("FlipbookSizeX"), "spec particle without FlipbookSizeX: {call}");

    drop(input);
    let status = child.wait().expect("wait for the server");
    assert!(status.success(), "server exited with an error: {status}");
}

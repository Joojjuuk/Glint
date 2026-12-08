//! `glint mcp`: servidor MCP por stdio (JSON-RPC, uma mensagem por linha). Cada ferramenta roda o próprio
//! executável com a linha de comando correspondente e devolve "saida: N" + stdout + stderr.
// ponytail: JSON-RPC à mão com serde_json; trocar por rmcp se precisar de recursos além de tools.

use serde_json::{Value, json};
use std::io::{BufRead, Write};

/// Roda o próprio executável com `args` e devolve "saida: N" + stdout + stderr.
fn rodar_cli(args: &[&str]) -> String {
    match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(args).output()) {
        Ok(out) => format!(
            "saida: {}\n{}{}",
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        Err(e) => format!("saida: -1\nglint: não consegui rodar a CLI: {e}\n"),
    }
}

fn ferramentas() -> Value {
    let arq = json!({"type": "string", "description": "Caminho do arquivo .glint"});
    let saida = json!({"type": "string", "description": "Pasta de saída (padrão .glint/)"});
    json!([
        {"name": "spec", "description": "Formato do .glint e tópicos (particle, criacao)",
         "inputSchema": {"type": "object", "properties": {"topic": {"type": "string"}}}},
        {"name": "run", "description": "Gera texturas, verifica, desenha prévia e mede um efeito .glint",
         "inputSchema": {"type": "object", "properties": {"arquivo": arq, "saida": saida}, "required": ["arquivo"]}},
        {"name": "tex", "description": "Gera as texturas (flipbooks) descritas num .glint",
         "inputSchema": {"type": "object", "properties": {"arquivo": arq, "saida": saida}, "required": ["arquivo"]}},
        {"name": "ref", "description": "Comparação com referência em vídeo (marco 3)",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "export", "description": "Grava o efeito .glint como ModuleScript Luau",
         "inputSchema": {"type": "object", "properties": {"arquivo": arq, "luau": {"type": "string"}},
                         "required": ["arquivo", "luau"]}},
    ])
}

fn chamar(nome: &str, a: &Value) -> String {
    let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (arq, saida) = (s("arquivo"), s("saida"));
    let com_saida = |cmd: &str| {
        if saida.is_empty() { rodar_cli(&[cmd, &arq]) } else { rodar_cli(&[cmd, &arq, "--saida", &saida]) }
    };
    match nome {
        "spec" if s("topic").is_empty() => rodar_cli(&["spec"]),
        "spec" => rodar_cli(&["spec", "--topic", &s("topic")]),
        "run" => com_saida("run"),
        "tex" => com_saida("tex"),
        "ref" => "saida: 0\ncomparação com vídeo chega no marco 3\n".into(),
        "export" => rodar_cli(&["export", &arq, "--luau", &s("luau")]),
        _ => format!("saida: 2\nferramenta desconhecida: {nome}\n"),
    }
}

/// Resposta para uma mensagem; None para notificações.
fn responder(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let p = &msg["params"];
    let r = match msg["method"].as_str().unwrap_or("") {
        "initialize" => Ok(json!({
            "protocolVersion": p["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "glint", "version": env!("CARGO_PKG_VERSION")}
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": ferramentas()})),
        "tools/call" => {
            let texto = chamar(p["name"].as_str().unwrap_or(""), &p["arguments"]);
            let erro = !texto.starts_with("saida: 0");
            Ok(json!({"content": [{"type": "text", "text": texto}], "isError": erro}))
        }
        m => Err(json!({"code": -32601, "message": format!("método desconhecido: {m}")})),
    };
    Some(match r {
        Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
        Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
    })
}

/// Serve no stdin/stdout até o cliente fechar. Sempre 0.
pub fn servir() -> i32 {
    let mut out = std::io::stdout().lock();
    for linha in std::io::stdin().lock().lines().map_while(Result::ok) {
        let resp = match serde_json::from_str::<Value>(&linha) {
            Ok(msg) => responder(&msg),
            Err(_) if linha.trim().is_empty() => None,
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
mod testes {
    use super::*;

    #[test]
    fn notificacao_nao_responde_e_metodo_ruim_da_erro() {
        assert!(responder(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        let r = responder(&json!({"jsonrpc": "2.0", "id": 7, "method": "xyz"})).unwrap();
        assert_eq!(r["error"]["code"], -32601);
        assert_eq!(r["id"], 7);
    }
}

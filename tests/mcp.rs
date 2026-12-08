use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// Manda uma mensagem JSON-RPC por linha e lê a resposta de mesmo id (sem parser: confere trechos).
fn ler_resposta<R: BufRead>(leitor: &mut R) -> String {
    let mut linha = String::new();
    leitor.read_line(&mut linha).expect("ler resposta do servidor");
    assert!(!linha.is_empty(), "servidor fechou a saída sem responder");
    linha
}

#[test]
fn mcp_lista_cinco_ferramentas_e_chama_spec() {
    let mut filho = Command::new(env!("CARGO_BIN_EXE_glint"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("iniciar glint mcp");
    let mut entrada = filho.stdin.take().expect("stdin do servidor");
    let mut saida = BufReader::new(filho.stdout.take().expect("stdout do servidor"));

    writeln!(
        entrada,
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-11-25","capabilities":{{}},"clientInfo":{{"name":"teste","version":"0"}}}}}}"#
    )
    .unwrap();
    let init = ler_resposta(&mut saida);
    assert!(init.contains(r#""id":1"#), "initialize sem resposta: {init}");
    assert!(init.contains(r#""result""#), "initialize falhou: {init}");

    writeln!(entrada, r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#).unwrap();
    writeln!(entrada, r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list"}}"#).unwrap();
    let lista = ler_resposta(&mut saida);
    for nome in ["spec", "run", "tex", "ref", "export"] {
        assert!(lista.contains(&format!(r#""name":"{nome}""#)), "falta a ferramenta {nome}: {lista}");
    }

    writeln!(
        entrada,
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"spec","arguments":{{"topic":"particle"}}}}}}"#
    )
    .unwrap();
    let chamada = ler_resposta(&mut saida);
    assert!(chamada.contains(r#""id":3"#), "tools/call sem resposta: {chamada}");
    assert!(chamada.contains("saida: 0"), "spec particle não devolveu saida: 0: {chamada}");
    assert!(chamada.contains("FlipbookSizeX"), "spec particle sem FlipbookSizeX: {chamada}");

    drop(entrada);
    let estado = filho.wait().expect("esperar o servidor");
    assert!(estado.success(), "servidor saiu com erro: {estado}");
}

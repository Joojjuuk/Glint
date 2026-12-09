use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn raiz() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Exporta `fonte` com o Glint e roda o .luau no Lune com o mock. Devolve (código, stdout, stderr).
/// `tag` separa o diretório temporário de cada teste (rodam em paralelo no mesmo processo).
fn exporta_e_roda(fonte: &str, tag: &str) -> (Option<i32>, String, String) {
    let lune_ok = Command::new("lune").arg("--version").output().map(|o| o.status.success());
    assert!(
        matches!(lune_ok, Ok(true)),
        "lune 0.10.5 não está no PATH; o teste de Luau precisa dele"
    );

    let tmp: PathBuf = std::env::temp_dir().join(format!("glint-export-luau-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("não consegui criar diretório temporário");

    let glint_file = tmp.join("a.glint");
    let luau_file = tmp.join("x.luau");
    fs::write(&glint_file, fonte).expect("não consegui escrever a cópia");

    let export = Command::new(env!("CARGO_BIN_EXE_glint"))
        .arg("export")
        .arg(&glint_file)
        .arg("--luau")
        .arg(&luau_file)
        .output()
        .expect("não consegui rodar o glint");
    assert_eq!(export.status.code(), Some(0), "export falhou:\n{}", String::from_utf8_lossy(&export.stderr));

    let run = Command::new("lune")
        .arg("run")
        .arg(raiz().join("tests/luau/mock.luau"))
        .arg(&luau_file)
        .output()
        .expect("não consegui rodar o lune");
    let _ = fs::remove_dir_all(&tmp);
    (
        run.status.code(),
        String::from_utf8_lossy(&run.stdout).into_owned(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
    )
}

/// Valor do fato `chave=valor` na saída do mock.
fn fato(saida: &str, chave: &str) -> String {
    saida
        .lines()
        .find_map(|l| l.strip_prefix(chave).and_then(|r| r.strip_prefix('=')))
        .map(str::to_string)
        .unwrap_or_else(|| panic!("falta `{chave}` na saída:\n{saida}"))
}

#[test]
fn luau_exportado_roda_no_lune_e_dispara_emits_por_marca() {
    // Cópia do slash_m0 com uma timeline: duas marcas (0 e 0.3) entram pelo mock.
    let mut fonte = fs::read_to_string(raiz().join("examples/slash_m0.glint")).expect("sem slash_m0");
    fonte.push_str(
        "\nper hit {\n  timeline {\n    0.00  emit core 1, emit shadow 1, emit wind 4, emit sparks 30\n  }\n}\n",
    );
    let (codigo, saida, erros_lune) = exporta_e_roda(&fonte, "slash");

    assert_eq!(codigo, Some(0), "lune saiu com erro:\n{erros_lune}\n{saida}");
    assert!(erros_lune.trim().is_empty(), "lune escreveu em stderr:\n{erros_lune}");

    assert_eq!(fato(&saida, "erro"), "nenhum", "o Luau exportado falhou:\n{saida}");
    assert_eq!(fato(&saida, "emit.core"), "2", "saída:\n{saida}");
    assert_eq!(fato(&saida, "emit.sparks"), "60", "saída:\n{saida}");
    let destruidas: u32 = fato(&saida, "destruidas").parse().expect("destruidas não é número");
    assert!(destruidas > 0, "a limpeza automática não destruiu nada:\n{saida}");
}

#[test]
fn marco2_exportado_roda_no_lune_e_destroi_tudo() {
    let fonte = fs::read_to_string(raiz().join("examples/milestone2.glint")).expect("sem milestone2");
    let (codigo, saida, erros_lune) = exporta_e_roda(&fonte, "milestone2");

    assert_eq!(codigo, Some(0), "lune saiu com erro:\n{erros_lune}\n{saida}");
    assert!(erros_lune.trim().is_empty(), "lune escreveu em stderr:\n{erros_lune}");

    assert_eq!(fato(&saida, "erro"), "nenhum", "o Luau exportado falhou:\n{saida}");
    // milestone2.glint declara 10 objetos: Part, 2 Attachment, SpecialMesh, Decal, Beam, Trail, Highlight e 2 efeitos de tela.
    assert_eq!(fato(&saida, "criadas"), "10", "saída:\n{saida}");
    // Nada fica vivo depois da limpeza automática: Parts, Highlight e efeitos de tela inclusive.
    assert_eq!(fato(&saida, "destruidas"), "10", "saída:\n{saida}");
    assert_eq!(fato(&saida, "vivas"), "0", "saída:\n{saida}");
}

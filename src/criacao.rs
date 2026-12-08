//! Módulo de Criação (PLANO §6): lê a pasta de dados `criacao/`. Só lê, nunca grava.

use std::fs;
use std::path::{Path, PathBuf};

const DESLIGADA: &str = "Criação desligada ou não encontrada (pasta criacao/ ou GLINT_CRIACAO)";

/// Pasta da Criação: GLINT_CRIACAO, se definida; senão `criacao` relativa ao diretório atual.
fn pasta() -> Option<PathBuf> {
    let p = std::env::var_os("GLINT_CRIACAO").map_or_else(|| PathBuf::from("criacao"), PathBuf::from);
    p.is_dir().then_some(p)
}

/// Roda `f` na pasta da Criação. 0 = ok, 1 = pasta ausente ou nome inexistente.
fn com_pasta(f: impl FnOnce(&Path) -> Result<String, String>) -> i32 {
    let Some(dir) = pasta() else {
        eprintln!("{DESLIGADA}");
        return 1;
    };
    match f(&dir) {
        Ok(texto) => {
            print!("{texto}");
            0
        }
        Err(msg) => {
            eprintln!("glint: {msg}");
            1
        }
    }
}

/// `glint criacao receita|principio|estilo ...`. 0 = ok, 1 = pasta ausente ou nome inexistente, 2 = uso.
pub fn executar(args: &[&str]) -> i32 {
    match args {
        ["receita", tipo] => com_pasta(|d| receita(d, tipo, None)),
        ["receita", tipo, "--style", estilo] => com_pasta(|d| receita(d, tipo, Some(estilo))),
        ["principio", id] => com_pasta(|d| achar(d, "principios", id)),
        ["estilo", nome] => com_pasta(|d| achar(d, "estilos", nome)),
        _ => {
            eprint!("{}", super::USO);
            2
        }
    }
}

/// `glint spec --topic criacao`: fluxo.md e as listas de ids.
pub fn spec() -> i32 {
    com_pasta(spec_criacao)
}

/// Conteúdo de `<sub>/<nome>.md`. Nome inexistente: erro com os nomes disponíveis em `<sub>/`.
fn achar(dir: &Path, sub: &str, nome: &str) -> Result<String, String> {
    let pasta = dir.join(sub);
    let arq = pasta.join(format!("{nome}.md"));
    if nome.contains(['/', '\\']) || !arq.is_file() {
        let disp = lista(&nomes(&pasta, "md"));
        return Err(format!("`{nome}` não existe em {sub}/. Disponíveis: {disp}"));
    }
    ler(&arq)
}

/// `receitas/<tipo>.md`; com estilo, depois o `receitas/<tipo>_<estilo>.glint` como partida.
fn receita(dir: &Path, tipo: &str, estilo: Option<&str>) -> Result<String, String> {
    let mut out = com_nl(achar(dir, "receitas", tipo)?);
    let Some(estilo) = estilo else {
        return Ok(out);
    };
    let rec = dir.join("receitas");
    let nome = format!("{tipo}_{estilo}");
    let arq = rec.join(format!("{nome}.glint"));
    if estilo.contains(['/', '\\']) || !arq.is_file() {
        let prefixo = format!("{tipo}_");
        let estilos: Vec<String> = nomes(&rec, "glint")
            .iter()
            .filter_map(|n| n.strip_prefix(prefixo.as_str()))
            .map(str::to_string)
            .collect();
        return Err(format!(
            "receita `{tipo}` não tem o estilo `{estilo}`. Estilos disponíveis: {}",
            lista(&estilos)
        ));
    }
    out.push_str(&format!("--- partida: receitas/{nome}.glint\n"));
    out.push_str(&com_nl(ler(&arq)?));
    Ok(out)
}

fn spec_criacao(dir: &Path) -> Result<String, String> {
    let mut out = com_nl(ler(&dir.join("fluxo.md"))?);
    out.push_str(&format!("principios: {}\n", lista(&nomes(&dir.join("principios"), "md"))));
    out.push_str(&format!("estilos: {}\n", lista(&nomes(&dir.join("estilos"), "md"))));
    out.push_str(&format!("receitas: {}\n", lista(&nomes(&dir.join("receitas"), "md"))));
    Ok(out)
}

/// Nomes sem extensão dos arquivos `.ext` de `pasta`, ordenados. Pasta ilegível = vazio.
fn nomes(pasta: &Path, ext: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(pasta)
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

fn lista(v: &[String]) -> String {
    if v.is_empty() { "(nenhum)".into() } else { v.join(", ") }
}

fn ler(arq: &Path) -> Result<String, String> {
    fs::read_to_string(arq).map_err(|e| format!("não consegui ler {}: {e}", arq.display()))
}

fn com_nl(mut s: String) -> String {
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

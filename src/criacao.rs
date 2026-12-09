//! Módulo de Criação (PLANO §6): lê a pasta de dados `creation/` e grava só `.glint/config`
//! (`glint config criacao on|off`).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const DESLIGADA: &str = "Criação desligada ou não encontrada (pasta creation/ ou GLINT_CRIACAO)";
const DESLIGADA_CONFIG: &str = "Criação desligada (glint config criacao on para ligar)";
const CONFIG: &str = ".glint/config";

/// A Criação está ligada? Sem `.glint/config` (ou sem a linha `criacao = off`), vale on.
/// Config que existe mas não se lê (permissão, diretório, UTF-8 inválido) avisa em stderr e vale on.
pub fn ligada() -> bool {
    let texto = match fs::read_to_string(CONFIG) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => return true,
        Err(e) => {
            eprintln!("glint: não consegui ler {CONFIG} ({e}); Criação ligada");
            return true;
        }
    };
    !texto.lines().any(|l| l.split_once('=').is_some_and(|(k, v)| k.trim() == "criacao" && v.trim() == "off"))
}

/// `glint config` (mostra o estado) e `glint config criacao on|off` (grava `.glint/config`).
/// 0 = ok, 1 = erro ao gravar, 2 = uso.
pub fn config(args: &[&str]) -> i32 {
    match args {
        [] => {
            println!("criacao = {}", if ligada() { "on" } else { "off" });
            0
        }
        ["criacao", valor @ ("on" | "off")] => {
            let gravar = fs::create_dir_all(".glint").and_then(|()| fs::write(CONFIG, format!("criacao = {valor}\n")));
            if let Err(e) = gravar {
                eprintln!("glint: não consegui gravar {CONFIG}: {e}");
                return 1;
            }
            println!("criacao = {valor}");
            0
        }
        _ => {
            eprint!("{}", super::USAGE);
            2
        }
    }
}

/// Pasta da Criação: GLINT_CRIACAO, se definida; senão `creation` relativa ao diretório atual.
fn pasta() -> Option<PathBuf> {
    let p = std::env::var_os("GLINT_CRIACAO").map_or_else(|| PathBuf::from("creation"), PathBuf::from);
    p.is_dir().then_some(p)
}

/// Roda `f` na pasta da Criação. 0 = ok, 1 = pasta ausente ou nome inexistente.
/// Com a Criação desligada na config, só avisa e sai 0.
fn com_pasta(f: impl FnOnce(&Path) -> Result<String, String>) -> i32 {
    if !ligada() {
        println!("{DESLIGADA_CONFIG}");
        return 0;
    }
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
/// Com a Criação desligada, avisa e sai 0, inclusive com argumentos inválidos.
pub fn executar(args: &[&str]) -> i32 {
    if !ligada() {
        println!("{DESLIGADA_CONFIG}");
        return 0;
    }
    match args {
        ["receita", tipo] => com_pasta(|d| receita(d, tipo, None)),
        ["receita", tipo, "--style", estilo] => com_pasta(|d| receita(d, tipo, Some(estilo))),
        ["principio", id] => com_pasta(|d| achar(d, "principles", id)),
        ["estilo", nome] => com_pasta(|d| achar(d, "styles", nome)),
        _ => {
            eprint!("{}", super::USAGE);
            2
        }
    }
}

/// `glint spec --topic criacao`: workflow.md e as listas de ids.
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

/// `recipes/<tipo>.md`; com estilo, depois o `recipes/<tipo>_<estilo>.glint` como partida.
fn receita(dir: &Path, tipo: &str, estilo: Option<&str>) -> Result<String, String> {
    let mut out = com_nl(achar(dir, "recipes", tipo)?);
    let Some(estilo) = estilo else {
        return Ok(out);
    };
    let rec = dir.join("recipes");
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
    out.push_str(&format!("--- partida: recipes/{nome}.glint\n"));
    out.push_str(&com_nl(ler(&arq)?));
    Ok(out)
}

fn spec_criacao(dir: &Path) -> Result<String, String> {
    let mut out = com_nl(ler(&dir.join("workflow.md"))?);
    out.push_str(&format!("principios: {}\n", lista(&nomes(&dir.join("principles"), "md"))));
    out.push_str(&format!("estilos: {}\n", lista(&nomes(&dir.join("styles"), "md"))));
    out.push_str(&format!("receitas: {}\n", lista(&nomes(&dir.join("recipes"), "md"))));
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

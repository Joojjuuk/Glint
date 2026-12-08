mod assets;
mod check;
mod desenho;
mod esquema;
mod exportar;
mod formato;
mod imagem;
mod previa;
mod render;
mod sim;
mod textura;
mod validar;
mod valor;

use std::path::Path;

use esquema::Tipo;

const USO: &str = "uso: glint check <arquivo>\n     glint spec [--topic particle]\n     glint tex <arquivo.glint> [--saida <pasta>]\n     glint tex validar <arquivo.png> --grid <c>x<l> [--sem-tinta]\n     glint assets ligar <arquivo.glint> <textura[.camada]> <id>\n     glint export <efeito.glint> --luau <saida.luau>\n";

const SPEC_FORMATO: &str = "\
Formato (marco 0):
  effect <nome>
  Attachment <nome> on <ancora> [at (x,y,z)] [{ Prop = valor, ... }]
  layer <papel>: ParticleEmitter in <attachment> { Prop = valor, ... }
  <Classe> <nome> in <pai> { ... }
Âncoras: root, hand, weapon.base, weapon.tip, target, world
Tipos:
  NumberRange     0.3..0.4
  NumberSequence  [0:3, 0.4:6~1, 1:7]   (~ = envelope)
  ColorSequence   [0:#FFFFFF, 1:#B48CFF]
  Color3          #B48CFF
  Vector3         (0, 2.5, -4.5)
  Enum            pelo nome do item (ex.: Grid4x4)
Sequências: 2 a 20 pontos; começa em 0; termina em 1.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let partes: Vec<&str> = args.iter().map(String::as_str).collect();
    let codigo = match partes.as_slice() {
        ["check", arquivo] => checar_arquivo(arquivo),
        ["spec"] => {
            print!("{}{SPEC_FORMATO}", cabecalho());
            0
        }
        ["spec", "--topic", "particle"] => {
            print!("{}", spec_particle());
            0
        }
        ["tex", "validar", resto @ ..] => validar_png(resto),
        ["tex", resto @ ..] => gerar_tex(resto),
        ["assets", "ligar", resto @ ..] => ligar_asset(resto),
        ["export", arq, "--luau", saida] => exportar_luau(arq, saida),
        _ => {
            eprint!("{USO}");
            2
        }
    };
    std::process::exit(codigo);
}

/// Imprime os apontamentos do arquivo. 0 = limpo ou só avisos, 1 = há erro, 2 = ilegível.
fn checar_arquivo(caminho: &str) -> i32 {
    let fonte = match std::fs::read_to_string(caminho) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: não consegui ler {caminho}: {e}");
            return 2;
        }
    };
    let msgs = check::checar(&fonte);
    if msgs.is_empty() {
        return 0;
    }
    print!("{}", check::formatar(caminho, &msgs));
    if msgs.iter().any(|m| m.nivel == check::Nivel::Erro) { 1 } else { 0 }
}

/// `glint tex <arquivo> [--saida <pasta>]`: lê, desenha, salva uma folha por `out` e valida.
/// 0 = sem Erro, 1 = erro no arquivo ou em alguma folha, 2 = uso ou arquivo ilegível.
fn gerar_tex(args: &[&str]) -> i32 {
    let (arquivo, saida) = match args {
        [arq] => (*arq, ".glint/tex"),
        [arq, "--saida", pasta] => (*arq, *pasta),
        _ => {
            eprint!("{USO}");
            return 2;
        }
    };
    let fonte = match std::fs::read_to_string(arquivo) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: não consegui ler {arquivo}: {e}");
            return 2;
        }
    };
    let tex = match textura::ler(&fonte) {
        Ok(t) => t,
        Err(erros) => {
            for (linha, msg) in erros {
                println!("ERRO  {arquivo}:{linha}  {msg}");
            }
            return 1;
        }
    };
    let folhas = match desenho::desenhar(&tex) {
        Ok(f) => f,
        Err(msg) => {
            println!("ERRO  {arquivo}  {msg}");
            return 1;
        }
    };
    let mut erro = false;
    for (nome, img) in &folhas {
        let png = Path::new(saida).join(format!("{}_{nome}.png", tex.nome));
        if let Err(e) = imagem::salvar_png(img, &png) {
            eprintln!("glint: {e}");
            return 2;
        }
        let rotulo = png.display().to_string();
        let achados = validar::validar(img, tex.colunas, tex.linhas, true);
        erro |= imprimir_achados(&rotulo, &achados);
        let mudanca = validar::mudanca_forma(img, tex.colunas, tex.linhas);
        println!("folha: {rotulo} · mudança de forma {mudanca:.2}");
    }
    if erro { 1 } else { 0 }
}

/// `glint tex validar <arquivo.png> --grid <c>x<l> [--sem-tinta]`: confere uma folha pronta.
/// 0 = sem Erro, 1 = há Erro, 2 = uso ou PNG ilegível.
fn validar_png(args: &[&str]) -> i32 {
    let (arquivo, grade, tingida) = match args {
        [arq, "--grid", g] => (*arq, *g, true),
        [arq, "--grid", g, "--sem-tinta"] => (*arq, *g, false),
        _ => {
            eprint!("{USO}");
            return 2;
        }
    };
    let Some((colunas, linhas)) = grade_de(grade) else {
        eprint!("{USO}");
        return 2;
    };
    let img = match imagem::abrir_png(Path::new(arquivo)) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("glint: {e}");
            return 2;
        }
    };
    let achados = validar::validar(&img, colunas, linhas, tingida);
    let erro = imprimir_achados(arquivo, &achados);
    let mudanca = validar::mudanca_forma(&img, colunas, linhas);
    println!("folha: {arquivo} · mudança de forma {mudanca:.2}");
    if erro { 1 } else { 0 }
}

/// `glint assets ligar <efeito.glint> <textura[.camada]> <id>`: grava o id em `assets.txt` ao lado do .glint.
/// 0 = ligado, 1 = textura não declarada ou .glint com erro, 2 = uso, id inválido ou arquivo ilegível.
fn ligar_asset(args: &[&str]) -> i32 {
    let &[arquivo, textura, id] = args else {
        eprint!("{USO}");
        return 2;
    };
    let fonte = match std::fs::read_to_string(arquivo) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: não consegui ler {arquivo}: {e}");
            return 2;
        }
    };
    let efeito = match formato::ler(&fonte) {
        Ok(e) => e,
        Err(erros) => {
            for e in erros {
                println!("ERRO  {arquivo}:{}  {}", e.linha, e.msg);
            }
            return 1;
        }
    };
    let base = textura.split_once('.').map_or(textura, |(b, _)| b);
    if !efeito.texturas.iter().any(|t| t.nome == base) {
        println!("ERRO  {arquivo}  textura `{base}` não declarada");
        return 1;
    }
    let pasta = Path::new(arquivo).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let normal = match assets::normalizar_id(id) {
        Ok(n) => n,
        Err(e) => {
            eprintln!("glint: {e}");
            return 2;
        }
    };
    if let Err(e) = assets::ligar(pasta, textura, id) {
        eprintln!("glint: {e}");
        return 2;
    }
    println!("ligado: {textura} = {normal}");
    0
}

/// `glint export <efeito.glint> --luau <saida.luau>`: check, confere o id de cada textura e grava o ModuleScript.
/// 0 = gravado, 1 = erro no .glint ou textura sem id, 2 = arquivo ilegível ou não gravável.
fn exportar_luau(arquivo: &str, saida: &str) -> i32 {
    let fonte = match std::fs::read_to_string(arquivo) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: não consegui ler {arquivo}: {e}");
            return 2;
        }
    };
    let msgs = check::checar(&fonte);
    if !msgs.is_empty() {
        print!("{}", check::formatar(arquivo, &msgs));
    }
    if msgs.iter().any(|m| m.nivel == check::Nivel::Erro) {
        return 1;
    }
    // Sem Erro do check, o formato lê: check já devolve os erros de sintaxe como Erro.
    let Ok(efeito) = formato::ler(&fonte) else {
        return 1;
    };
    let pasta = Path::new(arquivo).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let ids = assets::ler(pasta);
    let luau = match exportar::gerar(&efeito, &ids, arquivo) {
        Ok(t) => t,
        Err(erros) => {
            for (linha, msg) in erros {
                println!("ERRO  {arquivo}:{linha}  {msg}");
            }
            return 1;
        }
    };
    if let Err(e) = std::fs::write(saida, luau) {
        eprintln!("glint: não consegui gravar {saida}: {e}");
        return 2;
    }
    println!("luau: {saida}");
    0
}

/// `<c>x<l>` com c e l maiores que 0.
fn grade_de(s: &str) -> Option<(u32, u32)> {
    let (c, l) = s.split_once('x')?;
    let (c, l) = (c.parse::<u32>().ok()?, l.parse::<u32>().ok()?);
    (c > 0 && l > 0).then_some((c, l))
}

/// Imprime os achados de uma folha. Devolve true se algum é Erro.
fn imprimir_achados(png: &str, achados: &[validar::Achado]) -> bool {
    let mut erro = false;
    for a in achados {
        let grav = match a.gravidade {
            validar::Gravidade::Erro => {
                erro = true;
                "ERRO"
            }
            validar::Gravidade::Aviso => "AVISO",
        };
        // validar.rs já escreve "quadro N ..." (N = índice + 1) nos achados de margem; nesses,
        // não repete o prefixo. Os demais (ex.: "primeiro quadro vazio") ganham "quadro N: ".
        let texto = match a.quadro {
            Some(q) if !a.texto.starts_with("quadro ") => format!("quadro {}: {}", q + 1, a.texto),
            _ => a.texto.clone(),
        };
        println!("{grav:<5} {png}  {texto}");
        println!("      fonte: {}", a.fonte);
    }
    erro
}

fn cabecalho() -> String {
    format!("fonte: {}; limites: docs create.roblox.com (2026-12-07)\n", esquema::versao())
}

fn spec_particle() -> String {
    let mut s = cabecalho();
    for classe in ["Attachment", "ParticleEmitter"] {
        s.push_str(&format!("\n{classe}\n"));
        for (nome, prop) in esquema::props(classe) {
            s.push_str(&format!("{nome}: {}", sintaxe(&prop.tipo)));
            if let Some(l) = esquema::limite(classe, &nome) {
                s.push_str(&format!(" [{}..{}]", fmt_opt(l.min), fmt_opt(l.max)));
            }
            s.push('\n');
        }
    }
    s
}

fn fmt_opt(v: Option<f64>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

fn sintaxe(tipo: &Tipo) -> String {
    match tipo {
        Tipo::Numero => "número".into(),
        Tipo::Inteiro => "inteiro".into(),
        Tipo::Bool => "true|false".into(),
        Tipo::Texto => "\"texto\"".into(),
        Tipo::Conteudo => "rbxassetid://id".into(),
        Tipo::Color3 => "#RRGGBB".into(),
        Tipo::Vector3 => "(x, y, z)".into(),
        Tipo::Vector2 => "(x, y)".into(),
        Tipo::NumberRange => "a..b".into(),
        Tipo::NumberSequence => "[t:v~e, ...]".into(),
        Tipo::ColorSequence => "[t:#RRGGBB, ...]".into(),
        Tipo::Enum(n) => esquema::itens_enum(n).join("|"),
        Tipo::Outro(n) => format!("({n}, não aceito)"),
    }
}

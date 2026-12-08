mod check;
mod desenho;
mod esquema;
mod formato;
mod imagem;
mod textura;
mod validar;
mod valor;

use esquema::Tipo;

const USO: &str = "uso: glint check <arquivo>\n     glint spec [--topic particle]\n";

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

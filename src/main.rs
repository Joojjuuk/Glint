mod assets;
mod check;
mod criacao;
mod drawing;
mod schema;
mod exportar;
mod format;
mod impressao;
mod importar;
mod image;
mod mcp;
mod preview;
mod referencia;
// Temporary bridge until referencia.rs is translated (F07): remove it when that file becomes reference.rs.
mod reference {
    pub use crate::referencia::{QuadroRef as RefFrame, quadro_ref as ref_frame};
}
mod render;
mod sim;
mod texture;
mod track;
mod validate;
mod value;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use schema::Type;

const USO: &str = "uso: glint check <arquivo>
     glint spec [--topic particle|criacao]
     glint run <efeito.glint> [--saida <pasta>] [--dur <s>] [--trilha <t.csv>] [--ref <nome>]
                              [--fundo claro|escuro] [--camera <px,py,pz>:<ax,ay,az>[:fov]]
     glint tex <arquivo.glint> [--saida <pasta>]
     glint tex validar <arquivo.png> --grid <c>x<l> [--sem-tinta]
     glint tex importar <saida.png> --grid <c>x<l> (<quadro.png>... | --preto <p1.png>... --branco <b1.png>...)
     glint assets ligar <arquivo.glint> <textura[.camada]> <id>
     glint assets subir <efeito.glint> [--so <textura>] [--seco]
     glint ref add <nome> <video> [--trecho a-b]
     glint ref list
     glint ref show <nome>
     glint export <efeito.glint> --luau <saida.luau>
     glint export <efeito.glint> --rbxmx <saida.rbxmx>
     glint import <modelo.rbxmx> [-o <saida.glint>]
     glint mcp                        (servidor MCP por stdio)
     glint criacao receita <tipo> [--style <estilo>]
     glint criacao principio <id>
     glint criacao estilo <nome>
     glint config [criacao on|off]
  (a pasta da Criação é GLINT_CRIACAO, se definida, senão creation/)
";

/// Texturas prontas por chave: `nome` (primeiro out ou o PNG), `nome.out` ou o `nome` de um PNG.
type Mapa = HashMap<String, image::Image>;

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
        ["spec", "--topic", "criacao"] => criacao::spec(),
        ["criacao", resto @ ..] => criacao::executar(resto),
        ["config", resto @ ..] => criacao::config(resto),
        ["tex", "validar", resto @ ..] => validar_png(resto),
        ["tex", "importar", resto @ ..] => importar_tex(resto),
        ["tex", resto @ ..] => gerar_tex(resto),
        ["assets", "ligar", resto @ ..] => ligar_asset(resto),
        ["assets", "subir", resto @ ..] => assets::subir(resto),
        ["ref", resto @ ..] => ref_cmd(resto),
        ["export", arq, "--luau", saida] => exportar_luau(arq, saida),
        ["export", arq, "--rbxmx", saida] => exportar_rbxmx(arq, saida),
        ["import", arq] => importar_rbxmx(arq, None),
        ["import", arq, "-o", saida] => importar_rbxmx(arq, Some(saida)),
        ["run", resto @ ..] => rodar(resto),
        ["mcp"] => mcp::servir(),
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
        [arq, "--saida" | "--out", pasta] => (*arq, *pasta),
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
    let tex = match texture::parse(&fonte) {
        Ok(t) => t,
        Err(erros) => {
            for (linha, msg) in erros {
                println!("ERRO  {arquivo}:{linha}  {msg}");
            }
            return 1;
        }
    };
    let folhas = match drawing::draw(&tex) {
        Ok(f) => f,
        Err(msg) => {
            println!("ERRO  {arquivo}  {msg}");
            return 1;
        }
    };
    let mut erro = false;
    for (nome, img) in &folhas {
        let png = Path::new(saida).join(format!("{}_{nome}.png", tex.name));
        if let Err(e) = image::save_png(img, &png) {
            eprintln!("glint: {e}");
            return 2;
        }
        let rotulo = png.display().to_string();
        let achados = validate::validate(img, tex.columns, tex.rows, tex.tinted(nome));
        erro |= imprimir_achados(&rotulo, &achados);
        let mudanca = validate::shape_change(img, tex.columns, tex.rows);
        println!("folha: {rotulo} · mudança de forma {mudanca:.2}");
    }
    if erro { 1 } else { 0 }
}

/// `glint run <efeito.glint> [--saida <pasta>] [--dur <s>] [--ref <nome>]`: check, texturas, prévia e números.
/// 0 = ok, 1 = Erro no efeito, numa textura ou numa folha, ou referência inexistente,
/// 2 = uso ou arquivo ilegível.
fn rodar(args: &[&str]) -> i32 {
    let Some((&arquivo, resto)) = args.split_first() else {
        eprint!("{USO}");
        return 2;
    };
    let Some((saida, dur, trilha_csv, ref_nome, enq)) = opcoes_run(resto) else {
        eprint!("{USO}");
        return 2;
    };
    // A referência é lida antes da simulação: nome errado falha sem gastar a prévia.
    let ref_carregada = match ref_nome.map(carregar_ref).transpose() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("glint: {e}");
            return 1;
        }
    };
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
    let efeito = match format::parse(&fonte) {
        Ok(e) => e,
        Err(erros) => {
            for e in erros {
                println!("ERRO  {arquivo}:{}  {}", e.line, e.msg);
            }
            return 1;
        }
    };

    let pasta = saida.map(PathBuf::from).unwrap_or_else(|| Path::new(".glint").join(&efeito.name));
    let base = Path::new(arquivo).parent().unwrap_or(Path::new(""));
    let mut mapa: Mapa = HashMap::new();
    let mut impressoes_tex = Vec::new();
    let mut erro = false;
    for t in &efeito.textures {
        let caminho = base.join(&t.path);
        if !caminho.exists() {
            println!("ERRO  {arquivo}:{}  textura `{}`: arquivo {} não existe", t.line, t.name, caminho.display());
            return 1;
        }
        if t.path.ends_with(".glint") {
            match textura_glint(&caminho, &t.name, &pasta, &mut mapa, &mut impressoes_tex) {
                Ok(achou) => erro |= achou,
                Err(codigo) => return codigo,
            }
        } else if t.path.ends_with(".png") {
            match image::open_png(&caminho) {
                Ok(img) => {
                    mapa.insert(t.name.clone(), img);
                }
                Err(e) => {
                    println!("ERRO  {arquivo}:{}  textura `{}`: {e}", t.line, t.name);
                    return 1;
                }
            }
        } else {
            println!("ERRO  {arquivo}:{}  textura `{}`: use .glint ou .png", t.line, t.name);
            return 1;
        }
    }
    if erro {
        return 1;
    }

    // A sim só lê `Texture` como nome declarado ou texto entre aspas. Aqui cada referência
    // vira texto entre aspas com a chave do mapa (`corte` ou `corte.glow`).
    let mut ef = efeito.clone();
    for o in ef.objects.iter_mut().filter(|o| o.class_name == "ParticleEmitter") {
        for p in o.props.iter_mut().filter(|p| p.name == "Texture") {
            let chave = p.value.trim().to_string();
            let nome = chave.split('.').next().unwrap_or("");
            if !efeito.textures.iter().any(|t| t.name == nome) {
                continue;
            }
            if !mapa.contains_key(&chave) {
                let camada = chave.split_once('.').map_or("", |(_, c)| c);
                println!("ERRO  {arquivo}:{}  textura `{chave}`: camada `{camada}` não existe em `{nome}`", p.line);
                return 1;
            }
            p.value = format!("\"{chave}\"");
        }
    }

    // A trilha entra na linha do tempo antes de calcular a duração padrão, para cobrir o fim dela.
    if let Some(caminho) = trilha_csv {
        let fonte_trilha = match std::fs::read_to_string(caminho) {
            Ok(f) => f,
            Err(e) => {
                println!("ERRO  {caminho}  não consegui ler a trilha: {e}");
                return 1;
            }
        };
        match track::parse(&fonte_trilha) {
            Ok(movs) => sim::with_track(&mut ef, &movs),
            Err((linha, msg)) => {
                let onde = if linha == 0 { caminho.to_string() } else { format!("{caminho}:{linha}") };
                println!("ERRO  {onde}  {msg}");
                return 1;
            }
        }
    }

    let dur = dur.unwrap_or_else(|| {
        if ef.timeline.is_empty() {
            return 1.0;
        }
        let ultimo = ef.timeline.iter().map(|e| e.t).fold(f64::MIN, f64::max);
        if !ultimo.is_finite() {
            return 1.0;
        }
        (ultimo + 0.8).max(1.0)
    });
    // ponytail: teto fixo de 30 s (900 quadros de 640x360); efeito de VFX passa longe disso.
    if dur > 30.0 {
        eprintln!("ERRO  duração da prévia {dur:.1} s passa do teto de 30 s");
        return 1;
    }
    let s = preview::simulate(&ef, &mapa, dur, 30.0, 640, 360, enq);

    // Folha: até 24 quadros, igualmente espaçados. Densa: todos os quadros dos primeiros 0.3 s.
    let n = s.frames.len();
    let folha_idx: Vec<usize> =
        if n <= 24 { (0..n).collect() } else { (0..24).map(|k| k * (n - 1) / 23).collect() };
    let densa_idx: Vec<usize> = (0..n).filter(|&i| s.times[i] < 0.3 - 1e-9).collect();
    let arq_folha = pasta.join("sheet.png");
    let arq_densa = pasta.join("dense.png");
    let arq_gif = pasta.join("preview.gif");
    let gravar = || -> Result<(), String> {
        image::save_png(&preview::sheet(&sub(&s, &folha_idx), 6, 0.5), &arq_folha)?;
        image::save_png(&preview::sheet(&sub(&s, &densa_idx), 5, 0.5), &arq_densa)?;
        preview::gif(&s, &arq_gif, 30.0)
    };
    if let Err(e) = gravar() {
        eprintln!("glint: {e}");
        return 2;
    }

    let nova = impressao::do_efeito(&s);
    let avisos = match impressao::registrar(Path::new(impressao::ARQUIVO), &efeito.name, nova, impressoes_tex) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("glint: {e}");
            return 2;
        }
    };
    let pico_vivas = s.live.iter().copied().max().unwrap_or(0);
    for aviso in avisos.iter().chain(&impressao::custo(&ef, pico_vivas)) {
        println!("{aviso}");
    }
    println!("---");
    println!("prévia: {} · {} · {}", arq_folha.display(), arq_densa.display(), arq_gif.display());
    println!("efeito: {}", preview::numbers(&s));
    if let Some((quadros_ref, rgb_ref)) = &ref_carregada {
        let nome = ref_nome.unwrap_or_default();
        if let Err(e) = comparar_ref(nome, &efeito.name, &s, quadros_ref, rgb_ref, &pasta) {
            eprintln!("glint: {e}");
            return 2;
        }
    }
    0
}

/// Lê `.glint/refs/<nome>.json` e decodifica de novo o vídeo: o JSON só tem as medidas, não os pixels.
/// Devolve os quadros medidos e os RGB, na mesma ordem.
fn carregar_ref(nome: &str) -> Result<(Vec<referencia::QuadroRef>, Vec<Vec<u8>>), String> {
    if !nome_ref_valido(nome) {
        return Err(format!("nome de referência inválido `{nome}`"));
    }
    let caminho = caminho_ref(nome, ".json");
    if !caminho.exists() {
        return Err(format!("referência `{nome}` não existe (crie com `glint ref add {nome} <vídeo>`)"));
    }
    let texto = std::fs::read_to_string(&caminho).map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
    let (_, _, quadros) = referencia::ler_json(&texto).map_err(|e| format!("{}: {e}", caminho.display()))?;
    let (video, trecho) = referencia::origem(&texto)?;
    let rgb = decodificar(&video, trecho)?;
    Ok((quadros, rgb))
}

/// `--ref`: mede a prévia com as métricas da referência, alinha pelo primeiro pico, imprime a tabela
/// e grava `<pasta>/<efeito>_vs_<nome>.png` (referência em cima, prévia embaixo).
fn comparar_ref(
    nome: &str,
    efeito: &str,
    s: &preview::PreviewOutput,
    quadros_ref: &[referencia::QuadroRef],
    rgb_ref: &[Vec<u8>],
    pasta: &Path,
) -> Result<(), String> {
    if s.frames.is_empty() {
        return Err("sem quadros na prévia para comparar".into());
    }
    let fps = 30.0;
    let medidos = preview::measure(s, fps);
    let (ev_ref, ev_previa) = (referencia::eventos_de(quadros_ref, referencia::FPS), referencia::eventos_de(&medidos, fps));
    // Prévia atrasada por `desloc`: o pico dela cai no do primeiro evento da referência.
    let desloc = match (ev_ref.first(), ev_previa.first()) {
        (Some(a), Some(b)) => {
            let (pr, pp) = (referencia::virgula(a.pico, 2), referencia::virgula(b.pico, 2));
            println!("alinhamento: pico da referência {pr} s · pico da prévia {pp} s");
            a.pico - b.pico
        }
        _ => {
            println!("alinhamento: sem evento em uma das duas; prévia sem deslocamento");
            0.0
        }
    };
    print!("{}", referencia::formatar(&referencia::comparar(quadros_ref, &medidos, referencia::FPS)));

    let n = quadros_ref.len().min(rgb_ref.len());
    let quadros: Vec<(f64, &[u8])> = referencia::instantes(&ev_ref, n, referencia::FPS)
        .into_iter()
        // `t` do JSON é o tempo no vídeo; eventos e prévia contam do início do trecho.
        .map(|i| (quadros_ref[i].t - quadros_ref[0].t, rgb_ref[i].as_slice()))
        .collect();
    let caminho = pasta.join(format!("{efeito}_vs_{nome}.png"));
    image::save_png(&referencia::lado_a_lado(&quadros, s, desloc), &caminho)?;
    println!("lado a lado: {}", caminho.display());
    Ok(())
}

/// `--saida <pasta>`, `--dur <s>`, `--trilha <t.csv>`, `--ref <nome>`, `--fundo claro|escuro` e
/// `--camera <px,py,pz>:<ax,ay,az>[:fov]`, em qualquer ordem. None = uso errado.
fn opcoes_run<'a>(args: &[&'a str]) -> Option<(Option<&'a str>, Option<f64>, Option<&'a str>, Option<&'a str>, preview::Framing)> {
    let (mut saida, mut dur, mut trilha, mut referencia) = (None, None, None, None);
    let mut enq = preview::Framing::default();
    let mut it = args.iter();
    while let Some(&flag) = it.next() {
        let valor = *it.next()?;
        match flag {
            "--saida" => saida = Some(valor),
            "--dur" => {
                dur = Some(valor.parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.)?)
            }
            "--trilha" => trilha = Some(valor),
            "--ref" => referencia = Some(valor),
            "--fundo" => {
                enq.dark = match valor {
                    "claro" => false,
                    "escuro" => true,
                    _ => return None,
                }
            }
            "--camera" => enq = preview::Framing { dark: enq.dark, ..ler_camera(valor)? },
            _ => return None,
        }
    }
    Some((saida, dur, trilha, referencia, enq))
}

/// `<px,py,pz>:<ax,ay,az>[:fov]`: posição da câmera, alvo e fov vertical (padrão 70). None = mal formado.
/// Câmera sem direção (alvo na própria posição ou em linha vertical) também é mal formada.
fn ler_camera(valor: &str) -> Option<preview::Framing> {
    fn ler_ponto(s: &str) -> Option<[f64; 3]> {
        let v = s.split(',').map(|x| x.parse::<f64>().ok().filter(|x| x.is_finite())).collect::<Option<Vec<f64>>>()?;
        <[f64; 3]>::try_from(v).ok()
    }
    let mut partes = valor.split(':');
    let pos = ler_ponto(partes.next()?)?;
    let alvo = ler_ponto(partes.next()?)?;
    let mut enq = preview::Framing { pos, target: alvo, ..preview::Framing::default() };
    if let Some(fov) = partes.next() {
        enq.fov_y = fov.parse::<f64>().ok().filter(|f| *f > 0. && *f < 180.)?;
    }
    if partes.next().is_some() || (pos[0] == alvo[0] && pos[2] == alvo[2]) {
        return None;
    }
    Some(enq)
}

/// Lê e desenha uma textura `.glint`: salva uma folha por out em `<pasta>/tex/` e põe no mapa
/// `nome.out`; `nome` aponta para o primeiro out. Cada folha também vai para `impressoes` (a
/// impressão da unicidade). Ok(true) = alguma folha tem Erro; Err(código) = encerra o `run`
/// com esse código (já impresso).
fn textura_glint(
    caminho: &Path,
    nome: &str,
    pasta: &Path,
    mapa: &mut Mapa,
    impressoes: &mut Vec<(String, impressao::Entrada)>,
) -> Result<bool, i32> {
    let fonte = std::fs::read_to_string(caminho).map_err(|e| {
        println!("ERRO  {}  textura `{nome}`: {e}", caminho.display());
        1
    })?;
    // Caminho canônico: o mesmo arquivo, visto de pastas diferentes, tem a mesma origem.
    let origem = std::fs::canonicalize(caminho).unwrap_or_else(|_| caminho.to_path_buf()).display().to_string();
    let tex = texture::parse(&fonte).map_err(|erros| {
        for (linha, msg) in erros {
            println!("ERRO  {}:{linha}  {msg}", caminho.display());
        }
        1
    })?;
    let folhas = drawing::draw(&tex).map_err(|msg| {
        println!("ERRO  {}  {msg}", caminho.display());
        1
    })?;
    let mut erro = false;
    for (k, (out, img)) in folhas.iter().enumerate() {
        let png = pasta.join("tex").join(format!("{nome}_{out}.png"));
        image::save_png(img, &png).map_err(|e| {
            eprintln!("glint: {e}");
            2
        })?;
        let rotulo = png.display().to_string();
        let achados = validate::validate(img, tex.columns, tex.rows, tex.tinted(out));
        erro |= imprimir_achados(&rotulo, &achados);
        let mudanca = validate::shape_change(img, tex.columns, tex.rows);
        println!("folha: {rotulo} · mudança de forma {mudanca:.2}");
        impressoes.push((impressao::chave_textura(&format!("{nome}.{out}")), impressao::da_textura(img, tex.columns, tex.rows, &origem)));
        mapa.insert(format!("{nome}.{out}"), img.clone());
        if k == 0 {
            mapa.insert(nome.to_string(), img.clone());
        }
    }
    Ok(erro)
}

/// Só os quadros de `idx`, na ordem dada.
fn sub(s: &preview::PreviewOutput, idx: &[usize]) -> preview::PreviewOutput {
    preview::PreviewOutput {
        frames: idx.iter().map(|&i| s.frames[i].clone()).collect(),
        times: idx.iter().map(|&i| s.times[i]).collect(),
        coverage: idx.iter().map(|&i| s.coverage[i]).collect(),
        live: idx.iter().map(|&i| s.live[i]).collect(),
        peak: 0,
        peak_mask: Vec::new(),
        base: s.base.clone(),
    }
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
    let img = match image::open_png(Path::new(arquivo)) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("glint: {e}");
            return 2;
        }
    };
    let achados = validate::validate(&img, colunas, linhas, tingida);
    let erro = imprimir_achados(arquivo, &achados);
    let mudanca = validate::shape_change(&img, colunas, linhas);
    println!("folha: {arquivo} · mudança de forma {mudanca:.2}");
    if erro { 1 } else { 0 }
}

/// `glint tex importar <saida.png> --grid <c>x<l> (<quadro.png>... | --preto <p.png>... --branco <b.png>...)`:
/// monta a folha em ordem de linha e roda `glint tex validar` nela.
/// 0 = sem Erro, 1 = há Erro na folha, 2 = uso errado ou PNG ilegível.
fn importar_tex(args: &[&str]) -> i32 {
    let [saida, "--grid", grade, resto @ ..] = args else {
        eprint!("{USO}");
        return 2;
    };
    let Some((colunas, linhas)) = grade_de(grade) else {
        eprint!("{USO}");
        return 2;
    };
    let (simples, pretos, brancos): (&[&str], &[&str], &[&str]) = match resto {
        ["--preto", resto @ ..] => match resto.iter().position(|a| *a == "--branco") {
            Some(i) if i > 0 && i + 1 < resto.len() => (&[], &resto[..i], &resto[i + 1..]),
            _ => {
                eprint!("{USO}");
                return 2;
            }
        },
        [_, ..] if resto.iter().all(|a| !a.starts_with("--")) => (resto, &[], &[]),
        _ => {
            eprint!("{USO}");
            return 2;
        }
    };
    let quadros = match montar_quadros(simples, pretos, brancos) {
        Ok(q) => q,
        Err(e) => {
            eprintln!("glint: {e}");
            return 2;
        }
    };
    let n = colunas as usize * linhas as usize;
    if quadros.len() > n {
        eprintln!("glint: {} quadros não cabem na grade {grade} ({n} células)", quadros.len());
        return 2;
    }
    if quadros.len() < n {
        println!("AVISO  {} quadros para {n} células: as {} restantes ficam vazias", quadros.len(), n - quadros.len());
    }
    let (fw, fh) = (quadros[0].w, quadros[0].h);
    let mut folha = image::new(colunas * fw, linhas * fh);
    for (k, q) in quadros.iter().enumerate() {
        let (ox, oy) = ((k as u32 % colunas) * fw, (k as u32 / colunas) * fh);
        for y in 0..q.h {
            for x in 0..q.w {
                folha.put(ox + x, oy + y, q.px(x, y));
            }
        }
    }
    if let Err(e) = image::save_png(&folha, Path::new(*saida)) {
        eprintln!("glint: {e}");
        return 2;
    }
    validar_png(&[*saida, "--grid", *grade])
}

/// Lê os quadros de um modo. Simples: todos no tamanho do primeiro. Preto/branco: converte os pares.
fn montar_quadros(simples: &[&str], pretos: &[&str], brancos: &[&str]) -> Result<Vec<image::Image>, String> {
    if pretos.is_empty() {
        let quadros = carregar(simples)?;
        let (fw, fh) = (quadros[0].w, quadros[0].h);
        return Ok(quadros.iter().map(|q| image::resize(q, fw, fh)).collect());
    }
    if pretos.len() != brancos.len() {
        return Err(format!("{} quadros pretos e {} brancos: as listas precisam ter o mesmo número", pretos.len(), brancos.len()));
    }
    let (ps, bs) = (carregar(pretos)?, carregar(brancos)?);
    let (w, h) = (ps[0].w, ps[0].h);
    if let Some(q) = ps.iter().chain(bs.iter()).find(|q| (q.w, q.h) != (w, h)) {
        return Err(format!("quadro de {}x{} junto de {w}x{h}: preto e branco precisam ter o mesmo tamanho", q.w, q.h));
    }
    Ok(ps.iter().zip(&bs).map(|(p, b)| image::from_black_white(p, b)).collect())
}

fn carregar(caminhos: &[&str]) -> Result<Vec<image::Image>, String> {
    caminhos.iter().map(|c| image::open_png(Path::new(c))).collect()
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
    let efeito = match format::parse(&fonte) {
        Ok(e) => e,
        Err(erros) => {
            for e in erros {
                println!("ERRO  {arquivo}:{}  {}", e.line, e.msg);
            }
            return 1;
        }
    };
    let base = textura.split_once('.').map_or(textura, |(b, _)| b);
    if !efeito.textures.iter().any(|t| t.name == base) {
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

/// `glint ref add|list|show` (PLANO.md §8): impressão digital de vídeo de referência.
/// 0 = ok, 1 = ffmpeg ausente ou falhou, vídeo sem quadros ou trecho ruim, 2 = uso ou arquivo ilegível.
fn ref_cmd(args: &[&str]) -> i32 {
    match args {
        ["add", nome, video] => ref_add(nome, video, None),
        ["add", nome, video, "--trecho", t] => match trecho_de(t) {
            Some(trecho) => ref_add(nome, video, Some(trecho)),
            None => {
                eprint!("{USO}");
                2
            }
        },
        ["list"] => ref_list(),
        ["show", nome] => ref_show(nome),
        _ => {
            eprint!("{USO}");
            2
        }
    }
}

/// `a-b` em segundos, com 0 <= a < b.
fn trecho_de(s: &str) -> Option<(f64, f64)> {
    let (a, b) = s.split_once('-')?;
    let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
    (a >= 0.0 && b > a).then_some((a, b))
}

/// O nome vira nome de arquivo em .glint/refs, então só letras, números, `-` e `_`.
fn nome_ref_valido(nome: &str) -> bool {
    !nome.is_empty() && nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn caminho_ref(nome: &str, sufixo: &str) -> PathBuf {
    Path::new(".glint/refs").join(format!("{nome}{sufixo}"))
}

fn ref_add(nome: &str, video: &str, trecho: Option<(f64, f64)>) -> i32 {
    if !nome_ref_valido(nome) {
        eprintln!("glint: nome de referência inválido `{nome}`: use letras, números, `-` e `_`");
        return 2;
    }
    let quadros = match decodificar(video, trecho) {
        Ok(q) => q,
        Err(e) => {
            eprintln!("glint: {e}");
            return 1;
        }
    };
    let (w, h) = (referencia::W, referencia::H);
    let mut medidos = referencia::medir(&quadros, w, h, referencia::FPS);
    if let Some((a, _)) = trecho {
        for q in &mut medidos {
            q.t += a;
        }
    }
    let json = referencia::gerar_json(nome, video, trecho, referencia::FPS, &medidos);
    let gravado = std::fs::create_dir_all(".glint/refs")
        .and_then(|_| std::fs::write(caminho_ref(nome, ".json"), json));
    if let Err(e) = gravado {
        eprintln!("glint: não consegui gravar a referência {nome}: {e}");
        return 2;
    }
    let masc = referencia::mascaras(&quadros, w, h);
    let folha = referencia::folha(&quadros, &masc, w, h);
    if let Err(e) = image::save_png(&folha, &caminho_ref(nome, "_folha.png")) {
        eprintln!("glint: {e}");
        return 2;
    }
    println!("{}", referencia::resumo(nome, &medidos));
    0
}

fn ref_list() -> i32 {
    let Ok(entradas) = std::fs::read_dir(".glint/refs") else {
        return 0;
    };
    let mut nomes: Vec<String> = entradas
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let caminho = e.path();
            if caminho.extension()? != "json" {
                return None;
            }
            Some(caminho.file_stem()?.to_string_lossy().into_owned())
        })
        .collect();
    nomes.sort();
    for nome in nomes {
        println!("{nome}");
    }
    0
}

fn ref_show(nome: &str) -> i32 {
    if !nome_ref_valido(nome) {
        eprintln!("glint: nome de referência inválido `{nome}`");
        return 2;
    }
    let caminho = caminho_ref(nome, ".json");
    let texto = match std::fs::read_to_string(&caminho) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("glint: não consegui ler {}: {e}", caminho.display());
            return 2;
        }
    };
    match referencia::ler_json(&texto) {
        Ok((lido, _fps, quadros)) => {
            println!("{}", referencia::resumo(&lido, &quadros));
            0
        }
        Err(e) => {
            eprintln!("glint: {}: {e}", caminho.display());
            2
        }
    }
}

/// Pede ao ffmpeg do PATH os quadros do vídeo, 256x144 RGB. O Glint não decodifica vídeo sozinho.
fn decodificar(video: &str, trecho: Option<(f64, f64)>) -> Result<Vec<Vec<u8>>, String> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error"]);
    if let Some((a, b)) = trecho {
        let (a, b) = (a.to_string(), b.to_string());
        cmd.args(["-ss", a.as_str(), "-to", b.as_str()]);
    }
    cmd.args(["-i", video, "-vf", referencia::FILTRO, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]);
    let saida = cmd.output().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            "ffmpeg não encontrado no PATH; o Glint usa o ffmpeg só para ler vídeo de referência".to_string()
        }
        _ => format!("não consegui rodar o ffmpeg: {e}"),
    })?;
    if !saida.status.success() {
        let erro = String::from_utf8_lossy(&saida.stderr);
        return Err(format!("ffmpeg falhou ao ler {video}: {}", erro.trim()));
    }
    let tamanho = referencia::W * referencia::H * 3;
    if saida.stdout.len() % tamanho != 0 {
        return Err(format!("ffmpeg devolveu {} bytes, que não são quadros inteiros", saida.stdout.len()));
    }
    let quadros: Vec<Vec<u8>> = saida.stdout.chunks_exact(tamanho).map(<[u8]>::to_vec).collect();
    if quadros.is_empty() {
        return Err(format!("nenhum quadro em {video} (o trecho está dentro do vídeo?)"));
    }
    Ok(quadros)
}

/// `glint export <efeito.glint> --luau <saida.luau>`: check, confere o id de cada textura e grava o ModuleScript.
fn exportar_luau(arquivo: &str, saida: &str) -> i32 {
    gravar_export(arquivo, saida, "luau", |e, ids, arq| exportar::gerar(e, ids, arq).map(String::into_bytes))
}

/// `glint export <efeito.glint> --rbxmx <saida.rbxmx>`: mesmas checagens do --luau, grava o modelo XML.
fn exportar_rbxmx(arquivo: &str, saida: &str) -> i32 {
    gravar_export(arquivo, saida, "rbxmx", exportar::gerar_rbxmx)
}

/// `glint import <modelo.rbxmx> [-o <saida.glint>]`: lê o .rbxmx do export e escreve o .glint.
/// Avisos vão para stderr, então sem `-o` o stdout é só o .glint.
/// 0 = escrito (com ou sem aviso), 1 = o .rbxmx não lê, tem nome que não é identificador ou o
/// .glint sairia com Erro do check (nada é gravado), 2 = arquivo ilegível ou não gravável.
fn importar_rbxmx(arquivo: &str, saida: Option<&str>) -> i32 {
    let f = match std::fs::File::open(arquivo) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("glint: não consegui ler {arquivo}: {e}");
            return 2;
        }
    };
    let dom = match rbx_xml::from_reader_default(f) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("glint: {arquivo} não é um .rbxmx legível: {e}");
            return 1;
        }
    };
    let nome = Path::new(arquivo).file_stem().and_then(|s| s.to_str()).unwrap_or("efeito");
    let (texto, avisos) = match importar::glint(&dom, nome) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("glint: {arquivo} recusado: {e}");
            return 1;
        }
    };
    for aviso in &avisos {
        eprintln!("aviso: {aviso}");
    }
    match saida {
        None => {
            print!("{texto}");
            0
        }
        Some(s) => {
            if let Err(e) = std::fs::write(s, texto) {
                eprintln!("glint: não consegui gravar {s}: {e}");
                return 2;
            }
            println!("importado: {s}");
            0
        }
    }
}

/// Check, id de textura, gerar e gravar. `rotulo` vai na saída de sucesso.
/// 0 = gravado, 1 = erro no .glint ou textura sem id, 2 = arquivo ilegível ou não gravável.
fn gravar_export(
    arquivo: &str,
    saida: &str,
    rotulo: &str,
    gerar: fn(&format::Effect, &HashMap<String, String>, &str) -> Result<Vec<u8>, Vec<(usize, String)>>,
) -> i32 {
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
    let Ok(efeito) = format::parse(&fonte) else {
        return 1;
    };
    let pasta = Path::new(arquivo).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let ids = assets::ler(pasta);
    let bytes = match gerar(&efeito, &ids, arquivo) {
        Ok(t) => t,
        Err(erros) => {
            for (linha, msg) in erros {
                println!("ERRO  {arquivo}:{linha}  {msg}");
            }
            return 1;
        }
    };
    if let Err(e) = std::fs::write(saida, bytes) {
        eprintln!("glint: não consegui gravar {saida}: {e}");
        return 2;
    }
    println!("{rotulo}: {saida}");
    0
}

/// `<c>x<l>` com c e l maiores que 0.
fn grade_de(s: &str) -> Option<(u32, u32)> {
    let (c, l) = s.split_once('x')?;
    let (c, l) = (c.parse::<u32>().ok()?, l.parse::<u32>().ok()?);
    (c > 0 && l > 0).then_some((c, l))
}

/// Imprime os achados de uma folha. Devolve true se algum é Erro.
fn imprimir_achados(png: &str, achados: &[validate::Finding]) -> bool {
    let mut erro = false;
    for a in achados {
        let grav = match a.severity {
            validate::Severity::Error => {
                erro = true;
                "ERRO"
            }
            validate::Severity::Warning => "AVISO",
        };
        // validar.rs já escreve "quadro N ..." (N = índice + 1) nos achados de margem; nesses,
        // não repete o prefixo. Os demais (ex.: "primeiro quadro vazio") ganham "quadro N: ".
        let texto = match a.frame {
            Some(q) if !a.text.starts_with("frame ") => format!("frame {}: {}", q + 1, a.text),
            _ => a.text.clone(),
        };
        println!("{grav:<5} {png}  {texto}");
        println!("      fonte: {}", a.source);
    }
    erro
}

fn cabecalho() -> String {
    format!("fonte: {}; limites: docs create.roblox.com (2026-12-07)\n", schema::version())
}

fn spec_particle() -> String {
    let mut s = cabecalho();
    for classe in ["Attachment", "ParticleEmitter"] {
        s.push_str(&format!("\n{classe}\n"));
        for (nome, prop) in schema::props(classe) {
            s.push_str(&format!("{nome}: {}", sintaxe(&prop.ty)));
            if let Some(l) = schema::limit(classe, &nome) {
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

fn sintaxe(tipo: &Type) -> String {
    match tipo {
        Type::Number => "número".into(),
        Type::Integer => "inteiro".into(),
        Type::Bool => "true|false".into(),
        Type::Text => "\"texto\"".into(),
        Type::Content => "rbxassetid://id".into(),
        Type::Color3 => "#RRGGBB".into(),
        Type::Vector3 => "(x, y, z)".into(),
        Type::Vector2 => "(x, y)".into(),
        Type::NumberRange => "a..b".into(),
        Type::NumberSequence => "[t:v~e, ...]".into(),
        Type::ColorSequence => "[t:#RRGGBB, ...]".into(),
        Type::Enum(n) => schema::enum_items(n).join("|"),
        Type::Other(n) => format!("({n}, não aceito)"),
    }
}

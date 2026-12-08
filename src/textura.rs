//! Leitor da linguagem de textura (PLANO.md §3.2). Só lê: monta a AST, não desenha.

#[derive(Debug, Clone, PartialEq)]
pub enum Num {
    Fixo(f64),
    Vida { de: f64, para: f64 },
    Life,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    N(Num),
    Palavra(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chamada {
    pub nome: String,
    pub args: Vec<(String, Arg)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub linha: usize,
    pub nome: String,
    pub forma: Chamada,
    pub mods: Vec<Chamada>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Shape(String),
    Outline { shape: String, px: f64 },
    Blur { shape: String, px: f64, k: f64 },
    /// `add(a, b)`: soma das alfas, limitada a 1. Operandos: shape ou outro add/max.
    Add(Box<Expr>, Box<Expr>),
    /// `max(a, b)`: máximo das alfas. Operandos: shape ou outro add/max.
    Max(Box<Expr>, Box<Expr>),
    /// `color(<expr>, #RRGGBB@pos, ...)`: a alfa de `expr` vira cor pela rampa (2 a 8 paradas,
    /// pos crescente em 0..1).
    Color { expr: Box<Expr>, rampa: Vec<(f64, [u8; 3])> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Out {
    pub linha: usize,
    pub nome: String,
    pub expr: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tex {
    pub nome: String,
    pub tamanho: u32,
    pub colunas: u32,
    pub linhas: u32,
    pub estilo: Option<String>,
    pub vida: (f64, f64),
    pub shapes: Vec<Shape>,
    pub outs: Vec<Out>,
}

impl Tex {
    /// Se a folha `out` leva a regra de tingida (branca). Folha de `color` é colorida de propósito.
    pub fn tingida(&self, out: &str) -> bool {
        self.outs.iter().find(|o| o.nome == out).map_or(true, |o| !matches!(o.expr, Expr::Color { .. }))
    }
}

const FORMAS: [&str; 8] = ["arc", "ring", "star", "spark", "circle", "rays", "blob", "brush"];
const MODS: [&str; 9] = ["rip", "holes", "sweep", "grow", "fade", "posterize", "mirror", "streaks", "erode"];

/// (linha, mensagem). Linha 0 = erro do arquivo inteiro.
type Erros = Vec<(usize, String)>;

pub fn ler(fonte: &str) -> Result<Tex, Erros> {
    let mut erros: Erros = Vec::new();
    let grupos = agrupar(fonte, &mut erros);
    if grupos.is_empty() {
        erros.push((0, "cabeçalho faltando: o arquivo está vazio".into()));
    }

    let mut cab: Option<Tex> = None;
    let mut vida = (0.0, 1.0);
    let mut life_vista = false;
    let mut shapes: Vec<Shape> = Vec::new();
    // Nomes declarados mesmo que a linha tenha erro: evita erro em cascata nos `out`.
    let mut declaradas: Vec<String> = Vec::new();
    let mut outs: Vec<Out> = Vec::new();

    for (idx, (linha, texto)) in grupos.iter().enumerate() {
        let linha = *linha;
        let (palavra, resto) = texto
            .split_once(char::is_whitespace)
            .unwrap_or((texto.as_str(), ""));
        if idx == 0 && palavra != "tex" {
            erros.push((linha, "cabeçalho faltando: a primeira instrução é `tex <nome> <tamanho> grid <c>x<l>`".into()));
        }
        if palavra == "shape" {
            if let Some((nome, _)) = resto.split_once('=') {
                declaradas.push(nome.trim().to_string());
            }
        }
        let r = match palavra {
            "tex" if idx == 0 => cabecalho(resto).map(|t| cab = Some(t)),
            "tex" => Err("`tex` só pode ser a primeira instrução".to_string()),
            "life" if life_vista => Err("`life` repetida".to_string()),
            "life" => {
                life_vista = true;
                intervalo(resto).map(|v| vida = v)
            }
            "shape" => forma(linha, resto).and_then(|s| {
                if shapes.iter().any(|x| x.nome == s.nome) {
                    Err(format!("shape `{}` repetida", s.nome))
                } else {
                    shapes.push(s);
                    Ok(())
                }
            }),
            "out" => saida(linha, resto).map(|o| outs.push(o)),
            _ => Err(format!("instrução desconhecida `{palavra}`")),
        };
        if let Err(m) = r {
            erros.push((linha, m));
        }
    }

    // Conta `out` com erro de sintaxe também: senão cada erro vira um "nenhum out" a mais.
    let tem_out = grupos.iter().any(|(_, t)| t.split_whitespace().next() == Some("out"));
    if !tem_out {
        erros.push((0, "nenhum `out`: a textura precisa de ao menos uma camada".into()));
    }
    for o in &outs {
        for alvo in shapes_da_expr(&o.expr) {
            if !declaradas.contains(alvo) {
                erros.push((o.linha, format!("shape `{alvo}` não declarada")));
            }
        }
    }

    let tex = match cab {
        Some(t) if erros.is_empty() => t,
        _ => {
            erros.sort_by_key(|e| e.0);
            return Err(erros);
        }
    };
    Ok(Tex { vida, shapes, outs, ..tex })
}

/// Tira comentários e vazios; linhas que começam com `|` continuam a shape anterior.
fn agrupar(fonte: &str, erros: &mut Erros) -> Vec<(usize, String)> {
    let mut grupos: Vec<(usize, String)> = Vec::new();
    for (i, bruta) in fonte.lines().enumerate() {
        let linha = i + 1;
        let texto = sem_comentario(bruta).trim();
        if texto.is_empty() {
            continue;
        }
        match texto.strip_prefix('|') {
            Some(resto) => match grupos.last_mut() {
                Some((_, ant)) if ant.starts_with("shape ") => {
                    ant.push_str(" |");
                    ant.push_str(resto);
                }
                _ => erros.push((linha, "linha começa com `|` mas não segue uma shape".into())),
            },
            None => grupos.push((linha, texto.to_string())),
        }
    }
    grupos
}

/// `#` seguido de espaço ou fim de linha começa comentário.
fn sem_comentario(linha: &str) -> &str {
    let corte = linha.char_indices().find(|&(i, c)| {
        c == '#' && linha[i + 1..].chars().next().map_or(true, char::is_whitespace)
    });
    match corte {
        Some((i, _)) => &linha[..i],
        None => linha,
    }
}

fn cabecalho(resto: &str) -> Result<Tex, String> {
    const FORMA: &str = "cabeçalho mal formado: use `tex <nome> <tamanho> grid <c>x<l> [style <estilo>]`";
    let t: Vec<&str> = resto.split_whitespace().collect();
    if !(t.len() == 4 || t.len() == 6) || t[2] != "grid" || (t.len() == 6 && t[4] != "style") {
        return Err(FORMA.into());
    }
    if !ident(t[0]) {
        return Err(format!("cabeçalho inválido: nome de textura `{}` inválido", t[0]));
    }
    let tamanho: u32 = t[1].parse().map_err(|_| FORMA)?;
    if tamanho == 0 {
        return Err("cabeçalho inválido: tamanho deve ser maior que 0".into());
    }
    let grade = t[3]
        .split_once('x')
        .and_then(|(c, l)| Some((c.parse::<u32>().ok()?, l.parse::<u32>().ok()?)));
    let (colunas, linhas) = grade.filter(|&(c, l)| c > 0 && l > 0).ok_or(FORMA)?;
    if tamanho % colunas != 0 || tamanho % linhas != 0 {
        return Err(format!("tamanho {tamanho} não é divisível pela grade {colunas}x{linhas}"));
    }
    Ok(Tex {
        nome: t[0].to_string(),
        tamanho,
        colunas,
        linhas,
        estilo: t.get(5).map(|s| s.to_string()),
        vida: (0.0, 1.0),
        shapes: Vec::new(),
        outs: Vec::new(),
    })
}

fn intervalo(s: &str) -> Result<(f64, f64), String> {
    let (a, b) = s
        .trim()
        .split_once("..")
        .ok_or_else(|| format!("intervalo de vida inválido: `{s}` (use a..b)"))?;
    let v = (medida(a)?, medida(b)?);
    if !(0.0 <= v.0 && v.0 <= v.1 && v.1 <= 1.0) {
        return Err(format!("vida inválida: `{s}` (use 0 <= a <= b <= 1)"));
    }
    Ok(v)
}

fn forma(linha: usize, resto: &str) -> Result<Shape, String> {
    let (nome, corpo) = resto
        .split_once('=')
        .ok_or("shape sem `=`: use shape <nome> = <forma>(...)")?;
    let nome = nome.trim();
    if !ident(nome) {
        return Err(format!("nome de shape inválido: `{nome}`"));
    }
    let mut partes = corpo.split('|');
    let forma = chamada(partes.next().unwrap_or(""))?;
    if !FORMAS.contains(&forma.nome.as_str()) {
        return Err(conhecidos("forma desconhecida", &forma.nome, &FORMAS));
    }
    let mut mods = Vec::new();
    for p in partes {
        let m = chamada(p)?;
        if !MODS.contains(&m.nome.as_str()) {
            return Err(conhecidos("modificador desconhecido", &m.nome, &MODS));
        }
        if m.nome == "erode" {
            checar_erode(&m)?;
        }
        mods.push(m);
    }
    Ok(Shape { linha, nome: nome.to_string(), forma, mods })
}

/// `erode(lo, hi)` exige lo < hi em toda a vida. Os dois são lineares em `life`, então
/// bastam as pontas 0 e 1. Sem nome, o 1º argumento é `lo`, como em desenho.rs.
fn checar_erode(m: &Chamada) -> Result<(), String> {
    let valor = |chave: &str, padrao: f64, v: f64| -> Option<f64> {
        match m.args.iter().find(|(k, _)| k == chave || (k.is_empty() && chave == "lo")) {
            None => Some(padrao),
            Some((_, Arg::N(Num::Fixo(c)))) => Some(*c),
            Some((_, Arg::N(Num::Vida { de, para }))) => Some(*de + (*para - *de) * v),
            Some((_, Arg::N(Num::Life))) => Some(v),
            Some((_, Arg::Palavra(_))) => None,
        }
    };
    for v in [0.0, 1.0] {
        if let (Some(lo), Some(hi)) = (valor("lo", 0.2, v), valor("hi", 0.5, v)) {
            if lo >= hi {
                return Err(format!("`erode`: lo ({lo}) tem de ser menor que hi ({hi}) com life = {v}"));
            }
        }
    }
    Ok(())
}

fn conhecidos(what: &str, nome: &str, lista: &[&str]) -> String {
    format!("{what} `{nome}`; conhecidos: {}", lista.join(", "))
}

fn saida(linha: usize, resto: &str) -> Result<Out, String> {
    let (nome, expr) = resto
        .split_once('=')
        .ok_or("out sem `=`: use out <camada> = <expr>")?;
    let nome = nome.trim();
    if !ident(nome) {
        return Err(format!("nome de camada inválido: `{nome}`"));
    }
    let expr = expr.trim();
    let expr = if expr.starts_with("color(") { colorida(expr)? } else { expressao(expr)? };
    Ok(Out { linha, nome: nome.to_string(), expr })
}

/// `color(<expr>, #RRGGBB@<pos>, ...)`: 2 a 8 paradas, pos em 0..1 e em ordem crescente.
fn colorida(s: &str) -> Result<Expr, String> {
    let erro = || format!("color mal formada: `{s}` (use color(<expr>, #RRGGBB@<pos>, ...) com 2 a 8 paradas)");
    let corpo = s.strip_prefix("color(").and_then(|c| c.strip_suffix(')')).ok_or_else(erro)?;
    let (expr, paradas) = separa2(corpo).ok_or_else(erro)?;
    let expr = Box::new(expressao(expr.trim())?);
    let mut rampa: Vec<(f64, [u8; 3])> = Vec::new();
    for parada in paradas.split(',') {
        let parada = parada.trim();
        let (hex, pos) = parada
            .split_once('@')
            .ok_or_else(|| format!("parada `{parada}` sem posição (use #RRGGBB@<pos>)"))?;
        let (hex, pos) = (hex.trim(), pos.trim());
        let cor = cor_hex(hex).ok_or_else(|| format!("cor `{hex}` inválida (use #RRGGBB com 6 dígitos hex)"))?;
        let p: f64 = pos.parse().map_err(|_| format!("posição `{pos}` inválida (use um número de 0 a 1)"))?;
        if !(0.0..=1.0).contains(&p) {
            return Err(format!("parada `{parada}` fora de 0..1"));
        }
        if let Some(&(anterior, _)) = rampa.last() {
            if p < anterior {
                return Err(format!("paradas fora de ordem: @{p} vem depois de @{anterior} (pos deve crescer)"));
            }
        }
        rampa.push((p, cor));
    }
    if !(2..=8).contains(&rampa.len()) {
        return Err(format!("color precisa de 2 a 8 paradas, veio {}", rampa.len()));
    }
    Ok(Expr::Color { expr, rampa })
}

/// `#RRGGBB` em três bytes.
fn cor_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()))?;
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Nomes de todas as shapes usadas numa expressão (add/max aninhados incluídos).
fn shapes_da_expr(e: &Expr) -> Vec<&String> {
    match e {
        Expr::Shape(n) | Expr::Outline { shape: n, .. } | Expr::Blur { shape: n, .. } => vec![n],
        Expr::Add(a, b) | Expr::Max(a, b) => {
            let mut v = shapes_da_expr(a);
            v.extend(shapes_da_expr(b));
            v
        }
        Expr::Color { expr, .. } => shapes_da_expr(expr),
    }
}

/// Divide `s` na vírgula de profundidade 0 (fora de parênteses). `None` se não houver.
fn separa2(s: &str) -> Option<(&str, &str)> {
    let mut p = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => p += 1,
            ')' => p -= 1,
            ',' if p == 0 => return Some((&s[..i], &s[i + 1..])),
            _ => {}
        }
    }
    None
}

fn expressao(s: &str) -> Result<Expr, String> {
    let erro = || {
        format!(
            "expressão inválida: `{s}` (use <shape>, outline(<shape>, <N>px), blur(<shape>, <N>px) [* k], add(<a>, <b>) ou max(<a>, <b>), onde <a> e <b> são shapes ou add/max)"
        )
    };
    let abre = match s.find('(') {
        Some(a) => a,
        None if ident(s) => return Ok(Expr::Shape(s.to_string())),
        None => return Err(erro()),
    };
    let nome = s[..abre].trim();
    if nome == "add" || nome == "max" {
        // O `)` final tem de fechar o `(` de abertura: o corpo inteiro é os dois operandos.
        let corpo = s[abre + 1..].strip_suffix(')').ok_or_else(erro)?;
        let (a, b) = separa2(corpo).ok_or_else(erro)?;
        if separa2(b).is_some() {
            return Err(erro());
        }
        let (a, b) = (operando(a.trim())?, operando(b.trim())?);
        let (a, b) = (Box::new(a), Box::new(b));
        return Ok(if nome == "add" { Expr::Add(a, b) } else { Expr::Max(a, b) });
    }
    let fecha = s.find(')').filter(|&f| f > abre).ok_or_else(erro)?;
    let args: Vec<&str> = s[abre + 1..fecha].split(',').collect();
    let resto = s[fecha + 1..].trim();
    if args.len() != 2 || !ident(args[0].trim()) {
        return Err(erro());
    }
    let shape = args[0].trim().to_string();
    let px = positivo(medida(args[1])?, s)?;
    match nome {
        "outline" if resto.is_empty() => Ok(Expr::Outline { shape, px }),
        "blur" => {
            let k = match resto.strip_prefix('*') {
                Some(k) => positivo(medida(k)?, s)?,
                None if resto.is_empty() => 1.0,
                None => return Err(erro()),
            };
            Ok(Expr::Blur { shape, px, k })
        }
        _ => Err(erro()),
    }
}

/// Operando de add/max: nome de shape ou outro add/max. Outline/blur não entram.
fn operando(s: &str) -> Result<Expr, String> {
    if ident(s) {
        return Ok(Expr::Shape(s.to_string()));
    }
    if s.starts_with("add(") || s.starts_with("max(") {
        return expressao(s);
    }
    Err(format!("expressão inválida: `{s}` (operando de add/max deve ser shape ou outro add/max)"))
}

fn positivo(v: f64, s: &str) -> Result<f64, String> {
    if v >= 0.0 {
        Ok(v)
    } else {
        Err(format!("valor negativo em `{s}`"))
    }
}

/// `nome(arg, chave = valor, ...)`. Arg sem chave (ex.: `sweep(0deg -> 40deg)`) fica com chave "".
fn chamada(s: &str) -> Result<Chamada, String> {
    let s = s.trim();
    let erro = || format!("chamada mal formada: `{s}` (use nome(args))");
    let (nome, resto) = s.split_once('(').ok_or_else(erro)?;
    let interno = resto.strip_suffix(')').ok_or_else(erro)?;
    let nome = nome.trim();
    if !ident(nome) {
        return Err(erro());
    }
    let mut args = Vec::new();
    if !interno.trim().is_empty() {
        for parte in interno.split(',') {
            let (chave, v) = match parte.split_once('=') {
                Some((k, v)) => (k.trim().to_string(), v),
                None => (String::new(), parte),
            };
            args.push((chave, valor(v)?));
        }
    }
    Ok(Chamada { nome: nome.to_string(), args })
}

fn valor(s: &str) -> Result<Arg, String> {
    let s = s.trim();
    if s == "life" || s.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.')) {
        return num(s).map(Arg::N);
    }
    if ident(s) {
        Ok(Arg::Palavra(s.to_string()))
    } else {
        Err(format!("valor inválido: `{s}`"))
    }
}

fn num(s: &str) -> Result<Num, String> {
    let s = s.trim();
    if s == "life" {
        return Ok(Num::Life);
    }
    match s.split_once("->") {
        Some((a, b)) => Ok(Num::Vida { de: medida(a)?, para: medida(b)? }),
        None => Ok(Num::Fixo(medida(s)?)),
    }
}

/// Número com sufixo opcional `deg` ou `px` (descartado).
fn medida(s: &str) -> Result<f64, String> {
    let s = s.trim();
    let sem_sufixo = s.strip_suffix("deg").or_else(|| s.strip_suffix("px")).unwrap_or(s);
    let inicio_ok = sem_sufixo.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'));
    sem_sufixo
        .parse::<f64>()
        .ok()
        .filter(|_| inicio_ok)
        .ok_or_else(|| format!("número inválido: `{s}`"))
}

fn ident(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXEMPLO: &str = "\
tex corte 1024 grid 4x4 style anime          # 16 quadros de 256 px
  life 0..1                                   # cada quadro é um instante da vida
  shape arco = arc(r = 0.36, sweep = 200deg, width = 0.11 -> 0.015, taper = both)
               | rip(amount = 0.25, scale = 6, seed = 4)   # borda rasgada seguindo o fluxo
               | holes(from = 0.55, amount = life)          # furos que \"comem\" no fim
               | sweep(0deg -> 40deg)                       # varre ao longo da vida
  out body = arco                                           # camada corpo (branca)
  out rim  = outline(arco, 3px)                             # camada borda
  out glow = blur(arco, 22px) * 0.6                         # camada brilho
";

    fn ok(f: &str) -> Tex {
        ler(f).unwrap_or_else(|e| panic!("{e:?}"))
    }

    fn erros(f: &str) -> Erros {
        ler(f).expect_err("devia dar erro")
    }

    fn arg<'a>(c: &'a Chamada, chave: &str) -> &'a Arg {
        &c.args.iter().find(|(k, _)| k == chave).unwrap().1
    }

    fn bx(n: &str) -> Box<Expr> {
        Box::new(Expr::Shape(n.into()))
    }

    #[test]
    fn le_exemplo_do_plano() {
        let t = ok(EXEMPLO);
        assert_eq!((t.nome.as_str(), t.tamanho, t.colunas, t.linhas), ("corte", 1024, 4, 4));
        assert_eq!(t.estilo.as_deref(), Some("anime"));
        assert_eq!(t.vida, (0.0, 1.0));

        assert_eq!(t.shapes.len(), 1);
        let s = &t.shapes[0];
        assert_eq!((s.linha, s.nome.as_str()), (3, "arco"));
        assert_eq!(s.forma.nome, "arc");
        assert_eq!(arg(&s.forma, "r"), &Arg::N(Num::Fixo(0.36)));
        assert_eq!(arg(&s.forma, "sweep"), &Arg::N(Num::Fixo(200.0)));
        assert_eq!(arg(&s.forma, "width"), &Arg::N(Num::Vida { de: 0.11, para: 0.015 }));
        assert_eq!(arg(&s.forma, "taper"), &Arg::Palavra("both".into()));

        let mods: Vec<&str> = s.mods.iter().map(|m| m.nome.as_str()).collect();
        assert_eq!(mods, ["rip", "holes", "sweep"]);
        assert_eq!(arg(&s.mods[0], "amount"), &Arg::N(Num::Fixo(0.25)));
        assert_eq!(arg(&s.mods[1], "amount"), &Arg::N(Num::Life));
        assert_eq!(arg(&s.mods[1], "from"), &Arg::N(Num::Fixo(0.55)));
        assert_eq!(s.mods[2].args[0], (String::new(), Arg::N(Num::Vida { de: 0.0, para: 40.0 })));

        assert_eq!(t.outs.len(), 3);
        assert_eq!(t.outs[0], Out { linha: 7, nome: "body".into(), expr: Expr::Shape("arco".into()) });
        assert_eq!(t.outs[1].expr, Expr::Outline { shape: "arco".into(), px: 3.0 });
        assert_eq!(t.outs[2].expr, Expr::Blur { shape: "arco".into(), px: 22.0, k: 0.6 });
    }

    #[test]
    fn blur_sem_k_vale_1() {
        let t = ok("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = blur(x, 4px)\n");
        assert_eq!(t.outs[0].expr, Expr::Blur { shape: "x".into(), px: 4.0, k: 1.0 });
    }

    #[test]
    fn forma_desconhecida_lista_as_conhecidas() {
        let e = erros("tex a 64 grid 1x1\nshape x = cubo(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].0, 2);
        assert!(e[0].1.contains("arc, ring, star, spark"), "{}", e[0].1);
    }

    #[test]
    fn mod_desconhecido_da_erro() {
        let e = erros("tex a 64 grid 1x1\nshape x = arc(r = 1) | melt(a = 1)\nout c = x\n");
        assert!(e.iter().any(|(l, m)| *l == 2 && m.contains("rip, holes")), "{e:?}");
    }

    #[test]
    fn out_com_shape_inexistente_da_erro() {
        let e = erros("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = fantasma\n");
        assert_eq!(e, vec![(3, "shape `fantasma` não declarada".to_string())]);
    }

    #[test]
    fn sem_out_da_erro() {
        let e = erros("tex a 64 grid 1x1\nshape x = arc(r = 1)\n");
        assert!(e.iter().any(|(_, m)| m.contains("nenhum `out`")), "{e:?}");
    }

    #[test]
    fn tamanho_nao_divisivel_pela_grade_da_erro() {
        let e = erros("tex a 1000 grid 3x3\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1);
        assert!(e[0].1.contains("divisível"), "{}", e[0].1);
    }

    #[test]
    fn junta_todos_os_erros() {
        let e = erros("tex a 1000 grid 3x3\nshape x = cubo(r = 1)\nout c = y\n");
        assert_eq!(e.len(), 3, "{e:?}");
    }

    #[test]
    fn tamanho_zero_da_erro() {
        let e = erros("tex a 0 grid 1x1\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 1);
        assert!(e[0].1.contains("maior que 0"), "{}", e[0].1);
    }

    #[test]
    fn nome_de_textura_invalido_da_erro() {
        let e = erros("tex a-b 64 grid 1x1\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 1);
        assert!(e[0].1.contains("nome de textura"), "{}", e[0].1);
    }

    #[test]
    fn life_fora_de_0_1_ou_invertida_da_erro() {
        for (vida, msg) in [("5..-3", "vida"), ("-1..1", "vida"), ("0..2", "vida"), ("0.6..0.2", "vida")] {
            let e = erros(&format!("tex a 64 grid 1x1\nlife {vida}\nshape x = arc(r = 1)\nout c = x\n"));
            assert_eq!(e.len(), 1, "{vida}: {e:?}");
            assert_eq!(e[0].0, 2, "{vida}");
            assert!(e[0].1.contains(msg), "{vida}: {}", e[0].1);
        }
    }

    #[test]
    fn life_valida_na_faixa_passa() {
        let t = ok("tex a 64 grid 1x1\nlife 0.2..0.8\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(t.vida, (0.2, 0.8));
    }

    #[test]
    fn life_repetida_da_erro() {
        let e = erros("tex a 64 grid 1x1\nlife 0..1\nlife 0..0.5\nshape x = arc(r = 1)\nout c = x\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 3);
        assert!(e[0].1.contains("repetida"), "{}", e[0].1);
    }

    #[test]
    fn px_negativo_da_erro() {
        for expr in ["outline(x, -3px)", "blur(x, -5px)"] {
            let e = erros(&format!("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = {expr}\n"));
            assert_eq!(e.len(), 1, "{expr}: {e:?}");
            assert_eq!(e[0].0, 3, "{expr}");
            assert!(e[0].1.contains("negativo"), "{expr}: {}", e[0].1);
        }
    }

    #[test]
    fn k_negativo_da_erro() {
        let e = erros("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = blur(x, 4px) * -2\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 3);
        assert!(e[0].1.contains("negativo"), "{}", e[0].1);
    }

    #[test]
    fn px_e_k_zero_passam() {
        let t = ok("tex a 64 grid 1x1\nshape x = arc(r = 1)\nout c = blur(x, 0px) * 0\nout d = outline(x, 0px)\n");
        assert_eq!(t.outs[0].expr, Expr::Blur { shape: "x".into(), px: 0.0, k: 0.0 });
        assert_eq!(t.outs[1].expr, Expr::Outline { shape: "x".into(), px: 0.0 });
    }

    #[test]
    fn add_e_max_leem_exatamente_duas_shapes() {
        let t = ok("tex a 64 grid 1x1\nshape x = ring(r = 1)\nshape y = circle(r = 1)\nout c = add(x, y)\nout d = max(y, x)\n");
        assert_eq!(t.outs[0].expr, Expr::Add(bx("x"), bx("y")));
        assert_eq!(t.outs[1].expr, Expr::Max(bx("y"), bx("x")));
    }

    #[test]
    fn add_e_max_aninhados_viram_arvore() {
        let t = ok("tex a 64 grid 1x1\nshape x = ring(r = 1)\nshape y = circle(r = 1)\nshape z = star()\nout c = max(max(x, y), add(z, x))\n");
        let esperado = Expr::Max(
            Box::new(Expr::Max(bx("x"), bx("y"))),
            Box::new(Expr::Add(bx("z"), bx("x"))),
        );
        assert_eq!(t.outs[0].expr, esperado);
    }

    #[test]
    fn add_e_max_com_operando_nao_declarado_no_aninhamento_da_erro() {
        let e = erros("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = max(max(x, fantasma), x)\n");
        assert_eq!(e, vec![(3, "shape `fantasma` não declarada".to_string())]);
    }

    #[test]
    fn add_e_max_nao_aceitam_outline_ou_blur_como_operando() {
        let e = erros("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = max(outline(x, 2px), x)\n");
        assert!(e.iter().any(|(l, m)| *l == 3 && m.contains("expressão inválida")), "{e:?}");
    }

    #[test]
    fn add_e_max_com_numero_errado_de_shapes_da_erro() {
        for expr in ["add(x)", "max(x)", "add(x, y, x)", "max(x, y, x, y)", "max()", "max(x, add(y, x, x))", "add(x, y) z)"] {
            let e = erros(&format!("tex a 64 grid 1x1\nshape x = ring(r = 1)\nshape y = circle(r = 1)\nout c = {expr}\n"));
            assert!(e.iter().any(|(l, m)| *l == 4 && m.contains("expressão inválida")), "{expr}: {e:?}");
        }
    }

    #[test]
    fn max_com_shape_nao_declarada_da_erro() {
        let e = erros("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = max(x, fantasma)\n");
        assert_eq!(e, vec![(3, "shape `fantasma` não declarada".to_string())]);
    }

    #[test]
    fn mirror_le_como_modificador() {
        let t = ok("tex a 64 grid 1x1\nshape x = circle(r = 0.3) | mirror(axis = y)\nout c = x\n");
        assert_eq!(t.shapes[0].mods[0].nome, "mirror");
    }

    #[test]
    fn pipe_sem_shape_da_erro() {
        let e = erros("tex a 64 grid 1x1\nout c = x\n  | rip(amount = 1)\n");
        assert!(e.iter().any(|(l, _)| *l == 3), "{e:?}");
    }

    #[test]
    fn erode_com_lo_maior_ou_igual_a_hi_da_erro() {
        let e = erros("tex a 64 grid 1x1\nshape x = ring(r = 0.3) | erode(lo = 0.5, hi = 0.2)\nout c = x\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert_eq!(e[0].0, 2);
        assert!(e[0].1.contains("erode"), "{}", e[0].1);
    }

    #[test]
    fn color_le_expr_e_rampa() {
        let t = ok("tex a 64 grid 1x1\nshape arco = arc(r = 1)\nout c = color(arco, #FF0000@0, #FFFF00@1)\n");
        assert_eq!(
            t.outs[0].expr,
            Expr::Color { expr: bx("arco"), rampa: vec![(0.0, [255, 0, 0]), (1.0, [255, 255, 0])] }
        );
        assert!(!t.tingida("c"));
    }

    #[test]
    fn color_aceita_blur_e_add_como_expr() {
        let t = ok("tex a 64 grid 1x1\nshape x = ring(r = 1)\nshape y = circle(r = 1)\nout c = color(blur(x, 4px) * 0.5, #000000@0, #FFFFFF@0.5, #FF0000@1)\nout d = color(add(x, y), #000000@0, #FFFFFF@1)\n");
        let Expr::Color { expr, rampa } = &t.outs[0].expr else { panic!("{:?}", t.outs[0]) };
        assert_eq!(**expr, Expr::Blur { shape: "x".into(), px: 4.0, k: 0.5 });
        assert_eq!(rampa.len(), 3);
        assert_eq!(t.outs[1].expr, Expr::Color { expr: Box::new(Expr::Add(bx("x"), bx("y"))), rampa: vec![(0.0, [0, 0, 0]), (1.0, [255, 255, 255])] });
    }

    #[test]
    fn color_com_hex_invalido_da_erro() {
        for cor in ["#FF00", "#GG0000", "FF0000", "#FF00000"] {
            let e = erros(&format!("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color(x, {cor}@0, #FFFFFF@1)\n"));
            assert_eq!(e.len(), 1, "{cor}: {e:?}");
            assert_eq!(e[0].0, 3);
            assert!(e[0].1.contains("cor") && e[0].1.contains(cor), "{cor}: {}", e[0].1);
        }
    }

    #[test]
    fn color_com_pos_fora_de_0_1_da_erro() {
        for pos in ["1.5", "-0.1", "2"] {
            let e = erros(&format!("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color(x, #000000@0, #FFFFFF@{pos})\n"));
            assert_eq!(e.len(), 1, "{pos}: {e:?}");
            assert!(e[0].1.contains("fora de 0..1"), "{pos}: {}", e[0].1);
        }
    }

    #[test]
    fn color_com_paradas_fora_de_ordem_da_erro() {
        let e = erros("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color(x, #000000@0.7, #FFFFFF@0.3)\n");
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].1.contains("fora de ordem"), "{}", e[0].1);
    }

    #[test]
    fn color_fora_de_2_a_8_paradas_da_erro() {
        let uma = "x, #FFFFFF@0";
        let nove = "x, #FFFFFF@0, #000000@0.1, #000000@0.2, #000000@0.3, #000000@0.4, #000000@0.5, #000000@0.6, #000000@0.7, #000000@0.8, #000000@0.9";
        for corpo in [uma, nove] {
            let e = erros(&format!("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color({corpo})\n"));
            assert_eq!(e.len(), 1, "{corpo}: {e:?}");
            assert!(e[0].1.contains("2 a 8 paradas"), "{corpo}: {}", e[0].1);
        }
        let e = erros("tex a 64 grid 1x1\nshape x = ring(r = 1)\nout c = color(x)\n");
        assert!(e[0].1.contains("color mal formada"), "{e:?}");
    }
}

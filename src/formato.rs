#[derive(Debug, Clone, PartialEq)]
pub struct PropBruta {
    pub linha: usize,
    pub nome: String,
    pub valor: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pai {
    Ancora { nome: String, pos: Option<String>, rot: Option<String> },
    Objeto(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Objeto {
    pub linha: usize,
    pub classe: String,
    pub nome: String,
    pub papel: Option<String>,
    pub pai: Pai,
    pub props: Vec<PropBruta>,
    pub variante_de: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paleta {
    pub linha: usize,
    pub nome: String,
    pub cores: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TexturaDecl {
    pub linha: usize,
    pub nome: String,
    pub caminho: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Acao {
    Emit { obj: String, n: i64 },
    Set { obj: String, prop: String, valor: String },
    Tween {
        obj: String,
        prop: String,
        de: String,
        para: String,
        dur: f64,
        estilo: Option<String>,
        direcao: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Evento {
    pub linha: usize,
    pub t: f64,
    pub acao: Acao,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Efeito {
    pub nome: String,
    pub objetos: Vec<Objeto>,
    pub estilo: Option<(String, usize)>,
    pub paletas: Vec<Paleta>,
    pub texturas: Vec<TexturaDecl>,
    pub por_golpe: bool,
    pub timeline: Vec<Evento>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ErroSintaxe {
    pub linha: usize,
    pub msg: String,
}

/// Lê um .glint (marcos 0 e 1). Valores das props ficam como texto cru.
pub fn ler(fonte: &str) -> Result<Efeito, Vec<ErroSintaxe>> {
    let linhas: Vec<(usize, &str)> = fonte
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, sem_comentario(l)))
        .collect();
    let mut erros = Vec::new();
    let mut nome_efeito = None;
    let mut objetos: Vec<Objeto> = Vec::new();
    let mut estilo: Option<(String, usize)> = None;
    let mut paletas: Vec<Paleta> = Vec::new();
    let mut texturas: Vec<TexturaDecl> = Vec::new();
    let mut por_golpe = false;
    let mut timeline: Vec<Evento> = Vec::new();
    let mut timeline_vista = false;
    // (nome do arco, N) e (papel de layer replicada, N), declarados antes da timeline.
    let mut arcos: Vec<(String, usize)> = Vec::new();
    let mut replicados: Vec<(String, usize)> = Vec::new();

    let primeira = linhas.iter().position(|(_, l)| !l.trim().is_empty());
    if !primeira.map_or(false, |i| palavra(linhas[i].1) == "effect") {
        erros.push(ErroSintaxe { linha: 1, msg: "falta `effect <nome>`".into() });
    }

    let mut i = 0;
    while i < linhas.len() {
        let (no, raw) = linhas[i];
        if raw.trim().is_empty() {
            i += 1;
            continue;
        }
        let (cab, bloco) = match raw.find('{') {
            Some(p) => (raw[..p].trim(), Some(&raw[p + 1..])),
            None => (raw.trim(), None),
        };
        let pal = palavra(cab);

        if pal == "per" || pal == "timeline" {
            let (ev, golpe, prox) = ler_golpe(&linhas, i, &mut erros, &replicados);
            if timeline_vista {
                erros.push(ErroSintaxe { linha: no, msg: "só uma timeline por arquivo".into() });
            } else {
                timeline_vista = true;
                timeline = ev;
                por_golpe = golpe;
            }
            i = prox;
            continue;
        }

        // Cada cabeçalho vira uma lista de (objeto, props-base de variante). Um grupo gera N.
        let novos: Vec<(Objeto, Option<Vec<PropBruta>>)> = if pal == "effect" {
            let partes: Vec<&str> = cab.split_whitespace().collect();
            if primeira != Some(i) {
                erros.push(ErroSintaxe { linha: no, msg: "`effect` deve ser a primeira instrução".into() });
            } else if partes.len() == 2 {
                nome_efeito = Some(partes[1].to_string());
            } else {
                erros.push(ErroSintaxe { linha: no, msg: "falta o nome em `effect <nome>`".into() });
            }
            Vec::new()
        } else if pal == "layer" {
            match ler_layer(cab) {
                Some(Layer::Nova(papel, classe, pai)) => match expande_pai(&arcos, &papel, &pai) {
                    Ok(copias) => {
                        if pai.ends_with("[*]") {
                            replicados.push((papel, copias.len()));
                        }
                        copias
                            .into_iter()
                            .map(|(nome, pai)| {
                                let o = Objeto {
                                    linha: no,
                                    classe: classe.clone(),
                                    nome: nome.clone(),
                                    papel: Some(nome),
                                    pai: Pai::Objeto(pai),
                                    props: Vec::new(),
                                    variante_de: None,
                                };
                                (o, None)
                            })
                            .collect()
                    }
                    Err(msg) => {
                        erros.push(ErroSintaxe { linha: no, msg });
                        Vec::new()
                    }
                },
                Some(Layer::Variante(papel, base, grupo, pai_explicito)) => {
                    let mut out = Vec::new();
                    match grupo.as_deref().map_or(Ok(1), |g| grupo_n(&arcos, g)) {
                        Err(msg) => erros.push(ErroSintaxe { linha: no, msg }),
                        Ok(n) => {
                            if grupo.is_some() {
                                replicados.push((papel.clone(), n));
                            }
                            for k in 1..=n {
                                let sufixo = if grupo.is_some() { k.to_string() } else { String::new() };
                                let nome = format!("{papel}{sufixo}");
                                let base_nome = format!("{base}{sufixo}");
                                match objetos.iter().find(|x| x.nome == base_nome) {
                                    Some(b) => out.push((
                                        Objeto {
                                            linha: no,
                                            classe: b.classe.clone(),
                                            nome: nome.clone(),
                                            papel: Some(nome),
                                            pai: match &grupo {
                                                Some(g) => Pai::Objeto(format!("{g}{k}")),
                                                None => pai_explicito.clone().map_or_else(|| b.pai.clone(), Pai::Objeto),
                                            },
                                            props: Vec::new(),
                                            variante_de: Some(base_nome),
                                        },
                                        Some(b.props.clone()),
                                    )),
                                    None => erros.push(ErroSintaxe {
                                        linha: no,
                                        msg: format!("variant de `{base}`: camada base não declarada antes"),
                                    }),
                                }
                            }
                        }
                    }
                    out
                }
                None => {
                    erros.push(ErroSintaxe {
                        linha: no,
                        msg: "esperado `layer <papel>: <Classe> in <pai>` ou `layer <papel>: variant <base> [in <pai>]`".into(),
                    });
                    Vec::new()
                }
            }
        } else if pal == "style" {
            match cab.split_whitespace().collect::<Vec<_>>().as_slice() {
                ["style", nome] if estilo.is_none() => estilo = Some((nome.to_string(), no)),
                ["style", _] => erros.push(ErroSintaxe {
                    linha: no,
                    msg: "`style` repetido: só um por arquivo".into(),
                }),
                _ => erros.push(ErroSintaxe { linha: no, msg: "esperado `style <nome>`".into() }),
            }
            Vec::new()
        } else if pal == "palette" {
            match ler_paleta(cab) {
                Some((nome, cores)) => paletas.push(Paleta { linha: no, nome, cores }),
                None => erros.push(ErroSintaxe {
                    linha: no,
                    msg: "esperado `palette <nome> = #hex, #hex, ...`".into(),
                }),
            }
            Vec::new()
        } else if pal == "texture" {
            match ler_textura(cab) {
                Some((nome, caminho)) => texturas.push(TexturaDecl { linha: no, nome, caminho }),
                None => erros.push(ErroSintaxe {
                    linha: no,
                    msg: "esperado `texture <nome> = <caminho>`".into(),
                }),
            }
            Vec::new()
        } else if eh_classe(pal) && cab.contains(" along ") {
            match ler_arco(cab) {
                Ok((grupo, pais)) => {
                    arcos.push((grupo.clone(), pais.len()));
                    pais.into_iter()
                        .enumerate()
                        .map(|(k, pai)| {
                            let o = Objeto {
                                linha: no,
                                classe: "Attachment".into(),
                                nome: format!("{grupo}{}", k + 1),
                                papel: None,
                                pai,
                                props: Vec::new(),
                                variante_de: None,
                            };
                            (o, None)
                        })
                        .collect()
                }
                Err(msg) => {
                    erros.push(ErroSintaxe { linha: no, msg });
                    Vec::new()
                }
            }
        } else if eh_classe(pal) {
            match ler_cabecalho_objeto(cab) {
                Some((classe, nome, pai)) => vec![(
                    Objeto {
                        linha: no,
                        classe,
                        nome,
                        papel: None,
                        pai,
                        props: Vec::new(),
                        variante_de: None,
                    },
                    None,
                )],
                None => {
                    erros.push(ErroSintaxe {
                        linha: no,
                        msg: "esperado `<Classe> <nome> in <pai>` ou `<Classe> <nome> on <ancora> [at (x, y, z)]`"
                            .into(),
                    });
                    Vec::new()
                }
            }
        } else if pal.is_empty() {
            erros.push(ErroSintaxe { linha: no, msg: "instrução não reconhecida".into() });
            Vec::new()
        } else {
            erros.push(ErroSintaxe { linha: no, msg: format!("`{pal}` não é instrução do .glint") });
            Vec::new()
        };

        // Sempre consome o bloco, mesmo se o cabeçalho deu erro, para não
        // confundir as props com instruções.
        let (props, prox) = match bloco {
            Some(resto) => ler_bloco(&linhas, i, resto, &mut erros),
            None => (Vec::new(), i + 1),
        };

        for (mut o, base) in novos {
            if objetos.iter().any(|x| x.nome == o.nome) {
                erros.push(ErroSintaxe { linha: o.linha, msg: format!("objeto `{}` repetido", o.nome) });
            } else {
                o.props = match base {
                    Some(mut base) => {
                        mescla(&mut base, props.clone());
                        base
                    }
                    None => props.clone(),
                };
                objetos.push(o);
            }
        }
        i = prox;
    }

    erros.sort_by_key(|e| e.linha);
    match nome_efeito {
        Some(nome) if erros.is_empty() => Ok(Efeito {
            nome,
            objetos,
            estilo,
            paletas,
            texturas,
            por_golpe,
            timeline,
        }),
        _ => Err(erros),
    }
}

/// Props do override trocam as de mesmo nome (valor e linha); as novas entram no fim.
fn mescla(base: &mut Vec<PropBruta>, over: Vec<PropBruta>) {
    for p in over {
        match base.iter_mut().find(|x| x.nome == p.nome) {
            Some(x) => *x = p,
            None => base.push(p),
        }
    }
}

/// Cópias `(papel, pai)` de uma layer. Pai `<grupo>[*]` vira `<papel>1..N` sobre `<grupo>1..N`.
fn expande_pai(arcos: &[(String, usize)], papel: &str, pai: &str) -> Result<Vec<(String, String)>, String> {
    match pai.strip_suffix("[*]") {
        None => Ok(vec![(papel.to_string(), pai.to_string())]),
        Some(grupo) => {
            let n = grupo_n(arcos, grupo)?;
            Ok((1..=n).map(|k| (format!("{papel}{k}"), format!("{grupo}{k}"))).collect())
        }
    }
}

/// N do arco `grupo`; erro se nenhum arco com esse nome foi declarado antes.
fn grupo_n(arcos: &[(String, usize)], grupo: &str) -> Result<usize, String> {
    arcos
        .iter()
        .find(|(g, _)| g.as_str() == grupo)
        .map(|(_, n)| *n)
        .ok_or_else(|| {
            format!("grupo `{grupo}` inexistente: declare antes `Attachment {grupo}[N] on <ancora> along arc(...)`")
        })
}

/// Teto de N num arco: evita que uma entrada externa peça milhões de attachments.
const ARCO_N_MAX: i64 = 1000;

/// `Attachment <nome>[N] on <ancora> along arc(c = (x, y, z), r = R, from = A, to = B, plane = XY|XZ|YZ)`.
/// Devolve o nome do grupo e a pai (âncora + pos + rot) de cada um dos N attachments.
/// Pontos inclusive nas pontas (A e B); no plano XY o rot põe o eixo Y para fora do arco.
fn ler_arco(cab: &str) -> Result<(String, Vec<Pai>), String> {
    const USO: &str = "esperado `Attachment <nome>[N] on <ancora> along arc(c = (x, y, z), r = R, from = A, to = B, plane = XY|XZ|YZ)`";
    let (antes, resto) = cab.split_once(" along ").ok_or(USO)?;
    let dentro = resto.trim().strip_prefix("arc(").and_then(|s| s.strip_suffix(')')).ok_or(USO)?;
    let (nome_n, ancora) = match antes.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["Attachment", nome_n, "on", ancora] => (*nome_n, *ancora),
        _ => return Err(USO.into()),
    };
    let (nome, n_txt) = nome_n
        .strip_suffix(']')
        .and_then(|s| s.split_once('['))
        .ok_or_else(|| format!("arco precisa de `<nome>[N]`, veio `{nome_n}`"))?;
    let n: i64 = n_txt.parse().map_err(|_| format!("N `{n_txt}` não é inteiro"))?;
    if n < 2 {
        return Err(format!("arco precisa de N >= 2, veio {n}"));
    }
    if n > ARCO_N_MAX {
        return Err(format!("arco aceita N até {ARCO_N_MAX}, veio {n}"));
    }

    let (mut c, mut r, mut de, mut para, mut plano) = (None, None, None, None, None);
    for parte in divide_fora(dentro, |ch| ch == ',') {
        let (k, v) = parte
            .split_once('=')
            .ok_or_else(|| format!("parâmetro `{}` sem `=` no arc", parte.trim()))?;
        let v = v.trim();
        match k.trim() {
            "c" => c = Some(ler_vetor3(v).ok_or_else(|| format!("c `{v}` não é (x, y, z)"))?),
            "r" => r = Some(ler_finito(v, "r")?),
            "from" => de = Some(ler_finito(v, "from")?),
            "to" => para = Some(ler_finito(v, "to")?),
            "plane" => plano = Some(v),
            outro => return Err(format!("parâmetro `{outro}` desconhecido no arc")),
        }
    }
    let falta = |nome: &str| format!("arc sem `{nome}`");
    let [cx, cy, cz] = c.ok_or_else(|| falta("c"))?;
    if ![cx, cy, cz].iter().all(|v| v.is_finite()) {
        return Err("c precisa ser número finito".into());
    }
    let r = r.ok_or_else(|| falta("r"))?;
    let de = de.ok_or_else(|| falta("from"))?;
    let para = para.ok_or_else(|| falta("to"))?;
    let plano = plano.ok_or_else(|| falta("plane"))?;
    if !matches!(plano, "XY" | "XZ" | "YZ") {
        return Err(format!("plane `{plano}` inválido: use XY, XZ ou YZ"));
    }

    let n = n as usize;
    let mut pais = Vec::with_capacity(n);
    for k in 0..n {
        let graus = de + (para - de) * k as f64 / (n - 1) as f64;
        if !graus.is_finite() {
            return Err(format!("posição do ponto {} do arc sai do intervalo de números", k + 1));
        }
        let a = graus.to_radians();
        let (x, y, z, rot) = match plano {
            "XY" => (cx + r * a.cos(), cy + r * a.sin(), cz, Some(format!("(0, 0, {})", num_txt(graus - 90.0)))),
            "XZ" => (cx + r * a.cos(), cy, cz + r * a.sin(), None),
            _ => (cx, cy + r * a.cos(), cz + r * a.sin(), None),
        };
        if ![x, y, z].iter().all(|v| v.is_finite()) {
            return Err(format!("posição do ponto {} do arc sai do intervalo de números", k + 1));
        }
        let pos = format!("({}, {}, {})", num_txt(x), num_txt(y), num_txt(z));
        pais.push(Pai::Ancora { nome: ancora.to_string(), pos: Some(pos), rot });
    }
    Ok((nome.to_string(), pais))
}

/// Número de pos/rot: arredonda a 1e-9 para tirar ruído (cos(90°) etc.) e não sai "-0".
/// Acima de 1e6 não arredonda: `v * 1e9` estouraria para `inf` (e o f64 já não tem essa casa).
fn num_txt(v: f64) -> String {
    let r = if v.abs() < 1e6 { (v * 1e9).round() / 1e9 } else { v };
    format!("{}", r + 0.0)
}

fn ler_f64(v: &str) -> Result<f64, String> {
    v.parse().map_err(|_| format!("`{v}` não é número"))
}

/// Número que precisa ser finito (rejeita `NaN` e `inf`, que o parse aceitaria).
fn ler_finito(v: &str, nome: &str) -> Result<f64, String> {
    let x = ler_f64(v)?;
    if x.is_finite() {
        Ok(x)
    } else {
        Err(format!("{nome} precisa ser número finito, veio `{v}`"))
    }
}

/// `(x, y, z)` -> três números.
fn ler_vetor3(s: &str) -> Option<[f64; 3]> {
    let v = s
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split(',')
        .map(|p| p.trim().parse::<f64>().ok())
        .collect::<Option<Vec<f64>>>()?;
    <[f64; 3]>::try_from(v).ok()
}

/// Lê `per hit { timeline { ... } }` ou `timeline { ... }` a partir de `i`.
/// Devolve (eventos, por_golpe, próximo índice).
fn ler_golpe(
    linhas: &[(usize, &str)],
    i: usize,
    erros: &mut Vec<ErroSintaxe>,
    rep: &[(String, usize)],
) -> (Vec<Evento>, bool, usize) {
    let (no, raw) = linhas[i];
    if palavra(raw) != "per" {
        if !cabecalho_abre(raw, "timeline") {
            erros.push(ErroSintaxe { linha: no, msg: "esperado `timeline {`".into() });
            return (Vec::new(), false, i + 1);
        }
        let (ev, prox) = ler_timeline(linhas, i, erros, rep);
        return (ev, false, prox);
    }
    if !cabecalho_abre(raw, "per hit") {
        erros.push(ErroSintaxe { linha: no, msg: "esperado `per hit {`".into() });
        return (Vec::new(), true, i + 1);
    }
    let j = prox_nao_vazia(linhas, i + 1);
    if j == linhas.len() || !cabecalho_abre(linhas[j].1, "timeline") {
        erros.push(ErroSintaxe { linha: no, msg: "esperado `timeline {` dentro de `per hit`".into() });
        return (Vec::new(), true, i + 1);
    }
    let (ev, k) = ler_timeline(linhas, j, erros, rep);
    let m = prox_nao_vazia(linhas, k);
    if m == linhas.len() {
        erros.push(ErroSintaxe { linha: no, msg: "`per hit {` sem `}` até o fim do arquivo".into() });
        (ev, true, m)
    } else if linhas[m].1.trim() == "}" {
        (ev, true, m + 1)
    } else {
        erros.push(ErroSintaxe { linha: linhas[m].0, msg: "esperado `}` fechando `per hit`".into() });
        (ev, true, k)
    }
}

/// `true` se a linha é `<nome> {` e nada mais depois da chave.
fn cabecalho_abre(raw: &str, nome: &str) -> bool {
    match raw.find('{') {
        Some(p) => raw[..p].trim() == nome && raw[p + 1..].trim().is_empty(),
        None => false,
    }
}

fn prox_nao_vazia(linhas: &[(usize, &str)], de: usize) -> usize {
    (de..linhas.len()).find(|&k| !linhas[k].1.trim().is_empty()).unwrap_or(linhas.len())
}

/// Lê as linhas de `timeline {` (índice `hdr`) até a `}` sozinha.
/// Devolve os eventos e o índice depois da `}`.
fn ler_timeline(
    linhas: &[(usize, &str)],
    hdr: usize,
    erros: &mut Vec<ErroSintaxe>,
    rep: &[(String, usize)],
) -> (Vec<Evento>, usize) {
    let mut evs = Vec::new();
    let mut k = hdr + 1;
    while k < linhas.len() {
        let (no, raw) = linhas[k];
        k += 1;
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if t == "}" {
            return (evs, k);
        }
        ler_linha_timeline(no, t, &mut evs, erros, rep);
    }
    erros.push(ErroSintaxe { linha: linhas[hdr].0, msg: "`{` sem `}` até o fim do arquivo".into() });
    (evs, k)
}

/// `<t>  <acao>, <acao>, ...` -> um Evento por ação, todos com o mesmo t.
/// Ação sobre layer replicada vira uma por cópia (`fogo` -> `fogo1`..`fogoN`).
/// `emit <papel> N sweep D` põe a cópia i no tempo t + (i-1)*D.
fn ler_linha_timeline(
    no: usize,
    t: &str,
    evs: &mut Vec<Evento>,
    erros: &mut Vec<ErroSintaxe>,
    rep: &[(String, usize)],
) {
    let (tempo, resto) = match t.split_once(char::is_whitespace) {
        Some((a, b)) => (a, b.trim()),
        None => (t, ""),
    };
    let Ok(tempo) = tempo.parse::<f64>() else {
        erros.push(ErroSintaxe { linha: no, msg: format!("tempo `{tempo}` não é número") });
        return;
    };
    if resto.is_empty() {
        erros.push(ErroSintaxe { linha: no, msg: "linha sem ação depois do tempo".into() });
        return;
    }
    for parte in divide_fora(resto, |c| c == ',') {
        let parte = parte.trim();
        let (texto, sweep) = match parte.split_once(" sweep ") {
            Some((a, d)) if a.split_whitespace().next() == Some("emit") => (a.trim(), Some(d.trim())),
            _ => (parte, None),
        };
        let acao = match ler_acao(texto) {
            Ok(a) => a,
            Err(msg) => {
                erros.push(ErroSintaxe { linha: no, msg });
                continue;
            }
        };
        let passo = match sweep {
            None => 0.0,
            Some(d) => match d.parse::<f64>() {
                Ok(d) => d,
                Err(_) => {
                    erros.push(ErroSintaxe { linha: no, msg: format!("sweep `{d}` não é número") });
                    continue;
                }
            },
        };
        let obj = objeto_da(&acao).to_string();
        match rep.iter().find(|(p, _)| *p == obj) {
            Some((_, n)) => {
                for k in 0..*n {
                    let novo = format!("{obj}{}", k + 1);
                    let t_k = tempo + k as f64 * passo;
                    evs.push(Evento { linha: no, t: t_k, acao: com_obj(&acao, novo) });
                }
            }
            None if sweep.is_some() => erros.push(ErroSintaxe {
                linha: no,
                msg: format!("sweep só vale para layer replicada: `{obj}` não é"),
            }),
            None => evs.push(Evento { linha: no, t: tempo, acao }),
        }
    }
}

fn objeto_da(acao: &Acao) -> &str {
    match acao {
        Acao::Emit { obj, .. } | Acao::Set { obj, .. } | Acao::Tween { obj, .. } => obj,
    }
}

fn com_obj(acao: &Acao, novo: String) -> Acao {
    let mut a = acao.clone();
    match &mut a {
        Acao::Emit { obj, .. } | Acao::Set { obj, .. } | Acao::Tween { obj, .. } => *obj = novo,
    }
    a
}

fn ler_acao(s: &str) -> Result<Acao, String> {
    let (verbo, resto) = match s.split_once(char::is_whitespace) {
        Some((a, b)) => (a, b.trim()),
        None => (s, ""),
    };
    match verbo {
        "emit" => match resto.split_whitespace().collect::<Vec<_>>().as_slice() {
            [obj, n] => match n.parse::<i64>() {
                Ok(n) => Ok(Acao::Emit { obj: obj.to_string(), n }),
                Err(_) => Err(format!("emit: `{n}` não é inteiro")),
            },
            _ => Err("esperado `emit <objeto> <n>`".into()),
        },
        "set" => {
            let uso = "esperado `set <objeto>.<Prop> = <valor>`";
            let Some((alvo, valor)) = resto.split_once('=') else {
                return Err(uso.into());
            };
            match alvo.trim().split_once('.') {
                Some((obj, prop)) if !obj.is_empty() && !prop.is_empty() => Ok(Acao::Set {
                    obj: obj.into(),
                    prop: prop.into(),
                    valor: valor.trim().into(),
                }),
                _ => Err(uso.into()),
            }
        }
        "tween" => ler_tween(resto),
        "" => Err("ação vazia".into()),
        outra => Err(format!("ação `{outra}` desconhecida")),
    }
}

/// `<obj>.<Prop> <de> -> <para> <dur> [<EasingStyle> [<EasingDirection>]]`
fn ler_tween(resto: &str) -> Result<Acao, String> {
    const USO: &str =
        "esperado `tween <objeto>.<Prop> <de> -> <para> <dur> [<EasingStyle> [<EasingDirection>]]`";
    let partes: Vec<&str> = divide_fora(resto, char::is_whitespace)
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    match partes.as_slice() {
        [alvo, de, "->", para, dur, extra @ ..] if extra.len() <= 2 => {
            let Some((obj, prop)) = alvo.split_once('.') else {
                return Err(USO.into());
            };
            let dur_n = dur.parse::<f64>().map_err(|_| format!("dur `{dur}` não é número"))?;
            Ok(Acao::Tween {
                obj: obj.into(),
                prop: prop.into(),
                de: de.to_string(),
                para: para.to_string(),
                dur: dur_n,
                estilo: extra.first().map(|s| s.to_string()),
                direcao: extra.get(1).map(|s| s.to_string()),
            })
        }
        _ => Err(USO.into()),
    }
}

/// Divide `s` nos separadores fora de `()` e `[]`. Partes vazias são mantidas.
fn divide_fora(s: &str, sep: impl Fn(char) -> bool) -> Vec<&str> {
    let mut partes = Vec::new();
    let mut profund: i32 = 0;
    let mut ini = 0;
    for (pos, c) in s.char_indices() {
        match c {
            '[' | '(' => profund += 1,
            ']' | ')' => profund = (profund - 1).max(0),
            _ if profund == 0 && sep(c) => {
                partes.push(&s[ini..pos]);
                ini = pos + c.len_utf8();
            }
            _ => {}
        }
    }
    partes.push(&s[ini..]);
    partes
}

/// `palette <nome> = #hex, #hex, ...`
fn ler_paleta(cab: &str) -> Option<(String, Vec<String>)> {
    let (nome, cores) = cab.strip_prefix("palette")?.split_once('=')?;
    let nome = nome.trim();
    let cores: Vec<String> = divide_fora(cores, |c| c == ',')
        .into_iter()
        .map(|c| c.trim().to_string())
        .collect();
    if nome.is_empty() || nome.contains(char::is_whitespace) || cores.iter().any(|c| c.is_empty()) {
        None
    } else {
        Some((nome.to_string(), cores))
    }
}

/// `texture <nome> = <caminho>`
fn ler_textura(cab: &str) -> Option<(String, String)> {
    let (nome, caminho) = cab.strip_prefix("texture")?.split_once('=')?;
    let (nome, caminho) = (nome.trim(), caminho.trim());
    if nome.is_empty() || nome.contains(char::is_whitespace) || caminho.is_empty() {
        None
    } else {
        Some((nome.to_string(), caminho.to_string()))
    }
}

/// Remove `# ...` quando o `#` é seguido de espaço, tab ou fim de linha.
fn sem_comentario(l: &str) -> &str {
    let b = l.as_bytes();
    for i in 0..b.len() {
        if b[i] == b'#' && (i + 1 == b.len() || b[i + 1] == b' ' || b[i + 1] == b'\t') {
            return &l[..i];
        }
    }
    l
}

fn palavra(l: &str) -> &str {
    l.split_whitespace().next().unwrap_or("")
}

fn eh_classe(s: &str) -> bool {
    s.chars().next().map_or(false, |c| c.is_uppercase())
}

/// `<Classe> <nome> in <pai>` ou `<Classe> <nome> on <ancora> [at (x, y, z) [rot (rx, ry, rz)]]`.
/// Só a forma `on` aceita `at`, e só `at` aceita `rot`; quem decide se a classe pode ficar ali é o check.
fn ler_cabecalho_objeto(cab: &str) -> Option<(String, String, Pai)> {
    let (resto, pos, rot) = match cab.find(" at (") {
        Some(p) => {
            let ini = p + 4;
            let fim = ini + cab[ini..].find(')')? + 1;
            let depois = cab[fim..].trim_start();
            let (rot, sobra) = if depois.starts_with("rot (") {
                let f = depois.find(')')? + 1;
                (Some(depois[4..f].to_string()), &depois[f..])
            } else {
                (None, depois)
            };
            (format!("{} {}", &cab[..p], sobra), Some(cab[ini..fim].to_string()), rot)
        }
        None => (cab.to_string(), None, None),
    };
    match resto.split_whitespace().collect::<Vec<_>>().as_slice() {
        [classe, nome, "in", pai] if pos.is_none() => {
            Some((classe.to_string(), nome.to_string(), Pai::Objeto(pai.to_string())))
        }
        [classe, nome, "on", ancora] => Some((
            classe.to_string(),
            nome.to_string(),
            Pai::Ancora { nome: ancora.to_string(), pos, rot },
        )),
        _ => None,
    }
}

enum Layer {
    /// (papel, classe, pai)
    Nova(String, String, String),
    /// (papel, base, grupo sem `[*]` quando replicada, pai explícito de `variant ... in <pai>`; sem os dois, herda o pai da base)
    Variante(String, String, Option<String>, Option<String>),
}

fn ler_layer(cab: &str) -> Option<Layer> {
    let resto = cab.strip_prefix("layer")?.trim_start();
    let (papel, r) = resto.split_once(':')?;
    let papel = papel.trim();
    if papel.is_empty() || papel.contains(char::is_whitespace) {
        return None;
    }
    match r.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["variant", base] => Some(Layer::Variante(papel.to_string(), base.to_string(), None, None)),
        ["variant", base, "in", grupo] if grupo.ends_with("[*]") => Some(Layer::Variante(
            papel.to_string(),
            base.to_string(),
            Some(grupo[..grupo.len() - "[*]".len()].to_string()),
            None,
        )),
        ["variant", base, "in", pai] => {
            Some(Layer::Variante(papel.to_string(), base.to_string(), None, Some(pai.to_string())))
        }
        [classe, "in", pai] if eh_classe(classe) => {
            Some(Layer::Nova(papel.to_string(), classe.to_string(), pai.to_string()))
        }
        _ => None,
    }
}

/// Lê o corpo de um bloco `{ ... }` a partir de `resto` (texto após o `{`
/// na linha `linhas[ini]`). Devolve as props e o índice da próxima linha.
fn ler_bloco(
    linhas: &[(usize, &str)],
    ini: usize,
    resto: &str,
    erros: &mut Vec<ErroSintaxe>,
) -> (Vec<PropBruta>, usize) {
    let mut props = Vec::new();
    let mut texto = String::new();
    let mut linha: Option<usize> = None;
    let mut profund: i32 = 0;
    let mut k = ini;
    let mut corpo = resto;
    loop {
        let no = linhas[k].0;
        for (pos, c) in corpo.char_indices() {
            if profund == 0 && c == '}' {
                fecha_prop(&mut texto, &mut linha, &mut props, erros);
                if !corpo[pos + 1..].trim().is_empty() {
                    erros.push(ErroSintaxe { linha: no, msg: "texto depois de `}`".into() });
                }
                return (props, k + 1);
            }
            if profund == 0 && c == ',' {
                fecha_prop(&mut texto, &mut linha, &mut props, erros);
                continue;
            }
            match c {
                '[' | '(' => profund += 1,
                ']' | ')' => profund = (profund - 1).max(0),
                _ => {}
            }
            if linha.is_none() && !c.is_whitespace() {
                linha = Some(no);
            }
            texto.push(c);
        }
        if profund == 0 {
            fecha_prop(&mut texto, &mut linha, &mut props, erros);
        } else {
            texto.push(' ');
        }
        k += 1;
        if k == linhas.len() {
            erros.push(ErroSintaxe {
                linha: linhas[ini].0,
                msg: "`{` sem `}` até o fim do arquivo".into(),
            });
            return (props, k);
        }
        corpo = linhas[k].1;
    }
}

fn fecha_prop(
    texto: &mut String,
    linha: &mut Option<usize>,
    props: &mut Vec<PropBruta>,
    erros: &mut Vec<ErroSintaxe>,
) {
    let t = texto.trim().to_string();
    texto.clear();
    let l = match linha.take() {
        Some(l) if !t.is_empty() => l,
        _ => return,
    };
    match t.split_once('=') {
        None => erros.push(ErroSintaxe { linha: l, msg: format!("propriedade `{t}` sem `=`") }),
        Some((n, _)) if n.trim().is_empty() => {
            erros.push(ErroSintaxe { linha: l, msg: "propriedade sem nome antes do `=`".into() })
        }
        Some((n, v)) => props.push(PropBruta {
            linha: l,
            nome: n.trim().to_string(),
            valor: v.trim().to_string(),
        }),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const EXEMPLO: &str = include_str!("../exemplos/slash_m0.glint");

    fn prop<'a>(o: &'a Objeto, nome: &str) -> &'a PropBruta {
        o.props.iter().find(|p| p.nome == nome).expect("prop existe")
    }

    #[test]
    fn exemplo_estrutura() {
        let e = ler(EXEMPLO).expect("exemplo válido");
        assert_eq!(e.nome, "slash_azul");
        assert_eq!(e.objetos.len(), 6);
        let attachments = e.objetos.iter().filter(|o| o.classe == "Attachment").count();
        let layers = e.objetos.iter().filter(|o| o.papel.is_some()).count();
        assert_eq!(attachments, 2);
        assert_eq!(layers, 4);
    }

    #[test]
    fn exemplo_centro_e_core() {
        let e = ler(EXEMPLO).unwrap();
        let centro = e.objetos.iter().find(|o| o.nome == "centro").unwrap();
        assert_eq!(
            centro.pai,
            Pai::Ancora { nome: "root".into(), pos: Some("(0, 1.5, -3)".into()), rot: None }
        );
        let core = e.objetos.iter().find(|o| o.nome == "core").unwrap();
        assert_eq!(core.papel.as_deref(), Some("core"));
        assert_eq!(core.classe, "ParticleEmitter");
        assert_eq!(core.pai, Pai::Objeto("centro".into()));
    }

    #[test]
    fn exemplo_valores_e_linhas() {
        let e = ler(EXEMPLO).unwrap();
        let core = e.objetos.iter().find(|o| o.nome == "core").unwrap();
        let size = prop(core, "Size");
        assert_eq!(size.valor, "[0:6, 0.3:8, 1:8.5]");
        assert_eq!(size.linha, 12);
        assert_eq!(prop(core, "Color").valor, "#FFFFFF");
        let sparks = e.objetos.iter().find(|o| o.nome == "sparks").unwrap();
        assert_eq!(prop(sparks, "SpreadAngle").valor, "(15, 120)");
    }

    #[test]
    fn bloco_numa_linha() {
        let e = ler("effect x\nParticleEmitter x in a { A = 1, B = [0:1, 1:2] }").unwrap();
        let o = &e.objetos[0];
        assert_eq!(o.props.len(), 2);
        assert_eq!(o.props[1].nome, "B");
        assert_eq!(o.props[1].valor, "[0:1, 1:2]");
    }

    #[test]
    fn bloco_vazio() {
        let e = ler("effect x\nParticleEmitter x in a { }").unwrap();
        assert!(e.objetos[0].props.is_empty());
    }

    #[test]
    fn comentario_no_fim_da_prop() {
        let e = ler("effect x\nParticleEmitter x in a {\n  A = 1 # texto\n  B = #FFF\n}").unwrap();
        let o = &e.objetos[0];
        assert_eq!(o.props.len(), 2);
        assert_eq!(o.props[0].valor, "1");
        assert_eq!(o.props[1].valor, "#FFF");
    }

    #[test]
    fn falta_effect() {
        let erros = ler("ParticleEmitter x in a").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 1 && e.msg.contains("falta `effect <nome>`")));
    }

    #[test]
    fn instrucao_desconhecida() {
        let erros = ler("effect x\nfoo anime").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 2 && e.msg.contains("não é instrução do .glint")));
    }

    #[test]
    fn style_repetido_erra_no_segundo() {
        let erros = ler("effect x\nstyle anime\nstyle gotico").unwrap_err();
        assert_eq!(erros.len(), 1);
        assert_eq!(erros[0].linha, 3);
        assert!(erros[0].msg.contains("repetido"));
    }

    const SLASH: &str = include_str!("../exemplos/slash.glint");

    fn objeto<'a>(e: &'a Efeito, nome: &str) -> &'a Objeto {
        e.objetos.iter().find(|o| o.nome == nome).expect("objeto existe")
    }

    fn tween(ev: &Evento) -> (&str, &str, &str, f64, Option<&str>, Option<&str>) {
        match &ev.acao {
            Acao::Tween { obj, prop, de, dur, estilo, direcao, .. } => (
                obj.as_str(),
                prop.as_str(),
                de.as_str(),
                *dur,
                estilo.as_deref(),
                direcao.as_deref(),
            ),
            outra => panic!("esperado Tween, veio {outra:?}"),
        }
    }

    #[test]
    fn slash_cabecalho_paletas_texturas() {
        let e = ler(SLASH).expect("slash válido");
        assert_eq!(e.estilo, Some(("anime".into(), 3)));
        assert_eq!(e.paletas.len(), 1);
        assert_eq!(e.paletas[0].nome, "azul");
        assert_eq!(e.paletas[0].cores, ["#FFFFFF", "#7FD4FF", "#1E6BFF"]);
        assert_eq!(e.texturas.len(), 3);
        assert_eq!(
            e.texturas[0],
            TexturaDecl { linha: 6, nome: "corte".into(), caminho: "tex/corte.glint".into() }
        );
        assert!(e.por_golpe);
    }

    #[test]
    fn slash_variante_shadow() {
        let e = ler(SLASH).unwrap();
        let s = objeto(&e, "shadow");
        assert_eq!(s.classe, "ParticleEmitter");
        assert_eq!(s.pai, Pai::Objeto("centro".into()));
        assert_eq!(s.papel.as_deref(), Some("shadow"));
        assert_eq!(s.variante_de.as_deref(), Some("core"));
        assert_eq!(prop(s, "Color").valor, "#000000");
        assert_eq!(prop(s, "Texture").valor, "corte");
        assert_eq!(prop(s, "Size").valor, "[0:6.3, 1:8.8]");
        assert_eq!(prop(s, "ZOffset").valor, "-0.2");
        assert_eq!(objeto(&e, "core").variante_de, None);
    }

    #[test]
    fn slash_flash_e_pointlight() {
        let e = ler(SLASH).unwrap();
        let f = objeto(&e, "flash");
        assert_eq!(f.classe, "PointLight");
        assert_eq!(f.pai, Pai::Objeto("centro".into()));
    }

    #[test]
    fn slash_timeline() {
        let e = ler(SLASH).unwrap();
        assert_eq!(e.timeline.len(), 6);
        let emits: Vec<(&str, i64)> = e.timeline[..4]
            .iter()
            .map(|ev| {
                assert_eq!(ev.t, 0.0);
                match &ev.acao {
                    Acao::Emit { obj, n } => (obj.as_str(), *n),
                    outra => panic!("esperado Emit, veio {outra:?}"),
                }
            })
            .collect();
        assert_eq!(emits, [("core", 1), ("shadow", 1), ("wind", 4), ("sparks", 30)]);
        assert_eq!(e.timeline[0].linha, 37);
        assert_eq!(
            tween(&e.timeline[4]),
            ("flash", "Brightness", "0", 0.04, Some("Linear"), None)
        );
        assert_eq!(e.timeline[4].t, 0.0);
        assert_eq!(
            tween(&e.timeline[5]),
            ("flash", "Brightness", "5", 0.20, Some("Quad"), Some("In"))
        );
        assert_eq!(e.timeline[5].t, 0.04);
    }

    #[test]
    fn slash_m0_continua_sem_marco_1() {
        let e = ler(EXEMPLO).unwrap();
        assert_eq!(e.estilo, None);
        assert!(e.paletas.is_empty() && e.texturas.is_empty() && e.timeline.is_empty());
        assert!(!e.por_golpe);
        assert!(e.objetos.iter().all(|o| o.variante_de.is_none()));
    }

    #[test]
    fn timeline_solta_nao_e_golpe() {
        let e = ler("effect x\ntimeline {\n  0 emit a 1\n}").unwrap();
        assert!(!e.por_golpe);
        assert_eq!(e.timeline.len(), 1);
    }

    #[test]
    fn segunda_timeline_erra() {
        let erros = ler("effect x\ntimeline {\n}\ntimeline {\n}").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 4 && e.msg.contains("só uma timeline")));
    }

    #[test]
    fn variant_de_base_nao_declarada_erra() {
        let erros = ler("effect x\nlayer a: variant nada { Rate = 0 }").unwrap_err();
        assert!(erros
            .iter()
            .any(|e| e.linha == 2 && e.msg.contains("camada base não declarada")));
    }

    #[test]
    fn variant_troca_e_acrescenta_props() {
        let e = ler("effect x\nParticleEmitter a in r { A = 1, B = 2 }\nlayer c: variant a { B = 3, C = 4 }")
            .unwrap();
        let c = objeto(&e, "c");
        assert_eq!(c.props.len(), 3);
        assert_eq!(prop(c, "B").valor, "3");
        assert_eq!(prop(c, "B").linha, 3);
        assert_eq!(prop(c, "C").valor, "4");
        assert_eq!(c.classe, "ParticleEmitter");
    }

    #[test]
    fn variant_in_troca_o_pai() {
        let e = ler("effect x\nParticleEmitter a in r { A = 1 }\nlayer b: variant a in outro { Rate = 0 }\nlayer c: variant a { Rate = 1 }")
            .unwrap();
        let b = objeto(&e, "b");
        assert_eq!(b.pai, Pai::Objeto("outro".into()));
        assert_eq!(b.variante_de.as_deref(), Some("a"));
        assert_eq!(b.classe, "ParticleEmitter");
        assert_eq!(prop(b, "Rate").valor, "0");
        let c = objeto(&e, "c");
        assert_eq!(c.pai, Pai::Objeto("r".into()));
        assert_eq!(c.variante_de.as_deref(), Some("a"));
    }

    #[test]
    fn variant_in_troca_pai_de_ancora() {
        let e = ler("effect x\nAttachment p on root\nParticleEmitter a on root { A = 1 }\nlayer b: variant a in p")
            .unwrap();
        assert_eq!(objeto(&e, "b").pai, Pai::Objeto("p".into()));
    }

    #[test]
    fn emit_nao_inteiro_erra() {
        let erros = ler("effect x\ntimeline {\n  0 emit core 1.5\n}").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 3 && e.msg.contains("não é inteiro")));
    }

    #[test]
    fn acao_desconhecida_erra() {
        let erros = ler("effect x\ntimeline {\n  0 explode core\n}").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 3 && e.msg.contains("`explode`")));
    }

    #[test]
    fn tween_vector3_com_espacos() {
        let e = ler("effect x\ntimeline {\n  0.1 tween a.Position (0, 1, 0) -> (0, 2, 0) 0.3\n}").unwrap();
        assert_eq!(e.timeline.len(), 1);
        assert_eq!(e.timeline[0].t, 0.1);
        assert_eq!(
            tween(&e.timeline[0]),
            ("a", "Position", "(0, 1, 0)", 0.3, None, None)
        );
        match &e.timeline[0].acao {
            Acao::Tween { para, .. } => assert_eq!(para, "(0, 2, 0)"),
            outra => panic!("esperado Tween, veio {outra:?}"),
        }
    }

    #[test]
    fn set_e_tempo_negativo() {
        let e = ler("effect x\ntimeline {\n  -0.1 set flash.Brightness = 2\n}").unwrap();
        assert_eq!(e.timeline[0].t, -0.1);
        assert_eq!(
            e.timeline[0].acao,
            Acao::Set { obj: "flash".into(), prop: "Brightness".into(), valor: "2".into() }
        );
    }

    #[test]
    fn bloco_sem_fechar_erra_na_linha_do_abre() {
        let erros = ler("effect x\nlayer a: ParticleEmitter in b {\n  A = 1\n").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 2));
    }

    #[test]
    fn prop_sem_igual_erra_na_linha_dela() {
        let erros = ler("effect x\nParticleEmitter x in a {\n  A 1\n}").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 3 && e.msg.contains("sem `=`")));
    }

    #[test]
    fn nome_repetido_erra_no_segundo() {
        let erros = ler("effect x\nParticleEmitter x in a\nParticleEmitter x in a").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 3 && e.msg.contains("repetido")));
    }

    #[test]
    fn junta_todos_os_erros() {
        let erros = ler("effect x\nfoo anime\nP y in a {\n  A 1\n}\nP y in a").unwrap_err();
        assert!(erros.len() >= 3);
        assert!(erros.windows(2).all(|w| w[0].linha <= w[1].linha));
    }

    #[test]
    fn part_on_camera_com_posicao() {
        let e = ler("effect x\nPart p on camera at (0, 1, 0) { Size = (1, 1, 1) }").unwrap();
        let p = objeto(&e, "p");
        assert_eq!(p.classe, "Part");
        assert_eq!(p.pai, Pai::Ancora { nome: "camera".into(), pos: Some("(0, 1, 0)".into()), rot: None });
        assert_eq!(prop(p, "Size").valor, "(1, 1, 1)");
    }

    #[test]
    fn on_vale_para_qualquer_classe() {
        let e = ler("effect x\nHighlight h on target { FillTransparency = 0.5 }").unwrap();
        let h = objeto(&e, "h");
        assert_eq!(h.classe, "Highlight");
        assert_eq!(h.pai, Pai::Ancora { nome: "target".into(), pos: None, rot: None });
    }

    #[test]
    fn attachment_in_part() {
        let e = ler("effect x\nPart p on root\nAttachment a in p").unwrap();
        assert_eq!(objeto(&e, "a").pai, Pai::Objeto("p".into()));
    }

    #[test]
    fn attachment_com_rot() {
        let e = ler("effect x
Attachment a on root at (1, 2, 3) rot (0, 0, 90)").unwrap();
        let a = objeto(&e, "a");
        assert_eq!(
            a.pai,
            Pai::Ancora { nome: "root".into(), pos: Some("(1, 2, 3)".into()), rot: Some("(0, 0, 90)".into()) }
        );
    }

    #[test]
    fn rot_sem_at_erra() {
        let erros = ler("effect x
Attachment a on root rot (0, 0, 90)").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 2 && e.msg.contains("esperado")));
    }

    #[test]
    fn at_so_com_on() {
        let erros = ler("effect x\nBeam b in a at (0, 1, 0)").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 2 && e.msg.contains("esperado `<Classe> <nome> in <pai>`")));
    }

    const ARCO: &str = "effect x\nAttachment tubo[4] on root along arc(c = (0, 1, -3), r = 2, from = -90, to = 90, plane = XY)";

    fn vetor(s: &str) -> [f64; 3] {
        ler_vetor3(s).expect("vetor")
    }

    fn perto(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    fn pos_rot(o: &Objeto) -> ([f64; 3], Option<[f64; 3]>) {
        match &o.pai {
            Pai::Ancora { pos, rot, .. } => (vetor(pos.as_deref().unwrap()), rot.as_deref().map(vetor)),
            outro => panic!("esperado âncora, veio {outro:?}"),
        }
    }

    #[test]
    fn arco_xy_posicoes_e_rot() {
        let e = ler(ARCO).unwrap();
        let nomes: Vec<&str> = e.objetos.iter().map(|o| o.nome.as_str()).collect();
        assert_eq!(nomes, ["tubo1", "tubo2", "tubo3", "tubo4"]);
        let s3 = 3f64.sqrt();
        let esperado = [
            ([0.0, -1.0, -3.0], [0.0, 0.0, -180.0]),
            ([s3, 0.0, -3.0], [0.0, 0.0, -120.0]),
            ([s3, 2.0, -3.0], [0.0, 0.0, -60.0]),
            ([0.0, 3.0, -3.0], [0.0, 0.0, 0.0]),
        ];
        for (o, (pos, rot)) in e.objetos.iter().zip(esperado) {
            assert_eq!(o.classe, "Attachment");
            let (p, r) = pos_rot(o);
            assert!(perto(p, pos), "{} pos {p:?}", o.nome);
            assert!(perto(r.unwrap(), rot), "{} rot {r:?}", o.nome);
        }
    }

    #[test]
    fn arco_xz_e_yz() {
        let xz = ler("effect x\nAttachment a[2] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XZ)").unwrap();
        assert!(perto(pos_rot(objeto(&xz, "a2")).0, [0.0, 1.0, -1.0]));
        assert_eq!(pos_rot(objeto(&xz, "a1")).1, None);
        let yz = ler("effect x\nAttachment a[2] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = YZ)").unwrap();
        assert!(perto(pos_rot(objeto(&yz, "a1")).0, [0.0, 3.0, -3.0]));
        assert!(perto(pos_rot(objeto(&yz, "a2")).0, [0.0, 1.0, -1.0]));
    }

    #[test]
    fn arco_erros_claros() {
        let trocado = |txt: &str| format!("effect x\nAttachment t[3] on root along arc({txt})");
        let plano = ler(&trocado("c = (0, 1, -3), r = 2, from = 0, to = 90, plane = AB")).unwrap_err();
        assert!(plano.iter().any(|e| e.linha == 2 && e.msg.contains("plane `AB` inválido")));
        let um = ler("effect x\nAttachment t[1] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XY)").unwrap_err();
        assert!(um.iter().any(|e| e.msg.contains("N >= 2")));
        let sem_n = ler("effect x\nAttachment t on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XY)").unwrap_err();
        assert!(sem_n.iter().any(|e| e.msg.contains("`<nome>[N]`")));
        let grupo = ler("effect x\nlayer fogo: ParticleEmitter in nada[*] { Rate = 0 }").unwrap_err();
        assert!(grupo.iter().any(|e| e.linha == 2 && e.msg.contains("grupo `nada` inexistente")));
    }

    #[test]
    fn arco_n_gigante_erra_sem_alocar() {
        let gigante = ler("effect x\nAttachment t[3000000000] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XY)").unwrap_err();
        assert!(gigante.iter().any(|e| e.linha == 2 && e.msg.contains("arco aceita N até 1000, veio 3000000000")));
        let no_teto = ler(&format!("effect x\nAttachment t[{ARCO_N_MAX}] on root along arc(c = (0, 1, -3), r = 2, from = 0, to = 90, plane = XY)"));
        assert!(no_teto.is_ok());
    }

    #[test]
    fn arco_valor_nao_finito_erra_na_linha() {
        let trocado = |txt: &str| format!("effect x\nAttachment t[2] on root along arc({txt})");
        let nan = ler(&trocado("c = (0, 1, -3), r = NaN, from = 0, to = 90, plane = XY")).unwrap_err();
        assert!(nan.iter().any(|e| e.linha == 2 && e.msg.contains("r precisa ser número finito")));
        let inf = ler(&trocado("c = (0, 1, -3), r = 2, from = -inf, to = 90, plane = XY")).unwrap_err();
        assert!(inf.iter().any(|e| e.linha == 2 && e.msg.contains("from precisa ser número finito")));
        let c_nan = ler(&trocado("c = (NaN, 1, -3), r = 2, from = 0, to = 90, plane = XY")).unwrap_err();
        assert!(c_nan.iter().any(|e| e.msg.contains("c precisa ser número finito")));
        let estoura = ler(&trocado("c = (1e308, 0, 0), r = 1e308, from = 0, to = 90, plane = XY")).unwrap_err();
        assert!(estoura.iter().any(|e| e.msg.contains("sai do intervalo de números")));
        // Valor finito grande: o arredondamento de num_txt não pode gerar `inf` no texto.
        let grande = ler(&trocado("c = (1e300, 0, 0), r = 1, from = 0, to = 90, plane = XY")).unwrap();
        let pos = match &grande.objetos[0].pai {
            Pai::Ancora { pos: Some(p), .. } => p.clone(),
            outro => panic!("pai inesperado: {outro:?}"),
        };
        assert!(!pos.contains("inf") && !pos.contains("NaN"), "pos: {pos}");
        for comp in pos.trim_matches(|ch| ch == '(' || ch == ')').split(',') {
            assert!(comp.trim().parse::<f64>().unwrap().is_finite(), "componente: {comp}");
        }
        // Graus que estouram em `para - de`: erro na linha do arco, não NaN na posição.
        let graus_inf = ler(&trocado("c = (0, 1, -3), r = 2, from = -1e308, to = 1e308, plane = XY")).unwrap_err();
        assert!(graus_inf.iter().any(|e| e.linha == 2 && e.msg.contains("sai do intervalo de números")));
    }

    #[test]
    fn layer_replicada_e_variante_de_grupo() {
        let src = format!("{ARCO}\nlayer fogo: ParticleEmitter in tubo[*] {{ Rate = 0 }}\nlayer brasa: variant fogo in tubo[*] {{ Rate = 5 }}");
        let e = ler(&src).unwrap();
        assert_eq!(e.objetos.len(), 12);
        let f3 = objeto(&e, "fogo3");
        assert_eq!(f3.papel.as_deref(), Some("fogo3"));
        assert_eq!(f3.pai, Pai::Objeto("tubo3".into()));
        assert_eq!(f3.classe, "ParticleEmitter");
        assert_eq!(prop(f3, "Rate").valor, "0");
        let b2 = objeto(&e, "brasa2");
        assert_eq!(b2.variante_de.as_deref(), Some("fogo2"));
        assert_eq!(b2.pai, Pai::Objeto("tubo2".into()));
        assert_eq!(prop(b2, "Rate").valor, "5");
    }

    #[test]
    fn emit_com_sweep_escalona_copias() {
        let src = format!("{ARCO}\nlayer fogo: ParticleEmitter in tubo[*] {{ Rate = 0 }}\ntimeline {{\n  0.1 emit fogo 2 sweep 0.01\n}}");
        let e = ler(&src).unwrap();
        assert_eq!(e.timeline.len(), 4);
        for (k, ev) in e.timeline.iter().enumerate() {
            let esperado_t = 0.1 + k as f64 * 0.01;
            assert!((ev.t - esperado_t).abs() < 1e-9, "t {} na cópia {}", ev.t, k + 1);
            assert_eq!(ev.acao, Acao::Emit { obj: format!("fogo{}", k + 1), n: 2 });
        }
    }

    #[test]
    fn emit_sem_sweep_e_tween_set_valem_para_todas() {
        let src = format!(
            "{ARCO}\nlayer fogo: ParticleEmitter in tubo[*] {{ Rate = 0 }}\ntimeline {{\n  0.2 emit fogo 1\n  0.3 set fogo.Rate = 2\n  0.3 tween fogo.Size 0 -> 1 0.5\n}}"
        );
        let e = ler(&src).unwrap();
        assert_eq!(e.timeline.len(), 12);
        assert!(e.timeline[..4].iter().all(|ev| ev.t == 0.2));
        assert!(e.timeline[4..8].iter().all(|ev| ev.t == 0.3));
        match &e.timeline[8].acao {
            Acao::Tween { obj, prop, .. } => assert_eq!((obj.as_str(), prop.as_str()), ("fogo1", "Size")),
            outra => panic!("esperado Tween, veio {outra:?}"),
        }
        assert_eq!(e.timeline[11].acao, Acao::Tween { obj: "fogo4".into(), prop: "Size".into(), de: "0".into(), para: "1".into(), dur: 0.5, estilo: None, direcao: None });
    }

    #[test]
    fn sweep_so_em_layer_replicada() {
        let erros = ler("effect x\nParticleEmitter core in r\ntimeline {\n  0 emit core 2 sweep 0.01\n}").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 4 && e.msg.contains("sweep só vale para layer replicada")));
    }
}

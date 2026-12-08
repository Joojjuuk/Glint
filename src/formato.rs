#[derive(Debug, Clone, PartialEq)]
pub struct PropBruta {
    pub linha: usize,
    pub nome: String,
    pub valor: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pai {
    Ancora { nome: String, pos: Option<String> },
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
}

#[derive(Debug, Clone, PartialEq)]
pub struct Efeito {
    pub nome: String,
    pub objetos: Vec<Objeto>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ErroSintaxe {
    pub linha: usize,
    pub msg: String,
}

/// Lê um .glint do marco 0. Valores das props ficam como texto cru.
pub fn ler(fonte: &str) -> Result<Efeito, Vec<ErroSintaxe>> {
    let linhas: Vec<(usize, &str)> = fonte
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, sem_comentario(l)))
        .collect();
    let mut erros = Vec::new();
    let mut nome_efeito = None;
    let mut objetos: Vec<Objeto> = Vec::new();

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

        let obj = if pal == "effect" {
            let partes: Vec<&str> = cab.split_whitespace().collect();
            if primeira != Some(i) {
                erros.push(ErroSintaxe { linha: no, msg: "`effect` deve ser a primeira instrução".into() });
            } else if partes.len() == 2 {
                nome_efeito = Some(partes[1].to_string());
            } else {
                erros.push(ErroSintaxe { linha: no, msg: "falta o nome em `effect <nome>`".into() });
            }
            None
        } else if pal == "Attachment" {
            match ler_attachment(cab) {
                Some((nome, ancora, pos)) => Some(Objeto {
                    linha: no,
                    classe: "Attachment".into(),
                    nome,
                    papel: None,
                    pai: Pai::Ancora { nome: ancora, pos },
                    props: Vec::new(),
                }),
                None => {
                    erros.push(ErroSintaxe {
                        linha: no,
                        msg: "esperado `Attachment <nome> on <ancora> [at (x, y, z)]`".into(),
                    });
                    None
                }
            }
        } else if pal == "layer" {
            match ler_layer(cab) {
                Some((papel, classe, pai)) => Some(Objeto {
                    linha: no,
                    classe,
                    nome: papel.clone(),
                    papel: Some(papel),
                    pai: Pai::Objeto(pai),
                    props: Vec::new(),
                }),
                None => {
                    erros.push(ErroSintaxe {
                        linha: no,
                        msg: "esperado `layer <papel>: <Classe> in <pai>`".into(),
                    });
                    None
                }
            }
        } else if eh_classe(pal) {
            match cab.split_whitespace().collect::<Vec<_>>().as_slice() {
                [classe, nome, "in", pai] => Some(Objeto {
                    linha: no,
                    classe: classe.to_string(),
                    nome: nome.to_string(),
                    papel: None,
                    pai: Pai::Objeto(pai.to_string()),
                    props: Vec::new(),
                }),
                _ => {
                    erros.push(ErroSintaxe {
                        linha: no,
                        msg: "esperado `<Classe> <nome> in <pai>`".into(),
                    });
                    None
                }
            }
        } else if pal.is_empty() {
            erros.push(ErroSintaxe { linha: no, msg: "instrução não reconhecida".into() });
            None
        } else {
            erros.push(ErroSintaxe { linha: no, msg: format!("`{pal}` ainda não é aceito (marco 1)") });
            None
        };

        // Sempre consome o bloco, mesmo se o cabeçalho deu erro, para não
        // confundir as props com instruções.
        let (props, prox) = match bloco {
            Some(resto) => ler_bloco(&linhas, i, resto, &mut erros),
            None => (Vec::new(), i + 1),
        };

        if let Some(mut o) = obj {
            if objetos.iter().any(|x| x.nome == o.nome) {
                erros.push(ErroSintaxe { linha: no, msg: format!("objeto `{}` repetido", o.nome) });
            } else {
                o.props = props;
                objetos.push(o);
            }
        }
        i = prox;
    }

    erros.sort_by_key(|e| e.linha);
    match nome_efeito {
        Some(nome) if erros.is_empty() => Ok(Efeito { nome, objetos }),
        _ => Err(erros),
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

fn ler_attachment(cab: &str) -> Option<(String, String, Option<String>)> {
    let (resto, pos) = match cab.find(" at (") {
        Some(p) => {
            let ini = p + 4;
            let fim = ini + cab[ini..].find(')')? + 1;
            (format!("{} {}", &cab[..p], &cab[fim..]), Some(cab[ini..fim].to_string()))
        }
        None => (cab.to_string(), None),
    };
    match resto.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["Attachment", nome, "on", ancora] => Some((nome.to_string(), ancora.to_string(), pos)),
        _ => None,
    }
}

/// Devolve (papel, classe, pai).
fn ler_layer(cab: &str) -> Option<(String, String, String)> {
    let resto = cab.strip_prefix("layer")?.trim_start();
    let (papel, r) = resto.split_once(':')?;
    let papel = papel.trim();
    if papel.is_empty() || papel.contains(char::is_whitespace) {
        return None;
    }
    match r.split_whitespace().collect::<Vec<_>>().as_slice() {
        [classe, "in", pai] if eh_classe(classe) => {
            Some((papel.to_string(), classe.to_string(), pai.to_string()))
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
            Pai::Ancora { nome: "root".into(), pos: Some("(0, 1.5, -3)".into()) }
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
    fn style_nao_aceito_no_marco_0() {
        let erros = ler("effect x\nstyle anime").unwrap_err();
        assert!(erros.iter().any(|e| e.linha == 2 && e.msg.contains("marco 1")));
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
        let erros = ler("effect x\nstyle anime\nP y in a {\n  A 1\n}\nP y in a").unwrap_err();
        assert!(erros.len() >= 3);
        assert!(erros.windows(2).all(|w| w[0].linha <= w[1].linha));
    }
}

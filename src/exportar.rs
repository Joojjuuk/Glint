//! Exportação Luau (PLANO §9): um ModuleScript que cria o efeito com `Instance.new`, agenda a
//! linha do tempo por marca (`task.delay` + `TweenService`) e limpa tudo no fim. Não depende de
//! jogo nem de plugin.
//!
//! DÍVIDA: o padrão de cada propriedade sai do `Debug` de `Variant` do banco. `rbx_types` não é
//! dependência direta (Cargo.toml está fora desta tarefa), então o tipo não é nomeado. Lemos só
//! números e `true`/`false` desse texto, pulando os nomes. Se o banco mudar a ordem dos campos do
//! `Debug`, os testes `padrao_*` quebram. Trocar por acesso tipado pede `rbx_types` no Cargo.toml.
//!
//! `com_paleta` é cópia de `sim::com_paleta` (privada lá).

use std::collections::HashMap;

use rbx_reflection_database::get_bundled;

use crate::assets;
use crate::esquema::{self, Tipo};
use crate::formato::{Acao, Efeito, Objeto, Pai, Paleta};
use crate::valor::{self, Valor};

/// Props que não passam pelo laço geral: Name vem do objeto e Position vem do `at (...)` do Attachment.
const A_PARTE: [&str; 2] = ["Name", "Position"];

/// Início de `M.play`: marcas, tabelas de objetos e fios, e o `handle` com `stop`.
/// `criados` guarda tudo que o efeito instancia (Parts e efeitos de tela também sobrevivem ao personagem).
const INICIO: &str = "  local marcas = ctx.marks or {0}\n  local O = {}\n  local criados = {}\n  local fios = {}\n  local handle = {\n    stop = function(self)\n      for _, f in ipairs(fios) do pcall(task.cancel, f) end\n      for _, a in ipairs(criados) do a:Destroy() end\n    end,\n  }\n";

/// Gera o ModuleScript. `ids` é o mapa de `assets.txt`; `arquivo` vai no cabeçalho.
/// Erros são (linha, mensagem), por exemplo textura sem id.
pub fn gerar(
    efeito: &Efeito,
    ids: &HashMap<String, String>,
    arquivo: &str,
) -> Result<String, Vec<(usize, String)>> {
    let mut g = Gerador { efeito, ids, erros: Vec::new() };
    let corpo = g.corpo();
    if !g.erros.is_empty() {
        return Err(g.erros);
    }
    Ok(format!(
        "-- gerado pelo Glint a partir de {arquivo}; não edite à mão\n\
         local TweenService = game:GetService(\"TweenService\")\n\
         local M = {{}}\n\
         function M.play(ctx)\n\
         {corpo}\
         end\n\
         return M\n"
    ))
}

struct Gerador<'a> {
    efeito: &'a Efeito,
    ids: &'a HashMap<String, String>,
    erros: Vec<(usize, String)>,
}

impl Gerador<'_> {
    fn corpo(&mut self) -> String {
        let efeito = self.efeito;
        let mut s = String::from(INICIO);
        // Parts, depois Attachments, depois o resto: cada objeto só aponta para quem já foi criado
        // (Attachment `in` Part, Beam/Trail/SpecialMesh/Decal/PointLight para Attachment ou Part).
        let mut ordem: Vec<&Objeto> = efeito.objetos.iter().collect();
        ordem.sort_by_key(|o| match o.classe.as_str() {
            "Part" => 0,
            "Attachment" => 1,
            _ => 2,
        });
        for o in ordem {
            s += &self.objeto(o);
        }
        let (linhas, fim) = self.linha_do_tempo();
        s += &linhas;
        s += &self.limpeza(fim);
        s += "  return handle\n";
        s
    }

    /// Cria um objeto: posição (Attachment ou Part), props (com padrão do banco quando faltam),
    /// referências, e por último Parent. Tudo vai para `criados`, para a limpeza.
    fn objeto(&mut self, o: &Objeto) -> String {
        let mut s = format!(
            "  do\n    local o = Instance.new({})\n    o.Name = {}\n",
            luau_str(&o.classe),
            luau_str(&o.nome)
        );
        // Comentário antes do Parent, quando o pai pede explicação.
        let mut cabeca = "";
        let pai = match &o.pai {
            Pai::Ancora { nome, pos } => {
                let p = match pos.as_ref().and_then(|t| self.valor_de(&Tipo::Vector3, t, o.linha)) {
                    Some(Valor::V3(v)) => v,
                    _ => [0.0; 3],
                };
                let ancora = format!("ctx[{}]", luau_str(nome));
                match o.classe.as_str() {
                    "Part" => {
                        let [x, y, z] = p.map(num);
                        s += &format!("    o.CFrame = {ancora}.CFrame * CFrame.new({x}, {y}, {z})\n");
                        cabeca = "    -- a Part é do efeito, não do personagem: fica no Workspace\n";
                        "workspace".to_string()
                    }
                    "Attachment" => {
                        s += &format!("    o.Position = {}\n", luau(&Valor::V3(p), &Tipo::Vector3));
                        ancora
                    }
                    _ if nome == "camera" => {
                        cabeca = "    -- efeito de tela: só existe no cliente\n";
                        "workspace.CurrentCamera".to_string()
                    }
                    _ => ancora,
                }
            }
            Pai::Objeto(nome) => format!("O[{}]", luau_str(nome)),
        };
        for (nome, tipo) in propriedades(&o.classe) {
            let v = match o.props.iter().find(|p| p.nome == nome) {
                Some(p) => self.valor_de(&tipo, &p.valor, p.linha),
                None => padrao(&o.classe, &nome, &tipo),
            };
            if let Some(v) = v {
                s += &format!("    o.{nome} = {}\n", luau(&v, &tipo));
            }
        }
        // Part do efeito: não colide, não é alvo de raio e não cai. Vem depois das props do .glint.
        if o.classe == "Part" {
            s += "    o.Anchored = true\n    o.CanCollide = false\n    o.CanQuery = false\n    o.CanTouch = false\n";
        }
        for p in o.props.iter().filter(|p| e_referencia(&o.classe, &p.nome)) {
            s += &format!("    o.{} = O[{}]\n", p.nome, luau_str(p.valor.trim()));
        }
        // Highlight sem Adornee grava aponta para a própria âncora (o alvo).
        let sem_adornee = !o.props.iter().any(|p| p.nome == "Adornee");
        if o.classe == "Highlight" && sem_adornee && matches!(o.pai, Pai::Ancora { .. }) {
            s += &format!("    o.Adornee = {pai}\n");
        }
        s += cabeca;
        s += &format!("    o.Parent = {pai}\n    O[{}] = o\n", luau_str(&o.nome));
        s += "    criados[#criados + 1] = o\n  end\n";
        s
    }

    /// Um `task.delay` por evento e por marca. Devolve o texto e o fim do tween mais tarde
    /// (t + dur), só dos tweens: é o que entra na fórmula de `limpeza`.
    fn linha_do_tempo(&mut self) -> (String, Option<f64>) {
        let efeito = self.efeito;
        if efeito.timeline.is_empty() {
            return (String::new(), None);
        }
        let mut s = String::from("  for _, m in ipairs(marcas) do\n");
        let mut fim: Option<f64> = None;
        for ev in &efeito.timeline {
            let (corpo, fim_ev) = match &ev.acao {
                Acao::Emit { obj, n } => (format!("O[{}]:Emit({n})", luau_str(obj)), None),
                Acao::Set { obj, prop, valor: txt } => {
                    let tipo = tipo_da_prop(efeito, obj, prop);
                    let Some(v) = self.valor_de(&tipo, txt, ev.linha) else {
                        continue;
                    };
                    (format!("O[{}].{prop} = {}", luau_str(obj), luau(&v, &tipo)), None)
                }
                Acao::Tween { obj, prop, de, para, dur, estilo, direcao } => {
                    let tipo = tipo_da_prop(efeito, obj, prop);
                    let (Some(a), Some(b)) =
                        (self.valor_de(&tipo, de, ev.linha), self.valor_de(&tipo, para, ev.linha))
                    else {
                        continue;
                    };
                    let est = estilo.as_deref().unwrap_or("Quad");
                    let dir = direcao.as_deref().unwrap_or("Out");
                    let alvo = format!("O[{}]", luau_str(obj));
                    let c = format!(
                        "{alvo}.{prop} = {}; TweenService:Create({alvo}, TweenInfo.new({}, Enum.EasingStyle.{est}, Enum.EasingDirection.{dir}), {{{prop} = {}}}):Play()",
                        luau(&a, &tipo),
                        num(*dur),
                        luau(&b, &tipo)
                    );
                    (c, Some(ev.t + *dur))
                }
            };
            s += &format!("    table.insert(fios, task.delay(m + {}, function() {corpo} end))\n", num(ev.t));
            if let Some(f) = fim_ev {
                fim = Some(fim.map_or(f, |g| g.max(f)));
            }
        }
        s += "  end\n";
        (s, fim)
    }

    /// Fim = maior (m + t + dur) dos tweens + maior Lifetime dos emissores + 0,1 s. Como as marcas
    /// só deslocam, o maior m + (t + dur) é maior marca + maior (t + dur): a conta sai em Rust e o
    /// Luau soma só a maior marca. Sem tween, o termo é 0. Ao fim, `handle:stop()` cancela e destrói.
    fn limpeza(&self, fim_eventos: Option<f64>) -> String {
        let efeito = self.efeito;
        let vida = efeito
            .objetos
            .iter()
            .filter(|o| o.classe == "ParticleEmitter")
            .map(|o| self.vida_max(o))
            .fold(0.0, f64::max);
        let fim = fim_eventos.unwrap_or(0.0) + vida + 0.1;
        format!(
            "  local maxMarca = marcas[1] or 0\n  for _, m in ipairs(marcas) do\n    if m > maxMarca then maxMarca = m end\n  end\n  local fim = maxMarca + {}\n  table.insert(fios, task.delay(fim, function() handle:stop() end))\n",
            num(fim)
        )
    }

    fn vida_max(&self, o: &Objeto) -> f64 {
        let v = match o.props.iter().find(|p| p.nome == "Lifetime") {
            Some(p) => valor::ler(&Tipo::NumberRange, &com_paleta(&p.valor, &self.efeito.paletas)).ok(),
            None => padrao(&o.classe, "Lifetime", &Tipo::NumberRange),
        };
        match v {
            Some(Valor::Faixa(_, max)) => max,
            _ => 0.0,
        }
    }

    /// Lê o texto de uma prop como `tipo`. Textura declarada vira o id ligado (assets.txt).
    /// Erro vai para `self.erros` com a linha; devolve None.
    fn valor_de(&mut self, tipo: &Tipo, txt: &str, linha: usize) -> Option<Valor> {
        let t = txt.trim();
        let lido = if *tipo == Tipo::Conteudo && self.efeito.texturas.iter().any(|x| x.nome == t) {
            match assets::id_de(self.ids, t) {
                Some(id) => Ok(Valor::Texto(id)),
                None => Err(format!("textura `{t}` sem id: rode glint assets ligar")),
            }
        } else {
            valor::ler(tipo, &com_paleta(t, &self.efeito.paletas))
        };
        match lido {
            Ok(v) => Some(v),
            Err(msg) => {
                // Variante herda as props da base com a mesma linha: uma mensagem basta.
                if !self.erros.iter().any(|(l, m)| *l == linha && *m == msg) {
                    self.erros.push((linha, msg));
                }
                None
            }
        }
    }
}

/// Props de referência a objeto (tipo Ref do banco, fora do laço geral): viram `O["nome"]`.
/// Mesmas do check (`classe_ref`), que é privada lá.
fn e_referencia(classe: &str, prop: &str) -> bool {
    matches!((classe, prop), ("Beam" | "Trail", "Attachment0" | "Attachment1") | ("Highlight", "Adornee"))
}

/// Props a escrever na classe, subindo pela cadeia de superclasses (sem repetir nome). Cada nível
/// vem de esquema::props (escrevíveis e não obsoletas), menos as de `A_PARTE`, FlipbookIncompatible
/// e tipos que o Glint não aceita. LightInfluence entra sempre.
fn propriedades(classe: &str) -> Vec<(String, Tipo)> {
    let db = get_bundled();
    let mut v: Vec<(String, Tipo)> = Vec::new();
    let mut atual = Some(classe);
    while let Some(c) = atual {
        for (nome, p) in esquema::props(c) {
            let pular = A_PARTE.contains(&nome.as_str())
                || nome == "FlipbookIncompatible"
                || matches!(p.tipo, Tipo::Outro(_))
                || v.iter().any(|(n, _)| *n == nome);
            if !pular {
                v.push((nome, p.tipo));
            }
        }
        atual = db.classes.get(c).and_then(|k| k.superclass);
    }
    if let Some(p) = esquema::prop(classe, "LightInfluence") {
        if p.escrevivel && !v.iter().any(|(n, _)| n == "LightInfluence") {
            v.push(("LightInfluence".into(), p.tipo));
        }
    }
    v
}

/// Padrão do banco para `prop` de `classe` (sobe pelas superclasses), lido como `tipo`.
/// None = sem valor útil: a prop é pulada (Content, tipos fora do Glint, sem padrão).
/// Lê o `Debug` do Variant (ver a dívida no topo do arquivo).
fn padrao(classe: &str, prop: &str, tipo: &Tipo) -> Option<Valor> {
    let db = get_bundled();
    let mut atual = db.classes.get(classe);
    let v = loop {
        let c = atual?;
        if let Some(v) = c.default_properties.get(prop) {
            break v;
        }
        atual = c.superclass.and_then(|s| db.classes.get(s));
    };
    let dbg = format!("{v:?}");
    let n = numeros(&dbg);
    match tipo {
        Tipo::Numero | Tipo::Inteiro => n.first().map(|x| Valor::Num(*x)),
        Tipo::Bool => Some(Valor::Bool(dbg.ends_with("(true)"))),
        Tipo::Texto => {
            let (a, b) = (dbg.find('"')?, dbg.rfind('"')?);
            (b > a).then(|| Valor::Texto(dbg[a + 1..b].to_string()))
        }
        Tipo::Color3 => n.get(..3).map(|c| Valor::Cor([rgb(c[0]), rgb(c[1]), rgb(c[2])])),
        Tipo::Vector3 => n.get(..3).map(|c| Valor::V3([c[0], c[1], c[2]])),
        Tipo::Vector2 => n.get(..2).map(|c| Valor::V2([c[0], c[1]])),
        Tipo::NumberRange => n.get(..2).map(|c| Valor::Faixa(c[0], c[1])),
        Tipo::NumberSequence => {
            let p: Vec<[f64; 3]> = n.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            (p.len() >= 2).then_some(Valor::SeqNum(p))
        }
        Tipo::ColorSequence => {
            let p: Vec<(f64, [u8; 3])> =
                n.chunks_exact(4).map(|c| (c[0], [rgb(c[1]), rgb(c[2]), rgb(c[3])])).collect();
            (p.len() >= 2).then_some(Valor::SeqCor(p))
        }
        Tipo::Enum(nome) => {
            let x = *n.first()? as u32;
            let item = get_bundled().enums.get(nome.as_str())?.items.iter().find(|(_, v)| **v == x)?.0;
            Some(Valor::Enum(item.to_string()))
        }
        Tipo::Conteudo | Tipo::Outro(_) => None,
    }
}

/// Números do `Debug` de um Variant, na ordem. Token que começa por letra é nome (`Float32`, `x`) e sai.
fn numeros(dbg: &str) -> Vec<f64> {
    dbg.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')))
        .filter(|t| t.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.'))
        .filter_map(|t| t.parse::<f64>().ok())
        .collect()
}

/// Cor 0..1 do banco para canal 0..255.
fn rgb(x: f64) -> u8 {
    (x * 255.0).round().clamp(0.0, 255.0) as u8
}

fn tipo_da_prop(e: &Efeito, obj: &str, prop: &str) -> Tipo {
    let o = e.objetos.iter().find(|o| o.nome == obj).expect("objeto checado pelo check");
    esquema::prop(&o.classe, prop).expect("prop checada pelo check").tipo
}

/// Texto de um valor já lido, como expressão Luau.
fn luau(v: &Valor, tipo: &Tipo) -> String {
    match v {
        Valor::Num(n) => num(*n),
        Valor::Bool(b) => b.to_string(),
        Valor::Texto(s) => luau_str(s),
        Valor::Cor([r, g, b]) => format!("Color3.fromRGB({r}, {g}, {b})"),
        Valor::V3([x, y, z]) => format!("Vector3.new({}, {}, {})", num(*x), num(*y), num(*z)),
        Valor::V2([x, y]) => format!("Vector2.new({}, {})", num(*x), num(*y)),
        Valor::Faixa(a, b) => format!("NumberRange.new({}, {})", num(*a), num(*b)),
        Valor::SeqNum(p) => {
            let kp: Vec<String> = p
                .iter()
                .map(|[t, v, e]| format!("NumberSequenceKeypoint.new({}, {}, {})", num(*t), num(*v), num(*e)))
                .collect();
            format!("NumberSequence.new({{{}}})", kp.join(", "))
        }
        Valor::SeqCor(p) => {
            let kp: Vec<String> = p
                .iter()
                .map(|(t, [r, g, b])| format!("ColorSequenceKeypoint.new({}, Color3.fromRGB({r}, {g}, {b}))", num(*t)))
                .collect();
            format!("ColorSequence.new({{{}}})", kp.join(", "))
        }
        Valor::Enum(item) => match tipo {
            Tipo::Enum(n) => format!("Enum.{n}.{item}"),
            _ => unreachable!("item de enum só existe com tipo Enum"),
        },
    }
}

/// Número em Luau: até 6 casas, sem zeros à direita e sem ruído de ponto flutuante
/// (1.14 sai como `1.14`, não `1.1400000000000001`). `-0` vira `0`.
fn num(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_string() } else { s.to_string() }
}

/// String Luau entre aspas, com `\`, aspas e quebra de linha escapados.
fn luau_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

/// Troca `paleta.n` pela cor. Cópia de `sim::com_paleta` (privada lá).
fn com_paleta(txt: &str, pal: &[Paleta]) -> String {
    let mut out = String::new();
    let mut palavra = String::new();
    for ch in txt.chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '.' {
            palavra.push(ch);
        } else {
            out.push_str(&troca(&palavra, pal));
            palavra.clear();
            out.push(ch);
        }
    }
    out.push_str(&troca(&palavra, pal));
    out
}

/// Cópia de `sim::troca`: `nome.n` vira a cor n da paleta; outra palavra fica como está.
fn troca(p: &str, pal: &[Paleta]) -> String {
    let cor = p.split_once('.').and_then(|(nome, n)| {
        let paleta = pal.iter().find(|x| x.nome == nome)?;
        let i = n.parse::<usize>().ok()?.checked_sub(1)?;
        paleta.cores.get(i)
    });
    cor.cloned().unwrap_or_else(|| p.to_string())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::formato;

    const SLASH_M0: &str = include_str!("../exemplos/slash_m0.glint");
    const SLASH: &str = include_str!("../exemplos/slash.glint");

    fn luau_de(fonte: &str) -> String {
        let e = formato::ler(fonte).expect("lê");
        gerar(&e, &HashMap::new(), "x.glint").expect("sem erro de id")
    }

    #[test]
    fn slash_m0_emissores_e_propriedades() {
        let l = luau_de(SLASH_M0);
        assert!(l.contains("Instance.new(\"ParticleEmitter\")"));
        assert!(l.contains("LightInfluence = 0"));
        assert!(l.contains("NumberSequence.new("));
        assert!(l.contains("Enum.ParticleOrientation.VelocityPerpendicular"));
        assert!(!l.contains("VelocitySpread"));
    }

    #[test]
    fn pointlight_herda_props_de_light() {
        // Brightness, Color, Enabled e Shadows vêm de Light, não de PointLight.
        let fonte = "effect x\npalette azul = #FFFFFF, #7FD4FF, #1E6BFF\nAttachment centro on root\nPointLight flash in centro { Brightness = 0, Range = 10, Color = azul.2 }";
        let l = luau_de(fonte);
        assert!(l.contains("o.Brightness = 0\n"), "{l}");
        assert!(l.contains("o.Color = Color3.fromRGB(127, 212, 255)\n"), "{l}");
        assert!(l.contains("o.Range = 10\n"), "{l}");
        assert!(l.contains("o.Enabled = "), "{l}");
        assert!(l.contains("o.Shadows = "), "{l}");
        assert!(l.contains("Instance.new(\"PointLight\")"), "{l}");
    }

    #[test]
    fn numeros_sem_ruido_de_ponto_flutuante() {
        assert_eq!(num(1.14), "1.14");
        assert_eq!(num(0.1 + 0.2 + 1.0), "1.3");
        assert_eq!(num(-0.0), "0");
        assert_eq!(num(3.0), "3");
        assert_eq!(num(-0.25), "-0.25");
    }

    #[test]
    fn ausente_usa_padrao_do_banco() {
        let l = luau_de("effect x\nAttachment a on root\nlayer c: ParticleEmitter in a { Rate = 0 }");
        assert!(l.contains("o.Rate = 0\n"));
        assert!(l.contains("o.Name = \"c\"\n"));
        assert!(l.contains("o.LightInfluence = "), "LightInfluence sem padrão: {l}");
        assert!(l.contains("o.Orientation = Enum.ParticleOrientation."));
        // Content sem valor e sem padrão útil: pulado.
        assert!(!l.contains("o.Texture"));
        // Padrão do banco de Rate é 20, como o check diz na mensagem de conserto.
        let l = luau_de("effect x\nAttachment a on root\nlayer c: ParticleEmitter in a { Lifetime = 1 }");
        assert!(l.contains("o.Rate = 20\n"), "{l}");
    }

    #[test]
    fn timeline_por_marca_com_tween_e_limpeza() {
        let e = formato::ler(SLASH).unwrap();
        let ids: HashMap<String, String> =
            e.texturas.iter().map(|t| (t.nome.clone(), "rbxassetid://1".to_string())).collect();
        let l = gerar(&e, &ids, "slash.glint").expect("sem erro");
        assert!(l.contains("for _, m in ipairs(marcas) do"));
        assert!(l.contains("task.delay(m + 0, function() O[\"core\"]:Emit(1) end)"));
        assert!(l.contains("TweenService:Create(O[\"flash\"], TweenInfo.new(0.2, Enum.EasingStyle.Quad, Enum.EasingDirection.In)"));
        assert!(l.contains("pcall(task.cancel, f)"));
        assert!(l.contains("a:Destroy()"));
        // Tween 0.04 + 0.20 = 0.24; maior Lifetime = sparks 0.8; + 0.1 = 1.14, sem ruído.
        assert!(l.contains("local fim = maxMarca + 1.14\n"), "{l}");
        assert!(!l.contains("00000"), "ruído de ponto flutuante: {l}");
    }

    #[test]
    fn marco2_pais_e_referencias() {
        let l = luau_de(include_str!("../exemplos/marco2.glint"));
        // Part: CFrame a partir da âncora, no Workspace, e as travas do efeito.
        assert!(l.contains("o.CFrame = ctx[\"root\"].CFrame * CFrame.new(0, 1.5, -3)\n"), "{l}");
        assert!(l.contains("o.CanQuery = false\n"), "{l}");
        // Attachment em âncora usa Position e Parent da âncora; Attachment em Part usa a Part.
        assert!(l.contains("o.Parent = ctx[\"hand\"]\n"), "{l}");
        assert!(l.contains("o.Parent = ctx[\"weapon.tip\"]\n"), "{l}");
        // SpecialMesh e Decal ficam na Part; Beam e Trail apontam para os Attachments criados.
        assert!(l.contains("o.Parent = O[\"centro\"]\n"), "{l}");
        assert!(l.contains("o.Attachment0 = O[\"mao\"]\n"), "{l}");
        assert!(l.contains("o.Attachment1 = O[\"ponta\"]\n"), "{l}");
        assert!(l.contains("o.Parent = O[\"ponta\"]\n"), "{l}");
        // Highlight aponta Adornee e Parent para o alvo; efeitos de tela vão para a câmera.
        assert!(l.contains("o.Adornee = ctx[\"target\"]\n    o.Parent = ctx[\"target\"]\n"), "{l}");
        assert!(l.contains("-- efeito de tela: só existe no cliente\n    o.Parent = workspace.CurrentCamera\n"), "{l}");
        assert_eq!(l.matches("o.Parent = workspace.CurrentCamera").count(), 2, "{l}");
        // Limpeza: tudo entra em `criados`, e o stop destrói essa lista.
        assert!(l.contains("criados[#criados + 1] = o\n"), "{l}");
        assert!(l.contains("for _, a in ipairs(criados) do a:Destroy() end"), "{l}");
    }

    #[test]
    fn part_e_criada_antes_do_attachment_que_esta_nela() {
        let l = luau_de("effect x\nAttachment a in p\nPart p on root");
        let part = l.find("o.Name = \"p\"").expect("Part criada");
        let att = l.find("o.Name = \"a\"").expect("Attachment criado");
        assert!(part < att, "{l}");
        assert!(l.contains("o.Parent = O[\"p\"]\n"), "{l}");
    }

    #[test]
    fn highlight_com_adornee_declarado_usa_o_objeto() {
        let l = luau_de("effect x\nPart p on root\nHighlight h on target { Adornee = p }");
        assert!(l.contains("o.Adornee = O[\"p\"]\n"), "{l}");
        assert!(!l.contains("o.Adornee = ctx[\"target\"]"), "{l}");
        assert!(l.contains("o.Parent = ctx[\"target\"]\n"), "{l}");
    }

    #[test]
    fn textura_sem_id_recusa() {
        let e = formato::ler(SLASH).unwrap();
        let erros = gerar(&e, &HashMap::new(), "slash.glint").unwrap_err();
        assert!(erros.iter().any(|(_, m)| m == "textura `corte` sem id: rode glint assets ligar"), "{erros:?}");
    }
}

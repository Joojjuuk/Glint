//! Exportação Luau (PLANO §9): um ModuleScript que cria o efeito com `Instance.new`, agenda a
//! linha do tempo por marca (`task.delay` + `TweenService`) e limpa tudo no fim. Não depende de
//! jogo nem de plugin.
//!
//! DÍVIDA: só `padrao` ainda lê o `Debug` de `Variant` do banco (valor padrão de cada prop). Lemos
//! só números e `true`/`false` desse texto, pulando os nomes. Se o banco mudar a ordem dos campos
//! do `Debug`, os testes `ausente_usa_padrao_do_banco` e os de timeline quebram. O resto usa
//! `Variant` tipado (`variante`, via `rbx_dom_weak::types`).
//!
//! `gerar_rbxmx` (PLANO §9) é o mesmo Luau no `Source` de um ModuleScript `Efeito`, dentro de um
//! Folder com o nome do efeito, mais o Folder `Modelo` com as Parts de âncora e os objetos já
//! montados. As props saem do mesmo `valor_de` e viram `Variant` do tipo exato do banco.
//!
//! `com_paleta` é cópia de `sim::with_palette` (privada lá).

use std::collections::{BTreeSet, HashMap};

use rbx_dom_weak::types::{
    CFrame, Color3, ColorSequence, ColorSequenceKeypoint, Content, ContentId, Enum, Matrix3,
    NumberRange, NumberSequence, NumberSequenceKeypoint, Ref, Variant, VariantType, Vector2, Vector3,
};
use rbx_dom_weak::{InstanceBuilder, WeakDom};
use rbx_reflection::DataType;
use rbx_reflection_database::get_bundled;

use crate::assets;
use crate::schema::{self, Type};
use crate::format::{Action, Effect, Object, Parent, Palette};
use crate::sim::{self, M3};
use crate::value::{self, Value};

/// Props que não passam pelo laço geral: Name vem do objeto e Position vem do `at (...)` do Attachment.
const A_PARTE: [&str; 2] = ["Name", "Position"];

/// Início de `M.play`: marcas, tabelas de objetos e fios, e o `handle` com `stop`.
/// `criados` guarda tudo que o efeito instancia (Parts e efeitos de tela também sobrevivem ao personagem).
const INICIO: &str = "  local marcas = ctx.marks or {0}\n  local O = {}\n  local criados = {}\n  local fios = {}\n  local handle = {\n    stop = function(self)\n      for _, f in ipairs(fios) do pcall(task.cancel, f) end\n      for _, a in ipairs(criados) do a:Destroy() end\n    end,\n  }\n";

/// Gera o ModuleScript. `ids` é o mapa de `assets.txt`; `arquivo` vai no cabeçalho.
/// Erros são (linha, mensagem), por exemplo textura sem id.
pub fn gerar(
    efeito: &Effect,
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

/// Parts, depois Attachments, depois o resto: cada objeto só aponta para quem já foi criado
/// (Attachment `in` Part, Beam/Trail/SpecialMesh/Decal/PointLight para Attachment ou Part).
fn ordem_de(objetos: &[Object]) -> Vec<&Object> {
    let mut ordem: Vec<&Object> = objetos.iter().collect();
    ordem.sort_by_key(|o| match o.class_name.as_str() {
        "Part" => 0,
        "Attachment" => 1,
        _ => 2,
    });
    ordem
}

/// Gera o .rbxmx (XML do banco de Roblox, abre no Studio por Inserir do arquivo). Mesmos erros de
/// `gerar`; o Source é exatamente o texto de `gerar`.
pub fn gerar_rbxmx(
    efeito: &Effect,
    ids: &HashMap<String, String>,
    arquivo: &str,
) -> Result<Vec<u8>, Vec<(usize, String)>> {
    let luau = gerar(efeito, ids, arquivo)?;
    let mut g = Gerador { efeito, ids, erros: Vec::new() };
    let (dom, pasta) = g.arvore(&luau);
    if !g.erros.is_empty() {
        return Err(g.erros);
    }
    let mut saida = Vec::new();
    rbx_xml::to_writer_default(&mut saida, &dom, &[pasta])
        .map_err(|e| vec![(0, format!("não consegui montar o .rbxmx: {e}"))])?;
    Ok(saida)
}

struct Gerador<'a> {
    efeito: &'a Effect,
    ids: &'a HashMap<String, String>,
    erros: Vec<(usize, String)>,
}

impl Gerador<'_> {
    /// Árvore do .rbxmx. Devolve o DOM e a pasta do efeito (o único item de topo).
    /// Passo 1 cria tudo com as props por valor; passo 2 liga as Refs, porque o alvo pode vir depois.
    fn arvore(&mut self, luau: &str) -> (WeakDom, Ref) {
        let efeito = self.efeito;
        let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
        let raiz = dom.root_ref();
        let pasta = dom.insert(raiz, InstanceBuilder::new("Folder").with_name(efeito.name.as_str()));
        let script = InstanceBuilder::new("ModuleScript")
            .with_name("Efeito")
            .with_property("Source", luau.to_string());
        dom.insert(pasta, script);
        let modelo = dom.insert(pasta, InstanceBuilder::new("Folder").with_name("Modelo"));

        // Efeito de tela (on camera) não usa âncora: vai para a pasta Camera.
        let eh_camera = |o: &Object| {
            !matches!(o.class_name.as_str(), "Part" | "Attachment")
                && matches!(&o.parent, Parent::Anchor { name: nome, .. } if nome == "camera")
        };
        let nomes: BTreeSet<&str> = efeito
            .objects
            .iter()
            .filter(|o| !eh_camera(o))
            .filter_map(|o| match &o.parent {
                Parent::Anchor { name: nome, .. } => Some(nome.as_str()),
                Parent::Object(_) => None,
            })
            .collect();
        let mut ancoras: HashMap<&str, Ref> = HashMap::new();
        for nome in nomes {
            let b = InstanceBuilder::new("Part")
                .with_name(format!("Ancora_{nome}"))
                .with_property("Anchored", true)
                .with_property("CanCollide", false)
                .with_property("Transparency", 1f32)
                .with_property("Size", Vector3::new(1., 1., 1.));
            ancoras.insert(nome, dom.insert(modelo, b));
        }
        let camera = efeito
            .objects
            .iter()
            .any(eh_camera)
            .then(|| dom.insert(modelo, InstanceBuilder::new("Folder").with_name("Camera")));

        let mut refs: HashMap<&str, Ref> = HashMap::new();
        let mut criados: Vec<(&Object, Ref)> = Vec::new();
        for o in ordem_de(&efeito.objects) {
            let pai = match &o.parent {
                Parent::Anchor { name: nome, .. } => match (o.class_name.as_str(), camera) {
                    ("Part", _) => Some(modelo),
                    (_, Some(c)) if eh_camera(o) => Some(c),
                    _ => ancoras.get(nome.as_str()).copied(),
                },
                Parent::Object(n) => refs.get(n.as_str()).copied(),
            };
            let Some(pai) = pai else {
                self.erros.push((o.line, format!("pai de `{}` não existe no modelo", o.name)));
                continue;
            };
            let mut b = InstanceBuilder::new(o.class_name.as_str()).with_name(o.name.as_str());
            if let Parent::Anchor { pos, rot, .. } = &o.parent {
                let p = match pos.as_ref().and_then(|t| self.valor_de(&Type::Vector3, t, o.line)) {
                    Some(Value::V3(v)) => v,
                    _ => [0.0; 3],
                };
                let m = match rot.as_ref().and_then(|t| self.valor_de(&Type::Vector3, t, o.line)) {
                    Some(Value::V3(r)) => matriz3(sim::rotation_matrix(r)),
                    _ => Matrix3::identity(),
                };
                let [x, y, z] = p.map(|c| c as f32);
                // Part e Attachment gravam CFrame: é a propriedade que o rbx_xml serializa (Position de
                // Attachment some do .rbxmx). Âncoras ficam na origem, então a posição é a do `at`.
                match o.class_name.as_str() {
                    "Part" | "Attachment" => {
                        b = b.with_property("CFrame", CFrame::new(Vector3::new(x, y, z), m));
                    }
                    _ => {}
                }
            }
            for p in o.props.iter().filter(|p| !A_PARTE.contains(&p.name.as_str()) && !e_referencia(&o.class_name, &p.name)) {
                let Some(prop) = schema::prop(&o.class_name, &p.name) else {
                    continue;
                };
                let Some(v) = self.valor_de(&prop.ty, &p.value, p.line) else {
                    continue;
                };
                match variante(&o.class_name, &p.name, &v) {
                    Some(x) => b = b.with_property(p.name.as_str(), x),
                    None => self.erros.push((p.line, format!("{} não tem conversão para o tipo do banco", p.name))),
                }
            }
            // Mesmas travas de `objeto`, depois das props do .glint.
            if o.class_name == "Part" {
                b = b
                    .with_property("Anchored", true)
                    .with_property("CanCollide", false)
                    .with_property("CanQuery", false)
                    .with_property("CanTouch", false);
            }
            let r = dom.insert(pai, b);
            refs.insert(o.name.as_str(), r);
            criados.push((o, r));
        }

        // Passo 2: Refs. Beam/Trail/Highlight apontam para o objeto declarado; Highlight sem Adornee
        // aponta para a própria âncora (o alvo), como no Luau.
        for (o, r) in criados {
            let mut ligar: Vec<(&str, Ref)> = Vec::new();
            for p in o.props.iter().filter(|p| e_referencia(&o.class_name, &p.name)) {
                match refs.get(p.value.trim()) {
                    Some(alvo) => ligar.push((p.name.as_str(), *alvo)),
                    None => self.erros.push((p.line, format!("`{}` não é um objeto do efeito", p.value.trim()))),
                }
            }
            let sem_adornee = !o.props.iter().any(|p| p.name == "Adornee");
            if let Parent::Anchor { name: nome, .. } = &o.parent {
                if o.class_name == "Highlight" && sem_adornee {
                    if let Some(a) = ancoras.get(nome.as_str()) {
                        ligar.push(("Adornee", *a));
                    }
                }
            }
            for (nome, alvo) in ligar {
                dom.get_by_ref_mut(r).expect("criado no passo 1").properties.insert(nome.into(), Variant::Ref(alvo));
            }
        }
        (dom, pasta)
    }

    fn corpo(&mut self) -> String {
        let efeito = self.efeito;
        let mut s = String::from(INICIO);
        for o in ordem_de(&efeito.objects) {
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
    fn objeto(&mut self, o: &Object) -> String {
        let mut s = format!(
            "  do\n    local o = Instance.new({})\n    o.Name = {}\n",
            luau_str(&o.class_name),
            luau_str(&o.name)
        );
        // Comentário antes do Parent, quando o pai pede explicação.
        let mut cabeca = "";
        let pai = match &o.parent {
            Parent::Anchor { name: nome, pos, rot } => {
                let p = match pos.as_ref().and_then(|t| self.valor_de(&Type::Vector3, t, o.line)) {
                    Some(Value::V3(v)) => v,
                    _ => [0.0; 3],
                };
                // Rotação só quando o `rot` existe: sem ele, a saída é a de antes.
                let orient = match rot.as_ref().and_then(|t| self.valor_de(&Type::Vector3, t, o.line)) {
                    Some(Value::V3(r)) => format!(" * {}", orientacao_luau(r)),
                    _ => String::new(),
                };
                let ancora = format!("ctx[{}]", luau_str(nome));
                match o.class_name.as_str() {
                    "Part" => {
                        let [x, y, z] = p.map(num);
                        s += &format!("    o.CFrame = {ancora}.CFrame * CFrame.new({x}, {y}, {z}){orient}\n");
                        cabeca = "    -- a Part é do efeito, não do personagem: fica no Workspace\n";
                        "workspace".to_string()
                    }
                    "Attachment" if !orient.is_empty() => {
                        let [x, y, z] = p.map(num);
                        s += &format!("    o.CFrame = CFrame.new({x}, {y}, {z}){orient}\n");
                        ancora
                    }
                    "Attachment" => {
                        s += &format!("    o.Position = {}\n", luau(&Value::V3(p), &Type::Vector3));
                        ancora
                    }
                    _ if nome == "camera" => {
                        cabeca = "    -- efeito de tela: só existe no cliente\n";
                        "workspace.CurrentCamera".to_string()
                    }
                    _ => ancora,
                }
            }
            Parent::Object(nome) => format!("O[{}]", luau_str(nome)),
        };
        for (nome, tipo) in propriedades(&o.class_name) {
            let v = match o.props.iter().find(|p| p.name == nome) {
                Some(p) => self.valor_de(&tipo, &p.value, p.line),
                None => padrao(&o.class_name, &nome, &tipo),
            };
            if let Some(v) = v {
                s += &format!("    o.{nome} = {}\n", luau(&v, &tipo));
            }
        }
        // Part do efeito: não colide, não é alvo de raio e não cai. Vem depois das props do .glint.
        if o.class_name == "Part" {
            s += "    o.Anchored = true\n    o.CanCollide = false\n    o.CanQuery = false\n    o.CanTouch = false\n";
        }
        for p in o.props.iter().filter(|p| e_referencia(&o.class_name, &p.name)) {
            s += &format!("    o.{} = O[{}]\n", p.name, luau_str(p.value.trim()));
        }
        // Highlight sem Adornee grava aponta para a própria âncora (o alvo).
        let sem_adornee = !o.props.iter().any(|p| p.name == "Adornee");
        if o.class_name == "Highlight" && sem_adornee && matches!(o.parent, Parent::Anchor { .. }) {
            s += &format!("    o.Adornee = {pai}\n");
        }
        s += cabeca;
        s += &format!("    o.Parent = {pai}\n    O[{}] = o\n", luau_str(&o.name));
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
            let (corpo, fim_ev) = match &ev.action {
                Action::Emit { obj, n } => (format!("O[{}]:Emit({n})", luau_str(obj)), None),
                Action::Set { obj, prop, value: txt } => {
                    let tipo = tipo_da_prop(efeito, obj, prop);
                    let Some(v) = self.valor_de(&tipo, txt, ev.line) else {
                        continue;
                    };
                    (format!("O[{}].{prop} = {}", luau_str(obj), luau(&v, &tipo)), None)
                }
                Action::Tween { obj, prop, from: de, to: para, dur, style: estilo, direction: direcao } => {
                    let tipo = tipo_da_prop(efeito, obj, prop);
                    let (Some(a), Some(b)) =
                        (self.valor_de(&tipo, de, ev.line), self.valor_de(&tipo, para, ev.line))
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
            .objects
            .iter()
            .filter(|o| o.class_name == "ParticleEmitter")
            .map(|o| self.vida_max(o))
            .fold(0.0, f64::max);
        let fim = fim_eventos.unwrap_or(0.0) + vida + 0.1;
        format!(
            "  local maxMarca = marcas[1] or 0\n  for _, m in ipairs(marcas) do\n    if m > maxMarca then maxMarca = m end\n  end\n  local fim = maxMarca + {}\n  table.insert(fios, task.delay(fim, function() handle:stop() end))\n",
            num(fim)
        )
    }

    fn vida_max(&self, o: &Object) -> f64 {
        let v = match o.props.iter().find(|p| p.name == "Lifetime") {
            Some(p) => value::parse(&Type::NumberRange, &com_paleta(&p.value, &self.efeito.palettes)).ok(),
            None => padrao(&o.class_name, "Lifetime", &Type::NumberRange),
        };
        match v {
            Some(Value::Range(_, max)) => max,
            _ => 0.0,
        }
    }

    /// Lê o texto de uma prop como `tipo`. Textura declarada (`nome` ou `nome.camada`) vira o id ligado
    /// (assets.txt). Layer e variante passam por aqui. Erro vai para `self.erros` com a linha; devolve None.
    fn valor_de(&mut self, tipo: &Type, txt: &str, linha: usize) -> Option<Value> {
        let t = txt.trim();
        let lido = if *tipo == Type::Content && assets::e_textura(self.efeito, t) {
            match assets::id_de(self.ids, t) {
                Some(id) => Ok(Value::Text(id)),
                None => Err(format!("textura `{t}` sem id: rode glint assets ligar")),
            }
        } else {
            value::parse(tipo, &com_paleta(t, &self.efeito.palettes))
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
pub fn e_referencia(classe: &str, prop: &str) -> bool {
    matches!((classe, prop), ("Beam" | "Trail", "Attachment0" | "Attachment1") | ("Highlight", "Adornee"))
}

/// Props a escrever na classe, subindo pela cadeia de superclasses (sem repetir nome). Cada nível
/// vem de schema::props (escrevíveis e não obsoletas), menos as de `A_PARTE`, FlipbookIncompatible
/// e tipos que o Glint não aceita. LightInfluence entra sempre.
pub fn propriedades(classe: &str) -> Vec<(String, Type)> {
    let db = get_bundled();
    let mut v: Vec<(String, Type)> = Vec::new();
    let mut atual = Some(classe);
    while let Some(c) = atual {
        for (nome, p) in schema::props(c) {
            let pular = A_PARTE.contains(&nome.as_str())
                || nome == "FlipbookIncompatible"
                || matches!(p.ty, Type::Other(_))
                || v.iter().any(|(n, _)| *n == nome);
            if !pular {
                v.push((nome, p.ty));
            }
        }
        atual = db.classes.get(c).and_then(|k| k.superclass);
    }
    if let Some(p) = schema::prop(classe, "LightInfluence") {
        if p.writable && !v.iter().any(|(n, _)| n == "LightInfluence") {
            v.push(("LightInfluence".into(), p.ty));
        }
    }
    v
}

/// Padrão do banco para `prop` de `classe` (sobe pelas superclasses), lido como `tipo`.
/// None = sem valor útil: a prop é pulada (Content, tipos fora do Glint, sem padrão).
/// Lê o `Debug` do Variant (ver a dívida no topo do arquivo).
fn padrao(classe: &str, prop: &str, tipo: &Type) -> Option<Value> {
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
        Type::Number | Type::Integer => n.first().map(|x| Value::Num(*x)),
        Type::Bool => Some(Value::Bool(dbg.ends_with("(true)"))),
        Type::Text => {
            let (a, b) = (dbg.find('"')?, dbg.rfind('"')?);
            (b > a).then(|| Value::Text(dbg[a + 1..b].to_string()))
        }
        Type::Color3 => n.get(..3).map(|c| Value::Color([rgb(c[0]), rgb(c[1]), rgb(c[2])])),
        Type::Vector3 => n.get(..3).map(|c| Value::V3([c[0], c[1], c[2]])),
        Type::Vector2 => n.get(..2).map(|c| Value::V2([c[0], c[1]])),
        Type::NumberRange => n.get(..2).map(|c| Value::Range(c[0], c[1])),
        Type::NumberSequence => {
            let p: Vec<[f64; 3]> = n.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            (p.len() >= 2).then_some(Value::SeqNum(p))
        }
        Type::ColorSequence => {
            let p: Vec<(f64, [u8; 3])> =
                n.chunks_exact(4).map(|c| (c[0], [rgb(c[1]), rgb(c[2]), rgb(c[3])])).collect();
            (p.len() >= 2).then_some(Value::SeqColor(p))
        }
        Type::Enum(nome) => {
            let x = *n.first()? as u32;
            let item = get_bundled().enums.get(nome.as_str())?.items.iter().find(|(_, v)| **v == x)?.0;
            Some(Value::Enum(item.to_string()))
        }
        Type::Content | Type::Other(_) => None,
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

fn tipo_da_prop(e: &Effect, obj: &str, prop: &str) -> Type {
    let o = e.objects.iter().find(|o| o.name == obj).expect("objeto checado pelo check");
    schema::prop(&o.class_name, prop).expect("prop checada pelo check").ty
}

/// `Value` como `Variant` do tipo que o banco declara para `classe.prop` (Float32 e Float64 são
/// tipos diferentes no Studio, então o tipo vem do banco, não do `Type` do Glint). None = sem conversão.
fn variante(classe: &str, prop: &str, v: &Value) -> Option<Variant> {
    let db = get_bundled();
    let mut atual = db.classes.get(classe);
    let tipo = loop {
        let c = atual?;
        if let Some(p) = c.properties.get(prop) {
            break &p.data_type;
        }
        atual = c.superclass.and_then(|s| db.classes.get(s));
    };
    Some(match (tipo, v) {
        (DataType::Enum(nome), Value::Enum(item)) => {
            let e = db.enums.get(*nome)?;
            Variant::Enum(Enum::from_u32(*e.items.get(item.as_str())?))
        }
        (DataType::Value(vt), v) => match (vt, v) {
            (VariantType::Float32, Value::Num(n)) => Variant::Float32(*n as f32),
            (VariantType::Float64, Value::Num(n)) => Variant::Float64(*n),
            (VariantType::Int32, Value::Num(n)) => Variant::Int32(*n as i32),
            (VariantType::Int64, Value::Num(n)) => Variant::Int64(*n as i64),
            (VariantType::Bool, Value::Bool(b)) => Variant::Bool(*b),
            (VariantType::String, Value::Text(s)) => Variant::String(s.clone()),
            (VariantType::ContentId, Value::Text(s)) => Variant::ContentId(ContentId::from(s.as_str())),
            (VariantType::Content, Value::Text(s)) => Variant::Content(Content::from(s.as_str())),
            (VariantType::Color3, Value::Color(c)) => Variant::Color3(cor_do_banco(*c)),
            (VariantType::Vector3, Value::V3([x, y, z])) => {
                Variant::Vector3(Vector3::new(*x as f32, *y as f32, *z as f32))
            }
            (VariantType::Vector2, Value::V2([x, y])) => Variant::Vector2(Vector2::new(*x as f32, *y as f32)),
            (VariantType::NumberRange, Value::Range(a, b)) => {
                Variant::NumberRange(NumberRange::new(*a as f32, *b as f32))
            }
            (VariantType::NumberSequence, Value::SeqNum(p)) => Variant::NumberSequence(NumberSequence {
                keypoints: p
                    .iter()
                    .map(|[t, val, e]| NumberSequenceKeypoint::new(*t as f32, *val as f32, *e as f32))
                    .collect(),
            }),
            (VariantType::ColorSequence, Value::SeqColor(p)) => Variant::ColorSequence(ColorSequence {
                keypoints: p
                    .iter()
                    .map(|(t, c)| ColorSequenceKeypoint::new(*t as f32, cor_do_banco(*c)))
                    .collect(),
            }),
            _ => return None,
        },
        _ => return None,
    })
}

/// Cor 0..255 do .glint para o Color3 do banco (0..1).
fn cor_do_banco([r, g, b]: [u8; 3]) -> Color3 {
    Color3::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

/// Texto de um valor já lido, como expressão Luau.
fn luau(v: &Value, tipo: &Type) -> String {
    match v {
        Value::Num(n) => num(*n),
        Value::Bool(b) => b.to_string(),
        Value::Text(s) => luau_str(s),
        Value::Color([r, g, b]) => format!("Color3.fromRGB({r}, {g}, {b})"),
        Value::V3([x, y, z]) => format!("Vector3.new({}, {}, {})", num(*x), num(*y), num(*z)),
        Value::V2([x, y]) => format!("Vector2.new({}, {})", num(*x), num(*y)),
        Value::Range(a, b) => format!("NumberRange.new({}, {})", num(*a), num(*b)),
        Value::SeqNum(p) => {
            let kp: Vec<String> = p
                .iter()
                .map(|[t, v, e]| format!("NumberSequenceKeypoint.new({}, {}, {})", num(*t), num(*v), num(*e)))
                .collect();
            format!("NumberSequence.new({{{}}})", kp.join(", "))
        }
        Value::SeqColor(p) => {
            let kp: Vec<String> = p
                .iter()
                .map(|(t, [r, g, b])| format!("ColorSequenceKeypoint.new({}, Color3.fromRGB({r}, {g}, {b}))", num(*t)))
                .collect();
            format!("ColorSequence.new({{{}}})", kp.join(", "))
        }
        Value::Enum(item) => match tipo {
            Type::Enum(n) => format!("Enum.{n}.{item}"),
            _ => unreachable!("item de enum só existe com tipo Enum"),
        },
    }
}

/// Número em Luau: até 6 casas, sem zeros à direita e sem ruído de ponto flutuante
/// (1.14 sai como `1.14`, não `1.1400000000000001`). `-0` vira `0`.
/// `CFrame.fromOrientation` com os graus de `rot` convertidos para radianos.
fn orientacao_luau(r: [f64; 3]) -> String {
    let [x, y, z] = r.map(|a| format!("math.rad({})", num(a)));
    format!("CFrame.fromOrientation({x}, {y}, {z})")
}

/// Matrix3 do rbx a partir da matriz por linhas: `x` é a primeira linha (R00, R01, R02), como o rbx_xml lê.
fn matriz3(m: M3) -> Matrix3 {
    let linha = |i: usize| Vector3::new(m[i][0] as f32, m[i][1] as f32, m[i][2] as f32);
    Matrix3::new(linha(0), linha(1), linha(2))
}

fn num(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_string() } else { s.to_string() }
}

/// String Luau entre aspas, com `\`, aspas e quebra de linha escapados.
fn luau_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

/// Troca `paleta.n` pela cor. Cópia de `sim::with_palette` (privada lá).
fn com_paleta(txt: &str, pal: &[Palette]) -> String {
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

/// Cópia de `sim::swap`: `nome.n` vira a cor n da paleta; outra palavra fica como está.
fn troca(p: &str, pal: &[Palette]) -> String {
    let cor = p.split_once('.').and_then(|(nome, n)| {
        let paleta = pal.iter().find(|x| x.name == nome)?;
        let i = n.parse::<usize>().ok()?.checked_sub(1)?;
        paleta.colors.get(i)
    });
    cor.cloned().unwrap_or_else(|| p.to_string())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::format;

    const SLASH_M0: &str = include_str!("../examples/slash_m0.glint");
    const SLASH: &str = include_str!("../examples/slash.glint");

    fn luau_de(fonte: &str) -> String {
        let e = format::parse(fonte).expect("lê");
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
        let fonte = "effect x\npalette blue = #FFFFFF, #7FD4FF, #1E6BFF\nAttachment center on root\nPointLight flash in center { Brightness = 0, Range = 10, Color = blue.2 }";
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
        let e = format::parse(SLASH).unwrap();
        let ids: HashMap<String, String> =
            e.textures.iter().map(|t| (t.name.clone(), "rbxassetid://1".to_string())).collect();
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
    fn attachment_com_rot_usa_from_orientation() {
        let l = luau_de("effect x\nAttachment a on root at (1, 2, 3) rot (0, 0, 90)\nAttachment b on root at (1, 2, 3)");
        assert!(l.contains("o.CFrame = CFrame.new(1, 2, 3) * CFrame.fromOrientation(math.rad(0), math.rad(0), math.rad(90))\n"), "{l}");
        // Sem rot, Attachment segue com Position, igual a antes.
        assert!(l.contains("o.Position = Vector3.new(1, 2, 3)\n"), "{l}");
    }

    #[test]
    fn part_com_rot_compoe_com_a_ancora() {
        let l = luau_de("effect x\nPart p on root at (0, 1, 0) rot (10, 20, 30) { Size = (1, 1, 1) }");
        assert!(l.contains("o.CFrame = ctx[\"root\"].CFrame * CFrame.new(0, 1, 0) * CFrame.fromOrientation(math.rad(10), math.rad(20), math.rad(30))\n"), "{l}");
    }

    /// Lê o .rbxmx de volta e devolve o eixo X (RightVector) e a posição do Attachment `nome`.
    fn eixo_x_do_rbxmx(fonte: &str, nome: &str) -> ([f32; 3], [f32; 3]) {
        let e = format::parse(fonte).expect("lê");
        let bytes = gerar_rbxmx(&e, &HashMap::new(), "x.glint").expect("gera");
        let dom = rbx_xml::from_reader_default(bytes.as_slice()).expect("lê rbxmx");
        let att = dom.descendants().find(|i| i.name == nome && i.class == "Attachment").expect("attachment");
        match att.properties.get(&"CFrame".into()) {
            Some(rbx_dom_weak::types::Variant::CFrame(c)) => {
                // RightVector é a primeira coluna: (R00, R10, R20), não a primeira linha.
                let o = c.orientation;
                let (x, p) = ([o.x.x, o.y.x, o.z.x], c.position);
                (x, [p.x, p.y, p.z])
            }
            outro => panic!("CFrame esperado, veio {outro:?}"),
        }
    }

    #[test]
    fn rbxmx_rot_z90_leva_o_eixo_x_para_y() {
        let (x, p) = eixo_x_do_rbxmx("effect x\nAttachment a on root at (1, 2, 3) rot (0, 0, 90)", "a");
        assert!(x[0].abs() < 1e-6 && (x[1] - 1.0).abs() < 1e-6 && x[2].abs() < 1e-6, "eixo X {x:?}");
        assert_eq!(p, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn marco2_pais_e_referencias() {
        let l = luau_de(include_str!("../examples/milestone2.glint"));
        // Part: CFrame a partir da âncora, no Workspace, e as travas do efeito.
        assert!(l.contains("o.CFrame = ctx[\"root\"].CFrame * CFrame.new(0, 1.5, -3)\n"), "{l}");
        assert!(l.contains("o.CanQuery = false\n"), "{l}");
        // Attachment em âncora usa Position e Parent da âncora; Attachment em Part usa a Part.
        assert!(l.contains("o.Parent = ctx[\"hand\"]\n"), "{l}");
        assert!(l.contains("o.Parent = ctx[\"weapon.tip\"]\n"), "{l}");
        // SpecialMesh e Decal ficam na Part; Beam e Trail apontam para os Attachments criados.
        assert!(l.contains("o.Parent = O[\"center\"]\n"), "{l}");
        assert!(l.contains("o.Attachment0 = O[\"hand\"]\n"), "{l}");
        assert!(l.contains("o.Attachment1 = O[\"tip\"]\n"), "{l}");
        assert!(l.contains("o.Parent = O[\"tip\"]\n"), "{l}");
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
        let e = format::parse(SLASH).unwrap();
        let erros = gerar(&e, &HashMap::new(), "slash.glint").unwrap_err();
        assert!(erros.iter().any(|(_, m)| m == "textura `cut` sem id: rode glint assets ligar"), "{erros:?}");
    }
}

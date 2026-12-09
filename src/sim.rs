//! Simulação das partículas e da linha do tempo, para a prévia.
//!
//! Cena genérica, não é medida do Roblox: as âncoras são números de prévia.
//! Os pontos marcados 🟡 são aproximações a calibrar no Studio.

// A prévia (tarefa seguinte) consome esta API; até lá ela só é usada nos testes.
#![allow(dead_code)]

use std::f64::consts::PI;

use crate::schema::{self, Type};
use crate::format::{Action, Effect, Event, Object, Parent, Palette};
use crate::track::Motion;
use crate::value::{self, Value};

/// Semente fixa: a mesma entrada gera sempre a mesma simulação.
const SEMENTE: u64 = 1;

/// Âncoras de objeto: as que uma trilha pode mover (`camera` não é).
pub const ANCHORS: [&str; 6] = ["root", "hand", "weapon.base", "weapon.tip", "target", "world"];

/// Uma partícula viva. `env_size` e `env_transp` têm um envelope por ponto das
/// sequências de Size, de Transparency e de Squash, sorteado na emissão.
#[derive(Debug, Clone)]
pub struct Particula {
    pub emissor: String,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub idade: f64,
    pub vida: f64,
    pub rot0: f64,
    pub rotvel: f64,
    pub env_size: Vec<f64>,
    pub env_transp: Vec<f64>,
    pub env_squash: Vec<f64>,
}

/// Matriz 3x3 por linhas. Rotação de Attachment e de emissor.
pub type M3 = [[f64; 3]; 3];

/// Matriz de `rot` (graus) como `CFrame.fromOrientation`: Ry·Rx·Rz.
pub fn giro(rot: [f64; 3]) -> M3 {
    let [rx, ry, rz] = rot.map(f64::to_radians);
    let rot_x = [[1.0, 0.0, 0.0], [0.0, rx.cos(), -rx.sin()], [0.0, rx.sin(), rx.cos()]];
    let rot_y = [[ry.cos(), 0.0, ry.sin()], [0.0, 1.0, 0.0], [-ry.sin(), 0.0, ry.cos()]];
    let rot_z = [[rz.cos(), -rz.sin(), 0.0], [rz.sin(), rz.cos(), 0.0], [0.0, 0.0, 1.0]];
    mul(rot_y, mul(rot_x, rot_z))
}

/// Produto de matrizes.
pub fn mul(a: M3, b: M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// Vetor girado por `m`.
pub fn girar(m: M3, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| (0..3).map(|k| m[i][k] * v[k]).sum())
}

/// Ângulos em graus (Z, X, Y como `giro`) de uma matriz Ry·Rx·Rz. Inversa de `giro` fora do gimbal lock.
pub fn angulos(m: M3) -> [f64; 3] {
    let rx = (-m[1][2]).clamp(-1.0, 1.0).asin();
    let ry = m[0][2].atan2(m[2][2]);
    let rz = m[1][0].atan2(m[1][1]);
    [rx, ry, rz].map(f64::to_degrees)
}

/// Emissor já lido. `tamanho`, `transp` e `squash` são [tempo, valor, envelope].
#[derive(Debug, Clone)]
pub struct Emissor {
    pub nome: String,
    pub pos: [f64; 3],
    /// Rotação do Attachment pai: gira a direção de emissão e o SpreadAngle.
    pub giro: M3,
    pub tamanho: Vec<[f64; 3]>,
    pub transp: Vec<[f64; 3]>,
    pub squash: Vec<[f64; 3]>,
    pub cor: Vec<(f64, [u8; 3])>,
    pub emissao_luz: f64,
    pub brilho: f64,
    pub orientacao: String,
    pub textura: Option<String>,
    pub grade: (u32, u32),
    pub modo_flip: String,
    pub fps_flip: (f64, f64),
    pub zoffset: f64,
}

/// Props de emissão e de movimento. Ficam fora de `Emissor` porque a prévia não as desenha.
struct Ajustes {
    rate: f64,
    ativo: bool,
    vida: (f64, f64),
    velocidade: (f64, f64),
    direcao: [f64; 3],
    spread: [f64; 2], // graus, ±valor 🟢 medido em Top e Front
    drag: f64,
    aceleracao: [f64; 3],
    rot: (f64, f64),
    rotvel: (f64, f64),
    escala_tempo: f64,
}

struct Fonte {
    em: Emissor,
    aj: Ajustes,
    acumulo: f64,
}

struct Luz {
    nome: String,
    pos: [f64; 3],
    cor: [u8; 3],
    brilho: f64,
    alcance: f64,
}

/// Valores de um tween: número (campo animável) ou vetor (Attachment.Position e Part.Size).
#[derive(Clone, Copy)]
enum Valores {
    Num(f64, f64),
    Vetor([f64; 3], [f64; 3]),
}

struct Tween {
    alvo: String,
    prop: String,
    valores: Valores,
    ini: f64,
    dur: f64,
    estilo: String,
    dir: String,
}

/// Attachment com a posição atual (muda com `set` e `tween` de Position).
struct Att {
    nome: String,
    pos: [f64; 3],
    giro: M3,
}

/// Posição de um Attachment num instante, dada de fora (trilha de movimento). Vale como `set` de Position.
#[derive(Debug, Clone)]
pub struct Posicao {
    pub t: f64,
    pub att: String,
    pub pos: [f64; 3],
}

/// Beam já lido. Liga dois Attachments; a prévia desenha a curva.
#[derive(Debug, Clone)]
pub struct Feixe {
    pub nome: String,
    pub att0: String,
    pub att1: String,
    pub ativo: bool,
    pub segmentos: usize,
    /// CurveSize0 e CurveSize1.
    pub curva: [f64; 2],
    /// Width0 e Width1.
    pub largura: [f64; 2],
    pub cor: Vec<(f64, [u8; 3])>,
    pub transp: Vec<[f64; 3]>,
    pub emissao_luz: f64,
    pub brilho: f64,
    pub textura: Option<String>,
    pub modo: String,
    /// TextureLength e TextureSpeed (ciclos/s).
    pub comprimento_textura: f64,
    pub vel_textura: f64,
}

/// Ponto gravado por um Trail: posição dos dois Attachments e idade em segundos.
#[derive(Debug, Clone, Copy)]
pub struct Ponto {
    pub a0: [f64; 3],
    pub a1: [f64; 3],
    pub idade: f64,
}

/// Trail já lido, com os pontos vivos, do mais velho ao mais novo.
#[derive(Debug, Clone)]
pub struct Rastro {
    pub nome: String,
    pub att0: String,
    pub att1: String,
    pub cor: Vec<(f64, [u8; 3])>,
    pub transp: Vec<[f64; 3]>,
    /// WidthScale, pela idade / Lifetime.
    pub escala_largura: Vec<[f64; 3]>,
    pub vida: f64,
    pub min_comp: f64,
    pub max_comp: f64,
    pub pontos: Vec<Ponto>,
    /// Posições dos Attachments no último ponto gravado (o que MinLength compara).
    ultimo: ([f64; 3], [f64; 3]),
}

/// Forma de uma Part na prévia: caixa, ou esfera quando o SpecialMesh filho é Sphere.
#[derive(Clone, Copy)]
pub enum Forma {
    Caixa,
    Esfera,
}

/// Part já lida. `transp` é animável (tween e set). `escala` é a Scale do SpecialMesh filho (1, 1, 1 sem ele).
#[derive(Clone)]
pub struct Parte {
    pub nome: String,
    pub pos: [f64; 3],
    pub tamanho: [f64; 3],
    pub transp: f64,
    pub cor: [u8; 3],
    /// Material Neon: cor chapada, sem sombreamento (🟡).
    pub neon: bool,
    pub forma: Forma,
    pub escala: [f64; 3],
}

/// Highlight já lido. A prévia só tem um alvo (o `target` da cena), que é o Adornee.
#[derive(Debug, Clone)]
pub struct Destaque {
    pub nome: String,
    pub ativo: bool,
    pub cor_fundo: [u8; 3],
    pub transp_fundo: f64,
    pub cor_contorno: [u8; 3],
    pub transp_contorno: f64,
}

/// ColorCorrectionEffect já lido. Brightness, Contrast e Saturation são animáveis como números.
#[derive(Debug, Clone)]
pub struct CorTela {
    pub nome: String,
    pub ativo: bool,
    pub brilho: f64,
    pub contraste: f64,
    pub saturacao: f64,
    pub tom: [u8; 3],
}

/// BloomEffect já lido. Threshold, Size e Intensity são animáveis como números.
#[derive(Debug, Clone)]
pub struct BloomTela {
    pub nome: String,
    pub ativo: bool,
    pub limiar: f64,
    pub tamanho: f64,
    pub intensidade: f64,
}

/// xorshift64 (13, 7, 17). Gerador próprio, sem crate.
struct Rng(u64);

impl Rng {
    fn prox(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// Uniforme em [a, b).
    fn uniforme(&mut self, a: f64, b: f64) -> f64 {
        let u = (self.prox() >> 11) as f64 / (1u64 << 53) as f64;
        a + (b - a) * u
    }
}

pub struct Sim {
    agora: f64,
    /// Lido do formato: `per hit` (um golpe por vez; marcas ficam para o export, m1-13).
    pub por_golpe: bool,
    rng: Rng,
    paletas: Vec<Palette>,
    fontes: Vec<Fonte>,
    luzes: Vec<Luz>,
    vivas: Vec<Particula>,
    linha: Vec<Event>,
    feitos: Vec<bool>,
    tweens: Vec<Tween>,
    atts: Vec<Att>,
    feixes: Vec<Feixe>,
    rastros: Vec<Rastro>,
    partes: Vec<Parte>,
    destaques: Vec<Destaque>,
    cores: Vec<CorTela>,
    blooms: Vec<BloomTela>,
    trilha: Vec<Posicao>,
    trilha_feita: Vec<bool>,
}

impl Sim {
    /// Cria a simulação em t = 0 e já dispara os eventos com t <= 0.
    /// A linha do tempo roda uma vez a partir de t = 0, com ou sem `per hit`.
    /// Com `per hit` (`por_golpe`), isso é um golpe; as marcas (vários golpes) ficam para o export (m1-13).
    pub fn nova(e: &Effect) -> Sim {
        Sim::nova_com(e, None)
    }

    /// Como `nova`, com uma trilha opcional de posições de Attachments por instante.
    pub fn nova_com(e: &Effect, trilha: Option<&[Posicao]>) -> Sim {
        let pal = &e.palettes;
        let trilha = trilha.unwrap_or(&[]).to_vec();
        let mut sim = Sim {
            agora: 0.0,
            por_golpe: e.per_hit,
            rng: Rng(SEMENTE),
            paletas: e.palettes.clone(),
            fontes: Vec::new(),
            luzes: Vec::new(),
            vivas: Vec::new(),
            linha: e.timeline.clone(),
            feitos: vec![false; e.timeline.len()],
            tweens: Vec::new(),
            atts: Vec::new(),
            feixes: Vec::new(),
            rastros: Vec::new(),
            partes: Vec::new(),
            destaques: Vec::new(),
            cores: Vec::new(),
            blooms: Vec::new(),
            trilha_feita: vec![false; trilha.len()],
            trilha,
        };
        for o in &e.objects {
            match o.class_name.as_str() {
                "Attachment" => sim.atts.push(Att { nome: o.name.clone(), pos: pos_attachment(o), giro: giro_attachment(o) }),
                "Beam" => sim.feixes.push(feixe(e, o)),
                "Trail" => sim.rastros.push(rastro(e, o)),
                "Part" => sim.partes.push(parte(e, o)),
                "Highlight" => sim.destaques.push(destaque(e, o)),
                "ColorCorrectionEffect" => sim.cores.push(cor_tela(e, o)),
                "BloomEffect" => sim.blooms.push(bloom_tela(e, o)),
                "ParticleEmitter" => {
                    let pos = pos_do_pai(e, o);
                    sim.fontes.push(fonte(e, o, pos));
                }
                "PointLight" => sim.luzes.push(Luz {
                    nome: o.name.clone(),
                    pos: pos_do_pai(e, o),
                    cor: cor(ler_prop(o, "Color", "#FFFFFF", pal)),
                    brilho: num(ler_prop(o, "Brightness", "1", pal)),
                    alcance: num(ler_prop(o, "Range", "8", pal)),
                }),
                _ => {}
            }
        }
        sim.eventos();
        sim.aplicar_trilha();
        sim.avancar_tweens();
        // Trail começa no ponto onde os Attachments estão em t = 0 (depois de set e tween de t <= 0).
        let atts = &sim.atts;
        for r in sim.rastros.iter_mut() {
            let (a0, a1) = (pos_att(atts, &r.att0), pos_att(atts, &r.att1));
            r.pontos.push(Ponto { a0, a1, idade: 0.0 });
            r.ultimo = (a0, a1);
        }
        sim
    }

    /// Avança `dt` segundos: eventos, emissão contínua, partículas, tweens.
    pub fn passo(&mut self, dt: f64) {
        self.agora += dt;
        self.eventos();
        for f in self.fontes.iter_mut() {
            if !(f.aj.ativo && f.aj.rate > 0.0) {
                continue;
            }
            f.acumulo += f.aj.rate * dt;
            let n = f.acumulo.floor();
            f.acumulo -= n;
            for _ in 0..n as usize {
                self.vivas.push(criar(f, &mut self.rng));
            }
        }
        let fontes = &self.fontes;
        self.vivas.retain_mut(|p| {
            let aj = &fontes.iter().find(|f| f.em.nome == p.emissor).expect("emissor da partícula").aj;
            p.idade += dt * aj.escala_tempo;
            if p.idade >= p.vida {
                return false;
            }
            // 🟡 aproximação, a calibrar no Studio: Euler explícito (vel += a*dt, depois pos += vel*dt).
            for k in 0..3 {
                p.vel[k] += aj.aceleracao[k] * dt;
            }
            // 🟢 medido no Studio em 2026-12-08 (FIDELITY.md): v·2^(-Drag·t). doc: Drag é "taxa, em segundos, em que a partícula perde metade da velocidade".
            // Lido aqui como fator 2^(-Drag*dt) por passo; a calibrar no Studio.
            let fator = 2f64.powf(-aj.drag * dt);
            for k in 0..3 {
                p.vel[k] *= fator;
                p.pos[k] += p.vel[k] * dt;
            }
            true
        });
        self.aplicar_trilha();
        self.avancar_tweens();
        self.atualizar_rastros(dt);
    }

    pub fn agora(&self) -> f64 {
        self.agora
    }

    pub fn vivas(&self) -> &[Particula] {
        &self.vivas
    }

    /// (posição, cor, brilho, alcance) de cada PointLight, no estado atual.
    pub fn luzes(&self) -> Vec<([f64; 3], [f32; 3], f64, f64)> {
        self.luzes
            .iter()
            .map(|l| (l.pos, l.cor.map(|c| c as f32 / 255.0), l.brilho, l.alcance))
            .collect()
    }

    pub fn emissor(&self, nome: &str) -> &Emissor {
        &self.fontes.iter().find(|f| f.em.nome == nome).expect("emissor não existe").em
    }

    pub fn feixes(&self) -> &[Feixe] {
        &self.feixes
    }

    pub fn rastros(&self) -> &[Rastro] {
        &self.rastros
    }

    pub fn partes(&self) -> &[Parte] {
        &self.partes
    }

    pub fn destaques(&self) -> &[Destaque] {
        &self.destaques
    }

    pub fn cores(&self) -> &[CorTela] {
        &self.cores
    }

    pub fn blooms(&self) -> &[BloomTela] {
        &self.blooms
    }

    /// Posição atual de um Attachment (zero se não existe).
    pub fn posicao(&self, nome: &str) -> [f64; 3] {
        pos_att(&self.atts, nome)
    }

    /// Eixo X (RightVector) do Attachment `nome`, já girado. Sem rot, é +X.
    pub fn eixo_x(&self, nome: &str) -> [f64; 3] {
        self.atts.iter().find(|a| a.nome == nome).map_or([1.0, 0.0, 0.0], |a| girar(a.giro, [1.0, 0.0, 0.0]))
    }

    /// Dispara uma vez cada evento com t <= agora, na ordem do arquivo.
    fn eventos(&mut self) {
        for i in 0..self.linha.len() {
            if self.feitos[i] || self.linha[i].t > self.agora {
                continue;
            }
            self.feitos[i] = true;
            let t = self.linha[i].t;
            match self.linha[i].action.clone() {
                Action::Emit { obj, n } => {
                    if let Some(f) = self.fontes.iter().find(|f| f.em.nome == obj) {
                        for _ in 0..n.max(0) {
                            self.vivas.push(criar(f, &mut self.rng));
                        }
                    }
                }
                Action::Set { obj, prop, value: txt } => self.set(&obj, &prop, &txt),
                Action::Tween { obj, prop, from: de, to: para, dur, style: estilo, direction: direcao } => {
                    // 🟡 só números (Brightness, Range, Rate, Transparency...) e vetores (Position, Size); tween de cor é ignorado aqui.
                    let valores = if self.prop_vetor(&obj, &prop) {
                        let (Ok(Value::V3(de)), Ok(Value::V3(para))) =
                            (value::parse(&Type::Vector3, &de), value::parse(&Type::Vector3, &para))
                        else {
                            continue;
                        };
                        Valores::Vetor(de, para)
                    } else {
                        let (Ok(Value::Num(de)), Ok(Value::Num(para))) =
                            (value::parse(&Type::Number, &de), value::parse(&Type::Number, &para))
                        else {
                            continue;
                        };
                        Valores::Num(de, para)
                    };
                    self.tweens.push(Tween {
                        alvo: obj,
                        prop,
                        valores,
                        ini: t,
                        dur,
                        estilo: estilo.unwrap_or_else(|| "Quad".into()),
                        dir: direcao.unwrap_or_else(|| "Out".into()),
                    });
                }
            }
        }
    }

    fn set(&mut self, alvo: &str, prop: &str, txt: &str) {
        if prop == "Enabled" {
            let ativo = matches!(lerv(&Type::Bool, txt, &[]), Value::Bool(true));
            if let Some(f) = self.fontes.iter_mut().find(|f| f.em.nome == alvo) {
                f.aj.ativo = ativo;
            }
            if let Some(f) = self.feixes.iter_mut().find(|f| f.nome == alvo) {
                f.ativo = ativo;
            }
            if let Some(d) = self.destaques.iter_mut().find(|d| d.nome == alvo) {
                d.ativo = ativo;
            }
            if let Some(c) = self.cores.iter_mut().find(|c| c.nome == alvo) {
                c.ativo = ativo;
            }
            if let Some(b) = self.blooms.iter_mut().find(|b| b.nome == alvo) {
                b.ativo = ativo;
            }
        } else if prop == "Position" {
            let v = v3(lerv(&Type::Vector3, txt, &self.paletas));
            if let Some(p) = self.pos_mut(alvo) {
                *p = v;
            }
        } else if prop == "Size" && self.prop_vetor(alvo, prop) {
            let v = v3(lerv(&Type::Vector3, txt, &self.paletas));
            if let Some(p) = self.parte_mut(alvo) {
                p.tamanho = v;
            }
        } else if prop == "Color" {
            if let Some(l) = self.luzes.iter_mut().find(|l| l.nome == alvo) {
                l.cor = cor(lerv(&Type::Color3, txt, &self.paletas));
            }
        } else if let Some(c) = self.campo(alvo, prop) {
            *c = num(lerv(&Type::Number, txt, &[]));
        }
    }

    /// Position (Attachment) e Size de Part são Vector3; o resto, inclusive BloomEffect.Size, é número.
    fn prop_vetor(&self, alvo: &str, prop: &str) -> bool {
        prop == "Position" || (prop == "Size" && self.partes.iter().any(|p| p.nome == alvo))
    }

    /// Campo numérico animável: Brightness e Range de PointLight, Rate de ParticleEmitter,
    /// Transparency de Part, Brightness/Contrast/Saturation de ColorCorrection, Threshold/Size/Intensity de Bloom.
    fn campo(&mut self, alvo: &str, prop: &str) -> Option<&mut f64> {
        if let Some(l) = self.luzes.iter_mut().find(|l| l.nome == alvo) {
            return match prop {
                "Brightness" => Some(&mut l.brilho),
                "Range" => Some(&mut l.alcance),
                _ => None,
            };
        }
        if let Some(p) = self.partes.iter_mut().find(|p| p.nome == alvo) {
            return if prop == "Transparency" { Some(&mut p.transp) } else { None };
        }
        if let Some(c) = self.cores.iter_mut().find(|c| c.nome == alvo) {
            return match prop {
                "Brightness" => Some(&mut c.brilho),
                "Contrast" => Some(&mut c.contraste),
                "Saturation" => Some(&mut c.saturacao),
                _ => None,
            };
        }
        if let Some(b) = self.blooms.iter_mut().find(|b| b.nome == alvo) {
            return match prop {
                "Threshold" => Some(&mut b.limiar),
                "Size" => Some(&mut b.tamanho),
                "Intensity" => Some(&mut b.intensidade),
                _ => None,
            };
        }
        let f = self.fontes.iter_mut().find(|f| f.em.nome == alvo)?;
        match prop {
            "Rate" => Some(&mut f.aj.rate),
            _ => None,
        }
    }

    fn avancar_tweens(&mut self) {
        let agora = self.agora;
        let mut tweens = std::mem::take(&mut self.tweens);
        tweens.retain(|tw| {
            let p = if tw.dur <= 0.0 { 1.0 } else { ((agora - tw.ini) / tw.dur).clamp(0.0, 1.0) };
            let k = easing(&tw.estilo, &tw.dir, p);
            match tw.valores {
                Valores::Num(de, para) => {
                    if let Some(c) = self.campo(&tw.alvo, &tw.prop) {
                        *c = de + (para - de) * k;
                    }
                }
                Valores::Vetor(de, para) => {
                    let v: [f64; 3] = std::array::from_fn(|i| de[i] + (para[i] - de[i]) * k);
                    if tw.prop == "Size" {
                        if let Some(p) = self.parte_mut(&tw.alvo) {
                            p.tamanho = v;
                        }
                    } else if let Some(pos) = self.pos_mut(&tw.alvo) {
                        *pos = v;
                    }
                }
            }
            p < 1.0
        });
        self.tweens = tweens;
    }

    /// Aplica as posições da trilha com t <= agora que ainda não foram aplicadas, na ordem dada.
    fn aplicar_trilha(&mut self) {
        for i in 0..self.trilha.len() {
            if self.trilha_feita[i] || self.trilha[i].t > self.agora {
                continue;
            }
            self.trilha_feita[i] = true;
            let (att, pos) = (self.trilha[i].att.clone(), self.trilha[i].pos);
            if let Some(p) = self.pos_mut(&att) {
                *p = pos;
            }
        }
    }

    /// Posição de um Attachment ou de uma Part, para `set` e `tween` de Position.
    fn pos_mut(&mut self, nome: &str) -> Option<&mut [f64; 3]> {
        if let Some(a) = self.atts.iter_mut().find(|a| a.nome == nome) {
            return Some(&mut a.pos);
        }
        self.partes.iter_mut().find(|p| p.nome == nome).map(|p| &mut p.pos)
    }

    fn parte_mut(&mut self, nome: &str) -> Option<&mut Parte> {
        self.partes.iter_mut().find(|p| p.nome == nome)
    }

    /// Trail: grava um ponto quando algum Attachment andou >= MinLength desde o último ponto gravado.
    /// Envelhece os pontos, tira os que passaram do Lifetime e corta os mais velhos pelo MaxLength.
    fn atualizar_rastros(&mut self, dt: f64) {
        let atts = &self.atts;
        for r in self.rastros.iter_mut() {
            for p in r.pontos.iter_mut() {
                p.idade += dt;
            }
            let (a0, a1) = (pos_att(atts, &r.att0), pos_att(atts, &r.att1));
            if dist(a0, r.ultimo.0).max(dist(a1, r.ultimo.1)) >= r.min_comp {
                r.pontos.push(Ponto { a0, a1, idade: 0.0 });
                r.ultimo = (a0, a1);
            }
            let vida = r.vida;
            r.pontos.retain(|p| p.idade < vida);
            // 🟡 MaxLength em studs, medido pelo caminho do A0; tira os mais velhos até caber.
            if r.max_comp > 0.0 {
                while r.pontos.len() > 1 && comprimento(&r.pontos) > r.max_comp {
                    r.pontos.remove(0);
                }
            }
        }
    }
}

/// Trilha de âncora (PLANO §7): cada Attachment e Part pendurado na âncora segue a trilha.
/// Acrescenta à linha do tempo um `set` de Position em t = 0 (primeira posição) e um `tween` linear
/// entre cada par de linhas. O `at (...)` de cada filho é somado. Antes da primeira linha vale a
/// primeira posição; depois da última, a última (o último tween termina nela).
pub fn com_trilha(e: &mut Effect, movs: &[Motion]) {
    let mut feitas: Vec<&str> = Vec::new();
    for m in movs {
        if feitas.contains(&m.anchor.as_str()) {
            continue;
        }
        feitas.push(&m.anchor);
        let linhas: Vec<&Motion> = movs.iter().filter(|x| x.anchor == m.anchor).collect();
        let filhos: Vec<(String, [f64; 3])> = e
            .objects
            .iter()
            .filter(|o| matches!(o.class_name.as_str(), "Attachment" | "Part"))
            .filter(|o| matches!(&o.parent, Parent::Anchor { name: nome, .. } if *nome == m.anchor))
            .map(|o| (o.name.clone(), deslocamento(o)))
            .collect();
        for (nome, d) in filhos {
            let txt = |p: [f64; 3]| format!("({}, {}, {})", p[0] + d[0], p[1] + d[1], p[2] + d[2]);
            let mut novos = vec![Event {
                line: 0,
                t: 0.0,
                action: Action::Set { obj: nome.clone(), prop: "Position".into(), value: txt(linhas[0].pos) },
            }];
            for w in linhas.windows(2) {
                novos.push(Event {
                    line: 0,
                    t: w[0].t,
                    action: Action::Tween {
                        obj: nome.clone(),
                        prop: "Position".into(),
                        from: txt(w[0].pos),
                        to: txt(w[1].pos),
                        dur: w[1].t - w[0].t,
                        style: Some("Linear".into()),
                        direction: None,
                    },
                });
            }
            e.timeline.extend(novos);
        }
    }
}

/// Curva do TweenService: `estilo` (Quad se ausente) e `dir` (Out se ausente).
/// 🟡 estilos sem fórmula aqui (Bounce, Elastic, ...) caem para Linear.
fn easing(estilo: &str, dir: &str, p: f64) -> f64 {
    let entra = |q: f64| -> f64 {
        match estilo {
            "Quad" => q * q,
            "Cubic" => q.powi(3),
            "Quart" => q.powi(4),
            "Quint" => q.powi(5),
            "Sine" => 1.0 - (q * PI / 2.0).cos(),
            "Circular" => 1.0 - (1.0 - q * q).max(0.0).sqrt(),
            "Exponential" if q == 0.0 => 0.0,
            "Exponential" => 2f64.powf(10.0 * (q - 1.0)),
            "Back" => 2.70158 * q.powi(3) - 1.70158 * q * q,
            _ => q, // Linear, e os estilos sem curva aqui (ponytail)
        }
    };
    match dir {
        "In" => entra(p),
        "InOut" if p < 0.5 => entra(2.0 * p) / 2.0,
        "InOut" => 1.0 - entra(2.0 - 2.0 * p) / 2.0,
        _ => 1.0 - entra(1.0 - p), // Out, padrão
    }
}

/// Value da sequência de números em `t` (0..1). Cada ponto vale `valor + envelope sorteado`.
pub fn avaliar_seq(seq: &[[f64; 3]], env: &[f64], t: f64) -> f64 {
    let pts: Vec<(f64, f64)> = seq
        .iter()
        .enumerate()
        .map(|(i, p)| (p[0], p[1] + env.get(i).copied().unwrap_or(0.0)))
        .collect();
    if pts.is_empty() {
        return 0.0;
    }
    if t <= pts[0].0 {
        return pts[0].1;
    }
    for w in pts.windows(2) {
        let ((t0, v0), (t1, v1)) = (w[0], w[1]);
        if t <= t1 {
            let k = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
            return v0 + (v1 - v0) * k;
        }
    }
    pts[pts.len() - 1].1
}

/// Cor da sequência de cores em `t` (0..1), interpolada canal a canal, em 0..1.
pub fn avaliar_cor(seq: &[(f64, [u8; 3])], t: f64) -> [f32; 3] {
    let norm = |c: [u8; 3]| c.map(|x| x as f32 / 255.0);
    if seq.is_empty() {
        return [0.0; 3];
    }
    if t <= seq[0].0 {
        return norm(seq[0].1);
    }
    for w in seq.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t <= t1 {
            let k = (if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 }) as f32;
            let (a, b) = (norm(c0), norm(c1));
            return std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k);
        }
    }
    norm(seq[seq.len() - 1].1)
}

/// Cria uma partícula de `f`, sorteando vida, velocidade, spread, rotação e envelopes.
/// 🟡 Emissão: aproximação, a calibrar no Studio (sorteios uniformes, spread em ±metade do ângulo).
fn criar(f: &Fonte, rng: &mut Rng) -> Particula {
    let aj = &f.aj;
    // 🟡 aproximação, a calibrar no Studio: vida, velocidade e direção sorteadas uniformes nas faixas.
    let vida = rng.uniforme(aj.vida.0, aj.vida.1);
    let velocidade = rng.uniforme(aj.velocidade.0, aj.velocidade.1);
    // 🟢 medido: SpreadAngle em graus é ±valor, ângulos uniformes em [-s, s] em cada eixo.
    let ax = rng.uniforme(-aj.spread[0], aj.spread[0]).to_radians();
    let ay = rng.uniforme(-aj.spread[1], aj.spread[1]).to_radians();
    let d = girar(f.em.giro, desviar(aj.direcao, ax, ay));
    // 🟡 rotação inicial e velocidade de rotação uniformes nas faixas; a prévia só guarda o valor.
    let rot0 = rng.uniforme(aj.rot.0, aj.rot.1);
    let rotvel = rng.uniforme(aj.rotvel.0, aj.rotvel.1);
    Particula {
        emissor: f.em.nome.clone(),
        pos: f.em.pos,
        vel: d.map(|x| x * velocidade),
        idade: 0.0,
        vida,
        rot0,
        rotvel,
        // 🟡 envelope: uniforme em [-e, e] por ponto da sequência.
        env_size: f.em.tamanho.iter().map(|p| rng.uniforme(-p[2], p[2])).collect(),
        env_transp: f.em.transp.iter().map(|p| rng.uniforme(-p[2], p[2])).collect(),
        env_squash: f.em.squash.iter().map(|p| rng.uniforme(-p[2], p[2])).collect(),
    }
}

/// Desvia `d` como o Studio, com eixos do mundo (o emissor não gira): a componente X gira em torno
/// de X, e a componente Y gira em torno de `d × X` normalizado (🟢 medido para Top e Front).
/// Se `d` é ±X, o eixo X vira Y no lugar de X (🟡 não medido).
fn desviar(d: [f64; 3], ax: f64, ay: f64) -> [f64; 3] {
    const X: [f64; 3] = [1.0, 0.0, 0.0];
    const Y: [f64; 3] = [0.0, 1.0, 0.0];
    let eixo_x = if d[1].abs() + d[2].abs() < 1e-9 { Y } else { X };
    let c = cruz(d, eixo_x);
    let n = produto(c, c).sqrt();
    let k = c.map(|x| x / n);
    rodriga(rodriga(d, eixo_x, ax), k, ay)
}

/// Rotação de `x` em torno do eixo unitário `k`, ângulo `th` em radianos (Rodrigues).
fn rodriga(x: [f64; 3], k: [f64; 3], th: f64) -> [f64; 3] {
    let (c, s) = (th.cos(), th.sin());
    let kx = cruz(k, x);
    let kd = produto(k, x);
    std::array::from_fn(|i| x[i] * c + kx[i] * s + k[i] * kd * (1.0 - c))
}

fn cruz(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn produto(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Posição do pai Attachment de `o`.
fn pos_do_pai(e: &Effect, o: &Object) -> [f64; 3] {
    let Parent::Object(att) = &o.parent else {
        return [0.0; 3];
    };
    match e.objects.iter().find(|x| x.name == *att) {
        Some(a) => pos_attachment(a),
        None => [0.0; 3],
    }
}

/// Posição de um Attachment: âncora + offset. Sem rotação. Attachment dentro de Part fica na origem.
fn pos_attachment(a: &Object) -> [f64; 3] {
    match &a.parent {
        Parent::Anchor { name: nome, .. } => {
            let base = ancora(nome);
            let d = deslocamento(a);
            std::array::from_fn(|i| base[i] + d[i])
        }
        Parent::Object(_) => [0.0; 3],
    }
}

/// Rotação do Attachment `a` (`rot`); identidade se não tem.
fn giro_attachment(a: &Object) -> M3 {
    match &a.parent {
        Parent::Anchor { rot: Some(t), .. } => giro(v3(lerv(&Type::Vector3, t, &[]))),
        _ => giro([0.0; 3]),
    }
}

/// Offset `at (x,y,z)` de um filho de âncora; zero se não tem.
fn deslocamento(a: &Object) -> [f64; 3] {
    match &a.parent {
        Parent::Anchor { pos: Some(t), .. } => v3(lerv(&Type::Vector3, t, &[])),
        _ => [0.0; 3],
    }
}

fn pos_att(atts: &[Att], nome: &str) -> [f64; 3] {
    atts.iter().find(|a| a.nome == nome).map_or([0.0; 3], |a| a.pos)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// Comprimento do rastro: soma das distâncias entre pontos seguidos do A0.
fn comprimento(pontos: &[Ponto]) -> f64 {
    pontos.windows(2).map(|w| dist(w[0].a0, w[1].a0)).sum()
}

/// Beam com os padrões do banco quando a prop falta. Attachment0 e Attachment1 vêm do texto cru.
fn feixe(e: &Effect, o: &Object) -> Feixe {
    let pal = &e.palettes;
    let p = |nome: &str, padrao: &str| ler_prop(o, nome, padrao, pal);
    Feixe {
        nome: o.name.clone(),
        att0: att_prop(o, "Attachment0"),
        att1: att_prop(o, "Attachment1"),
        ativo: matches!(p("Enabled", "true"), Value::Bool(true)),
        segmentos: num(p("Segments", "10")).max(1.0) as usize,
        curva: [num(p("CurveSize0", "0")), num(p("CurveSize1", "0"))],
        largura: [num(p("Width0", "1")), num(p("Width1", "1"))],
        cor: seq_cor(p("Color", "#FFFFFF")),
        transp: seq_num(p("Transparency", "[0:0, 1:0]")),
        emissao_luz: num(p("LightEmission", "0")),
        brilho: num(p("Brightness", "1")),
        textura: textura(e, o),
        modo: texto(p("TextureMode", "Wrap")),
        comprimento_textura: num(p("TextureLength", "1")),
        vel_textura: num(p("TextureSpeed", "0")),
    }
}

/// Trail com os padrões do banco (Lifetime 2 e MinLength 0.1 são os da prévia).
fn rastro(e: &Effect, o: &Object) -> Rastro {
    let pal = &e.palettes;
    let p = |nome: &str, padrao: &str| ler_prop(o, nome, padrao, pal);
    Rastro {
        nome: o.name.clone(),
        att0: att_prop(o, "Attachment0"),
        att1: att_prop(o, "Attachment1"),
        cor: seq_cor(p("Color", "#FFFFFF")),
        transp: seq_num(p("Transparency", "[0:0, 1:0]")),
        escala_largura: seq_num(p("WidthScale", "[0:1, 1:1]")),
        vida: num(p("Lifetime", "2")),
        min_comp: num(p("MinLength", "0.1")),
        max_comp: num(p("MaxLength", "0")),
        pontos: Vec::new(),
        ultimo: ([0.0; 3], [0.0; 3]),
    }
}

/// Part com os padrões do banco (Roblox 741): Size (4, 1.2, 2), Color #A3A2A5, Transparency 0, Material Plastic.
/// O SpecialMesh filho decide a forma: Sphere é esfera; o resto (Brick, Cylinder, FileMesh, ...) vira caixa (🟡).
fn parte(e: &Effect, o: &Object) -> Parte {
    let pal = &e.palettes;
    let p = |nome: &str, padrao: &str| ler_prop(o, nome, padrao, pal);
    let forma = match tipo_malha(e, o).as_deref() {
        Some("Sphere") => Forma::Esfera,
        _ => Forma::Caixa,
    };
    let escala = malha_da(e, o).map_or([1.0; 3], |m| v3(ler_prop(m, "Scale", "(1, 1, 1)", pal)));
    Parte {
        nome: o.name.clone(),
        pos: pos_attachment(o),
        tamanho: v3(p("Size", "(4, 1.2, 2)")),
        transp: num(p("Transparency", "0")),
        cor: cor(p("Color", "#A3A2A5")),
        neon: texto(p("Material", "Plastic")) == "Neon",
        forma,
        escala,
    }
}

/// SpecialMesh filho direto da Part, se houver.
fn malha_da<'a>(e: &'a Effect, parte: &Object) -> Option<&'a Object> {
    e.objects.iter().find(|m| m.class_name == "SpecialMesh" && m.parent == Parent::Object(parte.name.clone()))
}

/// MeshType do SpecialMesh filho da Part, lido com paleta (padrão Head). None se a Part não tem SpecialMesh.
/// Fonte única para a forma na prévia e para o aviso de FileMesh.
pub fn tipo_malha(e: &Effect, parte: &Object) -> Option<String> {
    malha_da(e, parte).map(|m| texto(ler_prop(m, "MeshType", "Head", &e.palettes)))
}

/// Highlight com os padrões do banco: FillColor vermelho, FillTransparency 0.5, OutlineColor branco, OutlineTransparency 0.
fn destaque(e: &Effect, o: &Object) -> Destaque {
    let pal = &e.palettes;
    let p = |nome: &str, padrao: &str| ler_prop(o, nome, padrao, pal);
    Destaque {
        nome: o.name.clone(),
        ativo: matches!(p("Enabled", "true"), Value::Bool(true)),
        cor_fundo: cor(p("FillColor", "#FF0000")),
        transp_fundo: num(p("FillTransparency", "0.5")),
        cor_contorno: cor(p("OutlineColor", "#FFFFFF")),
        transp_contorno: num(p("OutlineTransparency", "0")),
    }
}

/// ColorCorrectionEffect com os padrões do banco: Brightness, Contrast e Saturation 0, TintColor branco.
fn cor_tela(e: &Effect, o: &Object) -> CorTela {
    let pal = &e.palettes;
    let p = |nome: &str, padrao: &str| ler_prop(o, nome, padrao, pal);
    CorTela {
        nome: o.name.clone(),
        ativo: matches!(p("Enabled", "true"), Value::Bool(true)),
        brilho: num(p("Brightness", "0")),
        contraste: num(p("Contrast", "0")),
        saturacao: num(p("Saturation", "0")),
        tom: cor(p("TintColor", "#FFFFFF")),
    }
}

/// BloomEffect com os padrões do banco: Intensity 0.4, Size 24, Threshold 0.95.
fn bloom_tela(e: &Effect, o: &Object) -> BloomTela {
    let pal = &e.palettes;
    let p = |nome: &str, padrao: &str| ler_prop(o, nome, padrao, pal);
    BloomTela {
        nome: o.name.clone(),
        ativo: matches!(p("Enabled", "true"), Value::Bool(true)),
        limiar: num(p("Threshold", "0.95")),
        tamanho: num(p("Size", "24")),
        intensidade: num(p("Intensity", "0.4")),
    }
}

/// Nome do Attachment ligado por `prop` (Attachment0 ou Attachment1).
fn att_prop(o: &Object, prop: &str) -> String {
    o.props.iter().find(|p| p.name == prop).map_or(String::new(), |p| p.value.trim().to_string())
}

/// Âncoras da cena de prévia (genérica, não é medida do Roblox).
fn ancora(nome: &str) -> [f64; 3] {
    match nome {
        "hand" | "weapon.base" => [1.5, 0.0, -1.0],
        "weapon.tip" => [1.5, 0.0, -5.0],
        "target" => [0.0, 0.0, -10.0],
        _ => [0.0; 3], // root e world
    }
}

/// Monta o emissor e seus ajustes, com os padrões do banco quando a prop falta.
/// Squash (padrão `[0:0, 1:0]` do banco, sem deformação) é lido como sequência, como Size.
fn fonte(e: &Effect, o: &Object, pos: [f64; 3]) -> Fonte {
    let pal = &e.palettes;
    let p = |nome: &str, padrao: &str| ler_prop(o, nome, padrao, pal);
    let direcao = match texto(p("EmissionDirection", "Top")).as_str() {
        "Bottom" => [0.0, -1.0, 0.0],
        "Front" => [0.0, 0.0, -1.0],
        "Back" => [0.0, 0.0, 1.0],
        "Right" => [1.0, 0.0, 0.0],
        "Left" => [-1.0, 0.0, 0.0],
        _ => [0.0, 1.0, 0.0], // Top
    };
    let spread = v2(p("SpreadAngle", "(0, 0)"));
    // Attachment pai com rot gira a emissão. Sem pai Attachment, a identidade.
    let giro_pai = match &o.parent {
        Parent::Object(att) => e.objects.iter().find(|x| x.name == *att).map_or(giro([0.0; 3]), giro_attachment),
        Parent::Anchor { .. } => giro([0.0; 3]),
    };
    Fonte {
        em: Emissor {
            nome: o.name.clone(),
            pos,
            giro: giro_pai,
            tamanho: seq_num(p("Size", "[0:1, 1:1]")),
            transp: seq_num(p("Transparency", "[0:0, 1:0]")),
            squash: seq_num(p("Squash", "[0:0, 1:0]")),
            cor: seq_cor(p("Color", "#FFFFFF")),
            emissao_luz: num(p("LightEmission", "0")),
            brilho: num(p("Brightness", "1")),
            orientacao: texto(p("Orientation", "FacingCamera")),
            textura: textura(e, o),
            grade: grade(&texto(p("FlipbookLayout", "None"))),
            modo_flip: texto(p("FlipbookMode", "Loop")),
            fps_flip: faixa(p("FlipbookFramerate", "1..1")),
            zoffset: num(p("ZOffset", "0")),
        },
        aj: Ajustes {
            rate: num(p("Rate", "20")),
            ativo: matches!(p("Enabled", "true"), Value::Bool(true)), // padrão do banco 0.741: true
            vida: faixa(p("Lifetime", "5..10")),
            velocidade: faixa(p("Speed", "5..5")),
            direcao,
            spread: [spread[0], spread[1]],
            drag: num(p("Drag", "0")),
            aceleracao: v3(p("Acceleration", "(0, 0, 0)")),
            rot: faixa(p("Rotation", "0..0")),
            rotvel: faixa(p("RotSpeed", "0..0")),
            escala_tempo: num(p("TimeScale", "1")),
        },
        acumulo: 0.0,
    }
}

/// Texto da prop, ou o padrão, lido como o tipo do banco (com paleta).
fn ler_prop(o: &Object, nome: &str, padrao: &str, pal: &[Palette]) -> Value {
    let txt = o.props.iter().find(|p| p.name == nome).map_or(padrao, |p| p.value.as_str());
    let tipo = schema::prop(&o.class_name, nome).expect("prop checada pelo check").ty;
    lerv(&tipo, txt, pal)
}

fn lerv(tipo: &Type, txt: &str, pal: &[Palette]) -> Value {
    value::parse(tipo, &com_paleta(txt, pal)).expect("valor checado pelo check")
}

/// Troca `paleta.n` pela cor. Mesma regra de `resolver_paletas` do check.rs (privada lá).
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

fn troca(p: &str, pal: &[Palette]) -> String {
    let cor = p.split_once('.').and_then(|(nome, n)| {
        let paleta = pal.iter().find(|x| x.name == nome)?;
        let i = n.parse::<usize>().ok()?.checked_sub(1)?;
        paleta.colors.get(i)
    });
    cor.cloned().unwrap_or_else(|| p.to_string())
}

/// Textura: nome declarado (`texture x = ...`) ou texto entre aspas / rbxassetid.
fn textura(e: &Effect, o: &Object) -> Option<String> {
    let txt = o.props.iter().find(|p| p.name == "Texture")?.value.trim();
    if let Some(t) = e.textures.iter().find(|t| t.name == txt) {
        return Some(t.path.clone());
    }
    match value::parse(&Type::Content, txt) {
        Ok(Value::Text(s)) => Some(s),
        _ => None,
    }
}

/// 🟡 `GridAxB` vira (A, B); os outros layouts (None, ...) contam como 1x1.
fn grade(layout: &str) -> (u32, u32) {
    layout
        .strip_prefix("Grid")
        .and_then(|r| r.split_once('x'))
        .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)))
        .unwrap_or((1, 1))
}

fn num(v: Value) -> f64 {
    match v {
        Value::Num(n) => n,
        _ => unreachable!("tipo checado pelo esquema"),
    }
}

fn faixa(v: Value) -> (f64, f64) {
    match v {
        Value::Range(a, b) => (a, b),
        _ => unreachable!("tipo checado pelo esquema"),
    }
}

fn v2(v: Value) -> [f64; 2] {
    match v {
        Value::V2(p) => p,
        _ => unreachable!("tipo checado pelo esquema"),
    }
}

fn v3(v: Value) -> [f64; 3] {
    match v {
        Value::V3(p) => p,
        _ => unreachable!("tipo checado pelo esquema"),
    }
}

fn seq_num(v: Value) -> Vec<[f64; 3]> {
    match v {
        Value::SeqNum(p) => p,
        _ => unreachable!("tipo checado pelo esquema"),
    }
}

fn seq_cor(v: Value) -> Vec<(f64, [u8; 3])> {
    match v {
        Value::SeqColor(p) => p,
        _ => unreachable!("tipo checado pelo esquema"),
    }
}

fn cor(v: Value) -> [u8; 3] {
    match v {
        Value::Color(c) => c,
        _ => unreachable!("tipo checado pelo esquema"),
    }
}

fn texto(v: Value) -> String {
    match v {
        Value::Enum(s) | Value::Text(s) => s,
        _ => unreachable!("tipo checado pelo esquema"),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::format;

    const SLASH: &str = include_str!("../examples/slash.glint");

    fn slash() -> Sim {
        Sim::nova(&format::parse(SLASH).expect("slash.glint lê"))
    }

    #[test]
    fn por_golpe_vem_do_formato() {
        assert!(slash().por_golpe);
    }

    fn ate(s: &mut Sim, t: f64) {
        while s.agora() < t {
            s.passo(1.0 / 60.0);
        }
    }

    #[test]
    fn contagem_de_vivas_no_tempo() {
        let mut s = slash();
        ate(&mut s, 0.1);
        let conta = |n: &str| s.vivas().iter().filter(|p| p.emissor == n).count();
        assert_eq!((conta("core"), conta("shadow"), conta("wind"), conta("sparks")), (1, 1, 4, 30));
        ate(&mut s, 1.0);
        assert!(s.vivas().is_empty());
    }

    #[test]
    fn core_quase_parado() {
        let mut s = slash();
        ate(&mut s, 0.1);
        let c = s.emissor("core").pos;
        let p = s.vivas().iter().find(|p| p.emissor == "core").expect("core viva");
        let d: f64 = (0..3).map(|i| (p.pos[i] - c[i]).powi(2)).sum::<f64>().sqrt();
        assert!(d < 0.01, "core andou {d}");
    }

    #[test]
    fn drag_deixa_faiscas_mais_perto_da_origem() {
        let com = soma_faiscas(SLASH);
        let sem = soma_faiscas(&SLASH.replace("Drag = 4.5", "Drag = 0"));
        assert!(com < sem, "com drag {com}, sem {sem}");
    }

    fn soma_faiscas(fonte: &str) -> f64 {
        let mut s = Sim::nova(&format::parse(fonte).expect("lê"));
        ate(&mut s, 0.3);
        s.vivas()
            .iter()
            .filter(|p| p.emissor == "sparks")
            .map(|p| p.pos.iter().map(|x| x * x).sum::<f64>().sqrt())
            .sum()
    }

    /// Avança até `t` exato: passos de 1/60 e o último com o resto, sem passar de `t`.
    fn ate_exato(s: &mut Sim, t: f64) {
        while s.agora() + 1e-9 < t {
            s.passo((t - s.agora()).min(1.0 / 60.0));
        }
    }

    #[test]
    fn flash_sobe_e_desce() {
        let mut s = slash();
        ate_exato(&mut s, 0.04);
        assert!((s.luzes()[0].2 - 5.0).abs() < 0.1, "brilho {}", s.luzes()[0].2);
        ate_exato(&mut s, 0.25);
        assert!(s.luzes()[0].2.abs() < 1e-9, "brilho {}", s.luzes()[0].2);
    }

    const BASE: &str = "effect t\nAttachment a on root\nPointLight f in a { Brightness = 1 }\nlayer c: ParticleEmitter in a { Rate = 20 }\n";

    #[test]
    fn set_muda_brilho_e_cor_no_tempo_certo() {
        let fonte = format!("{BASE}timeline {{\n0.10 set f.Brightness = 3\n0.20 set f.Color = #FF0000\n}}\n");
        let mut s = Sim::nova(&format::parse(&fonte).expect("lê"));
        ate_exato(&mut s, 0.09);
        assert_eq!(s.luzes()[0].2, 1.0);
        ate_exato(&mut s, 0.11);
        assert_eq!(s.luzes()[0].2, 3.0);
        ate_exato(&mut s, 0.21);
        assert_eq!(s.luzes()[0].1, [1.0, 0.0, 0.0]);
    }

    #[test]
    fn set_enabled_e_rate_cortam_emissao() {
        let vivas_em_meio_segundo = |linha: &str| {
            let fonte = format!("{BASE}timeline {{\n{linha}\n}}\n");
            let mut s = Sim::nova(&format::parse(&fonte).expect("lê"));
            ate_exato(&mut s, 0.5);
            s.vivas().len()
        };
        let livre = vivas_em_meio_segundo("0.10 set c.Enabled = true");
        assert!(vivas_em_meio_segundo("0.10 set c.Enabled = false") < livre);
        assert!(vivas_em_meio_segundo("0.10 set c.Rate = 0") < livre);
    }

    #[test]
    fn avaliar_seq_interpola_com_envelope_zero() {
        let seq = [[0.0, 6.0, 0.0], [0.3, 8.0, 0.0], [1.0, 8.5, 0.0]];
        assert!((avaliar_seq(&seq, &[0.0, 0.0, 0.0], 0.15) - 7.0).abs() < 1e-9);
    }

    #[test]
    fn lifetime_sorteado_cai_no_intervalo() {
        let fonte = "effect t\nAttachment a on root\nlayer c: ParticleEmitter in a { Rate = 0, Lifetime = 0.25..0.3 }\ntimeline {\n0.00 emit c 50\n}\n";
        let s = Sim::nova(&format::parse(fonte).expect("lê"));
        assert_eq!(s.vivas().len(), 50);
        assert!(s.vivas().iter().all(|p| (0.25..=0.3).contains(&p.vida)));
        assert!(s.vivas().iter().any(|p| p.vida != s.vivas()[0].vida));
    }

    /// Velocidades unitárias de 500 partículas emitidas com `SpreadAngle = spread`, direção Top.
    fn sorteios(spread: &str) -> Vec<[f64; 3]> {
        let fonte = format!("effect t\nAttachment a on root\nlayer c: ParticleEmitter in a {{ Rate = 0, EmissionDirection = Top, SpreadAngle = {spread}, Speed = 10..10 }}\ntimeline {{\n0.00 emit c 500\n}}\n");
        let s = Sim::nova(&format::parse(&fonte).expect("lê"));
        assert_eq!(s.vivas().len(), 500);
        s.vivas().iter().map(|p| p.vel.map(|x| x / 10.0)).collect()
    }

    #[test]
    fn spread_e_mais_ou_menos_valor_nos_eixos_do_mundo() {
        // Top com (30, 0): X gira em torno de X, então x fica 0 e o ângulo com +Y chega a 30°.
        let v = sorteios("(30, 0)");
        assert!(v.iter().all(|p| p[0].abs() < 1e-9));
        let angulos: Vec<f64> = v.iter().map(|p| p[1].clamp(-1.0, 1.0).acos().to_degrees()).collect();
        assert!(angulos.iter().all(|a| *a <= 30.0 + 1e-6), "passa de 30°");
        assert!(angulos.iter().any(|a| *a > 25.0), "não chega perto de 30°");
        // Com (0, 30): Y gira em torno de Z (d × X), então z fica 0.
        let v = sorteios("(0, 30)");
        assert!(v.iter().all(|p| p[2].abs() < 1e-9));
    }

    #[test]
    fn emissao_gira_com_o_attachment() {
        // Rz de +90° leva +Y a -X, e o eixo X do Attachment a +Y.
        let fonte = "effect t
Attachment a on root at (0, 0, 0) rot (0, 0, 90)
layer c: ParticleEmitter in a { Rate = 0, EmissionDirection = Top, SpreadAngle = (0, 0), Speed = 10..10 }
timeline {
0.00 emit c 5
}
";
        let s = Sim::nova(&format::parse(fonte).expect("lê"));
        assert_eq!(s.vivas().len(), 5);
        for p in s.vivas() {
            let v = p.vel.map(|x| x / 10.0);
            assert!((v[0] + 1.0).abs() < 1e-6 && v[1].abs() < 1e-6 && v[2].abs() < 1e-6, "{v:?}");
        }
        let x = s.eixo_x("a");
        assert!(x[0].abs() < 1e-6 && (x[1] - 1.0).abs() < 1e-6 && x[2].abs() < 1e-6, "{x:?}");
        assert_eq!(s.eixo_x("inexistente"), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn mesma_semente_mesma_simulacao() {
        let (mut a, mut b) = (slash(), slash());
        ate(&mut a, 0.2);
        ate(&mut b, 0.2);
        assert_eq!(a.vivas().len(), b.vivas().len());
        for (p, q) in a.vivas().iter().zip(b.vivas()) {
            assert_eq!(p.pos, q.pos);
            assert_eq!(p.vida, q.vida);
        }
    }

    const ATT: &str = "effect t\nAttachment a on root\nAttachment b on root at (0, 0, -5)\n";

    #[test]
    fn set_position_move_attachment() {
        let fonte = format!("{ATT}timeline {{\n0.00 set a.Position = (1, 2, 3)\n}}\n");
        let s = Sim::nova(&format::parse(&fonte).expect("lê"));
        assert_eq!(s.posicao("a"), [1.0, 2.0, 3.0]);
        assert_eq!(s.posicao("b"), [0.0, 0.0, -5.0]);
    }

    #[test]
    fn tween_position_move_attachment() {
        let fonte = format!("{ATT}timeline {{\n0.10 tween a.Position (0, 0, 0) -> (2, 0, 0) 0.2\n}}\n");
        let mut s = Sim::nova(&format::parse(&fonte).expect("lê"));
        ate_exato(&mut s, 0.05);
        assert_eq!(s.posicao("a")[0], 0.0);
        ate_exato(&mut s, 0.2);
        let x = s.posicao("a")[0];
        assert!(x > 0.0 && x < 2.0, "x {x}");
        ate_exato(&mut s, 0.5);
        assert!((s.posicao("a")[0] - 2.0).abs() < 1e-9);
    }

    const TRAIL_MOVIDO: &str = "\ntimeline {\n0.10 tween a.Position (0, 0, 0) -> (2, 0, 0) 0.2\n}\n";

    #[test]
    fn trail_cria_pontos_e_expira_depois_do_lifetime() {
        let fonte = format!("{ATT}Trail r in a {{ Attachment0 = a, Attachment1 = b, Lifetime = 0.5 }}{TRAIL_MOVIDO}");
        let mut s = Sim::nova(&format::parse(&fonte).expect("lê"));
        ate_exato(&mut s, 0.25);
        let pontos = &s.rastros()[0].pontos;
        assert!(pontos.len() > 1, "pontos {}", pontos.len());
        assert!(pontos.iter().all(|p| p.idade < 0.5));
        ate_exato(&mut s, 0.9);
        assert!(s.rastros()[0].pontos.is_empty());
    }

    #[test]
    fn trail_min_length_nao_grava_movimento_pequeno() {
        let fonte = format!("{ATT}Trail r in a {{ Attachment0 = a, Attachment1 = b, MinLength = 100 }}{TRAIL_MOVIDO}");
        let mut s = Sim::nova(&format::parse(&fonte).expect("lê"));
        ate_exato(&mut s, 0.3);
        assert_eq!(s.rastros()[0].pontos.len(), 1);
    }

    #[test]
    fn trilha_move_attachment_e_trail_reage() {
        let fonte = format!("{ATT}Trail r in a {{ Attachment0 = a, Attachment1 = b, Lifetime = 0.5 }}\n");
        let trilha = [Posicao { t: 0.1, att: "a".into(), pos: [2.0, 0.0, 0.0] }];
        let mut s = Sim::nova_com(&format::parse(&fonte).expect("lê"), Some(&trilha));
        ate_exato(&mut s, 0.05);
        assert_eq!(s.posicao("a"), [0.0; 3]);
        ate_exato(&mut s, 0.2);
        assert_eq!(s.posicao("a"), [2.0, 0.0, 0.0]);
        assert!(s.rastros()[0].pontos.len() > 1, "pontos {}", s.rastros()[0].pontos.len());
        ate_exato(&mut s, 0.9);
        assert!(s.rastros()[0].pontos.is_empty());
    }

    #[test]
    fn tween_size_e_transparency_de_part() {
        let fonte = "effect t\nAttachment a on root\nPart p on root { Size = (2, 2, 2), Transparency = 0 }\ntimeline {\n0.10 tween p.Size (2, 2, 2) -> (4, 4, 4) 0.2\n0.10 tween p.Transparency 0 -> 0.5 0.2\n}\n";
        let mut s = Sim::nova(&format::parse(fonte).expect("lê"));
        ate_exato(&mut s, 0.2);
        let meio = &s.partes()[0];
        assert!(meio.tamanho[0] > 2.0 && meio.tamanho[0] < 4.0 && meio.transp > 0.0 && meio.transp < 0.5);
        ate_exato(&mut s, 0.5);
        let fim = &s.partes()[0];
        assert!(fim.tamanho.iter().all(|x| (x - 4.0).abs() < 1e-9), "tamanho {:?}", fim.tamanho);
        assert!((fim.transp - 0.5).abs() < 1e-9, "transp {}", fim.transp);
    }

    #[test]
    fn trail_max_length_corta_os_mais_velhos() {
        let fonte = format!("{ATT}Trail r in a {{ Attachment0 = a, Attachment1 = b, MaxLength = 0.5 }}{TRAIL_MOVIDO}");
        let mut s = Sim::nova(&format::parse(&fonte).expect("lê"));
        ate_exato(&mut s, 0.3);
        let pontos = &s.rastros()[0].pontos;
        assert!(comprimento(pontos) <= 0.5 + 1e-9, "comprimento {}", comprimento(pontos));
        assert!(pontos.len() >= 2);
    }

    const BLOOM: &str = "effect t\nBloomEffect b on camera { Size = 24 }\n";

    #[test]
    fn set_size_de_bloom_muda_raio() {
        let fonte = format!("{BLOOM}timeline {{\n0.00 set b.Size = 10\n}}\n");
        let s = Sim::nova(&format::parse(&fonte).expect("lê"));
        assert_eq!(s.blooms()[0].tamanho, 10.0);
    }

    #[test]
    fn trilha_de_ancora_move_attachment_e_part_por_interpolacao() {
        let mut e = format::parse("effect t\nAttachment a on hand at (0, 0, -1)\nPart p on hand\n").expect("lê");
        let movs = crate::track::parse("t,anchor,x,y,z\n0.1,hand,0,0,0\n0.3,hand,2,0,0\n").expect("trilha lê");
        com_trilha(&mut e, &movs);
        let mut s = Sim::nova(&e);
        // Antes da primeira linha: primeira posição (mais o offset do filho).
        ate_exato(&mut s, 0.05);
        assert_eq!(s.posicao("a"), [0.0, 0.0, -1.0]);
        // No meio do trecho: interpolação linear.
        ate_exato(&mut s, 0.2);
        assert!((s.posicao("a")[0] - 1.0).abs() < 1e-6, "a {:?}", s.posicao("a"));
        assert!((s.posicao("a")[2] + 1.0).abs() < 1e-6, "a {:?}", s.posicao("a"));
        assert!((s.partes()[0].pos[0] - 1.0).abs() < 1e-6, "p {:?}", s.partes()[0].pos);
        // Depois da última linha: fica nela.
        ate_exato(&mut s, 0.5);
        assert!((s.posicao("a")[0] - 2.0).abs() < 1e-6, "a {:?}", s.posicao("a"));
        assert!((s.partes()[0].pos[0] - 2.0).abs() < 1e-6, "p {:?}", s.partes()[0].pos);
    }

    #[test]
    fn tween_size_de_bloom_chega_ao_fim() {
        let fonte = format!("{BLOOM}timeline {{\n0.10 tween b.Size 24 -> 40 0.5\n}}\n");
        let mut s = Sim::nova(&format::parse(&fonte).expect("lê"));
        ate_exato(&mut s, 0.2);
        let meio = s.blooms()[0].tamanho;
        assert!(meio > 24.0 && meio < 40.0, "meio {meio}");
        ate_exato(&mut s, 0.7);
        assert!((s.blooms()[0].tamanho - 40.0).abs() < 1e-9, "fim {}", s.blooms()[0].tamanho);
    }
}

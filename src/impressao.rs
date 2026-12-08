//! Unicidade e avisos de custo (PLANO §4 e §5, camada 3: avisos, nunca bloqueiam).
//!
//! Cada efeito e cada folha de textura deixa uma impressão: silhueta (grade 32x18 binária),
//! paleta (até 4 cores) e movimento (curva de cobertura em 16 pontos). O acervo fica em
//! `.glint/impressoes.json`, escrito e lido à mão, sem crate.
//! Os limites de custo são do perfil padrão (gosto e custo), ajustáveis depois.

use std::path::Path;

use crate::formato::Efeito;
use crate::imagem::Imagem;
use crate::previa::Saida;
use crate::validar;

pub const ARQUIVO: &str = ".glint/impressoes.json";
const COLUNAS_GRADE: usize = 32;
const LINHAS_GRADE: usize = 18;
/// Fração mínima de uma célula da grade que precisa estar coberta para ela contar.
/// 🟡 Número escolhido por mim, sem fonte no PLANO nem medição: é um palpite, ajustável depois.
const MINIMO_CELULA: f64 = 0.1;
const CORES: usize = 4;
const ITERACOES: usize = 6;
const PONTOS_CURVA: usize = 16;
/// Acima disso, aviso de unicidade.
const LIMITE_UNICIDADE: f64 = 0.9;
// Limites de custo do perfil padrão.
const MAX_VIVAS: usize = 500;
const MAX_LUZES: usize = 4;
const MAX_HIGHLIGHT: usize = 30;
const PREFIXO_TEXTURA: &str = "textura:";

/// Impressão de um efeito (com paleta e curva) ou de uma folha de textura (com `forma`).
#[derive(Debug, Clone, PartialEq)]
pub struct Entrada {
    pub silhueta: String,
    pub paleta: Vec<[u8; 3]>,
    pub mov: Vec<f64>,
    /// Mudança de forma da folha (só textura).
    pub forma: Option<f64>,
    /// Caminho do arquivo `.glint` de origem da textura (só textura). Duas folhas do mesmo
    /// arquivo são reuso, não cópia.
    pub origem: Option<String>,
}

/// Impressão do efeito, a partir do quadro de pico da prévia.
pub fn do_efeito(s: &Saida) -> Entrada {
    let (w, h, paleta) = match s.quadros.get(s.pico) {
        Some(q) => (q.w as usize, q.h as usize, paleta(q, &s.mascara_pico)),
        None => (0, 0, Vec::new()),
    };
    let cobertura: Vec<f64> = s.mascara_pico.iter().map(|&m| f64::from(u8::from(m))).collect();
    Entrada { silhueta: grade(&cobertura, w, h), paleta, mov: curva(&s.cobertura), forma: None, origem: None }
}

/// Impressão de uma folha de textura de `origem`: silhueta média dos quadros e mudança de forma.
pub fn da_textura(img: &Imagem, colunas: u32, linhas: u32, origem: &str) -> Entrada {
    let (c, l) = (colunas as usize, linhas as usize);
    let (fw, fh) = (img.w as usize / c, img.h as usize / l);
    let mut media = vec![0.0; fw * fh];
    for k in 0..c * l {
        let (x0, y0) = ((k % c) * fw, (k / c) * fh);
        for y in 0..fh {
            for x in 0..fw {
                if img.alfa((x0 + x) as u32, (y0 + y) as u32) >= 128 {
                    media[y * fw + x] += 1.0 / (c * l) as f64;
                }
            }
        }
    }
    Entrada {
        silhueta: grade(&media, fw, fh),
        paleta: Vec::new(),
        mov: Vec::new(),
        forma: Some(arredonda(validar::mudanca_forma(img, colunas, linhas))),
        origem: Some(origem.to_string()),
    }
}

/// Chave do acervo de uma folha de textura (`nome.out`).
pub fn chave_textura(nome: &str) -> String {
    format!("{PREFIXO_TEXTURA}{nome}")
}

/// Semelhança de 0 a 1. None se uma impressão é de efeito e a outra de textura.
pub fn semelhanca(a: &Entrada, b: &Entrada) -> Option<f64> {
    match (a.forma, b.forma) {
        // Textura: 🟡 metade silhueta, metade mudança de forma (sem peso definido na especificação).
        (Some(fa), Some(fb)) => Some(0.5 * iou(&a.silhueta, &b.silhueta) + 0.5 * (1.0 - (fa - fb).abs())),
        // Efeito: 0.5 silhueta + 0.25 paleta + 0.25 movimento.
        (None, None) => Some(
            0.5 * iou(&a.silhueta, &b.silhueta)
                + 0.25 * (1.0 - dist_paletas(&a.paleta, &b.paleta))
                + 0.25 * (1.0 - dist_curvas(&a.mov, &b.mov)),
        ),
        _ => None,
    }
}

/// Avisos de unicidade de `nova` contra as entradas do acervo com outra chave.
/// Textura do mesmo arquivo de origem (ex.: `exemplos/tex/brilho_estrela.glint` usado por dois
/// efeitos) é reuso, não cópia: não avisa. O conteúdo não entra nessa decisão; textura idêntica
/// de arquivo diferente avisa como qualquer outra acima de 0.9.
pub fn unicidade(chave: &str, nova: &Entrada, acervo: &[(String, Entrada)]) -> Vec<String> {
    acervo
        .iter()
        .filter(|(k, _)| k.as_str() != chave)
        .filter_map(|(k, antiga)| {
            if nova.origem.is_some() && nova.origem == antiga.origem {
                return None;
            }
            let s = semelhanca(nova, antiga)?;
            (s > LIMITE_UNICIDADE).then(|| {
                format!("AVISO unicidade: parece {:.0}% com \"{}\" do mesmo projeto", s * 100.0, sem_prefixo(k))
            })
        })
        .collect()
}

/// Compara as impressões novas com o acervo, grava o acervo e devolve os avisos de unicidade.
pub fn registrar(
    caminho: &Path,
    nome: &str,
    efeito: Entrada,
    texturas: Vec<(String, Entrada)>,
) -> Result<Vec<String>, String> {
    let mut acervo = ler_acervo(caminho)?;
    let novas: Vec<(String, Entrada)> = texturas.into_iter().chain([(nome.to_string(), efeito)]).collect();
    // Tudo contra o acervo de antes: as folhas de um mesmo efeito não se acusam entre si.
    let avisos = novas.iter().flat_map(|(k, e)| unicidade(k, e, &acervo)).collect();
    for (k, e) in novas {
        guardar(&mut acervo, k, e);
    }
    gravar_acervo(caminho, &acervo)?;
    Ok(avisos)
}

/// Avisos de custo do perfil padrão: pico de partículas vivas, PointLight e Highlight.
pub fn custo(e: &Efeito, pico_vivas: usize) -> Vec<String> {
    let conta = |classe: &str| e.objetos.iter().filter(|o| o.classe == classe).count();
    let mut avisos = Vec::new();
    if pico_vivas > MAX_VIVAS {
        avisos.push(format!("AVISO custo: pico de {pico_vivas} partículas vivas (limite {MAX_VIVAS})"));
    }
    let luzes = conta("PointLight");
    if luzes > MAX_LUZES {
        avisos.push(format!("AVISO custo: {luzes} PointLight (limite {MAX_LUZES})"));
    }
    let destaques = conta("Highlight");
    if destaques > MAX_HIGHLIGHT {
        avisos.push(format!("AVISO custo: {destaques} Highlight (limite {MAX_HIGHLIGHT})"));
    }
    avisos
}

/// Reduz uma cobertura por pixel (w x h, linha a linha) à grade 32x18 em '0'/'1'.
/// Uma célula conta se pelo menos `MINIMO_CELULA` dela está coberta.
fn grade(cobertura: &[f64], w: usize, h: usize) -> String {
    let mut s = String::with_capacity(COLUNAS_GRADE * LINHAS_GRADE);
    for gy in 0..LINHAS_GRADE {
        for gx in 0..COLUNAS_GRADE {
            let (x0, x1) = (gx * w / COLUNAS_GRADE, (gx + 1) * w / COLUNAS_GRADE);
            let (y0, y1) = (gy * h / LINHAS_GRADE, (gy + 1) * h / LINHAS_GRADE);
            let celula = (y0..y1).flat_map(|y| (x0..x1).map(move |x| cobertura[y * w + x]));
            let (soma, total) = celula.fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
            s.push(if total > 0 && soma >= MINIMO_CELULA * total as f64 { '1' } else { '0' });
        }
    }
    s
}

/// Até 4 cores médias dos pixels alterados.
fn paleta(q: &Imagem, mascara: &[bool]) -> Vec<[u8; 3]> {
    let pontos: Vec<[f64; 3]> = mascara
        .iter()
        .enumerate()
        .filter(|(_, m)| **m)
        .map(|(i, _)| [0, 1, 2].map(|c| f64::from(q.rgba[i * 4 + c])))
        .collect();
    kmedias(&pontos, CORES, ITERACOES)
}

/// K-médias simples, com centros iniciais espalhados pela lista (sem sorteio, então é determinística).
/// Devolve só os centros que ficaram com algum ponto.
fn kmedias(pontos: &[[f64; 3]], k: usize, iteracoes: usize) -> Vec<[u8; 3]> {
    if pontos.is_empty() {
        return Vec::new();
    }
    let k = k.min(pontos.len());
    let mut centros: Vec<[f64; 3]> =
        (0..k).map(|c| pontos[c * (pontos.len() - 1) / (k - 1).max(1)]).collect();
    for _ in 0..iteracoes {
        let mut soma = vec![([0.0; 3], 0usize); k];
        for p in pontos {
            let j = mais_perto(p, &centros);
            for c in 0..3 {
                soma[j].0[c] += p[c];
            }
            soma[j].1 += 1;
        }
        for (centro, (s, n)) in centros.iter_mut().zip(&soma) {
            if *n > 0 {
                *centro = s.map(|v| v / *n as f64);
            }
        }
    }
    let mut n = vec![0usize; k];
    for p in pontos {
        n[mais_perto(p, &centros)] += 1;
    }
    centros.iter().zip(&n).filter(|(_, n)| **n > 0).map(|(c, _)| c.map(|v| v.round() as u8)).collect()
}

fn mais_perto(p: &[f64; 3], centros: &[[f64; 3]]) -> usize {
    centros
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| dist(*p, **a).total_cmp(&dist(*p, **b)))
        .map_or(0, |(j, _)| j)
}

/// Curva de cobertura reamostrada para 16 pontos (interpolação linear) e normalizada pelo máximo.
fn curva(cobertura: &[f64]) -> Vec<f64> {
    let n = cobertura.len();
    if n == 0 {
        return vec![0.0; PONTOS_CURVA];
    }
    let pontos: Vec<f64> = (0..PONTOS_CURVA)
        .map(|k| {
            let pos = k as f64 * (n - 1) as f64 / (PONTOS_CURVA - 1) as f64;
            let i = pos.floor() as usize;
            let j = (i + 1).min(n - 1);
            let f = pos - i as f64;
            cobertura[i] * (1.0 - f) + cobertura[j] * f
        })
        .collect();
    let max = pontos.iter().copied().fold(0.0, f64::max);
    pontos.iter().map(|v| arredonda(if max > 0.0 { v / max } else { *v })).collect()
}

/// Interseção sobre união das duas silhuetas. Sem nenhuma célula marcada, 0.
fn iou(a: &str, b: &str) -> f64 {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let inter = a.iter().zip(b).filter(|(x, y)| **x == b'1' && **y == b'1').count();
    let uniao = a.iter().zip(b).filter(|(x, y)| **x == b'1' || **y == b'1').count();
    if uniao == 0 { 0.0 } else { inter as f64 / uniao as f64 }
}

/// 🟡 Distância média entre paletas, de 0 a 1. Cada cor é pareada com a mais próxima da outra
/// paleta, nos dois sentidos. A distância é RGB euclidiana / 441 (≈ raiz de 3 × 255²), uma
/// aproximação de ΔE/100; não é CIEDE2000.
fn dist_paletas(a: &[[u8; 3]], b: &[[u8; 3]]) -> f64 {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => 0.0,
        (true, false) | (false, true) => 1.0,
        _ => {
            let media = |x: &[[u8; 3]], y: &[[u8; 3]]| -> f64 {
                let total: f64 = x
                    .iter()
                    .map(|c| y.iter().map(|d| dist(cor(c), cor(d))).fold(f64::MAX, f64::min))
                    .sum();
                total / x.len() as f64
            };
            ((media(a, b) + media(b, a)) / 2.0 / 441.0).min(1.0)
        }
    }
}

/// Diferença média entre duas curvas já normalizadas (0 a 1).
fn dist_curvas(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / PONTOS_CURVA as f64
}

fn cor(c: &[u8; 3]) -> [f64; 3] {
    c.map(f64::from)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f64>().sqrt()
}

fn arredonda(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}

fn sem_prefixo(chave: &str) -> &str {
    chave.strip_prefix(PREFIXO_TEXTURA).unwrap_or(chave)
}

fn guardar(acervo: &mut Vec<(String, Entrada)>, chave: String, e: Entrada) {
    match acervo.iter_mut().find(|(k, _)| *k == chave) {
        Some(par) => par.1 = e,
        None => acervo.push((chave, e)),
    }
}

/// Lê o acervo. Arquivo que não existe é acervo vazio; arquivo ilegível é erro (não é sobrescrito).
fn ler_acervo(caminho: &Path) -> Result<Vec<(String, Entrada)>, String> {
    let texto = match std::fs::read_to_string(caminho) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("não consegui ler {}: {e}", caminho.display())),
    };
    let falha = |msg: String| format!("{} inválido, {msg} (apague o arquivo para recomeçar)", caminho.display());
    let mut p = Leitor { s: texto.as_bytes(), i: 0 };
    let raiz = p.valor().map_err(falha)?;
    p.espaco();
    if p.i != p.s.len() {
        return Err(falha(p.erro("sobra texto depois do JSON")));
    }
    let Json::Obj(pares) = raiz else {
        return Err(falha("a raiz não é objeto".into()));
    };
    pares.into_iter().map(|(k, v)| Ok((k, entrada(&v).map_err(falha)?))).collect()
}

fn gravar_acervo(caminho: &Path, acervo: &[(String, Entrada)]) -> Result<(), String> {
    let mut s = String::from("{\n");
    for (i, (chave, e)) in acervo.iter().enumerate() {
        let paleta: Vec<String> = e.paleta.iter().map(|c| format!("[{}, {}, {}]", c[0], c[1], c[2])).collect();
        let mov: Vec<String> = e.mov.iter().map(f64::to_string).collect();
        let forma = e.forma.map_or(String::new(), |f| format!(", \"forma\": {f}"));
        let origem = e.origem.as_ref().map_or(String::new(), |o| format!(", \"origem\": \"{}\"", escapa(o)));
        let virgula = if i + 1 < acervo.len() { "," } else { "" };
        s += &format!(
            "  \"{}\": {{\"silhueta\": \"{}\", \"paleta\": [{}], \"mov\": [{}]{forma}{origem}}}{virgula}\n",
            escapa(chave),
            e.silhueta,
            paleta.join(", "),
            mov.join(", ")
        );
    }
    s.push_str("}\n");
    if let Some(pasta) = caminho.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pasta).map_err(|e| format!("não consegui criar {}: {e}", pasta.display()))?;
    }
    std::fs::write(caminho, s).map_err(|e| format!("não consegui gravar {}: {e}", caminho.display()))
}

fn entrada(v: &Json) -> Result<Entrada, String> {
    let Json::Obj(pares) = v else {
        return Err("impressão não é objeto".into());
    };
    let campo = |nome: &str| -> Result<&Json, String> {
        pares.iter().find(|(k, _)| k.as_str() == nome).map(|(_, v)| v).ok_or(format!("falta `{nome}`"))
    };
    let Json::Str(silhueta) = campo("silhueta")? else {
        return Err("silhueta não é texto".into());
    };
    let paleta = arr(campo("paleta")?)?
        .iter()
        .map(|c| -> Result<[u8; 3], String> {
            match arr(c)? {
                [r, g, b] => Ok([num(r)?, num(g)?, num(b)?].map(|x| x as u8)),
                _ => Err("cor com número errado de canais".into()),
            }
        })
        .collect::<Result<_, _>>()?;
    let mov = arr(campo("mov")?)?.iter().map(num).collect::<Result<_, _>>()?;
    let forma = match pares.iter().find(|(k, _)| k.as_str() == "forma") {
        Some((_, v)) => Some(num(v)?),
        None => None,
    };
    let origem = match pares.iter().find(|(k, _)| k.as_str() == "origem") {
        Some((_, Json::Str(o))) => Some(o.clone()),
        Some(_) => return Err("origem não é texto".into()),
        None => None,
    };
    Ok(Entrada { silhueta: silhueta.clone(), paleta, mov, forma, origem })
}

/// Escapa `\` e `"` para caber num texto JSON (o leitor aceita só esses escapes).
fn escapa(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn arr(v: &Json) -> Result<&[Json], String> {
    match v {
        Json::Arr(a) => Ok(a),
        _ => Err("esperava lista".into()),
    }
}

fn num(v: &Json) -> Result<f64, String> {
    match v {
        Json::Num(n) => Ok(*n),
        _ => Err("esperava número".into()),
    }
}

/// O subconjunto de JSON que o acervo usa: objeto, lista, texto e número.
enum Json {
    Obj(Vec<(String, Json)>),
    Arr(Vec<Json>),
    Str(String),
    Num(f64),
}

struct Leitor<'a> {
    s: &'a [u8],
    i: usize,
}

impl Leitor<'_> {
    fn espaco(&mut self) {
        while self.s.get(self.i).is_some_and(u8::is_ascii_whitespace) {
            self.i += 1;
        }
    }

    fn erro(&self, msg: &str) -> String {
        format!("byte {}: {msg}", self.i)
    }

    fn atual(&mut self) -> Option<u8> {
        self.espaco();
        self.s.get(self.i).copied()
    }

    fn espera(&mut self, c: u8) -> Result<(), String> {
        if self.atual() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(self.erro(&format!("esperava '{}'", c as char)))
        }
    }

    fn valor(&mut self) -> Result<Json, String> {
        match self.atual() {
            Some(b'{') => {
                self.i += 1;
                let pares = self.lista(b'}', |p| {
                    let k = p.texto()?;
                    p.espera(b':')?;
                    Ok((k, p.valor()?))
                })?;
                Ok(Json::Obj(pares))
            }
            Some(b'[') => {
                self.i += 1;
                Ok(Json::Arr(self.lista(b']', |p| p.valor())?))
            }
            Some(b'"') => Ok(Json::Str(self.texto()?)),
            Some(c) if c == b'-' || c.is_ascii_digit() => {
                let ini = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
                    self.i += 1;
                }
                let n = std::str::from_utf8(&self.s[ini..self.i]).ok().and_then(|t| t.parse::<f64>().ok());
                n.map(Json::Num).ok_or_else(|| self.erro("número inválido"))
            }
            _ => Err(self.erro("valor inesperado")),
        }
    }

    fn lista<T>(&mut self, fim: u8, item: impl Fn(&mut Self) -> Result<T, String>) -> Result<Vec<T>, String> {
        let mut v = Vec::new();
        if self.atual() == Some(fim) {
            self.i += 1;
            return Ok(v);
        }
        loop {
            v.push(item(self)?);
            match self.atual() {
                Some(b',') => self.i += 1,
                Some(c) if c == fim => {
                    self.i += 1;
                    return Ok(v);
                }
                _ => return Err(self.erro("esperava ',' ou fechamento")),
            }
        }
    }

    fn texto(&mut self) -> Result<String, String> {
        self.espera(b'"')?;
        let mut out = Vec::new();
        loop {
            let c = self.s.get(self.i).copied().ok_or_else(|| self.erro("texto sem fim"))?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).map_err(|_| self.erro("texto não é UTF-8")),
                b'\\' => {
                    let e = self.s.get(self.i).copied().ok_or_else(|| self.erro("escape sem fim"))?;
                    self.i += 1;
                    match e {
                        b'"' | b'\\' | b'/' => out.push(e),
                        _ => return Err(self.erro("escape não aceito")),
                    }
                }
                _ => out.push(c),
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::formato;

    fn tudo(w: usize, h: usize, v: f64) -> Vec<f64> {
        vec![v; w * h]
    }

    fn efeito(silhueta: char, cor: [u8; 3], mov: f64) -> Entrada {
        Entrada {
            silhueta: silhueta.to_string().repeat(COLUNAS_GRADE * LINHAS_GRADE),
            paleta: vec![cor],
            mov: vec![mov; PONTOS_CURVA],
            forma: None,
            origem: None,
        }
    }

    fn textura(origem: &str, forma: f64) -> Entrada {
        Entrada { paleta: vec![], mov: vec![], forma: Some(forma), origem: Some(origem.to_string()), ..efeito('1', [0, 0, 0], 0.0) }
    }

    #[test]
    fn grade_cheia_e_vazia() {
        assert_eq!(grade(&tudo(64, 36, 1.0), 64, 36), "1".repeat(576));
        assert_eq!(grade(&tudo(64, 36, 0.0), 64, 36), "0".repeat(576));
        assert_eq!(grade(&[], 0, 0), "0".repeat(576));
    }

    #[test]
    fn grade_marca_so_a_celula_coberta() {
        // Cada célula de 64x36 tem 2x2 px: só a do canto de cima à esquerda está coberta.
        let mut cob = tudo(64, 36, 0.0);
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            cob[y * 64 + x] = 1.0;
        }
        let g = grade(&cob, 64, 36);
        assert!(g.starts_with('1') && g[1..].chars().all(|c| c == '0'), "{g}");
    }

    #[test]
    fn kmedias_separa_dois_grupos() {
        let mut pontos = vec![[0.0, 0.0, 0.0]; 10];
        pontos.extend(vec![[255.0, 255.0, 255.0]; 10]);
        let mut cores = kmedias(&pontos, CORES, ITERACOES);
        cores.sort();
        assert_eq!(cores, vec![[0, 0, 0], [255, 255, 255]]);
        assert!(kmedias(&[], CORES, ITERACOES).is_empty());
    }

    #[test]
    fn curva_tem_16_pontos_com_maximo_um() {
        let c = curva(&[0.0, 2.0, 4.0, 2.0, 0.0]);
        assert_eq!(c.len(), PONTOS_CURVA);
        assert_eq!(c.iter().copied().fold(0.0, f64::max), 1.0);
        assert_eq!(curva(&[]), vec![0.0; PONTOS_CURVA]);
    }

    #[test]
    fn semelhanca_de_igual_e_1_e_de_diferente_fica_abaixo() {
        let a = efeito('1', [10, 20, 30], 0.5);
        assert!((semelhanca(&a, &a).unwrap() - 1.0).abs() < 1e-9);
        let b = efeito('0', [255, 0, 0], 0.0);
        assert!(semelhanca(&a, &b).unwrap() < 0.5);
    }

    #[test]
    fn efeito_e_textura_nao_se_comparam() {
        let e = efeito('1', [0, 0, 0], 0.0);
        let t = Entrada { paleta: vec![], mov: vec![], forma: Some(0.3), ..e.clone() };
        assert_eq!(semelhanca(&e, &t), None);
    }

    #[test]
    fn unicidade_ignora_a_propria_chave_e_avisa_outra() {
        let a = efeito('1', [10, 20, 30], 0.5);
        let acervo = vec![("slash_azul".to_string(), a.clone())];
        assert!(unicidade("slash_azul", &a, &acervo).is_empty());
        let avisos = unicidade("slash_copia", &a, &acervo);
        assert_eq!(avisos, ["AVISO unicidade: parece 100% com \"slash_azul\" do mesmo projeto"]);
    }

    #[test]
    fn textura_do_mesmo_arquivo_e_reuso_e_nao_avisa() {
        let t = textura("C:/tex/brilho_estrela.glint", 0.3);
        let acervo = vec![(chave_textura("corte.body"), t.clone())];
        assert!(unicidade(&chave_textura("vento.body"), &t, &acervo).is_empty());
    }

    #[test]
    fn textura_identica_de_arquivo_diferente_avisa() {
        // Conteúdo igual, arquivo de origem diferente: não é reuso, então passa do limite.
        let acervo = vec![(chave_textura("corte.body"), textura("C:/a/corte.glint", 0.3))];
        let avisos = unicidade(&chave_textura("vento.body"), &textura("C:/b/vento.glint", 0.3), &acervo);
        assert_eq!(avisos, ["AVISO unicidade: parece 100% com \"corte.body\" do mesmo projeto"]);
    }

    #[test]
    fn acervo_ida_e_volta() {
        let pasta = std::env::temp_dir().join(format!("glint-impressao-{}", std::process::id()));
        let caminho = pasta.join("impressoes.json");
        let acervo = vec![
            ("slash_azul".to_string(), efeito('1', [7, 8, 9], 0.25)),
            (chave_textura("corte.body"), Entrada { forma: Some(0.41), origem: Some("C:\\tex\\corte.glint".into()), ..efeito('0', [0, 0, 0], 0.0) }),
        ];
        gravar_acervo(&caminho, &acervo).unwrap();
        assert_eq!(ler_acervo(&caminho).unwrap(), acervo);
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn arquivo_quebrado_e_recusado_sem_ser_sobrescrito() {
        let pasta = std::env::temp_dir().join(format!("glint-impressao-ruim-{}", std::process::id()));
        let caminho = pasta.join("impressoes.json");
        for ruim in ["{\"a\": [1,}", "{\"a\" 1}", "[1]", "{} lixo", "{\"a\": {\"silhueta\": 1}}"] {
            std::fs::create_dir_all(&pasta).unwrap();
            std::fs::write(&caminho, ruim).unwrap();
            assert!(ler_acervo(&caminho).is_err(), "aceitou {ruim:?}");
            assert_eq!(std::fs::read_to_string(&caminho).unwrap(), ruim);
        }
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn custo_avisa_so_acima_dos_limites() {
        let com_luzes = |n: usize| {
            let mut f = String::from("effect t\nAttachment a on root\n");
            for k in 0..n {
                f.push_str(&format!("PointLight l{k} in a {{ Brightness = 1 }}\n"));
            }
            formato::ler(&f).expect("lê")
        };
        assert!(custo(&com_luzes(4), 500).is_empty());
        assert_eq!(custo(&com_luzes(5), 501).len(), 2);
        assert_eq!(custo(&com_luzes(5), 501)[0], "AVISO custo: pico de 501 partículas vivas (limite 500)");
    }
}

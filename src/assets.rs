use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::esquema::{self, Tipo};
use crate::{check, desenho, formato, imagem, textura, validar};

const ARQUIVO: &str = "assets.txt";
const API_PADRAO: &str = "https://apis.roblox.com";

/// Só `NotFound` vira `None` (arquivo ausente). Qualquer outro erro, inclusive não-UTF-8, vira Err.
fn ler_texto(caminho: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(caminho) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("não consegui ler {}: {e}", caminho.display())),
    }
}

/// Lê `assets.txt` da pasta. Arquivo ausente = mapa vazio.
/// A assinatura pedida não deixa propagar erro: erro de leitura (ex.: não-UTF-8) vira aviso no stderr
/// e mapa vazio. `ligar` não usa esta função e recusa esses casos antes de gravar.
pub fn ler(pasta: &Path) -> HashMap<String, String> {
    match ler_texto(&pasta.join(ARQUIVO)) {
        Ok(Some(texto)) => texto.lines().filter_map(par).collect(),
        Ok(None) => HashMap::new(),
        Err(e) => {
            eprintln!("glint: aviso: {e}");
            HashMap::new()
        }
    }
}

/// Liga `chave` (`textura` ou `textura.camada`) ao id: troca a linha se já existe, senão acrescenta.
/// Preserva o separador de cada linha (CRLF continua CRLF); as linhas que não mudam ficam byte a byte iguais.
pub fn ligar(pasta: &Path, chave: &str, id: &str) -> Result<(), String> {
    validar_chave(chave)?;
    let id = normalizar_id(id)?;
    let caminho = pasta.join(ARQUIVO);
    let texto = ler_texto(&caminho)?.unwrap_or_default();
    let nova = format!("{chave} = {id}");
    let sep = if texto.contains("\r\n") { "\r\n" } else { "\n" };
    let mut saida = String::new();
    let mut achou = false;
    for pedaco in texto.split_inclusive('\n') {
        let (conteudo, fim) = match pedaco.strip_suffix("\r\n") {
            Some(c) => (c, "\r\n"),
            None => match pedaco.strip_suffix('\n') {
                Some(c) => (c, "\n"),
                None => (pedaco, ""),
            },
        };
        if matches!(par(conteudo), Some((k, _)) if k == chave) {
            achou = true;
            saida.push_str(&nova);
            saida.push_str(fim);
        } else {
            saida.push_str(pedaco);
        }
    }
    if !achou {
        if !saida.is_empty() && !saida.ends_with('\n') {
            saida.push_str(sep);
        }
        saida.push_str(&nova);
        saida.push_str(sep);
    }
    std::fs::write(&caminho, saida).map_err(|e| format!("não consegui gravar {}: {e}", caminho.display()))
}

/// Aceita `123` ou `rbxassetid://123` e devolve `rbxassetid://123`. Só dígitos.
pub fn normalizar_id(id: &str) -> Result<String, String> {
    let limpo = id.trim();
    let digitos = limpo.strip_prefix("rbxassetid://").unwrap_or(limpo);
    if digitos.is_empty() || !digitos.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("id inválido `{id}`: use dígitos ou rbxassetid://<dígitos>"));
    }
    Ok(format!("rbxassetid://{digitos}"))
}

/// Id da chave exata (`corte` ou `corte.glow`). Sem fallback para o nome base: `corte.fumaca` sem id
/// não pode cair no id de `corte`, senão a layer sai com a folha errada sem aviso.
pub fn id_de(mapa: &HashMap<String, String>, chave: &str) -> Option<String> {
    mapa.get(chave).cloned()
}

/// `Texture` (ou outra prop Conteudo) que aponta para textura declarada: `nome` ou `nome.camada`, com no
/// máximo um ponto. Caminho, rbxassetid e texto entre aspas não passam. Quem resolve o id é `id_de`.
pub fn e_textura(efeito: &formato::Efeito, valor: &str) -> bool {
    let t = valor.trim();
    t.matches('.').count() <= 1 && efeito.texturas.iter().any(|d| d.nome == nome_da_chave(t))
}

/// Parte antes do ponto: o nome da textura de `nome` ou `nome.camada`.
fn nome_da_chave(chave: &str) -> &str {
    chave.split_once('.').map_or(chave, |(n, _)| n)
}

/// Chaves de textura que o efeito usa em props Conteudo (layers e variantes; a variante já traz as props da
/// base), sem repetir, na ordem em que aparecem.
fn chaves_usadas(efeito: &formato::Efeito) -> Vec<&str> {
    let mut chaves: Vec<&str> = Vec::new();
    for o in &efeito.objetos {
        for p in &o.props {
            let conteudo = esquema::prop(&o.classe, &p.nome).is_some_and(|x| x.tipo == Tipo::Conteudo);
            let k = p.valor.trim();
            if conteudo && e_textura(efeito, k) && !chaves.contains(&k) {
                chaves.push(k);
            }
        }
    }
    chaves
}

/// `nome` ou `nome.camada`; cada parte só com letras, dígitos e `_`, sem espaço, `=` ou quebra de linha.
fn validar_chave(chave: &str) -> Result<(), String> {
    let (nome, camada) = match chave.split_once('.') {
        Some((n, c)) => (n, Some(c)),
        None => (chave, None),
    };
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    if !ok(nome) || camada.is_some_and(|c| !ok(c)) {
        return Err(format!("chave inválida `{chave}`: use nome ou nome.camada, só letras, dígitos e _"));
    }
    Ok(())
}

/// Linha `chave = valor`. Linhas vazias, `#` comentário e sem `=` devolvem None.
fn par(linha: &str) -> Option<(String, String)> {
    let l = linha.trim();
    if l.is_empty() || l.starts_with('#') {
        return None;
    }
    let (chave, valor) = l.split_once('=')?;
    Some((chave.trim().to_string(), valor.trim().to_string()))
}

/// `glint assets subir <efeito.glint> [--so <textura>] [--seco]` (PLANO §3.5).
/// Cada folha passa pela validação de `glint tex` antes; folha com Erro não sobe (o resto segue).
/// 0 = subiu tudo (ou --seco), 1 = textura que não sobe (não .glint, sem folha, folha com Erro),
/// chave ou criador faltando, envio ou operação falhou, 2 = uso ou arquivo ilegível.
pub fn subir(args: &[&str]) -> i32 {
    let Some((arquivo, so, seco)) = opcoes_subir(args) else {
        eprint!("{}", crate::USO);
        return 2;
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
    let efeito = match formato::ler(&fonte) {
        Ok(e) => e,
        Err(erros) => {
            for e in erros {
                println!("ERRO  {arquivo}:{}  {}", e.linha, e.msg);
            }
            return 1;
        }
    };
    let usadas = chaves_usadas(&efeito);
    if let Some(t) = so {
        if !efeito.texturas.iter().any(|d| d.nome == t) {
            println!("ERRO  {arquivo}  textura `{t}` não declarada");
            return 1;
        }
        if !usadas.iter().any(|k| nome_da_chave(k) == t) {
            println!("ERRO  {arquivo}  textura `{t}` não é usada por nenhum objeto");
            return 1;
        }
    }
    let (chave, criador) = match credenciais() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("glint: {e}");
            return 1;
        }
    };
    let conta = Conta {
        base: std::env::var("GLINT_API_BASE")
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| API_PADRAO.to_string())
            .trim_end_matches('/')
            .to_string(),
        chave,
        criador,
    };
    let pasta = Path::new(arquivo).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let tex_dir = Path::new(".glint").join("tex");
    if let Err(e) = std::fs::create_dir_all(&tex_dir) {
        eprintln!("glint: não consegui criar {}: {e}", tex_dir.display());
        return 2;
    }

    // Decisão: textura pedida que não sobe conta como erro (saída 1); as outras continuam.
    // Só sobe o que o efeito usa: cada chave (`nome` ou `nome.camada`) vira uma folha e um envio.
    let mut erro = false;
    for d in &efeito.texturas {
        if so.is_some_and(|s| s != d.nome) {
            continue;
        }
        let chaves: Vec<&str> = usadas.iter().copied().filter(|k| nome_da_chave(k) == d.nome).collect();
        if chaves.is_empty() {
            continue;
        }
        if !d.caminho.ends_with(".glint") {
            println!("NÃO SUBIU  {}: só textura .glint gera folha para subir", d.nome);
            erro = true;
            continue;
        }
        let caminho = pasta.join(&d.caminho);
        let fonte_tex = match std::fs::read_to_string(&caminho) {
            Ok(f) => f,
            Err(e) => {
                println!("ERRO  {}  textura `{}`: {e}", caminho.display(), d.nome);
                erro = true;
                continue;
            }
        };
        let tex = match textura::ler(&fonte_tex) {
            Ok(t) => t,
            Err(errs) => {
                for (linha, msg) in errs {
                    println!("ERRO  {}:{linha}  {msg}", caminho.display());
                }
                erro = true;
                continue;
            }
        };
        let folhas = match desenho::desenhar(&tex) {
            Ok(f) => f,
            Err(msg) => {
                println!("ERRO  {}  {msg}", caminho.display());
                erro = true;
                continue;
            }
        };
        // Mesmos nomes e validação de `glint tex`: todas as folhas são geradas e checadas. Uma folha
        // com Erro barra a textura inteira.
        let mut com_erro = false;
        let mut pngs: Vec<(String, PathBuf)> = Vec::new();
        for (out, img) in &folhas {
            let png = tex_dir.join(format!("{}_{out}.png", tex.nome));
            if let Err(e) = imagem::salvar_png(img, &png) {
                eprintln!("glint: {e}");
                return 2;
            }
            let rotulo = png.display().to_string();
            com_erro |= crate::imprimir_achados(&rotulo, &validar::validar(img, tex.colunas, tex.linhas, tex.tingida(out)));
            pngs.push((out.clone(), png));
        }
        // A camada `nome` sem ponto é a primeira out.
        let Some(primeira) = pngs.first().map(|(o, _)| o.as_str()) else {
            println!("NÃO SUBIU  {}: a textura não tem folha", d.nome);
            erro = true;
            continue;
        };
        if com_erro {
            println!("NÃO SUBIU  {}: a folha tem Erro (veja acima)", d.nome);
            erro = true;
            continue;
        }
        for chave in chaves {
            let camada = chave.split_once('.').map_or(primeira, |(_, c)| c);
            let Some((_, png)) = pngs.iter().find(|(o, _)| o.as_str() == camada) else {
                println!("NÃO SUBIU  {chave}: a textura `{}` não tem a camada `{camada}`", d.nome);
                erro = true;
                continue;
            };
            let display = format!("{}_{}_{camada}", efeito.nome, d.nome);
            if seco {
                println!("subiria: {} como `{display}` (chave {chave})", png.display());
                continue;
            }
            match enviar(&conta, &display, png) {
                Ok((id, estado)) => {
                    if let Err(e) = ligar(pasta, chave, &id) {
                        eprintln!("glint: {e}");
                        return 1;
                    }
                    println!("{chave}: rbxassetid://{id} (moderação: {estado})");
                }
                Err(e) => {
                    eprintln!("glint: {e}");
                    return 1;
                }
            }
        }
    }
    if erro { 1 } else { 0 }
}

/// `<efeito.glint> [--so <textura>] [--seco]`, em qualquer ordem depois do arquivo. None = uso errado.
fn opcoes_subir<'a>(args: &[&'a str]) -> Option<(&'a str, Option<&'a str>, bool)> {
    let (&arquivo, resto) = args.split_first()?;
    let (mut so, mut seco) = (None, false);
    let mut it = resto.iter();
    while let Some(&flag) = it.next() {
        match flag {
            "--so" => so = Some(*it.next()?),
            "--seco" => seco = true,
            _ => return None,
        }
    }
    Some((arquivo, so, seco))
}

/// Chave e criador: variável de ambiente primeiro, depois o `.env` do diretório atual.
/// O erro só diz o nome do que falta; nunca o valor.
fn credenciais() -> Result<(String, String), String> {
    let do_env = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let (mut c, mut u) = (do_env("API_para_assets"), do_env("ROBLOX_CREATOR_ID"));
    // O .env só é lido se falta alguma variável: um .env ilegível não atrapalha quem já tem o ambiente.
    if c.is_none() || u.is_none() {
        let arq = ler_texto(Path::new(".env"))?.unwrap_or_default();
        let do_arq = |n: &str| {
            arq.lines().filter_map(par).find(|(k, _)| k == n).map(|(_, v)| v).filter(|v| !v.is_empty())
        };
        c = c.or_else(|| do_arq("API_para_assets"));
        u = u.or_else(|| do_arq("ROBLOX_CREATOR_ID"));
    }
    match (c, u) {
        (Some(c), Some(u)) => Ok((c, u)),
        (c, u) => {
            let mut falta = Vec::new();
            if c.is_none() {
                falta.push("API_para_assets");
            }
            if u.is_none() {
                falta.push("ROBLOX_CREATOR_ID");
            }
            Err(format!("faltando no ambiente ou no .env: {}", falta.join(", ")))
        }
    }
}

struct Conta {
    base: String,
    chave: String,
    criador: String,
}

/// Cria o asset (POST multipart) e espera a operação (1 s entre consultas, até 30). Devolve (id, moderação).
fn enviar(conta: &Conta, display: &str, png: &Path) -> Result<(String, String), String> {
    let pedido = serde_json::json!({
        "assetType": "Image",
        "displayName": display,
        "description": "Glint",
        "creationContext": {"creator": {"userId": conta.criador}}
    })
    .to_string();
    let url = format!("{}/assets/v1/assets", conta.base);
    let arquivo = format!("fileContent=@{};type=image/png", png.display());
    let corpo = curl(conta, &["-X", "POST", &url, "--form-string", &format!("request={pedido}"), "-F", &arquivo])?;
    let v: Value = serde_json::from_str(&corpo).map_err(|_| sem_id(&corpo))?;
    let id_op = v["path"]
        .as_str()
        .and_then(|p| p.strip_prefix("operations/"))
        .filter(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .ok_or_else(|| sem_id(&corpo))?;
    let url_op = format!("{}/assets/v1/operations/{id_op}", conta.base);
    for _ in 0..30 {
        std::thread::sleep(Duration::from_secs(1));
        let corpo = curl(conta, &[&url_op])?;
        let v: Value = serde_json::from_str(&corpo).map_err(|_| sem_id(&corpo))?;
        if v["done"].as_bool() == Some(true) {
            let id = v["response"]["assetId"].as_str().ok_or_else(|| sem_id(&corpo))?;
            let estado = v["response"]["moderationResult"]["moderationState"].as_str().unwrap_or("desconhecida");
            return Ok((id.to_string(), estado.to_string()));
        }
    }
    Err(format!("operação {id_op} não terminou em 30 s"))
}

/// Roda o `curl` do sistema, sem shell. A chave vai no cabeçalho; saída e erro saem sem ela.
fn curl(conta: &Conta, extra: &[&str]) -> Result<String, String> {
    let saida = Command::new("curl")
        .args(["-sS", "-H"])
        .arg(format!("x-api-key:{}", conta.chave))
        .args(extra)
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "curl não encontrado no PATH".to_string(),
            _ => format!("não consegui rodar o curl: {e}"),
        })?;
    let limpo = |b: &[u8]| String::from_utf8_lossy(b).replace(&conta.chave, "<oculta>");
    if !saida.status.success() {
        return Err(format!("curl falhou: {}", limpo(&saida.stderr).trim()));
    }
    Ok(limpo(&saida.stdout))
}

fn sem_id(corpo: &str) -> String {
    format!("resposta sem path/assetId: {corpo}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pasta(nome: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("glint-assets-{}-{nome}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn mapa(pares: &[(&str, &str)]) -> HashMap<String, String> {
        pares.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn ler_sem_arquivo_e_vazio() {
        let dir = pasta("ler-vazio");
        assert!(ler(&dir).is_empty());
    }

    #[test]
    fn ligar_cria_troca_e_preserva() {
        let dir = pasta("ligar");
        ligar(&dir, "corte", "111").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(ARQUIVO)).unwrap(), "corte = rbxassetid://111\n");

        std::fs::write(
            dir.join(ARQUIVO),
            "# meus ids\n\nvento = rbxassetid://5\ncorte.glow = rbxassetid://9\n",
        )
        .unwrap();
        ligar(&dir, "corte.glow", "rbxassetid://222").unwrap();
        ligar(&dir, "fogo", "333").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(ARQUIVO)).unwrap(),
            "# meus ids\n\nvento = rbxassetid://5\ncorte.glow = rbxassetid://222\nfogo = rbxassetid://333\n"
        );

        let m = ler(&dir);
        assert_eq!(m.get("vento").map(String::as_str), Some("rbxassetid://5"));
        assert_eq!(m.get("corte.glow").map(String::as_str), Some("rbxassetid://222"));
        assert_eq!(m.len(), 3);
    }

    #[test]
    fn ligar_id_invalido_da_erro_e_nao_escreve() {
        let dir = pasta("ligar-invalido");
        assert!(ligar(&dir, "corte", "abc").is_err());
        assert!(ligar(&dir, "corte", "rbxassetid://").is_err());
        assert!(ligar(&dir, "corte", "12 3").is_err());
        assert!(!dir.join(ARQUIVO).exists());
    }

    #[test]
    fn ligar_chave_invalida_da_erro_e_nao_escreve() {
        let dir = pasta("ligar-chave");
        for chave in ["corte.a=b", "corte.x\ny", "corte.x y", "corte.", ".glow", "a.b.c", "", "corte=1"] {
            assert!(ligar(&dir, chave, "123").is_err(), "aceitou `{chave:?}`");
        }
        assert!(!dir.join(ARQUIVO).exists());
        assert!(ligar(&dir, "corte_2.glow_fraco", "123").is_ok());
    }

    #[test]
    fn normaliza_id() {
        assert_eq!(normalizar_id("123").unwrap(), "rbxassetid://123");
        assert_eq!(normalizar_id("rbxassetid://123").unwrap(), "rbxassetid://123");
        assert!(normalizar_id("rbxassetid://12x").is_err());
    }

    #[test]
    fn id_de_so_chave_exata() {
        let m = mapa(&[("corte.glow", "rbxassetid://1"), ("corte", "rbxassetid://2"), ("vento", "rbxassetid://3")]);
        assert_eq!(id_de(&m, "corte.glow").as_deref(), Some("rbxassetid://1"));
        assert_eq!(id_de(&m, "corte").as_deref(), Some("rbxassetid://2"));
        assert_eq!(id_de(&m, "vento").as_deref(), Some("rbxassetid://3"));
        // camada sem id não cai no nome base
        assert_eq!(id_de(&m, "corte.fumaca"), None);
        assert_eq!(id_de(&m, "fogo"), None);
        assert_eq!(id_de(&m, "fogo.luz"), None);
    }

    #[test]
    fn ligar_nao_utf8_da_erro_e_preserva_arquivo() {
        let dir = pasta("ligar-latin1");
        let original: &[u8] = b"# ids da a\xe7\xe3o\ncorte.glow = rbxassetid://9\nvento = rbxassetid://5\n";
        std::fs::write(dir.join(ARQUIVO), original).unwrap();
        assert!(ligar(&dir, "corte.glow", "123").is_err());
        assert_eq!(std::fs::read(dir.join(ARQUIVO)).unwrap(), original);
    }

    #[test]
    fn ler_nao_utf8_devolve_vazio_sem_panico() {
        let dir = pasta("ler-latin1");
        std::fs::write(dir.join(ARQUIVO), b"vento = rbxassetid://5\xe7\n").unwrap();
        assert!(ler(&dir).is_empty());
    }

    #[test]
    fn ligar_preserva_crlf() {
        let dir = pasta("ligar-crlf");
        std::fs::write(dir.join(ARQUIVO), "# x\r\nvento = rbxassetid://5\r\n").unwrap();
        ligar(&dir, "fogo", "1").unwrap();
        ligar(&dir, "vento", "7").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(ARQUIVO)).unwrap(),
            "# x\r\nvento = rbxassetid://7\r\nfogo = rbxassetid://1\r\n"
        );
    }

    #[test]
    fn ligar_sem_quebra_no_fim_acrescenta_quebra() {
        let dir = pasta("ligar-sem-fim");
        std::fs::write(dir.join(ARQUIVO), "vento = rbxassetid://5").unwrap();
        ligar(&dir, "fogo", "1").unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(ARQUIVO)).unwrap(),
            "vento = rbxassetid://5\nfogo = rbxassetid://1\n"
        );
    }
}

use std::collections::HashMap;
use std::path::Path;

const ARQUIVO: &str = "assets.txt";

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

/// Procura o id da textura, nesta ordem:
/// 1. chave exata (`corte.glow`);
/// 2. nome base: a parte antes do ponto (`corte`).
/// Sem ponto, o nome base é o próprio valor, então o passo 2 repete a busca do passo 1 e some.
pub fn id_de(mapa: &HashMap<String, String>, valor_texture: &str) -> Option<String> {
    if let Some(id) = mapa.get(valor_texture) {
        return Some(id.clone());
    }
    let base = valor_texture.split_once('.').map_or(valor_texture, |(b, _)| b);
    mapa.get(base).cloned()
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
    fn id_de_segue_a_ordem_de_procura() {
        let m = mapa(&[("corte.glow", "rbxassetid://1"), ("corte", "rbxassetid://2"), ("vento", "rbxassetid://3")]);
        // chave exata vence
        assert_eq!(id_de(&m, "corte.glow").as_deref(), Some("rbxassetid://1"));
        // com ponto e sem chave exata: cai na parte antes do ponto
        assert_eq!(id_de(&m, "corte.fumaca").as_deref(), Some("rbxassetid://2"));
        // sem ponto: chave exata
        assert_eq!(id_de(&m, "vento").as_deref(), Some("rbxassetid://3"));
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

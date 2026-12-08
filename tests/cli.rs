use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn glint(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_glint"))
        .args(args)
        .output()
        .expect("não consegui rodar o glint")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn codigo(o: &Output) -> i32 {
    o.status.code().expect("processo sem código de saída")
}

#[test]
fn check_arquivo_limpo_sai_0_sem_saida() {
    let o = glint(&["check", "exemplos/slash_m0.glint"]);
    assert_eq!(codigo(&o), 0);
    assert_eq!(stdout(&o), "");
}

#[test]
fn check_arquivo_com_erros_sai_1_e_aponta_tudo() {
    let o = glint(&["check", "exemplos/erros_m0.glint"]);
    assert_eq!(codigo(&o), 1);
    let s = stdout(&o);
    for trecho in ["SpreadAngle", "VelocitySpread", "Grid5x5", "LightInfluence", "Rate", "Conserto:"] {
        assert!(s.contains(trecho), "falta `{trecho}` na saída:\n{s}");
    }
}

#[test]
fn check_arquivo_ilegivel_sai_2() {
    let o = glint(&["check", "nao_existe.glint"]);
    assert_eq!(codigo(&o), 2);
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
}

#[test]
fn spec_topic_particle() {
    let o = glint(&["spec", "--topic", "particle"]);
    assert_eq!(codigo(&o), 0);
    let s = stdout(&o);
    for trecho in ["FlipbookSizeX", "Grid4x4", "Position", "fonte: Roblox 0.741.19"] {
        assert!(s.contains(trecho), "falta `{trecho}` na saída:\n{s}");
    }
    let rate = s
        .lines()
        .find(|l| l.starts_with("Rate:"))
        .expect("sem linha de Rate");
    assert!(rate.contains("[..400]"), "linha de Rate: {rate}");
    assert!(s.chars().count() < 5000, "spec com {} caracteres", s.chars().count());
}

#[test]
fn spec_geral() {
    let o = glint(&["spec"]);
    assert_eq!(codigo(&o), 0);
    let s = stdout(&o);
    assert!(s.starts_with("fonte: "), "primeira linha: {s}");
    assert!(s.contains("effect"));
    assert!(s.contains('~'));
}

#[test]
fn sem_argumentos_sai_2() {
    let o = glint(&[]);
    assert_eq!(codigo(&o), 2);
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
}

#[test]
fn comando_desconhecido_sai_2() {
    let o = glint(&["nada"]);
    assert_eq!(codigo(&o), 2);
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
}

/// Diretório temporário próprio do teste, vazio.
fn pasta_temp(nome: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("glint-cli-{}-{nome}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn texto(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn config_criacao_off_desliga_receitas_e_avisos_de_estilo() {
    let dir = pasta_temp("config-criacao");
    // Um aviso de estilo (anime + FlipbookBlendFrames) e, fora dele, um erro e dois avisos comuns.
    let fonte = dir.join("anime.glint");
    std::fs::write(
        &fonte,
        "effect x\n  style anime\nAttachment a on root\n\
         layer c: ParticleEmitter in a { FlipbookBlendFrames = true, Rate = 500 }\n\
         layer d: ParticleEmitter in a { Zzz = 1, Lifetime = 0 }\n",
    )
    .unwrap();

    let o = glint_em(&dir, &["config"]);
    assert_eq!(codigo(&o), 0);
    assert!(stdout(&o).contains("criacao = on"), "{}", stdout(&o));
    let check_sem_config = glint_em(&dir, &["check", texto(&fonte)]);

    let o = glint_em(&dir, &["config", "criacao", "off"]);
    assert_eq!(codigo(&o), 0);
    assert_eq!(std::fs::read_to_string(dir.join(".glint/config")).unwrap(), "criacao = off\n");

    let o = glint_em(&dir, &["criacao", "receita", "slash"]);
    assert_eq!(codigo(&o), 0);
    assert!(stdout(&o).contains("Criação desligada (glint config criacao on para ligar)"), "{}", stdout(&o));
    assert!(!stdout(&o).contains("# receita: slash"));

    // Argumentos inválidos também saem 0 com a Criação desligada.
    for args in [&["criacao", "foo"][..], &["criacao", "receita"], &["criacao"]] {
        let o = glint_em(&dir, args);
        assert_eq!(codigo(&o), 0, "{args:?}");
        assert!(stdout(&o).contains("Criação desligada (glint config criacao on para ligar)"), "{}", stdout(&o));
    }

    let o = glint_em(&dir, &["spec", "--topic", "criacao"]);
    assert_eq!(codigo(&o), 0);
    assert!(stdout(&o).contains("Criação desligada (glint config criacao on para ligar)"), "{}", stdout(&o));

    let off = glint_em(&dir, &["check", texto(&fonte)]);
    assert_eq!(codigo(&off), 1, "{}", stdout(&off));
    let saida_off = stdout(&off);
    assert!(!saida_off.contains("estilo anime"), "{saida_off}");
    assert!(saida_off.contains("Rate = 500 fora de"), "{saida_off}");
    assert!(saida_off.contains("Rate acima de 100/s"), "{saida_off}");
    assert!(saida_off.contains("Zzz"), "{saida_off}");
    assert!(saida_off.contains("Lifetime 0 não emite nada"), "{saida_off}");

    let o = glint_em(&dir, &["config", "criacao", "on"]);
    assert_eq!(codigo(&o), 0);

    let o = glint_em(&dir, &["criacao", "foo"]);
    assert_eq!(codigo(&o), 2);

    let o = glint_em(&dir, &["criacao", "receita", "slash"]);
    assert_eq!(codigo(&o), 0);
    assert!(stdout(&o).contains("# receita: slash"), "{}", stdout(&o));

    // Ligada, a saída é a desligada mais o aviso de estilo; os demais achados são iguais nos dois modos.
    let on = glint_em(&dir, &["check", texto(&fonte)]);
    assert_eq!(codigo(&on), 1, "{}", stdout(&on));
    let saida_on = stdout(&on);
    assert!(saida_on.contains("estilo anime"), "{saida_on}");
    let sem_estilo: Vec<&str> = saida_on.lines().filter(|l| !l.contains("estilo anime")).collect();
    assert_eq!(sem_estilo, saida_off.lines().collect::<Vec<_>>());
    assert_eq!(stdout(&check_sem_config), saida_on);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_gera_folha_por_out_e_valida() {
    let dir = pasta_temp("tex-ok");
    let fonte = dir.join("t.glint");
    std::fs::write(
        &fonte,
        "tex t 128 grid 2x2\n\
         shape a = arc(r = 0.3, width = 0.08 -> 0.02, taper = both) | sweep(angle = 0 -> 90)\n\
         out body = a\n",
    )
    .unwrap();
    let saida = dir.join("saida");
    let o = glint(&["tex", texto(&fonte), "--saida", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    let s = stdout(&o);
    assert!(s.contains("mudança de forma"), "{s}");

    let png = saida.join("t_body.png");
    assert!(png.exists(), "falta {}", png.display());

    // A folha que saiu do `glint tex` também passa no `glint tex validar`.
    let o = glint(&["tex", "validar", texto(&png), "--grid", "2x2"]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    assert!(stdout(&o).contains("mudança de forma"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_circulo_magico_sai_0_e_passa_no_validador() {
    let dir = pasta_temp("tex-circulo-magico");
    let saida = dir.join("saida");
    let fonte = Path::new(env!("CARGO_MANIFEST_DIR")).join("criacao/texturas/circulo_magico.glint");
    let o = glint(&["tex", texto(&fonte), "--saida", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    assert!(stdout(&o).contains("mudança de forma"), "{}", stdout(&o));
    // Uma única saída, com o círculo inteiro (anéis, estrela e raios combinados com max).
    assert!(saida.join("circulo_magico_body.png").exists());
    assert!(!saida.join("circulo_magico_externo.png").exists());
    assert!(!saida.join("circulo_magico_interno.png").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_com_erro_de_sintaxe_sai_1() {
    let dir = pasta_temp("tex-erro");
    let fonte = dir.join("ruim.glint");
    std::fs::write(&fonte, "tex t 128 grid 2x2\nshape a = arc(r = 0.3\nout body = a\n").unwrap();
    let o = glint(&["tex", texto(&fonte), "--saida", texto(&dir.join("saida"))]);
    assert_eq!(codigo(&o), 1);
    assert!(stdout(&o).contains("ERRO"), "{}", stdout(&o));
    assert!(!dir.join("saida").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_sem_arquivo_sai_2() {
    let o = glint(&["tex"]);
    assert_eq!(codigo(&o), 2);
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
}

#[test]
fn tex_validar_png_30x30_sai_1() {
    let dir = pasta_temp("tex-validar");
    let png = dir.join("trigo.png");
    let arq = std::fs::File::create(&png).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(arq), 30, 30);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&vec![255u8; 30 * 30 * 4]).unwrap();

    // 30 não divide em 4x4 quadros inteiros: erro de grade.
    let o = glint(&["tex", "validar", texto(&png), "--grid", "4x4"]);
    assert_eq!(codigo(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("ERRO"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_validar_achado_de_quadro_nao_repete_o_numero() {
    let dir = pasta_temp("tex-quadro");
    let png = dir.join("borda.png");
    // 64x64 em 2x2: pixel (1, 1) no quadro 1 (primeiro), a 1 px da borda.
    let mut rgba = vec![0u8; 64 * 64 * 4];
    let i = (1 * 64 + 1) * 4;
    rgba[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
    let arq = std::fs::File::create(&png).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(arq), 64, 64);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();

    let o = glint(&["tex", "validar", texto(&png), "--grid", "2x2"]);
    assert_eq!(codigo(&o), 1, "{}", stdout(&o));
    let s = stdout(&o);
    assert!(s.contains("quadro 1 encosta na borda"), "{s}");
    assert!(!s.contains("quadro 1: quadro 1"), "número repetido:\n{s}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_ligar_recusa_textura_nao_declarada() {
    let dir = pasta_temp("assets-nao-declarada");
    let fonte = dir.join("efeito.glint");
    std::fs::write(&fonte, "effect teste\ntexture corte = tex/corte.glint\n").unwrap();

    let o = glint(&["assets", "ligar", texto(&fonte), "fogo.glow", "123"]);
    assert_eq!(codigo(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("fogo"), "{}", stdout(&o));
    assert!(!dir.join("assets.txt").exists());

    let o = glint(&["assets", "ligar", texto(&fonte), "corte.glow", "123"]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    assert_eq!(stdout(&o).trim(), "ligado: corte.glow = rbxassetid://123");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_ligar_nao_sobrescreve_assets_nao_utf8() {
    let dir = pasta_temp("assets-latin1");
    let fonte = dir.join("efeito.glint");
    std::fs::write(&fonte, "effect teste\ntexture corte = tex/corte.glint\n").unwrap();
    let original: &[u8] = b"# ids da a\xe7\xe3o\ncorte.glow = rbxassetid://9\nvento = rbxassetid://5\n";
    std::fs::write(dir.join("assets.txt"), original).unwrap();

    let o = glint(&["assets", "ligar", texto(&fonte), "corte.glow", "123"]);
    assert_ne!(codigo(&o), 0, "{}", stdout(&o));
    assert_eq!(std::fs::read(dir.join("assets.txt")).unwrap(), original);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_ligar_recusa_chave_com_lixo_na_camada() {
    let dir = pasta_temp("assets-chave-ruim");
    let fonte = dir.join("efeito.glint");
    std::fs::write(&fonte, "effect teste\ntexture corte = tex/corte.glint\n").unwrap();

    // a textura base (`corte`) é válida, mas a camada não pode carregar `=`, espaço ou quebra de linha
    for ruim in ["corte.a=b", "corte.x y", "corte.x\ny"] {
        let o = glint(&["assets", "ligar", texto(&fonte), ruim, "5"]);
        assert_eq!(codigo(&o), 2, "{ruim:?}: {}", stdout(&o));
        assert!(!dir.join("assets.txt").exists(), "gravou com {ruim:?}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}
fn run_slash_m0_gera_previa_e_numeros() {
    let dir = pasta_temp("run-slash");
    let saida = dir.join("saida");
    let o = glint(&["run", "exemplos/slash_m0.glint", "--saida", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    for arq in ["folha.png", "densa.png", "previa.gif"] {
        assert!(saida.join(arq).exists(), "falta {arq}");
    }
    assert!(stdout(&o).contains("pico"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_textura_inexistente_sai_1() {
    let dir = pasta_temp("run-inexistente");
    let fonte = dir.join("efeito.glint");
    std::fs::write(
        &fonte,
        "effect x\ntexture x = nao_existe.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = x }\n",
    )
    .unwrap();
    let o = glint(&["run", texto(&fonte), "--saida", texto(&dir.join("saida"))]);
    assert_eq!(codigo(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("textura `x`: arquivo"), "{}", stdout(&o));
    assert!(stdout(&o).contains("não existe"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_referencia_com_camada_e_camada_inexistente() {
    let dir = pasta_temp("run-camada");
    std::fs::write(
        dir.join("t.glint"),
        "tex t 128 grid 2x2\n\
         shape a = arc(r = 0.3, width = 0.08 -> 0.02, taper = both) | sweep(angle = 0 -> 90)\n\
         out body = a\n\
         out glow = blur(a, 1px) * 0.6\n",
    )
    .unwrap();
    let efeito = |camada: &str| {
        format!(
            "effect x\ntexture t = t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a {{ Texture = t.{camada} }}\n"
        )
    };

    std::fs::write(dir.join("ok.glint"), efeito("glow")).unwrap();
    let o = glint(&["run", texto(&dir.join("ok.glint")), "--saida", texto(&dir.join("saida"))]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    assert!(dir.join("saida").join("tex").join("t_glow.png").exists());

    std::fs::write(dir.join("ruim.glint"), efeito("nada")).unwrap();
    let o = glint(&["run", texto(&dir.join("ruim.glint")), "--saida", texto(&dir.join("saida2"))]);
    assert_eq!(codigo(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("camada `nada` não existe"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_dur_invalida_sai_2() {
    for d in ["inf", "NaN", "-1", "0"] {
        let o = glint(&["run", "exemplos/slash_m0.glint", "--saida",
            std::env::temp_dir().join("glint_dur_inv").to_str().unwrap(), "--dur", d]);
        assert_eq!(codigo(&o), 2, "--dur {d}: {}", stdout(&o));
    }
}

#[test]
fn run_trilha_move_o_braco_e_gera_cobertura() {
    let dir = pasta_temp("run-trilha");
    let saida = dir.join("saida");
    let o = glint(&[
        "run",
        "exemplos/trail_braco.glint",
        "--saida",
        texto(&saida),
        "--trilha",
        "exemplos/trilha_braco.csv",
    ]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    // Sem a trilha a mão fica parada e o Trail não grava nada; o pico só aparece se ela andou.
    let fala = stdout(&o);
    let pico = fala.split("pico ").nth(1).and_then(|r| r.split('%').next()).and_then(|n| n.trim().parse::<f64>().ok());
    assert!(pico.is_some_and(|p| p > 0.0), "{fala}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Roda o glint com `dir` como pasta atual (é ali que nasce `.glint/`, o acervo de impressões).
/// A Criação é a do repositório (GLINT_CRIACAO), para o `.glint/config` de `dir` decidir sozinho.
fn glint_em(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_glint"))
        .current_dir(dir)
        .env("GLINT_CRIACAO", Path::new(env!("CARGO_MANIFEST_DIR")).join("criacao"))
        .args(args)
        .output()
        .expect("não consegui rodar o glint")
}

/// Caminho de um arquivo do repositório.
fn do_repo(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// Cópia do slash anime com outro nome. As texturas viram caminho absoluto, porque a cópia não
/// mora em `exemplos/`.
fn copia_do_slash(dir: &Path, nome: &str) -> PathBuf {
    let tex = texto_barra(&do_repo("exemplos/tex"));
    let fonte = std::fs::read_to_string(do_repo("exemplos/slash.glint"))
        .unwrap()
        .replace("effect slash_azul", &format!("effect {nome}"))
        .replace("= tex/", &format!("= {tex}/"));
    let caminho = dir.join(format!("{nome}.glint"));
    std::fs::write(&caminho, fonte).unwrap();
    caminho
}

fn texto_barra(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

#[test]
fn run_grava_impressao_e_avisa_copia_antes_do_resumo() {
    let dir = pasta_temp("unicidade-copia");
    let o = glint_em(&dir, &["run", texto(&do_repo("exemplos/slash.glint")), "--saida", "s1"]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    let acervo = std::fs::read_to_string(dir.join(".glint").join("impressoes.json")).expect("grava impressoes.json");
    assert!(acervo.contains("\"slash_azul\": {\"silhueta\": \""), "{acervo}");

    // Mesmo efeito, outro nome: a impressão é idêntica, então 100%.
    let copia = copia_do_slash(&dir, "slash_copia");
    let o = glint_em(&dir, &["run", texto(&copia), "--saida", "s2"]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    let s = stdout(&o);
    let aviso = "AVISO unicidade: parece 100% com \"slash_azul\" do mesmo projeto";
    assert!(s.contains(aviso), "{s}");
    assert!(s.find(aviso) < s.find("---"), "aviso depois do resumo:\n{s}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn slash_anime_contra_realista_nao_avisa_unicidade() {
    let dir = pasta_temp("unicidade-estilos");
    let o = glint_em(&dir, &["run", texto(&do_repo("exemplos/slash.glint")), "--saida", "anime"]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    let o = glint_em(&dir, &["run", texto(&do_repo("criacao/receitas/slash_realista.glint")), "--saida", "realista"]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    assert!(!stdout(&o).contains("AVISO unicidade"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn custo_avisa_luzes_demais_sem_bloquear() {
    let dir = pasta_temp("custo-luzes");
    let mut fonte = String::from("effect luzes\nAttachment a on root\n");
    for k in 0..5 {
        fonte.push_str(&format!("PointLight l{k} in a {{ Brightness = 1 }}\n"));
    }
    let arquivo = dir.join("luzes.glint");
    std::fs::write(&arquivo, fonte).unwrap();
    let o = glint_em(&dir, &["run", texto(&arquivo), "--saida", "saida"]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    assert!(stdout(&o).contains("AVISO custo: 5 PointLight"), "{}", stdout(&o));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn criacao_receita_com_estilo_imprime_partida() {
    let o = glint(&["criacao", "receita", "slash", "--style", "anime"]);
    assert_eq!(codigo(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("partida"), "{s}");
    assert!(s.contains("effect slash_azul"), "{s}");
}

#[test]
fn criacao_receita_estilo_inexistente_lista_os_que_existem() {
    let o = glint(&["criacao", "receita", "slash", "--style", "pixel"]);
    assert_eq!(codigo(&o), 1);
    let e = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(e.contains("anime") && e.contains("realista"), "{e}");
}

#[test]
fn criacao_spec_topico_lista_principios_e_receitas() {
    let o = glint(&["spec", "--topic", "criacao"]);
    assert_eq!(codigo(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("pico-primeiro-quarto"), "{s}");
    assert!(s.contains("slash"), "{s}");
}

#[test]
fn criacao_pasta_inexistente_sai_1() {
    let o = Command::new(env!("CARGO_BIN_EXE_glint"))
        .args(["criacao", "principio", "pico-primeiro-quarto"])
        .env("GLINT_CRIACAO", "pasta_que_nao_existe_glint")
        .output()
        .expect("não consegui rodar o glint");
    assert_eq!(codigo(&o), 1);
    let e = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(e.contains("Criação desligada ou não encontrada"), "{e}");
}

fn gravar_rgba(caminho: &Path, w: u32, h: u32, rgba: &[u8]) {
    let arq = std::fs::File::create(caminho).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(arq), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn ler_rgba(caminho: &Path) -> (usize, usize, Vec<u8>) {
    let arq = std::io::BufReader::new(std::fs::File::open(caminho).unwrap());
    let mut leitor = png::Decoder::new(arq).read_info().unwrap();
    let mut buf = vec![0; leitor.output_buffer_size().unwrap()];
    let info = leitor.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (info.width as usize, info.height as usize, buf)
}

/// Quadro quadrado: cinza `g` dentro de uma margem de 4 px, transparente fora.
fn quadro_cinza(lado: u32, g: u8) -> Vec<u8> {
    let mut v = Vec::new();
    for y in 0..lado {
        for x in 0..lado {
            let dentro = (4..lado - 4).contains(&x) && (4..lado - 4).contains(&y);
            v.extend(if dentro { [g, g, g, 255] } else { [0, 0, 0, 0] });
        }
    }
    v
}

/// Quadro 32x32 com forma própria (quadrado, disco, cruz, triângulo), cinza `g`. Formas
/// diferentes para a folha passar na checagem de mudança de forma. As formas são simétricas
/// em torno do centro (15,5), com margem de 4 px nas quatro bordas.
fn quadro_forma(k: usize, g: u8) -> Vec<u8> {
    let dentro = |x: i32, y: i32| {
        // Coordenadas dobradas: o centro do quadro fica em 0 e o passo é 2 px.
        let (dx, dy) = (2 * x - 31, 2 * y - 31);
        match k {
            0 => (4..28).contains(&x) && (4..28).contains(&y),
            1 => dx * dx + dy * dy <= 529,
            2 => (dx.abs() <= 8 && (4..28).contains(&y)) || (dy.abs() <= 8 && (4..28).contains(&x)),
            _ => (4..28).contains(&y) && dx.abs() <= y - 3,
        }
    };
    let mut v = Vec::new();
    for y in 0..32 {
        for x in 0..32 {
            v.extend(if dentro(x, y) { [g, g, g, 255] } else { [0, 0, 0, 0] });
        }
    }
    v
}

#[test]
fn tex_importar_grade_2x2_em_ordem_de_linha() {
    let dir = pasta_temp("tex-importar-grade");
    let mut nomes = Vec::new();
    for k in 0..4usize {
        let p = dir.join(format!("q{k}.png"));
        gravar_rgba(&p, 32, 32, &quadro_forma(k, 40 + 50 * k as u8));
        nomes.push(texto(&p).to_string());
    }
    let saida = dir.join("folha.png");
    let mut args = vec!["tex", "importar", texto(&saida), "--grid", "2x2"];
    args.extend(nomes.iter().map(String::as_str));
    let o = glint(&args);
    assert_eq!(codigo(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));

    let (w, h, rgba) = ler_rgba(&saida);
    assert_eq!((w, h), (64, 64));
    let pixel = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };
    for k in 0..4usize {
        let (ox, oy) = ((k % 2) * 32, (k / 2) * 32);
        let g = 40 + 50 * k as u8;
        assert_eq!(pixel(ox + 16, oy + 16), [g, g, g, 255], "quadro {}", k + 1);
        assert_eq!(pixel(ox, oy)[3], 0, "canto do quadro {} deveria ser transparente", k + 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_importar_preto_branco_recupera_alfa_e_cor() {
    let dir = pasta_temp("tex-importar-pb");
    let preto = dir.join("p.png");
    let branco = dir.join("b.png");
    // Pixel vermelho com alfa 0.5: sobre preto (0.5,0,0), sobre branco (1,0.5,0.5).
    gravar_rgba(&preto, 1, 1, &[128, 0, 0, 255]);
    gravar_rgba(&branco, 1, 1, &[255, 128, 128, 255]);
    let saida = dir.join("folha.png");
    let o = glint(&[
        "tex", "importar", texto(&saida), "--grid", "1x1", "--preto", texto(&preto), "--branco", texto(&branco),
    ]);
    // Um pixel vermelho visível dispara a regra de moderação do validador (Erro): a folha sai
    // com código 1 mesmo com alfa e cor certos. Por isso a asserção é 1, e não 0.
    assert_eq!(codigo(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("moderar"), "{}", stdout(&o));

    let (_, _, rgba) = ler_rgba(&saida);
    let alfa = rgba[3] as f32 / 255.0;
    assert!((alfa - 0.5).abs() <= 0.01, "alfa {alfa}");
    for (c, esperado) in [(0, 1.0f32), (1, 0.0), (2, 0.0)] {
        let cor = rgba[c] as f32 / 255.0;
        assert!((cor - esperado).abs() <= 0.02, "canal {c}: {cor}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_importar_folha_com_erro_sai_1() {
    let dir = pasta_temp("tex-importar-erro");
    let mut nomes = Vec::new();
    for k in 0..4 {
        let p = dir.join(format!("q{k}.png"));
        // Quatro quadros de mesma forma: a folha gravada tem Erro (não muda de forma).
        gravar_rgba(&p, 32, 32, &quadro_cinza(32, 100));
        nomes.push(texto(&p).to_string());
    }
    let saida = dir.join("folha.png");
    let mut args = vec!["tex", "importar", texto(&saida), "--grid", "2x2"];
    args.extend(nomes.iter().map(String::as_str));
    let o = glint(&args);
    assert_eq!(codigo(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("não de forma"), "{}", stdout(&o));
    assert!(saida.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tex_importar_quadros_a_mais_sai_2() {
    let dir = pasta_temp("tex-importar-excesso");
    let mut nomes = Vec::new();
    for k in 0..5u8 {
        let p = dir.join(format!("q{k}.png"));
        gravar_rgba(&p, 32, 32, &quadro_cinza(32, 100));
        nomes.push(texto(&p).to_string());
    }
    let saida = dir.join("folha.png");
    let mut args = vec!["tex", "importar", texto(&saida), "--grid", "2x2"];
    args.extend(nomes.iter().map(String::as_str));
    let o = glint(&args);
    assert_eq!(codigo(&o), 2, "{}", stdout(&o));
    assert!(!String::from_utf8_lossy(&o.stderr).is_empty());
    assert!(!saida.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

use rbx_dom_weak::types::{Ref, Variant};
use rbx_dom_weak::{Instance, InstanceBuilder, WeakDom};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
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
    let o = glint(&["check", "examples/slash_m0.glint"]);
    assert_eq!(codigo(&o), 0);
    assert_eq!(stdout(&o), "");
}

#[test]
fn check_arquivo_com_erros_sai_1_e_aponta_tudo() {
    let o = glint(&["check", "examples/errors_m0.glint"]);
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
    let fonte = Path::new(env!("CARGO_MANIFEST_DIR")).join("creation/textures/magic_circle.glint");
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
fn tex_out_color_sai_0_sem_erro_de_tingida() {
    let dir = pasta_temp("tex-color");
    let fonte = dir.join("t.glint");
    std::fs::write(
        &fonte,
        "tex t 128 grid 1x1\n\
         shape a = circle(r = 0.2)\n\
         out body = color(blur(a, 6px), #00FF00@0, #FFFF00@1)\n",
    )
    .unwrap();
    let saida = dir.join("saida");
    let o = glint(&["tex", texto(&fonte), "--saida", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    assert!(!stdout(&o).contains("tingida"), "{}", stdout(&o));
    assert!(saida.join("t_body.png").exists());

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
    std::fs::write(&fonte, "effect teste\ntexture corte = tex/cut.glint\n").unwrap();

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
    std::fs::write(&fonte, "effect teste\ntexture corte = tex/cut.glint\n").unwrap();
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
    std::fs::write(&fonte, "effect teste\ntexture corte = tex/cut.glint\n").unwrap();

    // a textura base (`corte`) é válida, mas a camada não pode carregar `=`, espaço ou quebra de linha
    for ruim in ["corte.a=b", "corte.x y", "corte.x\ny"] {
        let o = glint(&["assets", "ligar", texto(&fonte), ruim, "5"]);
        assert_eq!(codigo(&o), 2, "{ruim:?}: {}", stdout(&o));
        assert!(!dir.join("assets.txt").exists(), "gravou com {ruim:?}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_slash_m0_gera_previa_e_numeros() {
    let dir = pasta_temp("run-slash");
    let saida = dir.join("saida");
    let o = glint(&["run", "examples/slash_m0.glint", "--saida", texto(&saida)]);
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
        let o = glint(&["run", "examples/slash_m0.glint", "--saida",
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
        "examples/trail_arm.glint",
        "--saida",
        texto(&saida),
        "--trilha",
        "examples/arm_track.csv",
    ]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    // Sem a trilha a mão fica parada e o Trail não grava nada; o pico só aparece se ela andou.
    let fala = stdout(&o);
    let pico = fala.split("pico ").nth(1).and_then(|r| r.split('%').next()).and_then(|n| n.trim().parse::<f64>().ok());
    assert!(pico.is_some_and(|p| p > 0.0), "{fala}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_fundo_escuro_e_camera_sai_0() {
    let dir = pasta_temp("run-camera");
    let saida = dir.join("saida");
    let o = glint(&["run", "examples/slash.glint", "--fundo", "escuro", "--camera", "0,3,8:0,1.5,-3:60", "--saida", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_camera_mal_formada_ou_fundo_invalido_sai_2() {
    for args in [["--camera", "1,2"], ["--camera", "1,2,3:0,0,0:abc"], ["--camera", "1,2,3:0,0,0:60:9"], ["--camera", "1,1,1:1,1,1"], ["--fundo", "azul"]] {
        let o = glint(&["run", "examples/slash.glint", args[0], args[1]]);
        assert_eq!(codigo(&o), 2, "{args:?}: {}", stdout(&o));
    }
}

/// Roda o glint com `dir` como pasta atual (é ali que nasce `.glint/`, o acervo de impressões).
/// A Criação é a do repositório (GLINT_CRIACAO), para o `.glint/config` de `dir` decidir sozinho.
fn glint_em(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_glint"))
        .current_dir(dir)
        .env("GLINT_CRIACAO", Path::new(env!("CARGO_MANIFEST_DIR")).join("creation"))
        .args(args)
        .output()
        .expect("não consegui rodar o glint")
}

/// Caminho de um arquivo do repositório.
fn do_repo(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// Cópia do slash anime com outro nome. As texturas viram caminho absoluto, porque a cópia não
/// mora em `examples/`.
fn copia_do_slash(dir: &Path, nome: &str) -> PathBuf {
    let tex = texto_barra(&do_repo("examples/tex"));
    let fonte = std::fs::read_to_string(do_repo("examples/slash.glint"))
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
    let o = glint_em(&dir, &["run", texto(&do_repo("examples/slash.glint")), "--saida", "s1"]);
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
fn slash_anime_contra_realistic_nao_avisa_unicidade() {
    let dir = pasta_temp("unicidade-estilos");
    let o = glint_em(&dir, &["run", texto(&do_repo("examples/slash.glint")), "--saida", "anime"]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    let o = glint_em(&dir, &["run", texto(&do_repo("creation/recipes/slash_realistic.glint")), "--saida", "realistic"]);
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
    assert!(e.contains("anime") && e.contains("realistic"), "{e}");
}

#[test]
fn criacao_spec_topico_lista_principios_e_receitas() {
    let o = glint(&["spec", "--topic", "criacao"]);
    assert_eq!(codigo(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("peak-in-first-quarter"), "{s}");
    assert!(s.contains("slash"), "{s}");
}

#[test]
fn criacao_pasta_inexistente_sai_1() {
    let o = Command::new(env!("CARGO_BIN_EXE_glint"))
        .args(["criacao", "principio", "peak-in-first-quarter"])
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

/// Slash numa pasta temporária, com as três texturas ligadas a ids (`assets ligar`), como o --luau.
fn slash_com_ids(dir: &Path) -> PathBuf {
    let caminho = copia_do_slash(dir, "slash_rbx");
    for (tex, id) in [("corte", "1001"), ("vento", "1002"), ("spec", "1003")] {
        let o = glint(&["assets", "ligar", texto(&caminho), tex, id]);
        assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    }
    caminho
}

/// Lê o .rbxmx de volta com o rbx_xml (o mesmo leitor que o teste usa para conferir a ida e volta).
fn le_rbxmx(p: &Path) -> WeakDom {
    let f = std::fs::File::open(p).expect("o export gravou o .rbxmx");
    rbx_xml::from_reader_default(f).expect("o .rbxmx lê de volta")
}

/// Valor de uma prop da instância (o banco indexa por Ustr).
fn prop<'a>(i: &'a Instance, nome: &str) -> Option<&'a Variant> {
    i.properties.get(&rbx_dom_weak::ustr(nome))
}

/// Instância pela classe e pelo nome, em qualquer nível do arquivo.
fn acha<'a>(dom: &'a WeakDom, classe: &str, nome: &str) -> &'a Instance {
    dom.descendants()
        .find(|i| i.class.as_str() == classe && i.name == nome)
        .unwrap_or_else(|| panic!("falta {classe} `{nome}` no .rbxmx"))
}

#[test]
fn export_rbxmx_slash_volta_com_emissor_luz_e_modulo() {
    let dir = pasta_temp("rbxmx-slash");
    let glint_arq = slash_com_ids(&dir);
    let saida = dir.join("slash.rbxmx");
    let o = glint(&["export", texto(&glint_arq), "--rbxmx", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));

    let dom = le_rbxmx(&saida);
    let core = acha(&dom, "ParticleEmitter", "core");
    assert_eq!(prop(core, "Rate"), Some(&Variant::Float32(0.0)));
    let Some(Variant::NumberRange(vida)) = prop(core, "Lifetime") else {
        panic!("Lifetime do core não é NumberRange: {:?}", prop(core, "Lifetime"));
    };
    assert!((vida.min - 0.25).abs() < 1e-6 && (vida.max - 0.3).abs() < 1e-6, "{vida:?}");

    let flash = acha(&dom, "PointLight", "flash");
    assert_eq!(prop(flash, "Range"), Some(&Variant::Float32(10.0)));
    // Color3 (azul.2 = #7FD4FF) e Enum lidos de volta com o tipo do banco.
    let Some(Variant::Color3(cor)) = prop(flash, "Color") else {
        panic!("Color do flash não é Color3: {:?}", prop(flash, "Color"));
    };
    assert!((cor.r - 127.0 / 255.0).abs() < 1e-3 && (cor.g - 212.0 / 255.0).abs() < 1e-3 && cor.b > 0.99, "{cor:?}");
    let orient = rbx_reflection_database::get_bundled()
        .enums
        .get("ParticleOrientation")
        .and_then(|e| e.items.get("VelocityPerpendicular"))
        .copied()
        .expect("item do banco");
    assert_eq!(prop(core, "Orientation"), Some(&Variant::Enum(rbx_dom_weak::types::Enum::from_u32(orient))));

    // Attachment `centro` grava CFrame com o `at (0, 1.5, -3)`: Position não sobrevive ao .rbxmx.
    let centro = acha(&dom, "Attachment", "centro");
    let Some(Variant::CFrame(cf)) = prop(centro, "CFrame") else {
        panic!("CFrame do centro não é CFrame: {:?}", prop(centro, "CFrame"));
    };
    let p = cf.position;
    assert!(p.x.abs() < 1e-6 && (p.y - 1.5).abs() < 1e-6 && (p.z + 3.0).abs() < 1e-6, "{p:?}");

    let modulo = acha(&dom, "ModuleScript", "Efeito");
    let Some(Variant::String(fonte)) = prop(modulo, "Source") else {
        panic!("Source do Efeito não é texto");
    };
    assert!(fonte.contains("function M.play"), "{fonte}");

    // Âncora usada pelo efeito (root, onde está o centro): Part invisível e ancorada, dentro de Modelo.
    let ancora = acha(&dom, "Part", "Ancora_root");
    assert_eq!(prop(ancora, "Transparency"), Some(&Variant::Float32(1.0)));
    assert_eq!(prop(ancora, "Anchored"), Some(&Variant::Bool(true)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_rbxmx_marco2_beam_aponta_para_o_attachment_mao() {
    let dir = pasta_temp("rbxmx-marco2");
    let saida = dir.join("marco2.rbxmx");
    let o = glint(&["export", texto(&do_repo("examples/milestone2.glint")), "--rbxmx", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));

    let dom = le_rbxmx(&saida);
    let feixe = acha(&dom, "Beam", "feixe");
    let Some(Variant::Ref(a0)) = prop(feixe, "Attachment0") else {
        panic!("Attachment0 do feixe não é Ref: {:?}", prop(feixe, "Attachment0"));
    };
    let alvo = dom.get_by_ref(*a0).expect("a Ref aponta para uma instância do arquivo");
    assert_eq!((alvo.class.as_str(), alvo.name.as_str()), ("Attachment", "mao"));

    // ColorSequence [0:#FFFFFF, 1:#7FD4FF] lida de volta: dois pontos, o último com o azul certo.
    let Some(Variant::ColorSequence(cs)) = prop(feixe, "Color") else {
        panic!("Color do feixe não é ColorSequence: {:?}", prop(feixe, "Color"));
    };
    assert_eq!(cs.keypoints.len(), 2);
    let fim = cs.keypoints[1].color;
    assert!((cs.keypoints[1].time - 1.0).abs() < 1e-6, "{:?}", cs.keypoints[1].time);
    assert!((fim.r - 127.0 / 255.0).abs() < 1e-3 && (fim.g - 212.0 / 255.0).abs() < 1e-3, "{fim:?}");

    // Part `centro` no `at (0, 1.5, -3)` como CFrame, como o Attachment.
    let centro = acha(&dom, "Part", "centro");
    let Some(Variant::CFrame(cf)) = prop(centro, "CFrame") else {
        panic!("CFrame da Part não é CFrame: {:?}", prop(centro, "CFrame"));
    };
    assert!((cf.position.y - 1.5).abs() < 1e-6 && (cf.position.z + 3.0).abs() < 1e-6, "{:?}", cf.position);

    // Efeito de tela fica na pasta Camera, dentro de Modelo.
    acha(&dom, "Folder", "Camera");
    acha(&dom, "ColorCorrectionEffect", "cor");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_rbxmx_textura_sem_id_sai_1_e_nao_grava() {
    let dir = pasta_temp("rbxmx-sem-id");
    let glint_arq = copia_do_slash(&dir, "sem_id");
    let saida = dir.join("sem_id.rbxmx");
    let o = glint(&["export", texto(&glint_arq), "--rbxmx", texto(&saida)]);
    assert_eq!(codigo(&o), 1, "{}", stdout(&o));
    assert!(stdout(&o).contains("textura `corte` sem id: rode glint assets ligar"), "{}", stdout(&o));
    assert!(!saida.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Linha do .glint que começa por `prefixo`.
fn linha_de<'a>(fonte: &'a str, prefixo: &str) -> &'a str {
    fonte.lines().find(|l| l.starts_with(prefixo)).unwrap_or_else(|| panic!("falta `{prefixo}`:\n{fonte}"))
}

#[test]
fn import_marco2_volta_com_check_limpo_e_props_fora_do_padrao() {
    let dir = pasta_temp("import-marco2");
    let rbxmx = dir.join("marco2.rbxmx");
    let o = glint(&["export", texto(&do_repo("examples/milestone2.glint")), "--rbxmx", texto(&rbxmx)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    let saida = dir.join("marco2_volta.glint");
    let o = glint(&["import", texto(&rbxmx), "-o", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let aviso = String::from_utf8_lossy(&o.stderr);
    assert!(
        aviso.contains("textura rbxassetid://1: sem arquivo para a prévia; ligue uma textura com glint assets ligar"),
        "{aviso}"
    );

    let c = glint(&["check", texto(&saida)]);
    assert_eq!(codigo(&c), 0, "{}", stdout(&c));
    assert!(!stdout(&c).contains("ERRO"), "{}", stdout(&c));

    let fonte = std::fs::read_to_string(&saida).unwrap();
    assert!(fonte.starts_with("effect marco2\nstyle livre\n"), "{fonte}");
    assert!(fonte.contains("# linha do tempo: veja o ModuleScript Efeito (não importada)"), "{fonte}");
    assert!(!fonte.contains("Ancora_"), "{fonte}");
    // Âncoras vêm das Parts Ancora_ (hand, weapon.tip, root) ou viram world, com a posição.
    assert!(linha_de(&fonte, "Attachment mao").starts_with("Attachment mao on hand at (0, 0, 0)"), "{fonte}");
    assert!(linha_de(&fonte, "Attachment ponta").starts_with("Attachment ponta on weapon.tip at"), "{fonte}");
    assert!(linha_de(&fonte, "Part centro").starts_with("Part centro on world at (0, 1.5, -3)"), "{fonte}");
    // Props fora do padrão voltam; as iguais ao padrão do banco (Segments, Scale, Size do Bloom...) não.
    let beam = linha_de(&fonte, "Beam feixe in mao");
    for trecho in ["Width0 = 0.2", "Color = [0:#FFFFFF, 1:#7FD4FF]", "Transparency = [0:0, 1:0.5]", "Attachment1 = ponta"] {
        assert!(beam.contains(trecho), "{beam}");
    }
    assert!(!beam.contains("Segments") && !beam.contains("LightInfluence"), "{beam}");
    assert_eq!(linha_de(&fonte, "Highlight destaque"), "Highlight destaque on target", "{fonte}");
    let cor = linha_de(&fonte, "ColorCorrectionEffect cor on camera");
    for trecho in ["Brightness = 0.05", "Contrast = 0.1", "Saturation = 0.1"] {
        assert!(cor.contains(trecho), "{cor}");
    }
    let bloom = linha_de(&fonte, "BloomEffect brilho on camera");
    assert!(bloom.contains("Intensity = 0.5") && bloom.contains("Threshold = 0.9"), "{bloom}");
    assert!(linha_de(&fonte, "SpecialMesh esfera in centro").contains("MeshType = Sphere"), "{fonte}");
    assert!(linha_de(&fonte, "Decal marca in centro").contains("Texture = rbxassetid://1"), "{fonte}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_classe_desconhecida_vira_comentario_e_aviso() {
    let dir = pasta_temp("import-desconhecida");
    let rbxmx = dir.join("x.rbxmx");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let raiz = dom.root_ref();
    let pasta = dom.insert(raiz, InstanceBuilder::new("Folder").with_name("x"));
    let modelo = dom.insert(pasta, InstanceBuilder::new("Folder").with_name("Modelo"));
    let ancora = dom.insert(modelo, InstanceBuilder::new("Part").with_name("Ancora_root"));
    dom.insert(ancora, InstanceBuilder::new("Sound").with_name("passos"));
    let mut f = std::fs::File::create(&rbxmx).unwrap();
    rbx_xml::to_writer_default(&mut f, &dom, &[pasta]).unwrap();
    drop(f);

    let saida = dir.join("x.glint");
    let o = glint(&["import", texto(&rbxmx), "-o", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let fonte = std::fs::read_to_string(&saida).unwrap();
    assert!(fonte.starts_with("effect x\n"), "{fonte}");
    assert!(fonte.contains("# ignorado: Sound passos\n"), "{fonte}");
    let aviso = String::from_utf8_lossy(&o.stderr);
    assert!(aviso.contains("classe Sound não é aceita pelo Glint; passos ficou de fora"), "{aviso}");
    let c = glint(&["check", texto(&saida)]);
    assert_eq!(codigo(&c), 0, "{}", stdout(&c));
    assert!(!stdout(&c).contains("ERRO"), "{}", stdout(&c));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_nome_com_espaco_recusa_sem_gravar() {
    let dir = pasta_temp("import-nome-invalido");
    let rbxmx = dir.join("marco2.rbxmx");
    let o = glint(&["export", texto(&do_repo("examples/milestone2.glint")), "--rbxmx", texto(&rbxmx)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    // Renomeia a Attachment `mao` para `mao cheia` no modelo.
    let mut dom = rbx_xml::from_reader_default(std::fs::File::open(&rbxmx).unwrap()).unwrap();
    let mao = dom.descendants().find(|i| i.name == "mao").unwrap().referent();
    dom.get_by_ref_mut(mao).unwrap().name = "mao cheia".to_string();
    let mut f = std::fs::File::create(&rbxmx).unwrap();
    rbx_xml::to_writer_default(&mut f, &dom, dom.root().children()).unwrap();
    drop(f);

    let saida = dir.join("volta.glint");
    let o = glint(&["import", texto(&rbxmx), "-o", texto(&saida)]);
    assert_eq!(codigo(&o), 1, "{}", stdout(&o));
    let erro = String::from_utf8_lossy(&o.stderr);
    assert!(erro.contains("Attachment `mao cheia` não é identificador"), "{erro}");
    assert!(!saida.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_particula_em_ancora_ganha_attachment_de_apoio() {
    let dir = pasta_temp("import-ancora-particula");
    let rbxmx = dir.join("x.rbxmx");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let raiz = dom.root_ref();
    let pasta = dom.insert(raiz, InstanceBuilder::new("Folder").with_name("x"));
    let ancora = dom.insert(pasta, InstanceBuilder::new("Part").with_name("Ancora_root"));
    // Emissor direto na Part de âncora ganha um Attachment de apoio no mesmo lugar (aviso avisa).
    dom.insert(ancora, InstanceBuilder::new("ParticleEmitter").with_name("fumaca"));
    let ponta = dom.insert(ancora, InstanceBuilder::new("Attachment").with_name("ponta"));
    dom.insert(ponta, InstanceBuilder::new("ParticleEmitter").with_name("brilho"));
    let mut f = std::fs::File::create(&rbxmx).unwrap();
    rbx_xml::to_writer_default(&mut f, &dom, &[pasta]).unwrap();
    drop(f);

    let saida = dir.join("x.glint");
    let o = glint(&["import", texto(&rbxmx), "-o", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let aviso = String::from_utf8_lossy(&o.stderr);
    assert!(
        aviso.contains("ParticleEmitter fumaca: pai Ancora_root não é Attachment; Attachment fumaca_ponto criado para ele"),
        "{aviso}"
    );

    let fonte = std::fs::read_to_string(&saida).unwrap();
    assert_eq!(linha_de(&fonte, "Attachment fumaca_ponto"), "Attachment fumaca_ponto on root at (0, 0, 0)", "{fonte}");
    assert_eq!(linha_de(&fonte, "layer fumaca:"), "layer fumaca: ParticleEmitter in fumaca_ponto", "{fonte}");
    assert!(linha_de(&fonte, "Attachment ponta").starts_with("Attachment ponta on root at"), "{fonte}");
    assert!(linha_de(&fonte, "layer brilho:").starts_with("layer brilho: ParticleEmitter in ponta"), "{fonte}");

    let c = glint(&["check", texto(&saida)]);
    assert_eq!(codigo(&c), 0, "{}", stdout(&c));
    assert!(!stdout(&c).contains("ERRO"), "{}", stdout(&c));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Monta um .rbxmx com `dom` (já montado) e devolve o caminho.
fn grava_rbxmx(dir: &Path, dom: &WeakDom, pastas: &[Ref]) -> PathBuf {
    let caminho = dir.join("x.rbxmx");
    let mut f = std::fs::File::create(&caminho).unwrap();
    rbx_xml::to_writer_default(&mut f, dom, pastas).unwrap();
    caminho
}

/// Roda `import -o` e confere que o .glint gravado não tem Erro no check. Devolve o texto.
fn importa_limpo(rbxmx: &Path, saida: &Path) -> String {
    let o = glint(&["import", texto(rbxmx), "-o", texto(saida)]);
    assert_eq!(codigo(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let c = glint(&["check", texto(saida)]);
    assert!(!stdout(&c).contains("ERRO"), "{}", stdout(&c));
    std::fs::read_to_string(saida).unwrap()
}

#[test]
fn import_filho_de_objeto_ignorado_tambem_fica_de_fora() {
    let dir = pasta_temp("import-filho-ignorado");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let raiz = dom.root_ref();
    let pasta = dom.insert(raiz, InstanceBuilder::new("Folder").with_name("x"));
    // Model não é Folder: a Part sai, e o SpecialMesh dentro dela não pode apontar para a Part.
    let modelo = dom.insert(pasta, InstanceBuilder::new("Model").with_name("Modelo"));
    let centro = dom.insert(modelo, InstanceBuilder::new("Part").with_name("centro"));
    dom.insert(centro, InstanceBuilder::new("SpecialMesh").with_name("esfera"));
    let rbxmx = grava_rbxmx(&dir, &dom, &[pasta]);

    let saida = dir.join("x.glint");
    let fonte = importa_limpo(&rbxmx, &saida);
    assert!(fonte.contains("# ignorado: Part centro\n"), "{fonte}");
    assert!(fonte.contains("# ignorado: SpecialMesh esfera\n"), "{fonte}");
    assert!(!fonte.contains("in centro"), "{fonte}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_ancora_fora_da_lista_fica_de_fora_com_aviso() {
    let dir = pasta_temp("import-ancora-fora");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let raiz = dom.root_ref();
    let pasta = dom.insert(raiz, InstanceBuilder::new("Folder").with_name("x"));
    let ancora = dom.insert(pasta, InstanceBuilder::new("Part").with_name("Ancora_foo"));
    dom.insert(ancora, InstanceBuilder::new("Attachment").with_name("a"));
    let rbxmx = grava_rbxmx(&dir, &dom, &[pasta]);

    let saida = dir.join("x.glint");
    let o = glint(&["import", texto(&rbxmx), "-o", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", String::from_utf8_lossy(&o.stderr));
    let aviso = String::from_utf8_lossy(&o.stderr);
    assert!(aviso.contains("Ancora_foo não é âncora do Glint"), "{aviso}");
    let fonte = std::fs::read_to_string(&saida).unwrap();
    assert!(fonte.contains("# ignorado: Attachment a\n"), "{fonte}");
    assert!(!fonte.contains("on foo"), "{fonte}");
    let c = glint(&["check", texto(&saida)]);
    assert_eq!(codigo(&c), 0, "{}", stdout(&c));
    assert!(!stdout(&c).contains("ERRO"), "{}", stdout(&c));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_particula_em_part_ganha_attachment_no_lugar_da_part() {
    let dir = pasta_temp("import-particula-part");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let raiz = dom.root_ref();
    let pasta = dom.insert(raiz, InstanceBuilder::new("Folder").with_name("x"));
    let modelo = dom.insert(pasta, InstanceBuilder::new("Folder").with_name("Modelo"));
    let p = dom.insert(modelo, InstanceBuilder::new("Part").with_name("p"));
    dom.insert(p, InstanceBuilder::new("ParticleEmitter").with_name("e"));
    let rbxmx = grava_rbxmx(&dir, &dom, &[pasta]);

    let saida = dir.join("x.glint");
    let fonte = importa_limpo(&rbxmx, &saida);
    assert_eq!(linha_de(&fonte, "Attachment e_ponto"), "Attachment e_ponto on world at (0, 0, 0)", "{fonte}");
    assert_eq!(linha_de(&fonte, "layer e:"), "layer e: ParticleEmitter in e_ponto", "{fonte}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_beam_com_attachment_que_ficou_de_fora_recusa() {
    let dir = pasta_temp("import-beam-recusa");
    let mut dom = WeakDom::new(InstanceBuilder::new("DataModel"));
    let raiz = dom.root_ref();
    let pasta = dom.insert(raiz, InstanceBuilder::new("Folder").with_name("x"));
    // O Attachment `a` está num Model (fica de fora); o Beam dele aponta para `a` e não tem como ficar válido.
    let modelo = dom.insert(pasta, InstanceBuilder::new("Model").with_name("Modelo"));
    let a = dom.insert(modelo, InstanceBuilder::new("Attachment").with_name("a"));
    let p = dom.insert(pasta, InstanceBuilder::new("Part").with_name("p"));
    dom.insert(
        p,
        InstanceBuilder::new("Beam")
            .with_name("b")
            .with_property("Attachment0", Variant::Ref(a))
            .with_property("Attachment1", Variant::Ref(a)),
    );
    let rbxmx = grava_rbxmx(&dir, &dom, &[pasta]);

    let saida = dir.join("x.glint");
    let o = glint(&["import", texto(&rbxmx), "-o", texto(&saida)]);
    assert_eq!(codigo(&o), 1, "{}", stdout(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("Beam b sem Attachment0"), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!saida.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Projeto mínimo de subir: um efeito com a textura `corte` (uma folha, `body`) numa pasta própria.
fn projeto_subir(nome: &str) -> PathBuf {
    let dir = pasta_temp(nome);
    std::fs::create_dir_all(dir.join("tex")).unwrap();
    std::fs::write(
        dir.join("tex").join("cut.glint"),
        "tex corte 128 grid 2x2\nshape a = arc(r = 0.3, width = 0.08 -> 0.02, taper = both) | sweep(angle = 0 -> 90)\nout body = a\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("efeito.glint"),
        "effect teste\ntexture corte = tex/cut.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = corte }\n",
    )
    .unwrap();
    dir
}

/// `glint assets subir` com o ambiente de credenciais limpo; `envs` põe o que o teste quer.
fn subir_em(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_glint"));
    c.current_dir(dir)
        .env_remove("API_para_assets")
        .env_remove("ROBLOX_CREATOR_ID")
        .env_remove("GLINT_API_BASE")
        .arg("assets")
        .arg("subir")
        .args(args);
    for (k, v) in envs {
        c.env(k, v);
    }
    c.output().expect("não consegui rodar o glint")
}

/// Servidor HTTP mínimo: o POST de criação responde a operação e o GET dela responde pronta, com um id
/// novo a cada GET (987, 988, ...). Atende duas conexões por envio (POST e GET) e depois fecha.
fn servidor_falso(envios: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut ids = 986u32;
        for stream in listener.incoming().take(2 * envios) {
            let mut s = stream.unwrap();
            let mut leitor = BufReader::new(s.try_clone().unwrap());
            let mut linha = String::new();
            leitor.read_line(&mut linha).unwrap();
            let metodo = linha.split_whitespace().next().unwrap_or("").to_string();
            let mut tamanho = 0usize;
            loop {
                let mut h = String::new();
                leitor.read_line(&mut h).unwrap();
                if h.trim_end().is_empty() {
                    break;
                }
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                    tamanho = v.trim().parse().unwrap();
                }
            }
            let mut corpo_pedido = vec![0u8; tamanho];
            leitor.read_exact(&mut corpo_pedido).unwrap();
            let resposta = if metodo == "POST" {
                r#"{"path":"operations/abc"}"#.to_string()
            } else {
                ids += 1;
                format!(r#"{{"done":true,"response":{{"assetId":"{ids}","moderationResult":{{"moderationState":"Approved"}}}}}}"#)
            };
            write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resposta}",
                resposta.len()
            )
            .unwrap();
        }
    });
    base
}

#[test]
fn assets_subir_envia_espera_e_liga_o_id() {
    let dir = projeto_subir("assets-subir-rede");
    let base = servidor_falso(1);
    let o = subir_em(
        &dir,
        &["efeito.glint"],
        &[("API_para_assets", "teste"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", &base)],
    );
    assert_eq!(codigo(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("corte: rbxassetid://987 (moderação: Approved)"), "{}", stdout(&o));
    let ids = std::fs::read_to_string(dir.join("assets.txt")).unwrap();
    assert!(ids.contains("corte = rbxassetid://987"), "{ids}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_subir_seco_nao_usa_a_rede_nem_mostra_a_chave() {
    let dir = projeto_subir("assets-subir-seco");
    // Porta 9 (descarte) não responde: se o --seco tentasse a rede, falharia.
    let o = subir_em(
        &dir,
        &["efeito.glint", "--seco"],
        &[("API_para_assets", "segredo-xq7"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", "http://127.0.0.1:9")],
    );
    assert_eq!(codigo(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("subiria:") && s.contains("como `teste_corte_body` (chave corte)"), "{s}");
    let todo = format!("{s}{}", String::from_utf8_lossy(&o.stderr));
    assert!(!todo.contains("segredo-xq7"), "{todo}");
    assert!(!dir.join("assets.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_subir_sem_credencial_sai_1_e_diz_o_nome() {
    let dir = projeto_subir("assets-subir-sem-chave");
    let o = subir_em(&dir, &["efeito.glint", "--seco"], &[("ROBLOX_CREATOR_ID", "1")]);
    assert_eq!(codigo(&o), 1, "{}", stdout(&o));
    let e = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(e.contains("API_para_assets") && !e.contains("ROBLOX_CREATOR_ID"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_subir_folha_com_erro_nao_sobe() {
    let dir = pasta_temp("assets-subir-erro");
    std::fs::create_dir_all(dir.join("tex")).unwrap();
    // Raio 0.5 encosta na borda de cada quadro: Erro de margem na folha (a textura lê normal).
    std::fs::write(
        dir.join("tex").join("cut.glint"),
        "tex corte 128 grid 2x2\nshape a = arc(r = 0.5, width = 0.3 -> 0.3, taper = both) | sweep(angle = 0 -> 90)\nout body = a\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("efeito.glint"),
        "effect teste\ntexture corte = tex/cut.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = corte }\n",
    )
    .unwrap();
    // Porta que acabou de fechar: se o filtro deixasse a folha subir, o curl falharia.
    let fechada = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", l.local_addr().unwrap())
    };
    let o = subir_em(
        &dir,
        &["efeito.glint"],
        &[("API_para_assets", "teste"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", &fechada)],
    );
    assert_eq!(codigo(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("NÃO SUBIU  corte"), "{s}");
    assert!(!s.contains("rbxassetid"), "{s}");
    assert!(!dir.join("assets.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_subir_textura_png_nao_sobe_e_sai_1() {
    let dir = projeto_subir("assets-subir-png");
    std::fs::write(
        dir.join("efeito.glint"),
        "effect teste\ntexture x = algo.png\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = x }\n",
    )
    .unwrap();
    // Porta que acabou de fechar: se a textura chegasse à rede, o curl falharia.
    let fechada = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", l.local_addr().unwrap())
    };
    let o = subir_em(
        &dir,
        &["efeito.glint"],
        &[("API_para_assets", "chave-secreta-xyz"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", &fechada)],
    );
    assert_eq!(codigo(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let s = stdout(&o);
    assert!(s.contains("NÃO SUBIU  x"), "{s}");
    let todo = format!("{s}{}", String::from_utf8_lossy(&o.stderr));
    assert!(!todo.contains("chave-secreta-xyz"), "{todo}");
    assert!(!dir.join("assets.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_subir_env_ilegivel_nao_atrapalha_com_variaveis_no_ambiente() {
    let dir = projeto_subir("assets-subir-env-latin1");
    std::fs::write(dir.join(".env"), &[0xffu8, 0xfe]).unwrap();
    let o = subir_em(
        &dir,
        &["efeito.glint", "--seco"],
        &[("API_para_assets", "chave-secreta-xyz"), ("ROBLOX_CREATOR_ID", "1")],
    );
    assert_eq!(codigo(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let todo = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(!todo.contains("chave-secreta-xyz"), "{todo}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_subir_le_env_quando_falta_variavel() {
    let dir = projeto_subir("assets-subir-env");
    std::fs::write(dir.join(".env"), "API_para_assets=chave-secreta-xyz\nROBLOX_CREATOR_ID=1\n").unwrap();
    let o = subir_em(&dir, &["efeito.glint", "--seco"], &[]);
    assert_eq!(codigo(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("subiria:"), "{}", stdout(&o));
    let todo = format!("{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(!todo.contains("chave-secreta-xyz"), "{todo}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Textura `t` com duas folhas (body, glow). A layer `c` usa `t`; a variante `d` usa `t.glow`.
fn efeito_duas_camadas(dir: &Path) {
    std::fs::create_dir_all(dir.join("tex")).unwrap();
    std::fs::write(
        dir.join("tex").join("t.glint"),
        "tex t 128 grid 2x2\nshape a = arc(r = 0.3, width = 0.08 -> 0.02, taper = both) | sweep(angle = 0 -> 90)\nout body = a\nout glow = a\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("efeito.glint"),
        "effect teste\ntexture t = tex/t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = t }\nlayer d: variant c { Texture = t.glow }\n",
    )
    .unwrap();
}

#[test]
fn assets_subir_sobe_cada_camada_usada_e_liga_a_chave() {
    let dir = pasta_temp("assets-subir-camadas");
    efeito_duas_camadas(&dir);
    let creds = [("API_para_assets", "teste"), ("ROBLOX_CREATOR_ID", "1")];
    let seco = subir_em(&dir, &["efeito.glint", "--seco"], &creds);
    assert_eq!(codigo(&seco), 0, "{}{}", stdout(&seco), String::from_utf8_lossy(&seco.stderr));
    let s = stdout(&seco);
    assert!(s.contains("como `teste_t_body` (chave t)") && s.contains("como `teste_t_glow` (chave t.glow)"), "{s}");
    assert!(!dir.join("assets.txt").exists());

    // Dois envios: `t` leva o primeiro id (987) e `t.glow` o segundo (988).
    let base = servidor_falso(2);
    let mut envs = creds.to_vec();
    envs.push(("GLINT_API_BASE", base.as_str()));
    let o = subir_em(&dir, &["efeito.glint"], &envs);
    assert_eq!(codigo(&o), 0, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    let ids = std::fs::read_to_string(dir.join("assets.txt")).unwrap();
    assert!(ids.contains("t = rbxassetid://987") && ids.contains("t.glow = rbxassetid://988"), "{ids}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_rbxmx_textura_de_camada_em_layer_e_variante() {
    let dir = pasta_temp("rbxmx-camadas");
    efeito_duas_camadas(&dir);
    let efeito = dir.join("efeito.glint");
    for (chave, id) in [("t", "1001"), ("t.glow", "1002")] {
        let o = glint(&["assets", "ligar", texto(&efeito), chave, id]);
        assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    }
    let saida = dir.join("efeito.rbxmx");
    let o = glint(&["export", texto(&efeito), "--rbxmx", texto(&saida)]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));

    let dom = le_rbxmx(&saida);
    let layer = acha(&dom, "ParticleEmitter", "c");
    let variante = acha(&dom, "ParticleEmitter", "d");
    // ParticleEmitter.Texture é gravada como TextureContent no .rbxmx (nome de serialização do banco).
    let tex_layer = format!("{:?}", prop(layer, "TextureContent"));
    let tex_variante = format!("{:?}", prop(variante, "TextureContent"));
    assert!(tex_layer.contains("rbxassetid://1001") && !tex_layer.contains("1002"), "{tex_layer}");
    assert!(tex_variante.contains("rbxassetid://1002"), "{tex_variante}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_rbxmx_camada_inexistente_sai_1_e_nao_grava() {
    // `t` tem id, mas `t.nada` não é camada de `t`: sem id próprio, não pode cair no id de `t`.
    let dir = pasta_temp("rbxmx-camada-inexistente");
    efeito_duas_camadas(&dir);
    let efeito = dir.join("efeito.glint");
    let o = glint(&["assets", "ligar", texto(&efeito), "t", "1001"]);
    assert_eq!(codigo(&o), 0, "{}", stdout(&o));
    for fonte in [
        "effect teste\ntexture t = tex/t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = t.nada }\n",
        "effect teste\ntexture t = tex/t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = t }\nlayer d: variant c { Texture = t.nada }\n",
    ] {
        std::fs::write(&efeito, fonte).unwrap();
        let saida = dir.join("efeito.rbxmx");
        let o = glint(&["export", texto(&efeito), "--rbxmx", texto(&saida)]);
        assert_ne!(codigo(&o), 0, "{}", stdout(&o));
        assert!(stdout(&o).contains("textura `t.nada` sem id"), "{}", stdout(&o));
        assert!(!stdout(&o).contains("1001") && !saida.exists());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assets_subir_camada_inexistente_nao_envia_e_sai_1() {
    let dir = pasta_temp("assets-subir-camada-inexistente");
    efeito_duas_camadas(&dir);
    std::fs::write(
        dir.join("efeito.glint"),
        "effect teste\ntexture t = tex/t.glint\nAttachment a on root\nlayer c: ParticleEmitter in a { Texture = t.nada }\n",
    )
    .unwrap();
    // Porta fechada: se alguma folha chegasse à rede, o curl falharia com a mensagem dele.
    let fechada = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", l.local_addr().unwrap())
    };
    let o = subir_em(
        &dir,
        &["efeito.glint"],
        &[("API_para_assets", "teste"), ("ROBLOX_CREATOR_ID", "1"), ("GLINT_API_BASE", &fechada)],
    );
    assert_eq!(codigo(&o), 1, "{}{}", stdout(&o), String::from_utf8_lossy(&o.stderr));
    assert!(stdout(&o).contains("NÃO SUBIU  t.nada"), "{}", stdout(&o));
    assert!(!String::from_utf8_lossy(&o.stderr).contains("curl"), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(!dir.join("assets.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn arco_com_layer_replicada_passa_em_check_e_run() {
    let dir = pasta_temp("arco-fogo");
    let caminho = dir.join("fogo_arco.glint");
    std::fs::write(
        &caminho,
        "effect fogo_arco
Attachment tubo[4] on root along arc(c = (0, 1, -3), r = 2, from = -90, to = 90, plane = XY)

layer fogo: ParticleEmitter in tubo[*] {
  Rate = 0, Speed = 0.001, Lifetime = 0.25..0.3
  Size = [0:6, 1:8.5], Transparency = [0:0, 0.7:0, 1:1]
  Color = #FFFFFF, LightEmission = 1, LightInfluence = 0, Brightness = 6
}

timeline {
  0.00  emit fogo 2 sweep 0.02
}
",
    )
    .unwrap();
    let c = glint_em(&dir, &["check", texto(&caminho)]);
    assert_eq!(codigo(&c), 0, "{}", stdout(&c));
    let saida = dir.join("saida");
    let r = glint_em(&dir, &["run", texto(&caminho), "--saida", texto(&saida)]);
    assert_eq!(codigo(&r), 0, "{}", stdout(&r));
    let _ = std::fs::remove_dir_all(&dir);
}

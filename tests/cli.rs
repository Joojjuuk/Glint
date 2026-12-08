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

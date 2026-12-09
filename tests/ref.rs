use std::path::{Path, PathBuf};
use std::process::Command;

/// Caixa branca de 0,8 s a 1,1 s sobre fundo cinza-azulado, gerada pelo próprio ffmpeg.
#[test]
fn ref_add_marca_so_o_intervalo_da_caixa() {
    let dir: PathBuf = std::env::temp_dir().join(format!("glint-ref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("caixa.mp4");

    let gerou = Command::new("ffmpeg")
        .args([
            "-v", "error", "-y", "-f", "lavfi", "-i", "color=c=0x303840:s=320x180:d=2:r=30",
            "-vf", "drawbox=x=120:y=60:w=80:h=60:color=white:t=fill:enable='between(t,0.8,1.1)'",
        ])
        .arg(&video)
        .output()
        .expect("ffmpeg não está no PATH: o teste de referência precisa dele para gerar o vídeo");
    assert!(gerou.status.success(), "ffmpeg falhou: {}", String::from_utf8_lossy(&gerou.stderr));

    let o = Command::new(env!("CARGO_BIN_EXE_glint"))
        .current_dir(&dir)
        .args(["ref", "add", "caixa"])
        .arg(&video)
        .output()
        .expect("não consegui rodar o glint");
    assert_eq!(o.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&o.stderr));

    let json_path = dir.join(".glint").join("refs").join("caixa.json");
    let texto = std::fs::read_to_string(&json_path).expect("JSON da referência não foi gravado");
    let v: serde_json::Value = serde_json::from_str(&texto).unwrap();

    let com_efeito: Vec<f64> = v["frames"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["coverage"].as_f64().unwrap() > 0.01)
        .map(|q| q["t"].as_f64().unwrap())
        .collect();
    assert!(com_efeito.len() >= 5, "só {} quadros com efeito: {com_efeito:?}", com_efeito.len());
    for t in &com_efeito {
        assert!((0.75..=1.15).contains(t), "efeito fora do intervalo da caixa em t={t}");
    }

    assert!(dir.join(".glint").join("refs").join("caixa_sheet.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Flash branco de 0,1 s a 0,3 s sobre fundo escuro, gerado pelo ffmpeg.
#[test]
fn run_com_ref_compara_e_grava_lado_a_lado() {
    let dir: PathBuf = std::env::temp_dir().join(format!("glint-ref-flash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("flash.mp4");

    let gerou = Command::new("ffmpeg")
        .args([
            "-v", "error", "-y", "-f", "lavfi", "-i", "color=c=0x303840:s=320x180:d=2:r=30",
            "-vf", "drawbox=x=120:y=60:w=80:h=60:color=white:t=fill:enable='between(t,0.1,0.3)'",
        ])
        .arg(&video)
        .output()
        .expect("ffmpeg não está no PATH: o teste de referência precisa dele para gerar o vídeo");
    assert!(gerou.status.success(), "ffmpeg falhou: {}", String::from_utf8_lossy(&gerou.stderr));

    let add = Command::new(env!("CARGO_BIN_EXE_glint"))
        .current_dir(&dir)
        .args(["ref", "add", "flash"])
        .arg(&video)
        .output()
        .expect("não consegui rodar o glint");
    assert_eq!(add.status.code(), Some(0), "ref add: {}", String::from_utf8_lossy(&add.stderr));

    let efeito = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join("slash.glint");
    let saida = dir.join("saida");
    let run = Command::new(env!("CARGO_BIN_EXE_glint"))
        .current_dir(&dir)
        .args(["run"])
        .arg(&efeito)
        .args(["--ref", "flash", "--out"])
        .arg(&saida)
        .output()
        .expect("não consegui rodar o glint");
    let texto = String::from_utf8_lossy(&run.stdout).into_owned();
    assert_eq!(run.status.code(), Some(0), "run --ref: stdout {texto} stderr {}", String::from_utf8_lossy(&run.stderr));
    assert!(texto.contains("number of events"), "sem a linha de eventos: {texto}");
    assert!(texto.contains("ΔE"), "sem a linha de ΔE: {texto}");

    let png = saida.join("slash_blue_vs_flash.png");
    assert!(png.exists(), "lado a lado não gravado em {}", png.display());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_com_ref_inexistente_sai_1() {
    let dir: PathBuf = std::env::temp_dir().join(format!("glint-ref-falta-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let efeito = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join("slash.glint");
    let run = Command::new(env!("CARGO_BIN_EXE_glint"))
        .current_dir(&dir)
        .args(["run"])
        .arg(&efeito)
        .args(["--ref", "nao_existe"])
        .output()
        .expect("não consegui rodar o glint");
    assert_eq!(run.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&run.stderr).contains("does not exist"));
    let _ = std::fs::remove_dir_all(&dir);
}

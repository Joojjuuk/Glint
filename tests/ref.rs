use std::path::PathBuf;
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

    let com_efeito: Vec<f64> = v["quadros"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["cobertura"].as_f64().unwrap() > 0.01)
        .map(|q| q["t"].as_f64().unwrap())
        .collect();
    assert!(com_efeito.len() >= 5, "só {} quadros com efeito: {com_efeito:?}", com_efeito.len());
    for t in &com_efeito {
        assert!((0.75..=1.15).contains(t), "efeito fora do intervalo da caixa em t={t}");
    }

    assert!(dir.join(".glint").join("refs").join("caixa_folha.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

//! Pruebas de extremo a extremo de la interfaz de línea de órdenes.

use std::path::{Path, PathBuf};
use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_discarium-cli"))
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "discarium-cli-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = cli().args(args).output().expect("ejecutar discarium-cli");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn make_fixture(path: &Path, label: &str, sectors: &str, extra: &[&str]) {
    let mut args = vec![
        "fixture",
        "--out",
        path.to_str().unwrap(),
        "--sectors",
        sectors,
        "--label",
        label,
    ];
    args.extend_from_slice(extra);
    let (code, stdout, stderr) = run(&args);
    assert_eq!(code, 0, "fixture falló: {stdout} {stderr}");
    assert!(path.is_file());
}

#[test]
fn ciclo_completo_list_probe_image_verify() {
    let tmp = temp_dir("ciclo");
    let img = tmp.join("demo.bin");
    make_fixture(&img, "CLI_PRUEBA", "700", &[]);
    let meta = std::fs::metadata(&img).unwrap();
    assert_eq!(meta.len() % 2352, 0);

    // probe
    let (code, stdout, stderr) = run(&["probe", "--simulate-image", img.to_str().unwrap()]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("CLI_PRUEBA"));
    assert!(stdout.contains("Soportado       : sí"));

    // image
    let out_dir = tmp.join("salida");
    std::fs::create_dir(&out_dir).unwrap();
    let (code, stdout, stderr) = run(&[
        "image",
        "--out",
        out_dir.to_str().unwrap(),
        "--simulate-image",
        img.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{stdout}\n{stderr}");
    assert!(stdout.contains("Preservación completada"));
    let preserved = out_dir.join("CLI_PRUEBA");
    for name in [
        "disco.bin",
        "disco.iso",
        "disco.cue",
        "disco.toc",
        "sectores.csv",
        "metadata.json",
        "INFORME_PRESERVACION.md",
        "SHA256SUMS",
    ] {
        assert!(preserved.join(name).is_file(), "falta {name}");
    }

    // verify
    let (code, stdout, _) = run(&["verify", preserved.to_str().unwrap()]);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("Verificación correcta"));
    assert!(stdout.contains("Manifiesto SHA256SUMS: correcto"));

    // Una segunda digitalización no sobrescribe: crea CLI_PRUEBA-2.
    let (code, stdout, _) = run(&[
        "image",
        "--out",
        out_dir.to_str().unwrap(),
        "--simulate-image",
        img.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    assert!(stdout.contains("CLI_PRUEBA-2"));
    assert!(out_dir.join("CLI_PRUEBA-2").is_dir());

    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn errores_simulados_devuelven_codigo_parcial() {
    let tmp = temp_dir("parcial");
    let img = tmp.join("demo.bin");
    make_fixture(&img, "PARCIAL", "700", &[]);
    let out_dir = tmp.join("salida");
    std::fs::create_dir(&out_dir).unwrap();
    let (code, stdout, _) = run(&[
        "image",
        "--out",
        out_dir.to_str().unwrap(),
        "--simulate-image",
        img.to_str().unwrap(),
        "--simulate-errors",
        "300-360",
    ]);
    assert_eq!(code, 2, "se esperaba salida parcial: {stdout}");
    assert!(stdout.contains("Preservación parcial con errores documentados"));
    let preserved = out_dir.join("PARCIAL");
    let (code, stdout, _) = run(&["verify", preserved.to_str().unwrap()]);
    assert_eq!(code, 0, "{stdout}");
    let csv = std::fs::read_to_string(preserved.join("sectores.csv")).unwrap();
    assert!(csv.contains("ilegible"));
}

#[test]
fn formato_no_soportado_devuelve_codigo_cinco() {
    let tmp = temp_dir("mode2");
    let img = tmp.join("m2.bin");
    make_fixture(&img, "MODE2", "300", &["--mode2"]);
    let out_dir = tmp.join("salida");
    std::fs::create_dir(&out_dir).unwrap();
    let (code, _stdout, stderr) = run(&[
        "image",
        "--out",
        out_dir.to_str().unwrap(),
        "--simulate-image",
        img.to_str().unwrap(),
    ]);
    assert_eq!(code, 5, "stderr: {stderr}");
    assert!(stderr.contains("no soportado"));
    // No se crea ninguna carpeta para un medio no soportado.
    assert_eq!(std::fs::read_dir(&out_dir).unwrap().count(), 0);
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn verify_detecta_alteracion_de_metadata() {
    // El manifiesto ahora cubre metadata.json: alterarlo debe detectarse.
    let tmp = temp_dir("metadata");
    let img = tmp.join("demo.bin");
    make_fixture(&img, "META", "600", &[]);
    let out_dir = tmp.join("salida");
    std::fs::create_dir(&out_dir).unwrap();
    let (code, _, _) = run(&[
        "image",
        "--out",
        out_dir.to_str().unwrap(),
        "--simulate-image",
        img.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    let preserved = out_dir.join("META");
    let manifest = std::fs::read_to_string(preserved.join("SHA256SUMS")).unwrap();
    assert!(manifest.lines().any(|l| l.ends_with("  metadata.json")));
    let meta_path = preserved.join("metadata.json");
    let mut text = std::fs::read_to_string(&meta_path).unwrap();
    text.push(' ');
    std::fs::write(&meta_path, text).unwrap();
    let (code, stdout, _) = run(&["verify", preserved.to_str().unwrap()]);
    assert_eq!(code, 2, "{stdout}");
    assert!(stdout.contains("INCORRECTO"), "{stdout}");
    assert!(stdout.contains("SHA256SUMS"), "{stdout}");
}

#[test]
fn verify_detecta_ausencia_de_metadata_en_manifiesto() {
    let tmp = temp_dir("sin_metadata");
    let img = tmp.join("demo.bin");
    make_fixture(&img, "MANIF", "600", &[]);
    let out_dir = tmp.join("salida");
    std::fs::create_dir(&out_dir).unwrap();
    let (code, _, _) = run(&[
        "image",
        "--out",
        out_dir.to_str().unwrap(),
        "--simulate-image",
        img.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    let preserved = out_dir.join("MANIF");
    let sums = std::fs::read_to_string(preserved.join("SHA256SUMS")).unwrap();
    let sin_meta: String = sums
        .lines()
        .filter(|l| !l.ends_with("  metadata.json"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(sin_meta.lines().count(), 5);
    std::fs::write(preserved.join("SHA256SUMS"), sin_meta).unwrap();
    let (code, stdout, _) = run(&["verify", preserved.to_str().unwrap()]);
    assert_eq!(code, 2, "{stdout}");
    assert!(stdout.contains("INCORRECTO"), "{stdout}");
    assert!(stdout.contains("SHA256SUMS"), "{stdout}");
}

#[test]
fn verify_acepta_manifiesto_historico_de_cinco_entradas() {
    // Compatibilidad: una carpeta antigua (sin el campo manifiesto_con_metadata
    // y con SHA256SUMS de cinco entradas) debe seguir verificando.
    let tmp = temp_dir("historico");
    let img = tmp.join("demo.bin");
    make_fixture(&img, "HIST", "600", &[]);
    let out_dir = tmp.join("salida");
    std::fs::create_dir(&out_dir).unwrap();
    let (code, _, _) = run(&[
        "image",
        "--out",
        out_dir.to_str().unwrap(),
        "--simulate-image",
        img.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    let preserved = out_dir.join("HIST");
    let meta_path = preserved.join("metadata.json");
    let mut meta = std::fs::read_to_string(&meta_path).unwrap();
    assert!(meta.contains("\"manifiesto_con_metadata\": true"));
    meta = meta.replace(",\n  \"manifiesto_con_metadata\": true", "");
    assert!(!meta.contains("manifiesto_con_metadata"));
    std::fs::write(&meta_path, meta).unwrap();
    let sums = std::fs::read_to_string(preserved.join("SHA256SUMS")).unwrap();
    let sin_meta: String = sums
        .lines()
        .filter(|l| !l.ends_with("  metadata.json"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(preserved.join("SHA256SUMS"), sin_meta).unwrap();
    let (code, stdout, stderr) = run(&["verify", preserved.to_str().unwrap()]);
    assert_eq!(code, 0, "{stdout} {stderr}");
    assert!(stdout.contains("Verificación correcta"), "{stdout}");
}

#[test]
fn verify_detecta_alteracion_de_un_archivo() {
    let tmp = temp_dir("manipulado");
    let img = tmp.join("demo.bin");
    make_fixture(&img, "INTEGRIDAD", "600", &[]);
    let out_dir = tmp.join("salida");
    std::fs::create_dir(&out_dir).unwrap();
    let (code, _, _) = run(&[
        "image",
        "--out",
        out_dir.to_str().unwrap(),
        "--simulate-image",
        img.to_str().unwrap(),
    ]);
    assert_eq!(code, 0);
    let preserved = out_dir.join("INTEGRIDAD");
    // Se altera un byte de la ISO manteniendo el tamaño.
    let iso_path = preserved.join("disco.iso");
    let mut data = std::fs::read(&iso_path).unwrap();
    data[100] ^= 0xFF;
    std::fs::write(&iso_path, &data).unwrap();
    let (code, stdout, _) = run(&["verify", preserved.to_str().unwrap()]);
    assert_eq!(code, 2, "{stdout}");
    assert!(stdout.contains("NO"));
    assert!(stdout.contains("disco.iso"));
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn opciones_invalidas_dan_error_de_uso() {
    let tmp = temp_dir("uso");
    let (code, _, stderr) = run(&["image", "--simulate-image", "/no/existe.bin"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("--out"));
    let (code, stdout, _) = run(&["--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Discarium CLI"));
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn fixture_rechaza_una_imagen_existente() {
    let tmp = temp_dir("fixture-existente");
    let img = tmp.join("demo.bin");
    std::fs::write(&img, b"contenido previo").unwrap();
    let (code, _stdout, stderr) = run(&[
        "fixture",
        "--out",
        img.to_str().unwrap(),
        "--sectors",
        "300",
        "--label",
        "PRUEBA",
    ]);
    assert_ne!(code, 0, "fixture no debe sobrescribir un archivo existente");
    assert!(stderr.contains("ya existe"), "stderr: {stderr}");
    assert_eq!(std::fs::read(&img).unwrap(), b"contenido previo");
}

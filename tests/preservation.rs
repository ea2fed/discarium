//! Pruebas de integración del motor de preservación sobre fuentes simuladas.
//!
//! Todas las imágenes son sintéticas y se generan en tiempo de ejecución: el
//! repositorio no contiene ningún disco real ni material de terceros.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use discarium::backend::simulated::{
    build_cd_image, InjectedError, SimulatedError, SimulatedSource, SyntheticSpec,
};
use discarium::backend::{ReadOutcome, SectorSource, SenseInfo};
use discarium::core::model::{
    Confidence, DriveInfo, DriveState, JobStatus, MediaInfo, Phase, ProfileKind, ProgressEvent,
    ReadPolicy,
};
use discarium::engine::{run_job, JobError};

fn test_drive() -> DriveInfo {
    DriveInfo {
        path: "sim:test".into(),
        vendor: "Discarium".into(),
        model: "Unidad simulada".into(),
        state: DriveState::Ready,
        media_present: true,
        simulated: true,
        detail: None,
    }
}

fn unique_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "discarium-it-{}-{}-{}",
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

fn fast_policy() -> ReadPolicy {
    ReadPolicy {
        chunk_sectors: 16,
        chunk_attempts: 2,
        sector_attempts: 2,
        retry_delay_ms: 0,
    }
}

fn run(
    source: &mut dyn SectorSource,
    destination: &Path,
    cancel: &AtomicBool,
) -> Result<discarium::core::model::JobResult, JobError> {
    let mut events = Vec::new();
    run_job(
        source,
        &test_drive(),
        destination,
        &fast_policy(),
        cancel,
        &mut |e| events.push(e),
    )
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn disco_limpio_se_preserva_completo() {
    let spec = SyntheticSpec::simple("LIMPIO").with_file("DATOS.BIN", &[0x42u8; 5000]);
    let raw = build_cd_image(&spec);
    let mut src = SimulatedSource::from_raw(raw.clone(), 2352, vec![]).unwrap();
    let expected_total = src.total_sectors();
    let dest = unique_dir("clean");
    let cancel = AtomicBool::new(false);

    let result = run(&mut src, &dest, &cancel).expect("trabajo correcto");
    assert_eq!(result.status, JobStatus::Completed);
    assert_eq!(result.coverage.total, expected_total);
    assert_eq!(result.coverage.unreadable, 0);
    assert_eq!(result.coverage.not_verifiable, 0);
    assert_eq!(result.coverage.unexamined, 0);
    assert_eq!(result.profile.profile, ProfileKind::Convencional);
    assert_eq!(result.profile.confidence, Confidence::Identificada);
    // Un trabajo correcto no debe registrar avisos de discrepancias.
    assert!(
        !result.messages.iter().any(|m| m.contains("discrepancias")),
        "{:?}",
        result.messages
    );

    let dir = &result.output_dir;
    assert!(dir.ends_with("LIMPIO"));
    for name in [
        "disco.bin",
        "disco.iso",
        "disco.cue",
        "disco.toc",
        "SHA256SUMS",
        "metadata.json",
        "sectores.csv",
        "INFORME_PRESERVACION.md",
    ] {
        assert!(dir.join(name).is_file(), "falta {name}");
    }
    assert_eq!(
        std::fs::metadata(dir.join("disco.bin")).unwrap().len() as usize,
        raw.len()
    );
    // La ISO debe contener el texto del archivo de prueba.
    let iso = std::fs::read(dir.join("disco.iso")).unwrap();
    assert!(iso.windows(16).any(|w| w == b"imagen sintetica"));
    assert!(iso.len() % 2048 == 0);

    // La verificación posterior debe haber sido satisfactoria.
    let v = result.verification.expect("verificación");
    assert!(v.all_files_ok);
    assert!(v.consistency_ok);
    assert!(v.manifest_ok);
    assert_eq!(v.edc_invalid, 0);
    assert_eq!(v.edc_checked, expected_total as u32);
    assert_eq!(v.edc_skipped_empty, 0);

    // El manifiesto cubre los archivos de datos y también metadata.json.
    let manifest = read_text(&dir.join("SHA256SUMS"));
    assert!(manifest.contains("  disco.bin\n"));
    assert!(manifest.contains("  disco.iso\n"));
    assert!(manifest.contains("  disco.cue\n"));
    assert!(manifest.contains("  disco.toc\n"));
    assert!(manifest.contains("  sectores.csv\n"));
    assert!(manifest.contains("  metadata.json\n"));
    assert_eq!(manifest.lines().count(), 6);
    // El informe enumera exactamente los mismos seis hashes.
    let report_text = read_text(&dir.join("INFORME_PRESERVACION.md"));
    for f in [
        "disco.bin",
        "disco.iso",
        "disco.cue",
        "disco.toc",
        "sectores.csv",
        "metadata.json",
    ] {
        assert!(
            report_text.contains(&format!("  {f}")),
            "falta {f} en el informe"
        );
    }

    // Metadatos JSON válidos y coherentes.
    let meta_text = read_text(&dir.join("metadata.json"));
    let meta: serde_json::Value = serde_json::from_str(&meta_text).unwrap();
    assert_eq!(meta["trabajo"]["estado"], "completed");
    assert_eq!(meta["cobertura"]["recovered"], expected_total);
    assert_eq!(meta["relleno_sintetico"]["aplicable"], false);
    assert_eq!(meta["medio"]["label"], "LIMPIO");

    let report = read_text(&dir.join("INFORME_PRESERVACION.md"));
    assert!(report.contains("Preservación completada"));
    assert!(report.contains("Perfil aplicado"));
    assert!(!report.contains("100 % preservado"));
    assert!(!report.contains("copia perfecta"));
    assert!(!report.contains("INFORME_PRESERVACION.md"));
    assert!(report.contains("metadata.json"));

    let rows = read_text(&dir.join("sectores.csv"));
    assert!(rows.lines().count() >= 2);
    assert!(rows.contains("recuperado"));
    assert!(!rows.contains("ilegible"));
    std::fs::remove_dir_all(&dest).ok();
}

#[test]
fn anillo_continuo_produce_perfil_fx_y_relleno_documentado() {
    // Archivo de 1.200 sectores y una banda ilegible continua de 800 en medio.
    let spec = SyntheticSpec::simple("ANILLO").with_file("GRANDE.BIN", &vec![0x11u8; 1200 * 2048]);
    let raw = build_cd_image(&spec);
    let total = raw.len() / 2352;
    let band_start = 400u32;
    let band_len = 800u32;
    assert!(band_start + band_len < total as u32);
    let errors: Vec<SimulatedError> = (band_start..band_start + band_len)
        .map(|lsn| SimulatedError {
            lsn,
            kind: InjectedError::Unreadable,
        })
        .collect();
    let mut src = SimulatedSource::from_raw(raw.clone(), 2352, errors).unwrap();
    let dest = unique_dir("ring");
    let cancel = AtomicBool::new(false);
    let result = run(&mut src, &dest, &cancel).unwrap();

    assert_eq!(result.status, JobStatus::PartialWithErrors);
    assert_eq!(result.coverage.unreadable, band_len);
    assert_eq!(result.profile.profile, ProfileKind::AnilloFx);
    // Compatible con un anillo FX, pero clasificación probable (no definitiva).
    assert_eq!(result.profile.confidence, Confidence::Probable);
    assert_eq!(result.profile.unreadable_runs.len(), 1);
    assert_eq!(result.profile.unreadable_runs[0].start, band_start);
    assert_eq!(result.profile.unreadable_runs[0].len, band_len);

    let dir = &result.output_dir;
    // La imagen cruda conserva el tamaño completo; la banda está a cero.
    let bin = std::fs::read(dir.join("disco.bin")).unwrap();
    assert_eq!(bin.len(), raw.len());
    let off = band_start as usize * 2352;
    assert!(bin[off..off + 2352].iter().all(|b| *b == 0));
    // Justo antes de la banda siguen los datos originales.
    assert!(bin[off - 2352..off].iter().any(|b| *b != 0));

    let meta: serde_json::Value =
        serde_json::from_str(&read_text(&dir.join("metadata.json"))).unwrap();
    assert_eq!(meta["relleno_sintetico"]["aplicable"], true);
    assert_eq!(meta["relleno_sintetico"]["sectores"], band_len);
    assert_eq!(
        meta["relleno_sintetico"]["intervalos"][0]["start"],
        band_start
    );
    assert_eq!(meta["perfil"]["profile"], "anillo_fx");
    assert_eq!(meta["perfil"]["confidence"], "probable");
    assert!(meta["perfil"]["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e.as_str().unwrap().contains("Banda continua")));

    let csv = read_text(&dir.join("sectores.csv"));
    assert!(csv.contains("ilegible"));
    // En una banda extensa el motor puede marcar bloques completos sin
    // individualizar (estado «ilegible_bloque»): el mapa la divide en varios
    // intervalos cuya suma debe coincidir exactamente con la banda.
    let mut covered = 0u32;
    let mut covered_block = 0u32;
    let mut first = u32::MAX;
    let mut last = 0u32;
    for line in csv.lines().skip(1) {
        let campos: Vec<&str> = line.split(',').collect();
        if campos.len() >= 5 && campos[4].starts_with("ilegible") {
            let inicio: u32 = campos[0].parse().unwrap();
            let fin: u32 = campos[1].parse().unwrap();
            covered += fin - inicio + 1;
            if campos[4] == "ilegible_bloque" {
                covered_block += fin - inicio + 1;
            }
            first = first.min(inicio);
            last = last.max(fin);
        }
    }
    assert_eq!(covered, band_len);
    assert_eq!(first, band_start);
    assert_eq!(last, band_start + band_len - 1);
    // La banda de 800 sectores entra en «modo bloque»: hay bloques sin
    // individualizar además de los bordes refinados, y el estado del CSV los
    // distingue de los ilegibles confirmados individualmente.
    assert!(csv.contains("ilegible_bloque"));
    assert!(csv.contains("sin individualizar"));
    assert!(covered_block > 0 && covered_block < band_len);
    assert_eq!(meta["cobertura"]["unreadable_in_block"], covered_block);
    assert_eq!(meta["cobertura"]["unreadable"], band_len);

    let report = read_text(&dir.join("INFORME_PRESERVACION.md"));
    assert!(report.contains("Preservación parcial con errores documentados"));
    assert!(report.contains("Relleno sintético"));
    assert!(report.contains("Discos FX") || report.contains("anillo"));

    let v = result.verification.expect("verificación");
    assert!(v.all_files_ok);
    assert!(v.consistency_ok);
    assert_eq!(v.edc_skipped_empty, band_len);
    std::fs::remove_dir_all(&dest).ok();
}

#[test]
fn dispersion_inicial_con_firmas_produce_perfil_safedisc() {
    // Imagen de ~3.000 sectores con 100 errores sueltos y archivos de firma.
    let spec = SyntheticSpec::simple("SAFEDISC")
        .with_file("JUEGO.BIN", &vec![0x77u8; 2800 * 2048])
        .with_file("00000001.TMP", &vec![0x99u8; 2048])
        .with_file("00000809.16", &vec![0x88u8; 4096]);
    let raw = build_cd_image(&spec);
    let mut errors = Vec::new();
    let mut lsn = 120u32;
    while lsn < 900 && errors.len() < 100 {
        errors.push(SimulatedError {
            lsn,
            kind: InjectedError::Unreadable,
        });
        lsn += 8;
    }
    let mut src = SimulatedSource::from_raw(raw, 2352, errors).unwrap();
    let dest = unique_dir("safedisc");
    let cancel = AtomicBool::new(false);
    let result = run(&mut src, &dest, &cancel).unwrap();
    assert_eq!(result.status, JobStatus::PartialWithErrors);
    assert_eq!(result.profile.profile, ProfileKind::SafeDisc);
    assert_eq!(result.profile.confidence, Confidence::Probable);
    let meta: serde_json::Value =
        serde_json::from_str(&read_text(&result.output_dir.join("metadata.json"))).unwrap();
    assert!(meta["perfil"]["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e.as_str().unwrap().contains("00000001.TMP")));
    std::fs::remove_dir_all(&dest).ok();
}

#[test]
fn datos_corruptos_quedan_como_no_verificables() {
    let raw = build_cd_image(&SyntheticSpec::simple("CORRUPTO"));
    let mut src = SimulatedSource::from_raw(
        raw,
        2352,
        vec![SimulatedError {
            lsn: 20,
            kind: InjectedError::CorruptData,
        }],
    )
    .unwrap();
    let dest = unique_dir("corrupt");
    let cancel = AtomicBool::new(false);
    let result = run(&mut src, &dest, &cancel).unwrap();
    assert_eq!(result.status, JobStatus::PartialWithErrors);
    assert_eq!(result.coverage.not_verifiable, 1);
    assert_eq!(result.coverage.unreadable, 0);
    assert_eq!(result.profile.profile, ProfileKind::Generico);
    assert_eq!(result.profile.confidence, Confidence::Desconocida);
    let v = result.verification.unwrap();
    assert_eq!(v.edc_invalid, 1);
    assert!(v.all_files_ok);
    // El mapa de sectores marca el sector 20 como no verificable con EDC inválido.
    let csv = read_text(&result.output_dir.join("sectores.csv"));
    assert!(csv.contains("20,20,1,00:02:20,no_verificable,invalido"));
    std::fs::remove_dir_all(&dest).ok();
}

/// Fuente que activa la cancelación tras un número determinado de lecturas.
struct CancelAfter<S: SectorSource> {
    inner: S,
    reads: u32,
    cancel_after: u32,
    cancel: Arc<AtomicBool>,
    reads_counter: Arc<AtomicU64>,
}

impl<S: SectorSource> SectorSource for CancelAfter<S> {
    fn sector_size(&self) -> usize {
        self.inner.sector_size()
    }
    fn total_sectors(&self) -> u32 {
        self.inner.total_sectors()
    }
    fn is_raw_cd(&self) -> bool {
        self.inner.is_raw_cd()
    }
    fn media(&self) -> &discarium::core::model::MediaInfo {
        self.inner.media()
    }
    fn read(&mut self, lsn: u32, count: u16) -> ReadOutcome {
        self.reads += 1;
        self.reads_counter
            .store(u64::from(self.reads), Ordering::Relaxed);
        if self.reads >= self.cancel_after {
            self.cancel.store(true, Ordering::Relaxed);
        }
        self.inner.read(lsn, count)
    }
}

#[test]
fn cancelacion_conserva_resultado_parcial_identificado() {
    let spec = SyntheticSpec::simple("CANCEL").with_file("GRANDE.BIN", &vec![1u8; 300 * 2048]);
    let raw = build_cd_image(&spec);
    let inner = SimulatedSource::from_raw(raw, 2352, vec![]).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let counter = Arc::new(AtomicU64::new(0));
    let mut src = CancelAfter {
        inner,
        reads: 0,
        cancel_after: 3,
        cancel: cancel.clone(),
        reads_counter: counter,
    };
    let dest = unique_dir("cancel");
    let mut events = Vec::new();
    let result = run_job(
        &mut src,
        &test_drive(),
        &dest,
        &fast_policy(),
        &cancel,
        &mut |e| events.push(e),
    )
    .unwrap();
    assert_eq!(result.status, JobStatus::Cancelled);
    assert!(
        result.coverage.unexamined > 0,
        "debe quedar trabajo sin examinar"
    );
    assert!(
        result.coverage.recovered > 0,
        "algo se leyó antes de cancelar"
    );
    let meta: serde_json::Value =
        serde_json::from_str(&read_text(&result.output_dir.join("metadata.json"))).unwrap();
    assert_eq!(meta["trabajo"]["estado"], "cancelled");
    assert_eq!(meta["trabajo"]["cancelado"], true);
    let report = read_text(&result.output_dir.join("INFORME_PRESERVACION.md"));
    assert!(report.contains("Operación cancelada"));
    assert!(report.contains("parcial"));
    let csv = read_text(&result.output_dir.join("sectores.csv"));
    assert!(csv.contains("no_examinado"));
    // El resultado parcial incluye los archivos base y el informe.
    assert!(result.output_dir.join("disco.bin").is_file());
    assert!(result.output_dir.join("INFORME_PRESERVACION.md").is_file());
    std::fs::remove_dir_all(&dest).ok();
}

#[test]
fn retirada_de_soporte_durante_la_lectura_da_error_de_preservacion() {
    let spec = SyntheticSpec::simple("RETIRADO").with_file("GRANDE.BIN", &vec![2u8; 200 * 2048]);
    let raw = build_cd_image(&spec);
    let inner = SimulatedSource::from_raw(raw, 2352, vec![])
        .unwrap()
        .with_disconnect_after(5 * 16);
    let mut src = inner;
    let dest = unique_dir("disconnect");
    let cancel = AtomicBool::new(false);
    let result = run(&mut src, &dest, &cancel).unwrap();
    assert_eq!(result.status, JobStatus::Failed);
    assert!(result.coverage.unexamined > 0);
    let report = read_text(&result.output_dir.join("INFORME_PRESERVACION.md"));
    assert!(report.contains("Error de preservación"));
    assert!(report.contains("dejó de responder") || report.contains("retirado"));
    std::fs::remove_dir_all(&dest).ok();
}

#[test]
fn medio_mode2_no_soportado() {
    let mut spec = SyntheticSpec::simple("MODE2");
    spec.mode2 = true;
    let raw = build_cd_image(&spec);
    let mut src = SimulatedSource::from_raw(raw, 2352, vec![]).unwrap();
    assert!(!src.media().supported);
    assert!(src.media().unsupported_reason.is_some());
    let dest = unique_dir("mode2");
    let cancel = AtomicBool::new(false);
    let err = run(&mut src, &dest, &cancel).unwrap_err();
    assert!(matches!(err, JobError::Unsupported(_)));
    // No debe crearse ninguna carpeta de salida para un formato no soportado.
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 0);
    std::fs::remove_dir_all(&dest).ok();
}

#[test]
fn destino_inexistente_es_error() {
    let raw = build_cd_image(&SyntheticSpec::simple("DEST"));
    let mut src = SimulatedSource::from_raw(raw, 2352, vec![]).unwrap();
    let cancel = AtomicBool::new(false);
    let missing = std::env::temp_dir().join("discarium-no-existe-xyz");
    let err = run(&mut src, &missing, &cancel).unwrap_err();
    assert!(matches!(err, JobError::Output(_)));
}

#[test]
fn no_sobrescribe_carpetas_ni_archivos_existentes() {
    let raw = build_cd_image(&SyntheticSpec::simple("EXISTE"));
    let dest = unique_dir("exists");
    let previous = dest.join("EXISTE");
    std::fs::create_dir(&previous).unwrap();
    std::fs::write(previous.join("disco.bin"), b"NO TOCAR").unwrap();
    let mut src = SimulatedSource::from_raw(raw, 2352, vec![]).unwrap();
    let cancel = AtomicBool::new(false);
    let result = run(&mut src, &dest, &cancel).unwrap();
    assert_eq!(result.output_dir.file_name().unwrap(), "EXISTE-2");
    assert_eq!(
        std::fs::read(previous.join("disco.bin")).unwrap(),
        b"NO TOCAR"
    );
    assert!(result.output_dir.join("disco.bin").is_file());
    std::fs::remove_dir_all(&dest).ok();
}

#[test]
fn los_eventos_de_progreso_son_coherentes() {
    let spec = SyntheticSpec::simple("EVENTOS").with_file("GRANDE.BIN", &vec![3u8; 400 * 2048]);
    let raw = build_cd_image(&spec);
    let mut src = SimulatedSource::from_raw(raw, 2352, vec![]).unwrap();
    let dest = unique_dir("events");
    let cancel = AtomicBool::new(false);
    let mut events = Vec::new();
    run_job(
        &mut src,
        &test_drive(),
        &dest,
        &fast_policy(),
        &cancel,
        &mut |e| events.push(e),
    )
    .unwrap();
    let mut saw_reading = false;
    let mut last_done = 0u32;
    for e in &events {
        if let ProgressEvent::Reading {
            sectors_done,
            total,
            ..
        } = e
        {
            saw_reading = true;
            assert!(*sectors_done >= last_done);
            assert!(*sectors_done <= *total);
            last_done = *sectors_done;
        }
    }
    assert!(saw_reading);
    let phases: Vec<Phase> = events
        .iter()
        .filter_map(|e| match e {
            ProgressEvent::Phase(p) => Some(*p),
            _ => None,
        })
        .collect();
    assert_eq!(
        phases,
        vec![
            Phase::Preparing,
            Phase::Reading,
            Phase::WritingDerived,
            Phase::Verifying,
            Phase::WritingReport,
            Phase::Finished
        ]
    );
    let ids: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            ProgressEvent::Log(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    assert!(ids
        .iter()
        .any(|t| t.contains("LIMPIO") || t.contains("EVENTOS") || t.contains("Carpeta")));
    // El estado final del último evento de lectura es el total.
    assert_eq!(last_done, src.total_sectors());
    std::fs::remove_dir_all(&dest).ok();
}

/// Fuente que envuelve a `SimulatedSource` y devuelve `MEDIUM ERROR` en las
/// primeras `failed_calls` peticiones cuya dirección inicial cae en `zone`.
/// Reproduce el comportamiento observado en el lector TSSTcorp SE-208GB: tras
/// una banda dañada devolvió errores transitorios en sectores legibles del
/// borde antes de volver a leerlos bien.
struct TransientSource {
    inner: SimulatedSource,
    zone: (u32, u32),
    failed_calls: u32,
}

impl SectorSource for TransientSource {
    fn sector_size(&self) -> usize {
        self.inner.sector_size()
    }
    fn total_sectors(&self) -> u32 {
        self.inner.total_sectors()
    }
    fn is_raw_cd(&self) -> bool {
        self.inner.is_raw_cd()
    }
    fn media(&self) -> &MediaInfo {
        self.inner.media()
    }
    fn read(&mut self, lsn: u32, count: u16) -> ReadOutcome {
        if self.failed_calls > 0 && lsn >= self.zone.0 && lsn <= self.zone.1 {
            self.failed_calls -= 1;
            let len = usize::from(count) * self.inner.sector_size();
            return ReadOutcome::failed(
                len,
                len as i64,
                Some(SenseInfo {
                    key: 3,
                    asc: 0x11,
                    ascq: 0x05,
                }),
            );
        }
        self.inner.read(lsn, count)
    }
}

#[test]
fn fallos_transitorios_junto_al_borde_no_degradan_el_mapa() {
    // Banda de 700 sectores (400..1099) y dos respuestas transitorias en los
    // sectores legibles que siguen (1100..1200): la sonda del borde del bloque
    // y la lectura del bloque siguiente fallan una vez y luego todo se lee bien.
    let spec = SyntheticSpec::simple("BORDE").with_file("GRANDE.BIN", &vec![0x22u8; 1200 * 2048]);
    let raw = build_cd_image(&spec);
    let total = (raw.len() / 2352) as u32;
    let band_start = 400u32;
    let band_len = 700u32;
    let errors: Vec<SimulatedError> = (band_start..band_start + band_len)
        .map(|lsn| SimulatedError {
            lsn,
            kind: InjectedError::Unreadable,
        })
        .collect();
    let inner = SimulatedSource::from_raw(raw.clone(), 2352, errors).unwrap();
    let mut src = TransientSource {
        inner,
        zone: (1100, 1200),
        failed_calls: 2,
    };
    let dest = unique_dir("edge");
    let cancel = AtomicBool::new(false);
    let result = run(&mut src, &dest, &cancel).unwrap();

    assert_eq!(result.status, JobStatus::PartialWithErrors);
    assert_eq!(result.coverage.unreadable, band_len);
    assert_eq!(result.coverage.recovered, total - band_len);
    assert_eq!(result.profile.profile, ProfileKind::AnilloFx);
    assert_eq!(result.profile.confidence, Confidence::Probable);
    // El bloque del borde (1088..1135) y el siguiente (1136..1183) se refinaron:
    // los sectores 1100..1183 están recuperados con sus datos originales.
    let dir = &result.output_dir;
    let bin = std::fs::read(dir.join("disco.bin")).unwrap();
    assert_eq!(bin.len(), raw.len());
    for lsn in [1100u32, 1135, 1136, 1183] {
        let off = lsn as usize * 2352;
        assert_eq!(
            bin[off..off + 2352],
            raw[off..off + 2352],
            "el sector {lsn} debe conservar los datos originales"
        );
    }
    let csv = read_text(&dir.join("sectores.csv"));
    assert!(csv.contains("sin individualizar"));
    assert!(csv.contains("1100,1135,36,") || csv.contains("1100,"));
    std::fs::remove_dir_all(&dest).ok();
}

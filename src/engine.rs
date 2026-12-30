//! Motor de preservación: lectura en solo lectura, reintentos acotados,
//! cancelación segura, generación de imagen cruda y lógica, mapa de errores,
//! verificación y expediente final.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use chrono::Local;
use sha2::{Digest, Sha256};

use crate::backend::{ReadOutcome, SectorSource};
use crate::core::model::{
    CoverageStats, DriveInfo, JobResult, JobStatus, OutputFile, Phase, ProgressEvent, ReadPolicy,
    SectorState, VerificationSummary,
};
use crate::core::{edc, profile, sector};
use crate::output::{self, build_sector_rows, Metadata, OutputError, SectorRow, SyntheticFill};
use crate::verify::{self, VerifyRequest};

/// Tamaño de bloque usado dentro de una zona dañada extensa («modo bloque»).
/// 48 sectores de 2352 bytes = 112.896 B, por debajo del límite habitual de
/// 120 KiB por orden `SG_IO` del núcleo, de modo que cada bloque se resuelve
/// con una sola orden.
const BLOCK_MODE_SECTORS: u16 = 48;

/// Número de bloques fallidos que se retienen en «modo bloque» antes de darlos
/// por interiores. Permite corregir el borde de la zona dañada cuando el lector
/// devuelve fallos transitorios en sectores legibles justo después de la banda.
const COARSE_RETENTION: usize = 3;

/// Error que impide completar el trabajo.
#[derive(Debug)]
pub enum JobError {
    Unsupported(String),
    Output(OutputError),
    Io(String),
}

impl std::fmt::Display for JobError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JobError::Unsupported(m) => write!(f, "formato no soportado: {m}"),
            JobError::Output(e) => write!(f, "{e}"),
            JobError::Io(m) => write!(f, "error de E/S: {m}"),
        }
    }
}

impl std::error::Error for JobError {}

impl From<OutputError> for JobError {
    fn from(e: OutputError) -> Self {
        JobError::Output(e)
    }
}

impl From<std::io::Error> for JobError {
    fn from(e: std::io::Error) -> Self {
        JobError::Io(e.to_string())
    }
}

/// Escritor que calcula SHA-256 y cuenta bytes mientras escribe.
struct HashingWriter {
    inner: BufWriter<File>,
    hasher: Sha256,
    written: u64,
}

impl HashingWriter {
    fn new(file: File) -> Self {
        HashingWriter {
            inner: BufWriter::with_capacity(1024 * 1024, file),
            hasher: Sha256::new(),
            written: 0,
        }
    }

    fn write_all(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.inner.write_all(data)?;
        self.hasher.update(data);
        self.written += data.len() as u64;
        Ok(())
    }

    /// Cierra el archivo y devuelve (tamaño, sha256 hexadecimal).
    fn finish(mut self) -> std::io::Result<(u64, String)> {
        self.inner.flush()?;
        let digest = self.hasher.finalize();
        Ok((self.written, verify::to_hex(&digest)))
    }
}

/// Resultado de una lectura con reintentos.
struct ReadResult {
    outcome: ReadOutcome,
    attempts: u8,
    /// La unidad ha dejado de responder o se ha retirado el soporte.
    device_lost: bool,
}

/// Lee un bloque con el número de intentos indicado.
fn read_block(
    source: &mut dyn SectorSource,
    lsn: u32,
    count: u16,
    attempts: u8,
    delay_ms: u64,
    cancel: &AtomicBool,
) -> ReadResult {
    let mut last = ReadOutcome::failed(usize::from(count) * source.sector_size(), 0, None);
    let mut used = 0u8;
    for attempt in 0..attempts.max(1) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        used = attempt + 1;
        last = source.read(lsn, count);
        if last.ok {
            return ReadResult {
                outcome: last,
                attempts: used,
                device_lost: false,
            };
        }
        let not_ready = last.sense.map(|s| s.key == 2).unwrap_or(false);
        if not_ready {
            return ReadResult {
                outcome: last,
                attempts: used,
                device_lost: true,
            };
        }
        if attempt + 1 < attempts && delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
    }
    ReadResult {
        outcome: last,
        attempts: used,
        device_lost: false,
    }
}

/// Clasifica un sector leído.
fn classify_sector(raw: &[u8], lsn: u32, raw_cd: bool) -> (SectorState, Option<String>) {
    if !raw_cd {
        return (SectorState::Recovered, None);
    }
    let check = edc::check_mode1_sector(raw, lsn);
    if check.is_valid_mode1() {
        (SectorState::Recovered, None)
    } else if !check.sync_ok {
        (
            SectorState::NotVerifiable,
            Some("sector sin sincronismo".into()),
        )
    } else if check.mode != Some(1) {
        (
            SectorState::NotVerifiable,
            Some(format!("modo de sector {:?} inesperado", check.mode)),
        )
    } else if !check.msf_ok {
        (
            SectorState::NotVerifiable,
            Some("cabecera MSF incoherente con la posición".into()),
        )
    } else {
        (SectorState::NotVerifiable, Some("EDC inválido".into()))
    }
}

fn timestamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S %z").to_string()
}

/// Resumen de metadatos de archivo para la lista de salida.
fn make_output_file(name: &str, role: &str, size: u64, sha256: String) -> OutputFile {
    OutputFile {
        name: name.to_string(),
        role: role.to_string(),
        size,
        sha256,
    }
}

fn write_text_file(
    dir: &Path,
    name: &str,
    role: &str,
    content: &str,
) -> Result<OutputFile, JobError> {
    let mut f = HashingWriter::new(output::create_new(dir, name)?);
    f.write_all(content.as_bytes())?;
    let (size, hash) = f.finish()?;
    Ok(make_output_file(name, role, size, hash))
}

/// Reescribe un archivo de texto propio de la carpeta de preservación.
///
/// Solo se usa durante la finalización para `metadata.json` y `SHA256SUMS`,
/// que este mismo trabajo acaba de crear en una carpeta recién reservada: no
/// puede pisar archivos ajenos.
fn overwrite_text_file(
    dir: &Path,
    name: &str,
    role: &str,
    content: &str,
) -> Result<OutputFile, JobError> {
    let path = dir.join(name);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .map_err(|e| JobError::Io(format!("{}: {e}", path.display())))?;
    let mut f = HashingWriter::new(file);
    f.write_all(content.as_bytes())?;
    let (size, hash) = f.finish()?;
    Ok(make_output_file(name, role, size, hash))
}

/// Registra un mensaje en la lista del trabajo y lo envía a la interfaz.
fn log_event(messages: &mut Vec<String>, on_event: &mut dyn FnMut(ProgressEvent), text: String) {
    if messages.len() < 500 {
        messages.push(text.clone());
    }
    (on_event)(ProgressEvent::Log(text));
}

/// Ejecuta una digitalización completa sobre la fuente indicada.
///
/// No sobrescribe nada: reserva una carpeta nueva dentro de `destination`.
pub fn run_job(
    source: &mut dyn SectorSource,
    drive: &DriveInfo,
    destination: &Path,
    policy: &ReadPolicy,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(ProgressEvent),
) -> Result<JobResult, JobError> {
    let started_at = timestamp();
    let t0 = Instant::now();
    let media = source.media().clone();
    if !media.supported {
        return Err(JobError::Unsupported(
            media
                .unsupported_reason
                .clone()
                .unwrap_or_else(|| "medio no soportado".into()),
        ));
    }
    let total = source.total_sectors();
    if total == 0 || total != media.total_sectors {
        return Err(JobError::Unsupported(
            "la fuente no informa de un número de sectores válido".into(),
        ));
    }
    let raw_cd = source.is_raw_cd();
    let sector_size = source.sector_size();
    let mut messages: Vec<String> = Vec::new();

    on_event(ProgressEvent::Phase(Phase::Preparing));
    log_event(
        &mut messages,
        on_event,
        format!(
            "Preparando destino: {} ({} sectores, {})",
            destination.display(),
            total,
            output::format_bytes(media.image_bytes())
        ),
    );
    let out_dir = output::reserve_output_dir(destination, media.label.as_deref())?;
    let needed = output::estimate_needed_bytes(&media);
    output::check_space(&out_dir, needed)?;
    log_event(
        &mut messages,
        on_event,
        format!(
            "Carpeta de preservación: {} (espacio necesario estimado: {})",
            out_dir.display(),
            output::format_bytes(needed)
        ),
    );

    // Nombres de archivo según el tipo de medio. La imagen lógica (disco.iso) se
    // escribe siempre: en CD es derivada y en DVD es la imagen principal.
    let bin_name: Option<&str> = if raw_cd { Some("disco.bin") } else { None };
    let iso_limit: u32 = if raw_cd {
        match media.volume_space_sectors {
            Some(v) if v > 0 && v <= total => v,
            _ => total,
        }
    } else {
        total
    };
    let iso_limit = iso_limit.min(total);

    let mut states = vec![SectorState::Unexamined; total as usize];
    let mut attempts_log = vec![0u8; total as usize];
    let mut error_log: Vec<Option<String>> = vec![None; total as usize];

    // Abre los archivos de imagen.
    let bin_file: Option<HashingWriter> = match bin_name {
        Some(name) => Some(HashingWriter::new(output::create_new(&out_dir, name)?)),
        None => None,
    };
    let iso_file: Option<HashingWriter> = Some(HashingWriter::new(output::create_new(
        &out_dir,
        "disco.iso",
    )?));

    on_event(ProgressEvent::Phase(Phase::Reading));
    log_event(
        &mut messages,
        on_event,
        format!("Iniciando lectura de {total} sectores"),
    );

    let reading = do_read(
        source,
        total,
        raw_cd,
        sector_size,
        bin_file,
        iso_limit,
        iso_file,
        policy,
        cancel,
        &mut states,
        &mut attempts_log,
        &mut error_log,
        &mut messages,
        t0,
        on_event,
    )?;

    let ReadPhaseOutput {
        bin_writer,
        iso_writer,
        mut cancelled,
        device_lost_message,
        block_chunks,
        block_sectors_marked,
    } = reading;

    // Cierra las imágenes y obtiene (tamaño, hash) de cada una.
    let mut data_files: Vec<OutputFile> = Vec::new();
    if let (Some(name), Some(writer)) = (bin_name, bin_writer) {
        let (size, hash) = writer.finish()?;
        data_files.push(make_output_file(name, "imagen_cruda", size, hash));
    }
    if let Some(writer) = iso_writer {
        let (size, hash) = writer.finish()?;
        data_files.push(make_output_file("disco.iso", "imagen_logica", size, hash));
    }

    on_event(ProgressEvent::Phase(Phase::WritingDerived));
    // Descriptores y mapa de sectores.
    if raw_cd {
        let bin = bin_name.unwrap_or("disco.bin");
        let cue = output::render_cue(bin, &media);
        data_files.push(write_text_file(
            &out_dir,
            "disco.cue",
            "descriptor_cue",
            &cue,
        )?);
        let toc = output::render_toc(bin, &media);
        data_files.push(write_text_file(
            &out_dir,
            "disco.toc",
            "descriptor_toc",
            &toc,
        )?);
    }
    let rows: Vec<SectorRow> = {
        let errors_text: Vec<Option<String>> = error_log.clone();
        build_sector_rows(&states, &attempts_log, &errors_text, raw_cd)
    };
    let csv = output::render_sectors_csv(&rows);
    data_files.push(write_text_file(
        &out_dir,
        "sectores.csv",
        "mapa_sectores",
        &csv,
    )?);

    // Perfil y cobertura.
    let coverage = CoverageStats::from_states(&states);
    let assessment = profile::assess(&states, media.iso.as_ref(), total);

    // Verificación independiente de los archivos ya cerrados.
    on_event(ProgressEvent::Phase(Phase::Verifying));
    log_event(
        &mut messages,
        on_event,
        "Verificando los archivos generados desde disco".into(),
    );
    let mut verification: Option<VerificationSummary> = None;
    if !cancelled {
        let mut progress = |fraction: f32| {
            (on_event)(ProgressEvent::Verifying {
                fraction: Some(fraction),
                detail: "Comprobando tamaños, hashes, EDC y coherencia".into(),
            });
        };
        let summary = verify::verify_outputs(VerifyRequest {
            directory: &out_dir,
            files: &data_files,
            raw_bin: if raw_cd { bin_name } else { None },
            iso_name: Some("disco.iso"),
            manifest: None,
            media: &media,
            states: &states,
            cancel,
            progress: &mut progress,
        })
        .map_err(JobError::Io)?;
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
        }
        // El veredicto sobre discrepancias se emite después de escribir y
        // comprobar el manifiesto (que incluye metadata.json).
        verification = Some(summary);
    }

    // Estado final.
    let status = if cancelled {
        JobStatus::Cancelled
    } else if device_lost_message.is_some() {
        JobStatus::Failed
    } else if coverage.unreadable == 0 && coverage.not_verifiable == 0 {
        JobStatus::Completed
    } else {
        JobStatus::PartialWithErrors
    };
    if let Some(msg) = &device_lost_message {
        log_event(&mut messages, on_event, msg.clone());
    }

    // Limitaciones detectadas.
    let mut limitations: Vec<String> = Vec::new();
    limitations.push(
        "La versión 0.1.0 realiza una única pasada de lectura por sector; no se ha hecho una segunda lectura de contraste."
            .to_string(),
    );
    limitations.push("La reanudación de trabajos interrumpidos no está implementada.".to_string());
    if raw_cd {
        limitations.push(
            "Solo se verifica EDC; el ECC no está implementado, por lo que un byte de ECC alterado no se detectaría."
                .to_string(),
        );
    }
    if coverage.unreadable > 0 {
        limitations.push(format!(
            "{} sectores ilegibles se han rellenado con ceros sintéticos; esa zona no procede del soporte.",
            output::format_thousands(u64::from(coverage.unreadable))
        ));
    }
    if block_sectors_marked > 0 {
        limitations.push(format!(
            "Zona dañada extensa: {} sectores ilegibles se marcaron en {} bloque(s) sin individualizar cada sector (los extremos de cada bloque se comprobaron individualmente).",
            output::format_thousands(u64::from(block_sectors_marked)),
            block_chunks
        ));
    }
    if coverage.not_verifiable > 0 {
        limitations.push(format!(
            "{} sectores se leyeron con datos presentes pero sin control de integridad válido; se conservan tal cual.",
            output::format_thousands(u64::from(coverage.not_verifiable))
        ));
    }
    if coverage.unexamined > 0 {
        limitations.push(format!(
            "{} sectores no llegaron a examinarse.",
            output::format_thousands(u64::from(coverage.unexamined))
        ));
    }
    if !raw_cd {
        limitations.push(
            "La imagen de DVD se obtiene en formato lógico de 2048 bytes por sector; no se conservan cabeceras, EDC ni ECC."
                .to_string(),
        );
    }
    if cancelled {
        limitations.push(
            "La operación se canceló: la imagen es parcial y los sectores no examinados no se han leído."
                .to_string(),
        );
    }
    if let Some(iso) = &media.iso {
        if iso.root_entries.len() >= 64 {
            limitations.push(
                "La lista de entradas de la raíz en metadata.json se limita a 64 entradas."
                    .to_string(),
            );
        }
    }
    limitations.push(
        "Discarium documenta el soporte y sus anomalías; no neutraliza protecciones ni garantiza que el contenido se ejecute sin el disco original."
            .to_string(),
    );
    if device_lost_message.is_some() {
        limitations.push(
            "La unidad dejó de responder o se retiró el soporte durante la lectura; el resultado es parcial."
                .to_string(),
        );
    }

    let finished_at = timestamp();
    let duration_secs = t0.elapsed().as_secs_f64();

    on_event(ProgressEvent::Phase(Phase::WritingReport));
    // Metadatos y manifiesto. El manifiesto SHA256SUMS cubre los archivos de
    // datos y también metadata.json. El resultado de comprobar el manifiesto se
    // guarda en la propia verificación, por lo que se escribe en dos pasadas
    // hasta que el contenido de metadata.json y el manifiesto son coherentes:
    //  1.ª pasada: metadata.json (manifest_ok inicial) → SHA256SUMS → comprobar.
    //  2.ª pasada: metadata.json con el resultado real → SHA256SUMS → comprobar.
    let mut metadata = Metadata::new(
        status,
        started_at.clone(),
        finished_at.clone(),
        duration_secs,
        drive,
        &media,
        assessment.clone(),
        coverage,
        policy,
        &rows,
        data_files.clone(),
        verification.clone(),
        limitations.clone(),
        messages.clone(),
    );
    // El relleno sintético se calcula en Metadata::new a partir de las filas.
    debug_assert!(metadata.relleno_sintetico.aplicable == (coverage.unreadable > 0));
    let mut metadata_file = make_output_file("metadata.json", "metadatos", 0, String::new());
    const AVISO_DISCREPANCIAS: &str =
        "La verificación ha encontrado discrepancias; revise el informe";
    for _ in 0..3 {
        metadata.verificacion = verification.clone();
        let hay_discrepancias = verification
            .as_ref()
            .map(|v| !v.all_files_ok || !v.consistency_ok || !v.manifest_ok)
            .unwrap_or(false);
        metadata.mensajes = messages.clone();
        if hay_discrepancias && !metadata.mensajes.iter().any(|m| m == AVISO_DISCREPANCIAS) {
            metadata.mensajes.push(AVISO_DISCREPANCIAS.to_string());
        }
        let metadata_json = serde_json::to_string_pretty(&metadata)
            .map_err(|e| JobError::Io(format!("no se pudo serializar metadata.json: {e}")))?;
        metadata_file = overwrite_text_file(
            &out_dir,
            "metadata.json",
            "metadatos",
            &format!("{metadata_json}\n"),
        )?;
        let mut manifest_files = data_files.clone();
        manifest_files.push(metadata_file.clone());
        let manifest_text = output::render_sha256sums(&manifest_files);
        overwrite_text_file(&out_dir, "SHA256SUMS", "manifiesto", &manifest_text)?;
        let expected: Vec<(String, String)> = manifest_files
            .iter()
            .map(|f| (f.name.clone(), f.sha256.clone()))
            .collect();
        let ok = verify::check_manifest(&out_dir.join("SHA256SUMS"), &expected);
        let ya_coincide = verification
            .as_ref()
            .map(|v| v.manifest_ok == ok)
            .unwrap_or(ok);
        if let Some(v) = verification.as_mut() {
            if !ok {
                v.notes
                    .push("SHA256SUMS no coincide con los archivos escritos".into());
            }
            v.manifest_ok = ok;
        }
        // Si el estado ya era estable (ok) o el manifiesto no se puede
        // confirmar, no se repite la pasada.
        if ya_coincide || !ok {
            break;
        }
    }

    let hay_discrepancias = verification
        .as_ref()
        .map(|v| !v.all_files_ok || !v.consistency_ok || !v.manifest_ok)
        .unwrap_or(false);
    if hay_discrepancias {
        log_event(&mut messages, on_event, AVISO_DISCREPANCIAS.into());
    }

    // Informe (incluye el hash de metadata.json, ya definitivo).
    let report_text = output::render_report_with_metadata_hash(&metadata, &metadata_file);
    let report_file =
        write_text_file(&out_dir, "INFORME_PRESERVACION.md", "informe", &report_text)?;

    let mut result_files = data_files.clone();
    result_files.push(metadata_file.clone());
    result_files.push(report_file);

    on_event(ProgressEvent::Phase(Phase::Finished));
    Ok(JobResult {
        status,
        output_dir: out_dir,
        media,
        coverage,
        profile: assessment,
        files: result_files,
        verification,
        started_at,
        finished_at,
        duration_secs,
        messages,
    })
}

struct ReadPhaseOutput {
    bin_writer: Option<HashingWriter>,
    iso_writer: Option<HashingWriter>,
    cancelled: bool,
    device_lost_message: Option<String>,
    /// Bloques marcados sin individualizar dentro de una zona dañada extensa.
    block_chunks: u32,
    block_sectors_marked: u32,
}

/// Bloque fallido retenido en «modo bloque» a la espera de confirmar si la
/// lectura vuelve a funcionar (borde de la zona dañada o fallo transitorio).
struct PendingCoarse {
    lsn: u32,
    count: u16,
    attempts: u8,
    sense: String,
}

/// Texto de un sentido SCSI, o un texto genérico si no lo hay.
fn sense_text(sense: Option<crate::backend::SenseInfo>) -> String {
    sense
        .map(|s| s.describe())
        .unwrap_or_else(|| "error de lectura sin sentido".into())
}

/// Escribe un bloque ya leído (o relleno de ceros) en las imágenes de salida.
#[allow(clippy::too_many_arguments)]
fn write_chunk_data(
    lsn: u32,
    count: u16,
    buffer: &[u8],
    raw_cd: bool,
    sector_size: usize,
    iso_limit: u32,
    bin_writer: &mut Option<HashingWriter>,
    iso_writer: &mut Option<HashingWriter>,
) -> Result<(), JobError> {
    if let Some(writer) = bin_writer.as_mut() {
        writer.write_all(buffer)?;
    }
    if raw_cd {
        if let Some(writer) = iso_writer.as_mut() {
            for k in 0..u32::from(count) {
                let s = lsn + k;
                if s >= iso_limit {
                    break;
                }
                let off = k as usize * sector_size;
                let raw = &buffer[off..off + sector_size];
                let user = sector::iso_user_block(raw);
                writer.write_all(user)?;
            }
        }
    } else if let Some(writer) = iso_writer.as_mut() {
        writer.write_all(buffer)?;
    }
    Ok(())
}

/// Resultado de refinar un bloque sector a sector.
struct RefineOutcome {
    data: Vec<u8>,
    failed: u32,
    cancelled: bool,
    device_lost: Option<String>,
}

/// Refina un bloque fallido leyendo sus sectores uno a uno: los recuperados se
/// guardan en `data` y los demás quedan como ilegibles en el mapa.
#[allow(clippy::too_many_arguments)]
fn refine_block(
    source: &mut dyn SectorSource,
    lsn: u32,
    count: u16,
    raw_cd: bool,
    sector_size: usize,
    policy: &ReadPolicy,
    cancel: &AtomicBool,
    base_attempts: u8,
    states: &mut [SectorState],
    attempts_log: &mut [u8],
    error_log: &mut [Option<String>],
    messages: &mut Vec<String>,
    errors_noted: &mut u32,
    on_event: &mut dyn FnMut(ProgressEvent),
) -> RefineOutcome {
    let mut data = vec![0u8; usize::from(count) * sector_size];
    let mut failed = 0u32;
    let mut cancelled = false;
    let mut device_lost = None;
    for k in 0..u32::from(count) {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let s = lsn + k;
        let r = read_block(
            source,
            s,
            1,
            policy.sector_attempts,
            policy.retry_delay_ms,
            cancel,
        );
        let off = k as usize * sector_size;
        if r.device_lost {
            device_lost = Some(format!(
                "La unidad ha dejado de responder o se ha retirado el soporte en el LSN {s} ({})",
                sense_text(r.outcome.sense)
            ));
            break;
        }
        let total_attempts = base_attempts.saturating_add(r.attempts);
        if r.outcome.ok {
            data[off..off + sector_size].copy_from_slice(&r.outcome.data);
            let (state, err) = classify_sector(&data[off..off + sector_size], s, raw_cd);
            states[s as usize] = state;
            error_log[s as usize] = err;
            attempts_log[s as usize] = total_attempts;
        } else {
            let sense = sense_text(r.outcome.sense);
            states[s as usize] = SectorState::Unreadable;
            error_log[s as usize] = Some(sense.clone());
            attempts_log[s as usize] = total_attempts;
            failed += 1;
            *errors_noted += 1;
            if *errors_noted <= 40 && messages.len() < 500 {
                let text = format!(
                    "Sector LSN {s} (MSF {}) ilegible tras {total_attempts} intento(s): {sense}",
                    sector::format_msf(s)
                );
                messages.push(text.clone());
                (on_event)(ProgressEvent::Log(text));
            }
        }
    }
    RefineOutcome {
        data,
        failed,
        cancelled,
        device_lost,
    }
}

/// Marca un bloque completo como ilegible sin individualizar (interior de una
/// zona dañada extensa, con ambos extremos comprobados).
#[allow(clippy::too_many_arguments)]
fn mark_coarse_block(
    lsn: u32,
    count: u16,
    attempts: u8,
    sense: &str,
    states: &mut [SectorState],
    attempts_log: &mut [u8],
    error_log: &mut [Option<String>],
    messages: &mut Vec<String>,
    block_chunks: &mut u32,
    block_sectors_marked: &mut u32,
    on_event: &mut dyn FnMut(ProgressEvent),
) {
    let last_lsn = lsn + u32::from(count) - 1;
    let msg = format!(
        "bloque de {count} sectores LSN {lsn}–{last_lsn} ilegible sin individualizar (extremos comprobados): {sense}"
    );
    for k in 0..u32::from(count) {
        let s = lsn + k;
        states[s as usize] = SectorState::UnreadableBlock;
        error_log[s as usize] = Some(msg.clone());
        attempts_log[s as usize] = attempts;
    }
    *block_chunks += 1;
    *block_sectors_marked += u32::from(count);
    if *block_chunks <= 20 && messages.len() < 500 {
        let text = format!(
            "Bloque ilegible LSN {lsn}–{last_lsn} ({count} sectores, sin individualizar): {sense}"
        );
        messages.push(text.clone());
        (on_event)(ProgressEvent::Log(text));
    }
}

/// Acceso agrupado al estado que necesita [`resolve_pending`].
struct ResolveEnv<'a> {
    source: &'a mut dyn SectorSource,
    raw_cd: bool,
    sector_size: usize,
    iso_limit: u32,
    policy: &'a ReadPolicy,
    cancel: &'a AtomicBool,
    states: &'a mut [SectorState],
    attempts_log: &'a mut [u8],
    error_log: &'a mut [Option<String>],
    messages: &'a mut Vec<String>,
    errors_noted: &'a mut u32,
    block_chunks: &'a mut u32,
    block_sectors_marked: &'a mut u32,
    bin_writer: &'a mut Option<HashingWriter>,
    iso_writer: &'a mut Option<HashingWriter>,
    bytes_read: &'a mut u64,
    cancelled: &'a mut bool,
}

/// Resuelve los bloques retenidos del modo bloque cuando la lectura vuelve a
/// funcionar (o al terminar). Se sondean de más nuevo a más antiguo: si el
/// último sector de un bloque se lee ahora, ese bloque era el borde de la zona
/// o un fallo transitorio del lector y se refina sector a sector; los bloques
/// anteriores que siguen fallando son interior y se rellenan a cero.
///
/// Devuelve `Some(mensaje)` si la unidad se ha perdido durante la resolución.
fn resolve_pending(
    pending: &mut Vec<PendingCoarse>,
    env: &mut ResolveEnv<'_>,
    on_event: &mut dyn FnMut(ProgressEvent),
) -> Result<Option<String>, JobError> {
    if pending.is_empty() {
        return Ok(None);
    }
    let mut refine_from = pending.len();
    for i in (0..pending.len()).rev() {
        let p = &pending[i];
        let last = p.lsn + u32::from(p.count) - 1;
        let probe = read_block(env.source, last, 1, 1, 0, env.cancel);
        if probe.device_lost {
            let msg = format!(
                "La unidad ha dejado de responder o se ha retirado el soporte en el LSN {last} ({})",
                sense_text(probe.outcome.sense)
            );
            // Los bloques retenidos se rellenan a cero para no acortar la imagen.
            for p in pending.drain(..) {
                let zeros = vec![0u8; usize::from(p.count) * env.sector_size];
                mark_coarse_block(
                    p.lsn,
                    p.count,
                    p.attempts,
                    &p.sense,
                    env.states,
                    env.attempts_log,
                    env.error_log,
                    env.messages,
                    env.block_chunks,
                    env.block_sectors_marked,
                    on_event,
                );
                write_chunk_data(
                    p.lsn,
                    p.count,
                    &zeros,
                    env.raw_cd,
                    env.sector_size,
                    env.iso_limit,
                    env.bin_writer,
                    env.iso_writer,
                )?;
                *env.bytes_read += zeros.len() as u64;
            }
            return Ok(Some(msg));
        }
        if probe.outcome.ok {
            refine_from = i;
        } else {
            break;
        }
    }
    let blocks: Vec<PendingCoarse> = std::mem::take(pending);
    for (i, p) in blocks.into_iter().enumerate() {
        if i >= refine_from {
            let r = refine_block(
                env.source,
                p.lsn,
                p.count,
                env.raw_cd,
                env.sector_size,
                env.policy,
                env.cancel,
                p.attempts,
                env.states,
                env.attempts_log,
                env.error_log,
                env.messages,
                env.errors_noted,
                on_event,
            );
            write_chunk_data(
                p.lsn,
                p.count,
                &r.data,
                env.raw_cd,
                env.sector_size,
                env.iso_limit,
                env.bin_writer,
                env.iso_writer,
            )?;
            *env.bytes_read += r.data.len() as u64;
            if r.cancelled {
                *env.cancelled = true;
                return Ok(None);
            }
            if r.device_lost.is_some() {
                return Ok(r.device_lost);
            }
        } else {
            let zeros = vec![0u8; usize::from(p.count) * env.sector_size];
            mark_coarse_block(
                p.lsn,
                p.count,
                p.attempts,
                &p.sense,
                env.states,
                env.attempts_log,
                env.error_log,
                env.messages,
                env.block_chunks,
                env.block_sectors_marked,
                on_event,
            );
            write_chunk_data(
                p.lsn,
                p.count,
                &zeros,
                env.raw_cd,
                env.sector_size,
                env.iso_limit,
                env.bin_writer,
                env.iso_writer,
            )?;
            *env.bytes_read += zeros.len() as u64;
        }
    }
    Ok(None)
}

/// Bucle de lectura. Escribe la imagen cruda y/o lógica y rellena el mapa.
#[allow(clippy::too_many_arguments)]
fn do_read(
    source: &mut dyn SectorSource,
    total: u32,
    raw_cd: bool,
    sector_size: usize,
    mut bin_writer: Option<HashingWriter>,
    iso_limit: u32,
    mut iso_writer: Option<HashingWriter>,
    policy: &ReadPolicy,
    cancel: &AtomicBool,
    states: &mut [SectorState],
    attempts_log: &mut [u8],
    error_log: &mut [Option<String>],
    messages: &mut Vec<String>,
    t0: Instant,
    on_event: &mut dyn FnMut(ProgressEvent),
) -> Result<ReadPhaseOutput, JobError> {
    let chunk = policy.chunk_sectors.clamp(1, 64);
    let mut lsn: u32 = 0;
    let mut cancelled = false;
    let mut device_lost_message: Option<String> = None;
    let mut last_emit = Instant::now();
    let mut bytes_read: u64 = 0;
    let mut errors_noted: u32 = 0;
    // Zona dañada extensa: si un bloque refinado tiene al menos 3/4 de sectores
    // ilegibles se pasa a «modo bloque». En ese modo cada bloque se intenta una
    // vez; si falla y también su último sector, el bloque se retiene en una cola
    // corta (aún no se escribe) hasta saber si la lectura vuelve a funcionar. Al
    // recuperarse la lectura se sondean los bloques retenidos de más nuevo a más
    // antiguo: los que ahora se leen eran el borde (o fallos transitorios) y se
    // refinan sector a sector; el resto son interior y se rellenan a cero.
    let mut block_mode = false;
    let mut pending: Vec<PendingCoarse> = Vec::new();
    let mut block_chunks: u32 = 0;
    let mut block_sectors_marked: u32 = 0;

    while lsn < total {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let count = if block_mode {
            BLOCK_MODE_SECTORS.min((total - lsn).min(u32::from(u16::MAX)) as u16)
        } else {
            chunk.min((total - lsn).min(u32::from(u16::MAX)) as u16)
        };
        let chunk_res = if block_mode {
            read_block(source, lsn, count, 1, 0, cancel)
        } else {
            read_block(
                source,
                lsn,
                count,
                policy.chunk_attempts,
                policy.retry_delay_ms,
                cancel,
            )
        };
        if chunk_res.device_lost {
            device_lost_message = Some(format!(
                "La unidad ha dejado de responder o se ha retirado el soporte en el LSN {lsn} ({})",
                sense_text(chunk_res.outcome.sense)
            ));
            break;
        }
        if chunk_res.outcome.ok {
            // Lectura correcta: si había bloques retenidos, confirmar el borde.
            if !pending.is_empty() {
                let mut env = ResolveEnv {
                    source,
                    raw_cd,
                    sector_size,
                    iso_limit,
                    policy,
                    cancel,
                    states,
                    attempts_log,
                    error_log,
                    messages,
                    errors_noted: &mut errors_noted,
                    block_chunks: &mut block_chunks,
                    block_sectors_marked: &mut block_sectors_marked,
                    bin_writer: &mut bin_writer,
                    iso_writer: &mut iso_writer,
                    bytes_read: &mut bytes_read,
                    cancelled: &mut cancelled,
                };
                let lost = resolve_pending(&mut pending, &mut env, on_event)?;
                if device_lost_message.is_none() {
                    device_lost_message = lost;
                }
                if cancelled || device_lost_message.is_some() {
                    break;
                }
            }
            block_mode = false;
            let buffer = chunk_res.outcome.data;
            for k in 0..u32::from(count) {
                let s = lsn + k;
                states[s as usize] = if raw_cd {
                    let off = k as usize * sector_size;
                    let raw = &buffer[off..off + sector_size];
                    let (state, err) = classify_sector(raw, s, raw_cd);
                    error_log[s as usize] = err;
                    state
                } else {
                    SectorState::Recovered
                };
                attempts_log[s as usize] = chunk_res.attempts;
            }
            write_chunk_data(
                lsn,
                count,
                &buffer,
                raw_cd,
                sector_size,
                iso_limit,
                &mut bin_writer,
                &mut iso_writer,
            )?;
            bytes_read += buffer.len() as u64;
        } else if block_mode {
            // Bloque fallido dentro de la zona dañada.
            if pending.len() >= COARSE_RETENTION {
                // La cola está llena: el más antiguo queda como interior.
                let old = pending.remove(0);
                let zeros = vec![0u8; usize::from(old.count) * sector_size];
                mark_coarse_block(
                    old.lsn,
                    old.count,
                    old.attempts,
                    &old.sense,
                    states,
                    attempts_log,
                    error_log,
                    messages,
                    &mut block_chunks,
                    &mut block_sectors_marked,
                    on_event,
                );
                write_chunk_data(
                    old.lsn,
                    old.count,
                    &zeros,
                    raw_cd,
                    sector_size,
                    iso_limit,
                    &mut bin_writer,
                    &mut iso_writer,
                )?;
                bytes_read += zeros.len() as u64;
            }
            let last_lsn = lsn + u32::from(count) - 1;
            let probe = read_block(source, last_lsn, 1, 1, 0, cancel);
            if probe.device_lost {
                device_lost_message = Some(format!(
                    "La unidad ha dejado de responder o se ha retirado el soporte en el LSN {last_lsn} ({})",
                    sense_text(probe.outcome.sense)
                ));
                break;
            }
            if probe.outcome.ok {
                // Borde de la zona: resolver los retenidos y refinar este bloque.
                let mut env = ResolveEnv {
                    source,
                    raw_cd,
                    sector_size,
                    iso_limit,
                    policy,
                    cancel,
                    states,
                    attempts_log,
                    error_log,
                    messages,
                    errors_noted: &mut errors_noted,
                    block_chunks: &mut block_chunks,
                    block_sectors_marked: &mut block_sectors_marked,
                    bin_writer: &mut bin_writer,
                    iso_writer: &mut iso_writer,
                    bytes_read: &mut bytes_read,
                    cancelled: &mut cancelled,
                };
                let lost = resolve_pending(&mut pending, &mut env, on_event)?;
                if device_lost_message.is_none() {
                    device_lost_message = lost;
                }
                if cancelled || device_lost_message.is_some() {
                    break;
                }
                let r = refine_block(
                    source,
                    lsn,
                    count,
                    raw_cd,
                    sector_size,
                    policy,
                    cancel,
                    chunk_res.attempts,
                    states,
                    attempts_log,
                    error_log,
                    messages,
                    &mut errors_noted,
                    on_event,
                );
                write_chunk_data(
                    lsn,
                    count,
                    &r.data,
                    raw_cd,
                    sector_size,
                    iso_limit,
                    &mut bin_writer,
                    &mut iso_writer,
                )?;
                bytes_read += r.data.len() as u64;
                if r.cancelled {
                    cancelled = true;
                    break;
                }
                if let Some(msg) = r.device_lost {
                    device_lost_message = Some(msg);
                }
                block_mode = count >= 8 && u64::from(r.failed) * 4 >= u64::from(count) * 3;
            } else {
                // Interior de la zona: se retiene hasta confirmar el borde.
                pending.push(PendingCoarse {
                    lsn,
                    count,
                    attempts: chunk_res.attempts.saturating_add(probe.attempts),
                    sense: sense_text(chunk_res.outcome.sense),
                });
            }
        } else {
            // Bloque fallido en modo normal: refinar sector a sector.
            let r = refine_block(
                source,
                lsn,
                count,
                raw_cd,
                sector_size,
                policy,
                cancel,
                chunk_res.attempts,
                states,
                attempts_log,
                error_log,
                messages,
                &mut errors_noted,
                on_event,
            );
            write_chunk_data(
                lsn,
                count,
                &r.data,
                raw_cd,
                sector_size,
                iso_limit,
                &mut bin_writer,
                &mut iso_writer,
            )?;
            bytes_read += r.data.len() as u64;
            if r.cancelled {
                cancelled = true;
                break;
            }
            if let Some(msg) = r.device_lost {
                device_lost_message = Some(msg);
            }
            block_mode = count >= 8 && u64::from(r.failed) * 4 >= u64::from(count) * 3;
        }

        lsn += u32::from(count);
        if lsn >= total || device_lost_message.is_some() {
            // Fuera del bucle: último aviso de progreso.
            let elapsed = t0.elapsed().as_secs_f64();
            (on_event)(ProgressEvent::Reading {
                sectors_done: lsn,
                total,
                current_lsn: lsn.saturating_sub(1),
                speed_bytes_s: if elapsed > 0.0 {
                    bytes_read as f64 / elapsed
                } else {
                    0.0
                },
                elapsed_secs: elapsed,
            });
            break;
        }
        if last_emit.elapsed() >= Duration::from_millis(100) {
            last_emit = Instant::now();
            let elapsed = t0.elapsed().as_secs_f64();
            (on_event)(ProgressEvent::Reading {
                sectors_done: lsn,
                total,
                current_lsn: lsn.saturating_sub(1),
                speed_bytes_s: if elapsed > 0.0 {
                    bytes_read as f64 / elapsed
                } else {
                    0.0
                },
                elapsed_secs: elapsed,
            });
        }
    }

    if !pending.is_empty() {
        let mut env = ResolveEnv {
            source,
            raw_cd,
            sector_size,
            iso_limit,
            policy,
            cancel,
            states,
            attempts_log,
            error_log,
            messages,
            errors_noted: &mut errors_noted,
            block_chunks: &mut block_chunks,
            block_sectors_marked: &mut block_sectors_marked,
            bin_writer: &mut bin_writer,
            iso_writer: &mut iso_writer,
            bytes_read: &mut bytes_read,
            cancelled: &mut cancelled,
        };
        let lost = resolve_pending(&mut pending, &mut env, on_event)?;
        if device_lost_message.is_none() {
            device_lost_message = lost;
        }
    }
    if block_chunks > 0 {
        log_event(
            messages,
            on_event,
            format!(
                "Zona dañada extensa: {block_chunks} bloque(s), {block_sectors_marked} sectores marcados como ilegibles sin individualizar (cada bloque con ambos extremos comprobados)",
            ),
        );
    }
    if device_lost_message.is_some() {
        log_event(
            messages,
            on_event,
            device_lost_message.clone().unwrap_or_default(),
        );
    }
    if cancelled {
        log_event(
            messages,
            on_event,
            format!(
                "Cancelado por el usuario en el LSN {lsn}; se conservan {} sectores examinados",
                lsn
            ),
        );
    }
    Ok(ReadPhaseOutput {
        bin_writer,
        iso_writer,
        cancelled,
        device_lost_message,
        block_chunks,
        block_sectors_marked,
    })
}

/// Calcula la cobertura y el perfil de un mapa sin ejecutar el motor (útil
/// para pruebas y para el comando de análisis de la CLI).
pub fn analyze_states(
    states: &[SectorState],
    iso: Option<&crate::core::model::IsoSummary>,
) -> crate::core::model::ProfileAssessment {
    profile::assess(states, iso, states.len() as u32)
}

/// Construye las limitaciones a partir de un resumen de cobertura y del medio.
pub fn describe_fill(coverage: &CoverageStats, sector_size: u16) -> SyntheticFill {
    SyntheticFill {
        aplicable: coverage.unreadable > 0,
        sectores: coverage.unreadable,
        bytes: u64::from(coverage.unreadable) * u64::from(sector_size),
        intervalos: Vec::new(),
        nota: "Los sectores ilegibles se han rellenado con ceros para conservar los offsets. Ese contenido es sintético y no procede del soporte.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clasificacion_de_sectores() {
        let good = sector::build_mode1_sector(50, &[0x11; 2048]);
        assert_eq!(classify_sector(&good, 50, true).0, SectorState::Recovered);
        let mut bad = good;
        bad[100] ^= 0xFF;
        let (state, err) = classify_sector(&bad, 50, true);
        assert_eq!(state, SectorState::NotVerifiable);
        assert_eq!(err.as_deref(), Some("EDC inválido"));
        let zeros = [0u8; sector::CD_RAW_SECTOR];
        assert_eq!(
            classify_sector(&zeros, 50, true).0,
            SectorState::NotVerifiable
        );
        // En DVD (lógico) no hay EDC a este nivel.
        assert_eq!(
            classify_sector(&[0u8; 2048], 50, false).0,
            SectorState::Recovered
        );
    }

    #[test]
    fn fill_sintetico() {
        let cov = CoverageStats {
            total: 10,
            recovered: 8,
            unreadable: 2,
            ..Default::default()
        };
        let fill = describe_fill(&cov, 2352);
        assert!(fill.aplicable);
        assert_eq!(fill.bytes, 4704);
    }
}

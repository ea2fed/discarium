//! Generación de la carpeta de preservación: nombres seguros, validación del
//! destino, descriptores CUE/TOC, mapa de sectores, metadatos, informe y
//! manifiesto de hashes.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backend::linux::available_space;
use crate::core::model::{
    format_percent_es, CoverageStats, DriveInfo, JobStatus, MediaInfo, OutputFile,
    ProfileAssessment, ReadPolicy, SectorRun, SectorState, VerificationSummary, APP_NAME,
    APP_VERSION,
};
use crate::core::sector::format_msf;

/// Error de preparación de la salida.
#[derive(Debug)]
pub enum OutputError {
    InvalidDestination(String),
    NotADirectory(String),
    NotWritable(String),
    InsufficientSpace { needed: u64, available: u64 },
    ExhaustedNames(PathBuf),
    Io(String),
}

impl std::fmt::Display for OutputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OutputError::InvalidDestination(m) => write!(f, "carpeta de destino no válida: {m}"),
            OutputError::NotADirectory(m) => {
                write!(f, "la carpeta de destino no es un directorio: {m}")
            }
            OutputError::NotWritable(m) => {
                write!(f, "no se puede escribir en la carpeta de destino: {m}")
            }
            OutputError::InsufficientSpace { needed, available } => write!(
                f,
                "espacio insuficiente: se necesitan {} y hay {} disponibles",
                format_bytes(*needed),
                format_bytes(*available)
            ),
            OutputError::ExhaustedNames(p) => {
                write!(f, "no quedan nombres libres en {}", p.display())
            }
            OutputError::Io(m) => write!(f, "error de escritura: {m}"),
        }
    }
}

impl std::error::Error for OutputError {}

/// Formatea bytes con separador de miles español y unidad binaria.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
    }
}

/// Formatea un número con punto como separador de miles (convención española).
pub fn format_thousands(value: u64) -> String {
    crate::core::model::format_thousands(value)
}

/// Convierte una etiqueta de volumen en un nombre de carpeta seguro y descriptivo.
///
/// Solo conserva letras ASCII (sin tildes), dígitos, guion y guion bajo; el
/// resto se sustituye por guion bajo. Nunca devuelve una ruta ni un nombre
/// reservado: si no queda nada utilizable, usa «DISCO».
pub fn sanitize_label(label: Option<&str>) -> String {
    let Some(label) = label else {
        return "DISCO".to_string();
    };
    let mut out = String::new();
    for ch in label.chars() {
        let mapped = match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' => Some(ch.to_ascii_uppercase()),
            '-' | '_' | ' ' => Some('_'),
            'á' | 'à' | 'ä' | 'â' | 'Á' | 'À' | 'Ä' | 'Â' => Some('A'),
            'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => Some('E'),
            'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => Some('I'),
            'ó' | 'ò' | 'ö' | 'ô' | 'Ó' | 'Ò' | 'Ö' | 'Ô' => Some('O'),
            'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => Some('U'),
            'ñ' | 'Ñ' => Some('N'),
            'ç' | 'Ç' => Some('C'),
            _ => Some('_'),
        };
        if let Some(c) = mapped {
            out.push(c);
        }
    }
    // Colapsa guiones bajos repetidos y recorta en los extremos.
    let mut collapsed = String::new();
    let mut last_underscore = false;
    for c in out.chars() {
        if c == '_' {
            if !last_underscore && !collapsed.is_empty() {
                collapsed.push('_');
            }
            last_underscore = true;
        } else {
            collapsed.push(c);
            last_underscore = false;
        }
    }
    let trimmed = collapsed.trim_matches('_');
    let limited: String = trimmed.chars().take(48).collect();
    let result = limited.trim_matches('_').to_string();
    if result.is_empty() {
        "DISCO".to_string()
    } else {
        result
    }
}

/// Valida que la carpeta de destino sea un directorio existente y escribible,
/// fuera de rutas de dispositivo o del sistema.
pub fn validate_destination(destination: &Path) -> Result<PathBuf, OutputError> {
    if destination.as_os_str().is_empty() {
        return Err(OutputError::InvalidDestination(
            "no se ha indicado carpeta".into(),
        ));
    }
    if destination
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(OutputError::InvalidDestination(
            "la ruta contiene «..»; use una ruta absoluta o normalizada".into(),
        ));
    }
    let meta = fs::metadata(destination)
        .map_err(|e| OutputError::NotADirectory(format!("{}: {e}", destination.display())))?;
    if !meta.is_dir() {
        return Err(OutputError::NotADirectory(
            destination.display().to_string(),
        ));
    }
    let canonical = fs::canonicalize(destination)
        .map_err(|e| OutputError::NotADirectory(format!("{}: {e}", destination.display())))?;
    for forbidden in ["/dev", "/proc", "/sys", "/run"] {
        if canonical.starts_with(forbidden) {
            return Err(OutputError::InvalidDestination(format!(
                "{} está en una ubicación reservada del sistema ({forbidden})",
                canonical.display()
            )));
        }
    }
    // Prueba real de escritura: crear y retirar un archivo temporal con nombre único.
    let probe = canonical.join(format!(
        ".discarium-prueba-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
        }
        Err(e) => {
            return Err(OutputError::NotWritable(format!(
                "{}: {e}",
                canonical.display()
            )))
        }
    }
    Ok(canonical)
}

/// Estima el espacio necesario para la salida completa.
pub fn estimate_needed_bytes(media: &MediaInfo) -> u64 {
    let image = media.image_bytes();
    let iso = u64::from(media.volume_space_sectors.unwrap_or(media.total_sectors))
        * u64::from(media.block_size);
    // La imagen lógica solo se genera para CD; para DVD ya es la imagen principal.
    let extra_iso = if media.is_raw_cd() { iso } else { 0 };
    // Margen para descriptores, mapas, metadatos e informe (2 MiB).
    image + extra_iso + 2 * 1024 * 1024
}

/// Comprueba el espacio disponible en la carpeta de destino.
pub fn check_space(destination: &Path, needed: u64) -> Result<u64, OutputError> {
    let available = available_space(destination).ok_or_else(|| {
        OutputError::NotWritable(format!(
            "no se puede consultar el espacio libre en {}",
            destination.display()
        ))
    })?;
    if available < needed {
        return Err(OutputError::InsufficientSpace { needed, available });
    }
    Ok(available)
}

/// Reserva una carpeta de salida nueva sin sobrescribir nada.
///
/// El nombre se deriva de la etiqueta del disco. Si ya existe, se prueban
/// sufijos numéricos; nunca se reutiliza una carpeta existente.
pub fn reserve_output_dir(root: &Path, label: Option<&str>) -> Result<PathBuf, OutputError> {
    let root = validate_destination(root)?;
    let base = sanitize_label(label);
    for i in 1..=999u32 {
        let name = if i == 1 {
            base.clone()
        } else {
            format!("{base}-{i}")
        };
        let candidate = root.join(&name);
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(OutputError::Io(format!("{}: {e}", candidate.display()))),
        }
    }
    Err(OutputError::ExhaustedNames(root))
}

/// Calcula qué carpeta se creará finalmente sin crearla (vista previa para la interfaz).
pub fn preview_output_dir(root: &Path, label: Option<&str>) -> Option<PathBuf> {
    let root = fs::canonicalize(root).ok()?;
    if !root.is_dir() {
        return None;
    }
    let base = sanitize_label(label);
    for i in 1..=999u32 {
        let name = if i == 1 {
            base.clone()
        } else {
            format!("{base}-{i}")
        };
        let candidate = root.join(&name);
        if fs::symlink_metadata(&candidate).is_err() {
            return Some(candidate);
        }
    }
    None
}

/// Crea un archivo nuevo dentro de la carpeta de salida sin sobrescribir.
///
/// Usa `create_new` (O_CREAT|O_EXCL): falla si el nombre ya existe, aunque sea
/// un enlace simbólico, y no sigue enlaces.
pub fn create_new(dir: &Path, name: &str) -> Result<File, OutputError> {
    let path = dir.join(name);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                OutputError::Io(format!("el archivo {} ya existe", path.display()))
            } else {
                OutputError::Io(format!("{}: {e}", path.display()))
            }
        })
}

/// Texto del estado final en español.
pub fn status_text_es(status: JobStatus) -> &'static str {
    match status {
        JobStatus::Completed => "Preservación completada",
        JobStatus::PartialWithErrors => "Preservación parcial con errores documentados",
        JobStatus::Cancelled => "Operación cancelada",
        JobStatus::Failed => "Error de preservación",
        JobStatus::Unsupported => "Formato no soportado",
    }
}

/// Genera el descriptor CUE para una única pista de datos Mode 1 / 2352.
pub fn render_cue(bin_name: &str, media: &MediaInfo) -> String {
    let label = media.label.clone().unwrap_or_else(|| "sin etiqueta".into());
    format!(
        "REM {APP_NAME} {APP_VERSION} — imagen cruda de CD-ROM\nREM {label} — {} sectores, 2352 B/sector, pista unica de datos\nFILE \"{bin_name}\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        media.total_sectors
    )
}

/// Formatea un número de bloques en MSF para cdrdao (`MM:SS:FF`): es una
/// longitud en bloques, sin el desplazamiento de 150 sectores del MSF absoluto.
pub fn format_msf_blocks(blocks: u32) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        blocks / 4500,
        (blocks / 75) % 60,
        blocks % 75
    )
}

/// Genera el descriptor TOC (estilo cdrdao) para una única pista de datos.
///
/// La imagen `disco.bin` contiene los 2352 bytes crudos de cada sector
/// (sincronismo, cabecera, datos y EDC/ECC), de modo que la pista es
/// `MODE1_RAW` (en cdrdao `MODE1` son 2048 bytes sin cabecera). La longitud de
/// `DATAFILE` es una longitud en bloques (`MM:SS:FF`), no una dirección MSF
/// absoluta: no incorpora los 150 sectores de desplazamiento.
pub fn render_toc(bin_name: &str, media: &MediaInfo) -> String {
    format!(
        "CD_ROM\n\n// {APP_NAME} {APP_VERSION}\n// {} sectores de 2352 bytes (MODE1_RAW)\n\nTRACK MODE1_RAW\nNO COPY\nDATAFILE \"{}\" {}\n",
        media.total_sectors,
        bin_name,
        format_msf_blocks(media.total_sectors)
    )
}

/// Fila del mapa de sectores (intervalo con estado homogéneo).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectorRow {
    pub start: u32,
    pub end: u32,
    pub state: SectorState,
    pub edc: String,
    pub max_attempts: u8,
    pub error: String,
}

/// Agrupa el registro de sectores en intervalos homogéneos.
pub fn build_sector_rows(
    states: &[SectorState],
    attempts: &[u8],
    errors: &[Option<String>],
    raw_cd: bool,
) -> Vec<SectorRow> {
    let mut rows: Vec<SectorRow> = Vec::new();
    for (lsn, state) in states.iter().enumerate() {
        let lsn = lsn as u32;
        let edc = match state {
            SectorState::Recovered => {
                if raw_cd {
                    "valido".to_string()
                } else {
                    "no_aplica".to_string()
                }
            }
            SectorState::Unreadable | SectorState::UnreadableBlock => "no_disponible".to_string(),
            SectorState::NotVerifiable => "invalido".to_string(),
            SectorState::Unexamined => "no_examinado".to_string(),
        };
        let attempts = attempts.get(lsn as usize).copied().unwrap_or(0);
        let error = errors
            .get(lsn as usize)
            .cloned()
            .flatten()
            .unwrap_or_default();
        match rows.last_mut() {
            Some(last)
                if last.end + 1 == lsn
                    && last.state == *state
                    && last.edc == edc
                    && last.error == error =>
            {
                last.end = lsn;
                last.max_attempts = last.max_attempts.max(attempts);
            }
            _ => rows.push(SectorRow {
                start: lsn,
                end: lsn,
                state: *state,
                edc: edc.clone(),
                max_attempts: attempts,
                error,
            }),
        }
    }
    rows
}

/// Coma-separador CSV con entrecomillado mínimo.
fn csv_field(text: &str) -> String {
    if text.contains(',') || text.contains('"') || text.contains('\n') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// Genera el contenido de `sectores.csv`.
pub fn render_sectors_csv(rows: &[SectorRow]) -> String {
    let mut out =
        String::from("lsn_inicio,lsn_fin,sectores,msf_inicio,estado,edc,intentos,error\n");
    for row in rows {
        let count = row.end - row.start + 1;
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            row.start,
            row.end,
            count,
            format_msf(row.start),
            row.state.code(),
            row.edc,
            row.max_attempts,
            csv_field(&row.error)
        ));
    }
    out
}

/// Metadatos de la aplicación.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApplicationInfo {
    pub nombre: String,
    pub version: String,
    pub licencia: String,
}

/// Información del trabajo de preservación.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkInfo {
    pub estado: JobStatus,
    pub estado_texto: String,
    pub inicio: String,
    pub fin: String,
    pub duracion_s: f64,
    pub cancelado: bool,
}

/// Política de lectura aplicada.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadPolicyInfo {
    pub sectores_por_bloque: u16,
    pub intentos_por_bloque: u8,
    pub intentos_por_sector: u8,
    pub pausa_reintento_ms: u64,
}

/// Relleno sintético aplicado a los sectores desconocidos.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyntheticFill {
    pub aplicable: bool,
    pub sectores: u32,
    pub bytes: u64,
    pub intervalos: Vec<SectorRun>,
    pub nota: String,
}

/// Documento `metadata.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Metadata {
    pub esquema: String,
    pub aplicacion: ApplicationInfo,
    pub trabajo: WorkInfo,
    pub unidad: DriveInfo,
    pub medio: MediaInfo,
    pub perfil: ProfileAssessment,
    pub cobertura: CoverageStats,
    pub politica_lectura: ReadPolicyInfo,
    pub relleno_sintetico: SyntheticFill,
    pub archivos: Vec<OutputFile>,
    pub verificacion: Option<VerificationSummary>,
    pub limitaciones: Vec<String>,
    pub mensajes: Vec<String>,
    /// Si es cierto, `SHA256SUMS` incluye también la entrada de
    /// `metadata.json`. Los metadatos históricos no tienen el campo y su
    /// manifiesto de cinco entradas se sigue aceptando.
    #[serde(default)]
    pub manifiesto_con_metadata: bool,
}

impl Metadata {
    /// Construye el documento a partir de los datos del trabajo.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        status: JobStatus,
        started_at: String,
        finished_at: String,
        duration_secs: f64,
        drive: &DriveInfo,
        media: &MediaInfo,
        profile: ProfileAssessment,
        coverage: CoverageStats,
        policy: &ReadPolicy,
        rows: &[SectorRow],
        files: Vec<OutputFile>,
        verification: Option<VerificationSummary>,
        limitations: Vec<String>,
        messages: Vec<String>,
    ) -> Self {
        // Intervalos de relleno sintético: todos los sectores sin datos reales.
        let mut intervals = Vec::new();
        let mut synthetic_sectors = 0u32;
        for row in rows {
            if row.state.is_unreadable() {
                intervals.push(SectorRun {
                    start: row.start,
                    len: row.end - row.start + 1,
                });
                synthetic_sectors += row.end - row.start + 1;
            }
        }
        let sector_size = u64::from(media.sector_size);
        Metadata {
            esquema: "discarium.metadata/1".to_string(),
            aplicacion: ApplicationInfo {
                nombre: APP_NAME.to_string(),
                version: APP_VERSION.to_string(),
                licencia: "GPL-3.0-only".to_string(),
            },
            trabajo: WorkInfo {
                estado: status,
                estado_texto: status_text_es(status).to_string(),
                inicio: started_at,
                fin: finished_at,
                duracion_s: duration_secs,
                cancelado: status == JobStatus::Cancelled,
            },
            unidad: drive.clone(),
            medio: media.clone(),
            perfil: profile,
            cobertura: coverage,
            politica_lectura: ReadPolicyInfo {
                sectores_por_bloque: policy.chunk_sectors,
                intentos_por_bloque: policy.chunk_attempts,
                intentos_por_sector: policy.sector_attempts,
                pausa_reintento_ms: policy.retry_delay_ms,
            },
            relleno_sintetico: SyntheticFill {
                aplicable: synthetic_sectors > 0,
                sectores: synthetic_sectors,
                bytes: u64::from(synthetic_sectors) * sector_size,
                intervalos: intervals,
                nota: "Los sectores ilegibles se han rellenado con ceros para conservar los offsets. Ese contenido es sintético y no procede del soporte.".to_string(),
            },
            archivos: files,
            verificacion: verification,
            limitaciones: limitations,
            mensajes: messages,
            manifiesto_con_metadata: true,
        }
    }
}

/// Genera el contenido de `SHA256SUMS` a partir de la lista de archivos.
pub fn render_sha256sums(files: &[OutputFile]) -> String {
    let mut out = String::new();
    for f in files {
        out.push_str(&format!("{}  {}\n", f.sha256, f.name));
    }
    out
}

/// Genera el informe de preservación en Markdown a partir de los metadatos.
pub fn render_report(meta: &Metadata) -> String {
    let media = &meta.medio;
    let cov = &meta.cobertura;
    let mut r = String::new();
    let label = media.label.clone().unwrap_or_else(|| "sin etiqueta".into());
    r.push_str(&format!("# Informe de preservación — {label}\n\n"));
    r.push_str(&format!(
        "**Aplicación:** {} {}\n\n**Fecha:** {}\n\n**Estado:** {}\n\n",
        meta.aplicacion.nombre,
        meta.aplicacion.version,
        meta.trabajo.fin,
        meta.trabajo.estado_texto
    ));
    if meta.trabajo.estado == JobStatus::Cancelled {
        r.push_str(
            "> La operación se canceló antes de terminar. Los archivos generados son un resultado **parcial**: \
             los sectores no examinados no se han leído y la imagen no está completa.\n\n",
        );
    }
    if meta.trabajo.estado == JobStatus::Failed {
        r.push_str(
            "> El trabajo se interrumpió por un error técnico. Los archivos generados son un resultado **parcial** \
             y no deben considerarse una imagen finalizada.\n\n",
        );
    }

    r.push_str("## 1. Identificación del disco\n\n");
    r.push_str("| Concepto | Valor |\n|---|---|\n");
    r.push_str(&format!("| Etiqueta de volumen | `{label}` |\n"));
    r.push_str(&format!("| Tipo de medio | {} |\n", media_kind_es(media)));
    r.push_str(&format!(
        "| Formato de sectores | {} |\n",
        if media.is_raw_cd() {
            format!(
                "CD-ROM Mode {}, 2352 bytes por sector",
                media.sector_mode.unwrap_or(1)
            )
        } else {
            format!("{} bytes por sector", media.sector_size)
        }
    ));
    r.push_str(&format!(
        "| Sectores direccionables | {} ({}) |\n",
        format_thousands(u64::from(media.total_sectors)),
        format_msf(media.total_sectors)
    ));
    r.push_str(&format!(
        "| Capacidad de datos | {} ({} bloques de {}) |\n",
        format_bytes(media.user_capacity_bytes()),
        format_thousands(u64::from(media.total_sectors)),
        media.block_size
    ));
    r.push_str(&format!(
        "| Pistas / sesiones | {} pista(s) / {} |\n",
        media.tracks.len(),
        media
            .sessions
            .map(|s| format!("{s} sesión(es)"))
            .unwrap_or_else(|| "sesiones desconocidas".into())
    ));
    r.push_str(&format!(
        "| Sistema de archivos | {} |\n",
        media
            .filesystem
            .clone()
            .unwrap_or_else(|| "no reconocido".into())
    ));
    if let Some(iso) = &media.iso {
        if !iso.root_entries.is_empty() {
            r.push_str(&format!(
                "| Entradas en la raíz | {} |\n",
                iso.root_entries.len()
            ));
        }
    }
    r.push_str("\n## 2. Lector y proceso\n\n");
    r.push_str("| Concepto | Valor |\n|---|---|\n");
    r.push_str(&format!(
        "| Lector | {} {} |\n",
        meta.unidad.vendor, meta.unidad.model
    ));
    r.push_str(&format!("| Dispositivo | `{}` |\n", meta.unidad.path));
    if meta.unidad.simulated {
        r.push_str("| Naturaleza | Unidad simulada (imagen local de prueba) |\n");
    }
    r.push_str(&format!(
        "| Inicio / fin | {} / {} |\n",
        meta.trabajo.inicio, meta.trabajo.fin
    ));
    r.push_str(&format!(
        "| Duración | {} s |\n",
        format!("{:.1}", meta.trabajo.duracion_s).replace('.', ",")
    ));
    r.push_str(&format!(
        "| Política de lectura | bloques de {} sectores, {} intento(s) por bloque, {} por sector |\n",
        meta.politica_lectura.sectores_por_bloque,
        meta.politica_lectura.intentos_por_bloque,
        meta.politica_lectura.intentos_por_sector
    ));
    r.push_str("| Modo de acceso | solo lectura; nunca se escribe en la unidad |\n");

    r.push_str("\n## 3. Formato obtenido\n\n");
    for f in &meta.archivos {
        r.push_str(&format!(
            "- `{}` — {} ({})\n",
            f.name,
            format_bytes(f.size),
            role_es(&f.role)
        ));
    }
    if media.is_raw_cd() {
        r.push_str(
            "\nLa imagen cruda conserva los 2352 bytes de cada sector (sincronismo, cabecera, datos y EDC/ECC). \
             La imagen lógica ISO se deriva únicamente de los datos de usuario Mode 1 y cubre el espacio declarado en el PVD.\n",
        );
    }

    r.push_str("\n## 4. Resultado de la adquisición\n\n");
    r.push_str("| Concepto | Valor |\n|---|---|\n");
    r.push_str(&format!(
        "| Sectores totales | {} |\n",
        format_thousands(u64::from(cov.total))
    ));
    r.push_str(&format!(
        "| Recuperados y verificados (EDC válido) | {} |\n",
        format_thousands(u64::from(cov.recovered))
    ));
    r.push_str(&format!(
        "| Ilegibles (relleno sintético a cero) | {} |\n",
        format_thousands(u64::from(cov.unreadable))
    ));
    if cov.unreadable > 0 {
        r.push_str(&format!(
            "| → confirmados individualmente (sector a sector) | {} |\n",
            format_thousands(u64::from(cov.unreadable_confirmed()))
        ));
        r.push_str(&format!(
            "| → no recuperados en bloque, sin individualizar | {} |\n",
            format_thousands(u64::from(cov.unreadable_in_block))
        ));
    }
    r.push_str(&format!(
        "| No verificables (datos con EDC inválido) | {} |\n",
        format_thousands(u64::from(cov.not_verifiable))
    ));
    r.push_str(&format!(
        "| No examinados | {} |\n",
        format_thousands(u64::from(cov.unexamined))
    ));
    r.push_str(&format!(
        "| Cobertura con datos | {} |\n",
        cov.coverage_percent()
            .map(|p| format_percent_es(p, 3))
            .unwrap_or_else(|| "no calculable".into())
    ));
    if meta.relleno_sintetico.aplicable {
        r.push_str(&format!(
            "\n**Relleno sintético:** {} sectores ({}) sin datos reales, distribuidos en {} intervalo(s). \
             Se han rellenado con ceros para mantener los offsets; ese contenido no procede del soporte.\n",
            format_thousands(u64::from(meta.relleno_sintetico.sectores)),
            format_bytes(meta.relleno_sintetico.bytes),
            meta.relleno_sintetico.intervalos.len()
        ));
    }

    r.push_str("\n## 5. Perfil de preservación\n\n");
    r.push_str(&format!(
        "- **Perfil aplicado:** {} ({})\n",
        profile_es(meta.perfil.profile),
        confidence_es(meta.perfil.confidence)
    ));
    r.push_str("- **Evidencias observadas:**\n");
    for e in &meta.perfil.evidence {
        r.push_str(&format!("  - {e}\n"));
    }
    r.push_str("- **Clasificación de anomalías:**\n");
    if meta.perfil.anomalies.is_empty() {
        r.push_str("  - Ninguna: el disco no presenta anomalías de lectura\n");
    }
    for a in &meta.perfil.anomalies {
        r.push_str(&format!("  - {a}\n"));
    }

    r.push_str("\n## 6. Verificación\n\n");
    match &meta.verificacion {
        Some(v) => {
            r.push_str(&format!(
                "- Archivos recalculados desde disco: {} de {} correctos\n",
                v.files.iter().filter(|f| f.size_ok && f.hash_ok).count(),
                v.files.len()
            ));
            r.push_str(&format!(
                "- Manifiesto SHA256SUMS coherente con los hashes reales: {}\n",
                if v.manifest_ok { "sí" } else { "no" }
            ));
            r.push_str(&format!(
                "- Cobertura del manifiesto: {} entradas ({} archivos de datos y `metadata.json`)\n",
                meta.archivos.len() + 1,
                meta.archivos.len()
            ));
            r.push_str(&format!(
                "- Coherencia de tamaños y formatos: {}\n",
                if v.consistency_ok {
                    "correcta"
                } else {
                    "con discrepancias"
                }
            ));
            if media.is_raw_cd() {
                r.push_str(&format!(
                    "- EDC de la imagen cruda: {} sectores con cabecera comprobados, {} con EDC inválido, {} sin datos\n",
                    format_thousands(u64::from(v.edc_checked)),
                    format_thousands(u64::from(v.edc_invalid)),
                    format_thousands(u64::from(v.edc_skipped_empty))
                ));
            }
            r.push_str(
                "\nLa verificación EDC cubre los primeros 2064 bytes de cada sector. El ECC no está implementado en esta versión, \
                 de modo que un byte de ECC alterado no se detectaría; la integridad del archivo generado se comprueba además por SHA-256.\n",
            );
            for c in &v.consistency {
                r.push_str(&format!("- {c}\n"));
            }
            for n in &v.notes {
                r.push_str(&format!("- Aviso: {n}\n"));
            }
        }
        None => r.push_str("- No se realizó verificación posterior.\n"),
    }

    r.push_str("\n## 7. Sumas SHA-256\n\n```\n");
    for f in &meta.archivos {
        r.push_str(&format!("{}  {}\n", f.sha256, f.name));
    }
    r.push_str("```\n\nEl archivo `SHA256SUMS` permite comprobar las sumas con `sha256sum -c SHA256SUMS`.\n");

    r.push_str("\n## 8. Limitaciones detectadas\n\n");
    if meta.limitaciones.is_empty() {
        r.push_str("- Ninguna adicional a las indicadas en el apartado de verificación.\n");
    } else {
        for l in &meta.limitaciones {
            r.push_str(&format!("- {l}\n"));
        }
    }

    r.push_str("\n## 9. Resultado final\n\n");
    r.push_str(&format!("**{}**\n\n", meta.trabajo.estado_texto));
    r.push_str(
        "El estado «Preservación completada» indica que todos los sectores direccionables se leyeron y \
         superaron la verificación disponible; no implica que el contenido sea utilizable sin el soporte \
         original si existiera alguna protección. Discarium no modifica, parchea ni elude protecciones.\n",
    );
    r
}

/// Añade al informe la fila con el hash de `metadata.json` (que se escribe
/// después del propio informe y por eso no está en `metadata.archivos`).
pub fn render_report_with_metadata_hash(meta: &Metadata, metadata_file: &OutputFile) -> String {
    let report = render_report(meta);
    let marker = "```\n\nEl archivo `SHA256SUMS`";
    let line = format!(
        "{}  {}  (metadatos del trabajo)\n",
        metadata_file.sha256, metadata_file.name
    );
    match report.find(marker) {
        Some(pos) => {
            let mut out = String::with_capacity(report.len() + line.len());
            out.push_str(&report[..pos]);
            out.push_str(&line);
            out.push_str(&report[pos..]);
            out
        }
        None => report,
    }
}

/// Nombre del tipo de medio en español.
pub fn media_kind_es(media: &MediaInfo) -> String {
    match media.kind {
        crate::core::model::MediaKind::CdRom => "CD-ROM (datos)".into(),
        crate::core::model::MediaKind::DvdRom => "DVD-ROM (datos)".into(),
        crate::core::model::MediaKind::CdAudio => "CD de audio (CD-DA)".into(),
        crate::core::model::MediaKind::MixedMode => "CD de modo mixto".into(),
        crate::core::model::MediaKind::DataMultisesion => "Disco multisesión".into(),
        crate::core::model::MediaKind::Unknown => "Desconocido".into(),
    }
}

/// Nombre del perfil en español.
pub fn profile_es(profile: crate::core::model::ProfileKind) -> &'static str {
    use crate::core::model::ProfileKind::*;
    match profile {
        Convencional => "Disco convencional",
        AnilloFx => "Disco FX con anillo físico",
        SafeDisc => "Disco con patrón SafeDisc",
        Generico => "Perfil genérico",
    }
}

/// Nombre de la confianza en español.
pub fn confidence_es(confidence: crate::core::model::Confidence) -> &'static str {
    use crate::core::model::Confidence::*;
    match confidence {
        Identificada => "identificada",
        Probable => "probable",
        Desconocida => "desconocida",
    }
}

/// Descripción del papel de un archivo.
pub fn role_es(role: &str) -> &'static str {
    match role {
        "imagen_cruda" => "imagen cruda 2352 B/sector",
        "imagen_logica" => "imagen lógica ISO 9660",
        "descriptor_cue" => "descriptor CUE",
        "descriptor_toc" => "descriptor TOC",
        "mapa_sectores" => "mapa de sectores",
        "metadatos" => "metadatos JSON",
        "manifiesto" => "manifiesto de hashes",
        "informe" => "informe de preservación",
        _ => "archivo generado",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etiquetas_seguras() {
        assert_eq!(sanitize_label(Some("Disco de prueba")), "DISCO_DE_PRUEBA");
        assert_eq!(sanitize_label(Some("España 2005")), "ESPANA_2005");
        assert_eq!(sanitize_label(Some("../../etc/passwd")), "ETC_PASSWD");
        assert_eq!(sanitize_label(Some("   ")), "DISCO");
        assert_eq!(sanitize_label(None), "DISCO");
        let long = "A".repeat(100);
        assert!(sanitize_label(Some(&long)).len() <= 48);
    }

    #[test]
    fn validacion_de_destino() {
        let tmp = std::env::temp_dir().join(format!(
            "discarium-dest-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let ok = validate_destination(&tmp).unwrap();
        assert!(ok.is_absolute());
        let file = tmp.join("archivo.txt");
        std::fs::write(&file, b"x").unwrap();
        assert!(matches!(
            validate_destination(&file),
            Err(OutputError::NotADirectory(_))
        ));
        assert!(matches!(
            validate_destination(&tmp.join("no-existe")),
            Err(OutputError::NotADirectory(_))
        ));
        assert!(matches!(
            validate_destination(Path::new("/dev")),
            Err(OutputError::InvalidDestination(_))
        ));
        assert!(matches!(
            validate_destination(Path::new("relativa/../x")),
            Err(OutputError::InvalidDestination(_))
        ));
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn reserva_sin_sobrescribir() {
        let tmp = std::env::temp_dir().join(format!(
            "discarium-reserve-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let a = reserve_output_dir(&tmp, Some("ETIQUETA_PRUEBA")).unwrap();
        let b = reserve_output_dir(&tmp, Some("ETIQUETA_PRUEBA")).unwrap();
        let c = reserve_output_dir(&tmp, Some("ETIQUETA_PRUEBA")).unwrap();
        assert_eq!(a.file_name().unwrap(), "ETIQUETA_PRUEBA");
        assert_eq!(b.file_name().unwrap(), "ETIQUETA_PRUEBA-2");
        assert_eq!(c.file_name().unwrap(), "ETIQUETA_PRUEBA-3");
        // Los archivos nuevos nunca se abren dos veces.
        let dir = &a;
        let _f = create_new(dir, "disco.bin").unwrap();
        assert!(create_new(dir, "disco.bin").is_err());
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn espacio_insuficiente_se_detecta() {
        let tmp = std::env::temp_dir();
        let err = check_space(&tmp, u64::MAX / 2).unwrap_err();
        assert!(matches!(err, OutputError::InsufficientSpace { .. }));
    }

    #[test]
    fn cue_y_toc_coherentes() {
        let media = MediaInfo {
            kind: crate::core::model::MediaKind::CdRom,
            label: Some("PRUEBA".into()),
            total_sectors: 343_028,
            sector_size: 2352,
            sector_mode: Some(1),
            block_size: 2048,
            tracks: vec![],
            sessions: Some(1),
            filesystem: None,
            volume_space_sectors: None,
            iso: None,
            supported: true,
            unsupported_reason: None,
            notes: vec![],
        };
        let cue = render_cue("disco.bin", &media);
        assert!(cue.contains("FILE \"disco.bin\" BINARY"));
        assert!(cue.contains("TRACK 01 MODE1/2352"));
        let toc = render_toc("disco.bin", &media);
        assert!(toc.contains("TRACK MODE1_RAW"));
        assert!(toc.contains("DATAFILE \"disco.bin\" 76:13:53"));
    }

    #[test]
    fn filas_de_sectores_agrupan() {
        let states = vec![
            SectorState::Recovered,
            SectorState::Recovered,
            SectorState::Unreadable,
            SectorState::Unreadable,
            SectorState::Unexamined,
        ];
        let attempts = vec![1, 1, 3, 3, 0];
        let errors = vec![None, None, Some("key=3".into()), Some("key=3".into()), None];
        let rows = build_sector_rows(&states, &attempts, &errors, true);
        assert_eq!(rows.len(), 3);
        assert_eq!((rows[0].start, rows[0].end), (0, 1));
        assert_eq!(rows[1].state, SectorState::Unreadable);
        assert_eq!(rows[1].max_attempts, 3);
        assert_eq!(rows[1].error, "key=3");
        assert_eq!(rows[2].state, SectorState::Unexamined);
        let csv = render_sectors_csv(&rows);
        assert!(
            csv.starts_with("lsn_inicio,lsn_fin,sectores,msf_inicio,estado,edc,intentos,error\n")
        );
        assert!(csv.contains("0,1,2,00:02:00,recuperado,valido,1,"));
        assert!(csv.contains("2,3,2,00:02:02,ilegible,no_disponible,3,key=3"));
    }
}

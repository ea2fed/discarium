//! Tipos de dominio compartidos por el motor, el backend, la salida y la interfaz.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const APP_NAME: &str = "Discarium";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Estado de una unidad óptica detectada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriveState {
    /// Unidad lista con soporte insertado y legible.
    Ready,
    /// Unidad accesible pero sin soporte.
    NoDisc,
    /// Bandeja abierta.
    TrayOpen,
    /// Unidad presente pero aún no lista (arranque, cambio de medio).
    NotReady,
    /// La unidad responde pero no permite determinar si hay medio.
    UnknownMedia,
    /// El dispositivo existe pero el usuario no tiene permisos de lectura.
    NoPermission,
    /// La unidad ha desaparecido o no responde.
    Unavailable,
}

/// Unidad óptica detectada en el sistema.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DriveInfo {
    /// Ruta del dispositivo, por ejemplo `/dev/sr0` o `sim:ruta/imagen.bin`.
    pub path: String,
    pub vendor: String,
    pub model: String,
    pub state: DriveState,
    pub media_present: bool,
    /// `true` cuando la "unidad" es en realidad una imagen local usada para pruebas.
    pub simulated: bool,
    /// Explicación breve del estado (permisos, error del dispositivo...).
    pub detail: Option<String>,
}

impl DriveInfo {
    /// Etiqueta legible para selectores: «Modelo — /dev/sr0».
    pub fn display_name(&self) -> String {
        if self.simulated {
            format!("{} — {}", self.model, self.path)
        } else if self.model.is_empty() {
            self.path.clone()
        } else {
            format!("{} — {}", self.model, self.path)
        }
    }
}

/// Familia del soporte detectado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    CdRom,
    DvdRom,
    CdAudio,
    MixedMode,
    DataMultisesion,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Data,
    Audio,
}

/// Pista de la tabla de contenidos. `end_lsn` es exclusivo.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrackInfo {
    pub number: u8,
    pub kind: TrackKind,
    pub start_lsn: u32,
    pub end_lsn: u32,
}

impl TrackInfo {
    pub fn sectors(&self) -> u32 {
        self.end_lsn.saturating_sub(self.start_lsn)
    }
}

/// Resumen del sistema de archivos ISO 9660 leído del volumen.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IsoSummary {
    pub pvd_ok: bool,
    pub volume_id: Option<String>,
    pub volume_space_sectors: Option<u32>,
    pub logical_block_size: Option<u32>,
    pub has_joliet: bool,
    /// Nombres de las entradas del directorio raíz (limitado para no crecer sin control).
    pub root_entries: Vec<String>,
    /// `true` si el campo «Application Use» o «Reserved» del PVD contiene bytes distintos de cero.
    pub pvd_extra_nonzero: bool,
}

/// Información del medio detectado en una unidad.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaInfo {
    pub kind: MediaKind,
    pub label: Option<String>,
    /// Total de sectores físicos direccionables (en CD incluye los 150 de post-gap).
    pub total_sectors: u32,
    /// Tamaño de sector que devuelve el lector para este medio (2352 en CD crudo, 2048 en DVD).
    pub sector_size: u16,
    /// Modo de sector CD detectado en la cabecera (1 o 2); `None` si no aplica o no se pudo leer.
    #[serde(default)]
    pub sector_mode: Option<u8>,
    /// Tamaño de bloque lógico (2048 en ISO 9660).
    pub block_size: u32,
    pub tracks: Vec<TrackInfo>,
    pub sessions: Option<u8>,
    pub filesystem: Option<String>,
    pub volume_space_sectors: Option<u32>,
    pub iso: Option<IsoSummary>,
    /// `true` si la versión 0.1.0 puede preservar este medio correctamente.
    pub supported: bool,
    pub unsupported_reason: Option<String>,
    pub notes: Vec<String>,
}

impl MediaInfo {
    /// Capacidad aproximada en bytes de datos de usuario.
    pub fn user_capacity_bytes(&self) -> u64 {
        u64::from(self.total_sectors) * u64::from(self.block_size)
    }
    /// Tamaño que ocupará la imagen cruda (CD) o lógica (DVD).
    pub fn image_bytes(&self) -> u64 {
        u64::from(self.total_sectors) * u64::from(self.sector_size)
    }
    pub fn is_raw_cd(&self) -> bool {
        self.kind == MediaKind::CdRom && self.sector_size == 2352
    }
}

/// Estado de lectura de un sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectorState {
    /// Leído y verificado (EDC válido cuando el formato lo permite).
    Recovered,
    /// El lector no pudo entregar datos; el hueco se rellena con ceros sintéticos.
    /// El fallo se confirmó leyendo el sector individualmente.
    Unreadable,
    /// No recuperado al leer por bloques dentro de una zona dañada extensa: no
    /// se individualizó el sector (los extremos del bloque sí se comprobaron).
    UnreadableBlock,
    /// Se obtuvieron bytes, pero su control de integridad no es válido.
    NotVerifiable,
    /// No llegó a examinarse (por ejemplo, tras una cancelación).
    Unexamined,
}

impl SectorState {
    /// ¿Es un sector sin datos (ilegible confirmado individualmente o marcado
    /// en bloque)?
    pub fn is_unreadable(&self) -> bool {
        matches!(self, SectorState::Unreadable | SectorState::UnreadableBlock)
    }

    pub fn code(&self) -> &'static str {
        match self {
            SectorState::Recovered => "recuperado",
            SectorState::Unreadable => "ilegible",
            SectorState::UnreadableBlock => "ilegible_bloque",
            SectorState::NotVerifiable => "no_verificable",
            SectorState::Unexamined => "no_examinado",
        }
    }

    pub fn from_code(code: &str) -> Option<SectorState> {
        match code {
            "recuperado" => Some(SectorState::Recovered),
            "ilegible" => Some(SectorState::Unreadable),
            "ilegible_bloque" => Some(SectorState::UnreadableBlock),
            "no_verificable" => Some(SectorState::NotVerifiable),
            "no_examinado" => Some(SectorState::Unexamined),
            _ => None,
        }
    }
}

/// Recuento de sectores por estado.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageStats {
    pub total: u32,
    pub recovered: u32,
    /// Total de sectores sin datos: incluye los confirmados individualmente y
    /// los no recuperados en bloque.
    pub unreadable: u32,
    /// Subconjunto de `unreadable`: sectores marcados en bloque sin
    /// individualizar dentro de una zona dañada extensa.
    #[serde(default)]
    pub unreadable_in_block: u32,
    pub not_verifiable: u32,
    pub unexamined: u32,
}

impl CoverageStats {
    pub fn from_states(states: &[SectorState]) -> Self {
        let mut s = CoverageStats {
            total: states.len() as u32,
            ..Default::default()
        };
        for state in states {
            match state {
                SectorState::Recovered => s.recovered += 1,
                SectorState::Unreadable => s.unreadable += 1,
                SectorState::UnreadableBlock => {
                    s.unreadable += 1;
                    s.unreadable_in_block += 1;
                }
                SectorState::NotVerifiable => s.not_verifiable += 1,
                SectorState::Unexamined => s.unexamined += 1,
            }
        }
        s
    }

    /// Sectores ilegibles confirmados leyendo el sector individualmente.
    pub fn unreadable_confirmed(&self) -> u32 {
        self.unreadable.saturating_sub(self.unreadable_in_block)
    }

    /// Sectores con datos aprovechables (recuperados o presentes pero no verificables).
    pub fn with_data(&self) -> u32 {
        self.recovered + self.not_verifiable
    }

    /// Porcentaje de cobertura sobre el total, o `None` si no hay total conocido.
    pub fn coverage_percent(&self) -> Option<f64> {
        if self.total == 0 {
            None
        } else {
            Some(100.0 * f64::from(self.with_data()) / f64::from(self.total))
        }
    }

    /// Porcentaje de sectores recuperados y verificados.
    pub fn recovered_percent(&self) -> Option<f64> {
        if self.total == 0 {
            None
        } else {
            Some(100.0 * f64::from(self.recovered) / f64::from(self.total))
        }
    }

    pub fn has_errors(&self) -> bool {
        self.unreadable > 0 || self.not_verifiable > 0
    }
}

/// Intervalo contiguo de sectores.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectorRun {
    pub start: u32,
    pub len: u32,
}

impl SectorRun {
    pub fn end(&self) -> u32 {
        self.start + self.len - 1
    }
    pub fn contains(&self, lsn: u32) -> bool {
        lsn >= self.start && lsn < self.start + self.len
    }
}

/// Perfiles de diagnóstico iniciales.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileKind {
    /// Disco convencional sin anomalías de lectura.
    Convencional,
    /// Anomalías compatibles con anillos FX (banda continua ilegible).
    AnilloFx,
    /// Anomalías compatibles con SafeDisc (sectores dispersos al principio del disco).
    SafeDisc,
    /// Perfil genérico: no hay evidencia suficiente para una familia.
    Generico,
}

/// Grado de confianza de la clasificación.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Identificada,
    Probable,
    Desconocida,
}

/// Resultado del diagnóstico de perfil.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProfileAssessment {
    pub profile: ProfileKind,
    pub confidence: Confidence,
    /// Evidencias observadas, en español, para el informe.
    pub evidence: Vec<String>,
    /// Intervalos de sectores ilegibles.
    pub unreadable_runs: Vec<SectorRun>,
    /// Intervalos de sectores leídos pero no verificables.
    pub not_verifiable_runs: Vec<SectorRun>,
    /// Clasificación de las anomalías: fabricación/protección, accidental o indeterminada.
    pub anomalies: Vec<String>,
}

/// Fase de un trabajo de preservación.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Preparing,
    Reading,
    WritingDerived,
    Verifying,
    WritingReport,
    Finished,
}

/// Estado final del trabajo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    /// Todos los sectores recuperados y verificados.
    Completed,
    /// Imagen generada con huecos o sectores no verificables documentados.
    PartialWithErrors,
    /// Cancelado por el usuario; se conserva el resultado parcial identificado como tal.
    Cancelled,
    /// Error técnico que impide continuar.
    Failed,
    /// El medio no está soportado por esta versión.
    Unsupported,
}

impl JobStatus {
    pub fn is_final_ok(&self) -> bool {
        matches!(self, JobStatus::Completed | JobStatus::PartialWithErrors)
    }
}

/// Archivo generado en la carpeta de preservación.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutputFile {
    pub name: String,
    /// Papel del archivo: imagen_cruda, imagen_logica, descriptor_cue, descriptor_toc,
    /// manifiesto, metadatos, mapa_sectores, informe.
    pub role: String,
    pub size: u64,
    pub sha256: String,
}

/// Resultado de comprobar un archivo ya cerrado en disco.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileVerification {
    pub name: String,
    pub expected_size: u64,
    pub actual_size: u64,
    pub sha256: String,
    pub size_ok: bool,
    pub hash_ok: bool,
}

/// Resumen de la verificación posterior a la escritura.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VerificationSummary {
    pub files: Vec<FileVerification>,
    pub all_files_ok: bool,
    /// Sectores crudos comprobados por EDC durante la verificación.
    pub edc_checked: u32,
    pub edc_invalid: u32,
    pub edc_skipped_empty: u32,
    /// Comprobaciones de coherencia de tamaños y formatos.
    pub consistency: Vec<String>,
    pub consistency_ok: bool,
    pub manifest_ok: bool,
    pub notes: Vec<String>,
}

/// Resultado completo de una digitalización.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JobResult {
    pub status: JobStatus,
    pub output_dir: PathBuf,
    pub media: MediaInfo,
    pub coverage: CoverageStats,
    pub profile: ProfileAssessment,
    pub files: Vec<OutputFile>,
    pub verification: Option<VerificationSummary>,
    pub started_at: String,
    pub finished_at: String,
    pub duration_secs: f64,
    pub messages: Vec<String>,
}

/// Configuración de lectura aplicada por el motor.
#[derive(Clone, Copy, Debug)]
pub struct ReadPolicy {
    /// Sectores por petición en la pasada principal.
    pub chunk_sectors: u16,
    /// Intentos por bloque antes de bajar a sector a sector.
    pub chunk_attempts: u8,
    /// Intentos por sector individual.
    pub sector_attempts: u8,
    /// Pausa entre reintentos (milisegundos).
    pub retry_delay_ms: u64,
}

impl Default for ReadPolicy {
    fn default() -> Self {
        ReadPolicy {
            chunk_sectors: 16,
            chunk_attempts: 2,
            sector_attempts: 3,
            retry_delay_ms: 40,
        }
    }
}

/// Peldaño de salida del motor.
#[derive(Clone, Debug)]
pub enum ProgressEvent {
    Phase(Phase),
    /// Progreso de lectura: sectores procesados y último LSN leído.
    Reading {
        sectors_done: u32,
        total: u32,
        current_lsn: u32,
        speed_bytes_s: f64,
        elapsed_secs: f64,
    },
    /// Progreso de verificación (0.0 a 1.0 cuando se conoce).
    Verifying {
        fraction: Option<f32>,
        detail: String,
    },
    Log(String),
}

/// Formatea un entero con punto como separador de miles (convención española).
pub fn format_thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Formatea un porcentaje con coma decimal y el número de decimales indicado.
pub fn format_percent_es(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$} %").replace('.', ",")
}

/// Resumen de la ocupación de una carpeta de salida propuesta.
#[derive(Clone, Debug)]
pub struct OutputPlan {
    pub directory: PathBuf,
    pub needed_bytes: u64,
    pub available_bytes: u64,
    pub files: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cobertura_antigua_sin_campo_de_bloque_se_lee() {
        // metadata.json anteriores (v0.1.0 sin el campo) deben seguir cargando.
        let cov: CoverageStats = serde_json::from_str(
            r#"{"total":10,"recovered":8,"unreadable":2,"not_verifiable":0,"unexamined":0}"#,
        )
        .unwrap();
        assert_eq!(cov.unreadable, 2);
        assert_eq!(cov.unreadable_in_block, 0);
        assert_eq!(cov.unreadable_confirmed(), 2);
    }

    #[test]
    fn codigos_de_estado_distinguen_bloque() {
        assert_eq!(SectorState::Unreadable.code(), "ilegible");
        assert_eq!(SectorState::UnreadableBlock.code(), "ilegible_bloque");
        assert_eq!(
            SectorState::from_code("ilegible_bloque"),
            Some(SectorState::UnreadableBlock)
        );
        assert!(SectorState::UnreadableBlock.is_unreadable());
        assert!(!SectorState::NotVerifiable.is_unreadable());
        let states = [
            SectorState::Recovered,
            SectorState::Unreadable,
            SectorState::UnreadableBlock,
            SectorState::UnreadableBlock,
        ];
        let c = CoverageStats::from_states(&states);
        assert_eq!((c.unreadable, c.unreadable_in_block), (3, 2));
        assert_eq!(c.unreadable_confirmed(), 1);
        assert_eq!(c.with_data(), 1);
    }
}

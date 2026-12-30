//! Acceso a unidades ópticas. Toda la dependencia del sistema operativo queda
//! aislada en `backend::linux`; el resto de la aplicación trabaja con el rasgo
//! [`SectorSource`].
//!
//! En esta versión solo existe backend para GNU/Linux. `backend::simulated`
//! permite pruebas reproducibles sin hardware.

pub mod linux;
pub mod simulated;

use crate::core::model::{DriveInfo, MediaInfo};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Error del backend de dispositivos.
#[derive(Debug)]
pub enum BackendError {
    /// No se puede acceder al dispositivo (permisos, inexistente...).
    Open(String),
    /// La unidad no responde o no es óptica.
    NotOptical(String),
    /// No hay soporte en la unidad.
    NoMedia(String),
    /// La unidad existe y responde, pero todavía no está preparada (arranque,
    /// cambio de medio, atención de unidad transitoria).
    NotReady(String),
    /// Error de comunicación con la unidad.
    Io(String),
    /// El medio no se puede preservar en esta versión.
    Unsupported(String),
    /// La fuente simulada no es válida.
    InvalidSource(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackendError::Open(m) => write!(f, "no se puede abrir el dispositivo: {m}"),
            BackendError::NotOptical(m) => write!(f, "el dispositivo no es una unidad óptica: {m}"),
            BackendError::NoMedia(m) => write!(f, "no hay soporte en la unidad: {m}"),
            BackendError::NotReady(m) => write!(f, "la unidad aún no está preparada: {m}"),
            BackendError::Io(m) => write!(f, "error de comunicación con la unidad: {m}"),
            BackendError::Unsupported(m) => write!(f, "formato no soportado: {m}"),
            BackendError::InvalidSource(m) => write!(f, "fuente no válida: {m}"),
        }
    }
}

impl std::error::Error for BackendError {}

/// Información SCSI sense asociada a una lectura fallida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SenseInfo {
    /// Clave de sentido (2 = NOT READY, 3 = MEDIUM ERROR, 5 = ILLEGAL REQUEST...).
    pub key: u8,
    pub asc: u8,
    pub ascq: u8,
}

impl SenseInfo {
    pub fn key_name(&self) -> &'static str {
        match self.key {
            0 => "NO SENSE",
            1 => "RECOVERED ERROR",
            2 => "NOT READY",
            3 => "MEDIUM ERROR",
            4 => "HARDWARE ERROR",
            5 => "ILLEGAL REQUEST",
            6 => "UNIT ATTENTION",
            7 => "DATA PROTECT",
            11 => "ABORTED COMMAND",
            _ => "DESCONOCIDO",
        }
    }

    /// Descripción textual estable para el registro y el CSV.
    pub fn describe(&self) -> String {
        format!(
            "key={} ({}) ASC=0x{:02X} ASCQ=0x{:02X}",
            self.key,
            self.key_name(),
            self.asc,
            self.ascq
        )
    }
}

/// Resultado de una petición de lectura.
#[derive(Clone, Debug)]
pub struct ReadOutcome {
    /// Siempre `count * sector_size` bytes. Los sectores no transferidos van a cero.
    pub data: Vec<u8>,
    /// `true` si la unidad completó la transferencia sin error.
    pub ok: bool,
    /// Bytes no transferidos (residuo).
    pub resid_bytes: i64,
    /// Información sense cuando hubo error.
    pub sense: Option<SenseInfo>,
}

impl ReadOutcome {
    pub fn ok(data: Vec<u8>) -> Self {
        ReadOutcome {
            data,
            ok: true,
            resid_bytes: 0,
            sense: None,
        }
    }

    pub fn failed(len: usize, resid_bytes: i64, sense: Option<SenseInfo>) -> Self {
        ReadOutcome {
            data: vec![0u8; len],
            ok: false,
            resid_bytes,
            sense,
        }
    }
}

/// Fuente de sectores: una unidad óptica real o una imagen simulada.
pub trait SectorSource: Send {
    /// Tamaño de sector que devuelve [`SectorSource::read`].
    fn sector_size(&self) -> usize;
    /// Total de sectores direccionables.
    fn total_sectors(&self) -> u32;
    /// `true` si los sectores son crudos de CD (2352 B, con cabecera y EDC).
    fn is_raw_cd(&self) -> bool;
    /// Metadatos del medio obtenidos al abrir la fuente.
    fn media(&self) -> &MediaInfo;
    /// Lee `count` sectores desde `lsn`. Nunca falla a nivel de Rust: los
    /// errores del dispositivo se describen en el [`ReadOutcome`].
    fn read(&mut self, lsn: u32, count: u16) -> ReadOutcome;
}

/// Punto de entrada del backend: detección de unidades y apertura de fuentes.
pub struct Backend {
    sysfs_root: PathBuf,
    simulated_image: Option<PathBuf>,
    simulated_errors: Option<String>,
}

impl Backend {
    /// Backend del sistema real. `DISCARIUM_SIMULATE_IMAGE` añade una unidad
    /// simulada para pruebas manuales sin hardware; `DISCARIUM_SIMULATE_ERRORS`
    /// acepta una lista de LSN (`123,456-789`) marcados como ilegibles.
    pub fn system() -> Self {
        let simulated_image = std::env::var_os("DISCARIUM_SIMULATE_IMAGE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let simulated_errors = std::env::var("DISCARIUM_SIMULATE_ERRORS").ok();
        Backend {
            sysfs_root: PathBuf::from("/sys"),
            simulated_image,
            simulated_errors,
        }
    }

    /// Backend con raíz sysfs alternativa (pruebas de detección).
    pub fn with_sysfs_root(sysfs_root: impl Into<PathBuf>) -> Self {
        Backend {
            sysfs_root: sysfs_root.into(),
            simulated_image: None,
            simulated_errors: None,
        }
    }

    /// Añade una imagen local como unidad simulada.
    pub fn with_simulated_image(
        mut self,
        image: impl Into<PathBuf>,
        errors: Option<String>,
    ) -> Self {
        self.simulated_image = Some(image.into());
        self.simulated_errors = errors;
        self
    }

    /// Enumera las unidades ópticas disponibles.
    pub fn list_drives(&self) -> Vec<DriveInfo> {
        let mut drives = linux::scan_optical_drives(&self.sysfs_root);
        if let Some(image) = &self.simulated_image {
            drives.push(simulated::simulated_drive_info(image));
        }
        drives
    }

    /// Abre una fuente de lectura para la unidad indicada.
    pub fn open_source(&self, drive: &DriveInfo) -> Result<Box<dyn SectorSource>, BackendError> {
        if drive.simulated {
            let image = drive
                .path
                .strip_prefix("sim:")
                .map(PathBuf::from)
                .ok_or_else(|| BackendError::InvalidSource(drive.path.clone()))?;
            let errors = self.simulated_errors.clone().unwrap_or_default();
            let source = simulated::SimulatedSource::from_image_file(&image, &errors)?;
            return Ok(Box::new(source));
        }
        let source = linux::LinuxSource::open(Path::new(&drive.path))?;
        Ok(Box::new(source))
    }
}

/// Referencia compartida al backend para los hilos de trabajo.
pub type SharedBackend = Arc<Backend>;

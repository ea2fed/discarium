//! Backend GNU/Linux: detección de unidades por sysfs y lectura de sectores
//! mediante SCSI generic (`SG_IO`) con el comando MMC `READ CD (0xBE)` para CD
//! crudos y `READ(10)` para DVD y lecturas lógicas.
//!
//! Todo el código `unsafe` de Discarium está en este archivo y está aislado en
//! el envoltorio [`sg_io`]. El dispositivo se abre siempre en solo lectura
//! (`O_RDONLY`): este backend no contiene ninguna operación de escritura sobre
//! el medio ni sobre la unidad.

use std::ffi::CString;
use std::fs;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::path::PathBuf;

use super::{BackendError, ReadOutcome, SectorSource, SenseInfo};
use crate::core::iso9660::{self, DirEntry, Pvd};
use crate::core::model::{
    DriveInfo, DriveState, IsoSummary, MediaInfo, MediaKind, TrackInfo, TrackKind,
};
use crate::core::sector::{self, CD_RAW_SECTOR, LOGICAL_SECTOR};

/// Constante `SG_IO` de `<scsi/sg.h>`.
const SG_IO: libc::c_ulong = 0x2285;
/// `SG_DXFER_FROM_DEV` (lectura de dispositivo a memoria).
const SG_DXFER_FROM_DEV: libc::c_int = -3;
/// `SG_DXFER_NONE` (órdenes sin transferencia de datos, p. ej. TEST UNIT READY).
const SG_DXFER_NONE: libc::c_int = -1;
/// Bit `DRIVER_SENSE` de `driver_status`: el búfer de sentido es válido; no es
/// por sí mismo un error de comunicación.
const DRIVER_SENSE: u16 = 0x08;
/// `CDROM_DRIVE_STATUS` de `<linux/cdrom.h>`.
const CDROM_DRIVE_STATUS: libc::c_ulong = 0x5326;
/// Estados devueltos por `CDROM_DRIVE_STATUS` (los demás se tratan como no listos).
const CDS_NO_DISC: libc::c_int = 1;
const CDS_TRAY_OPEN: libc::c_int = 2;
const CDS_DRIVE_NOT_READY: libc::c_int = 3;
const CDS_DISC_OK: libc::c_int = 4;

const TIMEOUT_MS: u32 = 15_000;

/// Cabecera `sg_io_hdr_t` de `<scsi/sg.h>`. La disposición debe coincidir con
/// la del núcleo; se comprueba en las pruebas de tamaño y alineación.
#[repr(C)]
struct SgIoHdr {
    interface_id: libc::c_int,
    dxfer_direction: libc::c_int,
    cmd_len: libc::c_uchar,
    mx_sb_len: libc::c_uchar,
    iovec_count: libc::c_ushort,
    dxfer_len: libc::c_uint,
    dxferp: *mut libc::c_void,
    cmdp: *const libc::c_uchar,
    sbp: *mut libc::c_uchar,
    timeout: libc::c_uint,
    flags: libc::c_uint,
    pack_id: libc::c_int,
    usr_ptr: *mut libc::c_void,
    status: libc::c_uchar,
    masked_status: libc::c_uchar,
    msg_status: libc::c_uchar,
    sb_len_wr: libc::c_uchar,
    host_status: libc::c_ushort,
    driver_status: libc::c_ushort,
    resid: libc::c_int,
    duration: libc::c_uint,
    info: libc::c_uint,
}

/// Resultado en bruto de un comando SG_IO, con todos los campos de diagnóstico
/// que el núcleo devuelve en la cabecera.
#[derive(Clone, Debug)]
struct SgResult {
    ok: bool,
    status: u8,
    host_status: u16,
    driver_status: u16,
    sb_len_wr: u8,
    /// Bytes que la unidad no llegó a transferir (0 si la transferencia fue completa).
    resid: i32,
    /// Longitud del búfer solicitado.
    dxfer_len: u32,
    /// Duración informada por el núcleo, en milisegundos.
    duration: u32,
    sense: Option<SenseInfo>,
}

impl SgResult {
    /// Bytes realmente transferidos.
    fn transferred(&self) -> usize {
        let len = i64::from(self.dxfer_len);
        let rest = i64::from(self.resid).clamp(0, len);
        (len - rest) as usize
    }

    /// `true` si el fallo no procede de una respuesta SCSI con sentido asociado
    /// (error de host, de driver o estado SCSI sin sentido).
    fn comm_error(&self) -> bool {
        self.host_status != 0
            || (self.driver_status & !DRIVER_SENSE) != 0
            || (self.status != 0 && self.sense.is_none())
    }

    /// Resumen técnico de todos los campos, para registro y mensajes de error.
    fn summary(&self) -> String {
        let mut out = match &self.sense {
            Some(s) => s.describe(),
            None => "sin información sense".to_string(),
        };
        out.push_str(&format!("; status=0x{:02X}", self.status));
        if self.sb_len_wr != 0 {
            out.push_str(&format!("; sense_len={}", self.sb_len_wr));
        }
        if self.host_status != 0 {
            out.push_str(&format!(
                "; host_status=0x{:02X} ({})",
                self.host_status,
                host_status_text(self.host_status)
            ));
        }
        if self.driver_status != 0 {
            out.push_str(&format!("; driver_status=0x{:02X}", self.driver_status));
        }
        let restante = i64::from(self.resid).clamp(0, i64::from(self.dxfer_len));
        out.push_str(&format!(
            "; resid={} de {} bytes; {} ms",
            restante, self.dxfer_len, self.duration
        ));
        out
    }
}

/// Nombre del código `host_status` de `<scsi/sg.h>`.
fn host_status_text(code: u16) -> &'static str {
    match code {
        0x00 => "DID_OK",
        0x01 => "DID_NO_CONNECT",
        0x02 => "DID_BUS_BUSY",
        0x03 => "DID_TIME_OUT",
        0x04 => "DID_BAD_TARGET",
        0x05 => "DID_ABORT",
        0x06 => "DID_PARITY",
        0x07 => "DID_ERROR",
        0x08 => "DID_RESET",
        0x09 => "DID_BAD_INTR",
        0x0A => "DID_PASSTHROUGH",
        0x0B => "DID_SOFT_ERROR",
        _ => "DID_DESCONOCIDO",
    }
}

/// Condición de éxito de `SG_IO`.
///
/// Un residuo positivo es normal en órdenes de respuesta de longitud variable
/// (READ TOC, GET CONFIGURATION): indica cuántos bytes del búfer no se usaron.
fn sg_success(status: u8, host_status: u16, driver_status: u16) -> bool {
    status == 0 && host_status == 0 && (driver_status & !DRIVER_SENSE) == 0
}

/// Categoría de diagnóstico de un fallo de la unidad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FailureKind {
    /// No hay soporte en la unidad (NOT READY con causa de medio ausente).
    NoMedia,
    /// La unidad todavía no está preparada (arranque, cambio de medio) o avisa
    /// de una atención de unidad transitoria.
    NotReady,
    /// La unidad responde, pero no permite saber si hay medio.
    UnknownMedia,
    /// Error de comunicación: host, driver o estado SCSI sin sentido asociado.
    CommError,
}

/// Fallo clasificado con su información sense (si la hay) y el detalle técnico.
#[derive(Clone, Debug)]
struct Failure {
    kind: FailureKind,
    sense: Option<SenseInfo>,
    detail: String,
}

impl Failure {
    fn new(kind: FailureKind, sense: Option<SenseInfo>, detail: String) -> Self {
        Failure {
            kind,
            sense,
            detail,
        }
    }

    /// Convierte el fallo en el error del backend correspondiente.
    fn into_backend_error(self) -> BackendError {
        match self.kind {
            FailureKind::NoMedia => BackendError::NoMedia(self.detail),
            FailureKind::NotReady => BackendError::NotReady(self.detail),
            FailureKind::UnknownMedia => {
                BackendError::Io(format!("presencia de medio desconocida: {}", self.detail))
            }
            FailureKind::CommError => BackendError::Io(self.detail),
        }
    }
}

/// Clasifica un resultado `SG_IO` fallido.
fn classify_failure(command: &str, res: &SgResult) -> Failure {
    let detail = format!("{command}: {}", res.summary());
    if let Some(sense) = res.sense {
        let kind = match sense.key {
            2 => {
                if sense.asc == 0x3A {
                    FailureKind::NoMedia
                } else {
                    FailureKind::NotReady
                }
            }
            // UNIT ATTENTION: transitorio (cambio de medio, reinicio de la unidad).
            6 => FailureKind::NotReady,
            // HARDWARE ERROR y ABORTED COMMAND: fallo de la unidad o del enlace.
            4 | 11 => FailureKind::CommError,
            // MEDIUM ERROR, ILLEGAL REQUEST...: la unidad responde, pero el estado
            // del medio no se puede determinar.
            _ => FailureKind::UnknownMedia,
        };
        return Failure::new(kind, Some(sense), detail);
    }
    if res.comm_error() {
        Failure::new(FailureKind::CommError, None, detail)
    } else {
        // Éxito de transporte sin sentido: no se puede atribuir al medio.
        Failure::new(FailureKind::UnknownMedia, None, detail)
    }
}

/// Traduce un fallo al estado que se muestra en la interfaz para la unidad.
fn drive_state_from_failure(failure: &Failure) -> (DriveState, Option<String>) {
    match failure.kind {
        FailureKind::NoMedia => (DriveState::NoDisc, Some(failure.detail.clone())),
        FailureKind::NotReady => (DriveState::NotReady, Some(failure.detail.clone())),
        FailureKind::UnknownMedia => (DriveState::UnknownMedia, Some(failure.detail.clone())),
        FailureKind::CommError => (
            DriveState::Unavailable,
            Some(format!(
                "error de comunicación con la unidad: {}",
                failure.detail
            )),
        ),
    }
}

fn errno_text() -> String {
    std::io::Error::last_os_error().to_string()
}

/// Envía un comando SCSI con `SG_IO`.
///
/// # Safety
/// `fd` debe ser un descriptor abierto. `buf` se usa como búfer de datos del
/// comando y `cdb` con la longitud indicada en `cdb.len()`. El núcleo copia
/// datos hacia `buf` (transferencia FROM_DEV); el búfer no se comparte.
unsafe fn sg_io(
    fd: RawFd,
    cdb: &[u8],
    buf: &mut [u8],
    timeout_ms: u32,
) -> Result<SgResult, BackendError> {
    let mut sense = [0u8; 64];
    let (direction, dxferp, dxfer_len) = if buf.is_empty() {
        (SG_DXFER_NONE, std::ptr::null_mut(), 0u32)
    } else {
        (
            SG_DXFER_FROM_DEV,
            buf.as_mut_ptr().cast::<libc::c_void>(),
            buf.len() as u32,
        )
    };
    let mut hdr = SgIoHdr {
        interface_id: b'S' as libc::c_int,
        dxfer_direction: direction,
        cmd_len: cdb.len() as libc::c_uchar,
        mx_sb_len: sense.len() as libc::c_uchar,
        iovec_count: 0,
        dxfer_len,
        dxferp,
        cmdp: cdb.as_ptr(),
        sbp: sense.as_mut_ptr(),
        timeout: timeout_ms,
        flags: 0,
        pack_id: 0,
        usr_ptr: std::ptr::null_mut(),
        status: 0,
        masked_status: 0,
        msg_status: 0,
        sb_len_wr: 0,
        host_status: 0,
        driver_status: 0,
        resid: 0,
        duration: 0,
        info: 0,
    };
    // SAFETY: el descriptor pertenece a una fuente abierta; las estructuras y
    // búferes viven durante toda la llamada al núcleo.
    let rc = unsafe { libc::ioctl(fd, SG_IO as _, &mut hdr) };
    if rc < 0 {
        let err = std::io::Error::last_os_error();
        let e = err.raw_os_error().unwrap_or(0);
        let msg = err.to_string();
        return match e {
            libc::EACCES | libc::EPERM => Err(BackendError::Open(msg)),
            libc::ENODEV | libc::ENXIO => Err(BackendError::NotOptical(msg)),
            _ => Err(BackendError::Io(msg)),
        };
    }
    // Un residuo positivo es normal cuando la unidad devuelve menos bytes de los
    // solicitados (READ TOC, GET CONFIGURATION): solo se usa para saber cuántos
    // bytes son válidos, no para decidir si la orden tuvo éxito.
    let ok = sg_success(hdr.status, hdr.host_status, hdr.driver_status);
    let mut sense_info = None;
    if !ok && hdr.sb_len_wr > 0 {
        let sb = &sense[..usize::from(hdr.sb_len_wr)];
        sense_info = parse_sense(sb);
    }
    Ok(SgResult {
        ok,
        status: hdr.status,
        host_status: hdr.host_status,
        driver_status: hdr.driver_status,
        sb_len_wr: hdr.sb_len_wr,
        resid: hdr.resid,
        dxfer_len: hdr.dxfer_len,
        duration: hdr.duration,
        sense: sense_info,
    })
}

/// Interpreta un buffer de sentido SCSI (formato fijo o descriptor).
fn parse_sense(sb: &[u8]) -> Option<SenseInfo> {
    if sb.len() < 14 {
        return None;
    }
    let response_code = sb[0] & 0x7F;
    if response_code == 0x72 {
        if sb.len() < 6 {
            return None;
        }
        return Some(SenseInfo {
            key: sb[1] & 0x0F,
            asc: sb[4],
            ascq: sb[5],
        });
    }
    if sb[0] & 0x70 == 0x70 {
        return Some(SenseInfo {
            key: sb[2] & 0x0F,
            asc: sb[12],
            ascq: sb[13],
        });
    }
    None
}

/// Envoltorio de un dispositivo óptico abierto en solo lectura.
struct Device {
    fd: OwnedFd,
}

impl Device {
    fn open(path: &Path) -> Result<Self, BackendError> {
        let c_path = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| BackendError::Open("ruta con byte nulo".into()))?;
        // SAFETY: `c_path` es una cadena C válida durante la llamada. Se abre
        // con O_RDONLY (solo lectura) y O_NONBLOCK para no bloquear la interfaz.
        let fd = unsafe {
            libc::open(
                c_path.as_ptr(),
                libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            let msg = errno_text();
            return Err(BackendError::Open(format!("{}: {}", path.display(), msg)));
        }
        // SAFETY: `fd` es un descriptor válido devuelto por open() y no lo usa nadie más.
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        Ok(Device { fd: owned })
    }

    fn raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    /// Estado de la unidad según `CDROM_DRIVE_STATUS`.
    ///
    /// El núcleo devuelve el estado (`CDS_*`) como valor de retorno del ioctl
    /// (no lo escribe en ningún argumento): 4 = disco correcto, 1 = sin disco,
    /// 2 = bandeja abierta, 3 = unidad no preparada.
    fn drive_status(&self) -> Option<i32> {
        // SAFETY: ioctl estándar de cdrom sobre un descriptor abierto; el
        // argumento se ignora (se pasa CDSL_CURRENT = INT_MAX por convención).
        let rc = unsafe { libc::ioctl(self.raw_fd(), CDROM_DRIVE_STATUS as _, libc::c_int::MAX) };
        if rc < 0 {
            None
        } else {
            Some(rc)
        }
    }
}

/// Espacio disponible en bytes para el usuario actual en la ruta indicada.
pub fn available_space(path: &Path) -> Option<u64> {
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: statvfs escribe en una estructura local válida y no retiene punteros.
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut st) };
    if rc != 0 {
        return None;
    }
    let blocks = st.f_bavail as u64;
    let frsize = st.f_frsize as u64;
    blocks.checked_mul(frsize)
}

/// Comprueba si un nombre de bloque sysfs es una unidad óptica `srN`.
fn is_sr_name(name: &str) -> bool {
    name.strip_prefix("sr")
        .map(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or(false)
}

/// Lee un atributo de texto de sysfs, recortando espacios y saltos de línea.
fn read_attr(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

/// Enumera las unidades ópticas del sistema a partir de `/sys/class/block`.
///
/// Solo se aceptan dispositivos `srN` cuyo `device/type` sea 5 (tipo SCSI de
/// unidad óptica). Se descartan discos duros, NVMe, memorias USB (`sdX`) y
/// cualquier otro dispositivo de almacenamiento aunque aparezca en `/dev`.
pub fn scan_optical_drives(sysfs_root: &Path) -> Vec<DriveInfo> {
    let class_block = sysfs_root.join("class/block");
    let Ok(entries) = fs::read_dir(&class_block) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| is_sr_name(n))
        .collect();
    names.sort();

    let mut drives = Vec::new();
    for name in names {
        let device_dir = class_block.join(&name).join("device");
        // Algunos equipos exponen el tipo en `device/type`; debe ser 5 (cd/dvd).
        let dev_type = read_attr(&device_dir.join("type"));
        if dev_type.as_deref() != Some("5") {
            continue;
        }
        let vendor = read_attr(&device_dir.join("vendor")).unwrap_or_default();
        let model = read_attr(&device_dir.join("model")).unwrap_or_default();
        let dev_path = PathBuf::from("/dev").join(&name);
        let (state, detail) = probe_drive_state(&dev_path);
        drives.push(DriveInfo {
            path: dev_path.to_string_lossy().to_string(),
            vendor,
            model,
            state,
            media_present: state == DriveState::Ready,
            simulated: false,
            detail,
        });
    }
    drives
}

/// Consulta el estado de una unidad abriéndola en solo lectura.
///
/// Se apoya primero en `CDROM_DRIVE_STATUS` (consulta local, sin tráfico SCSI
/// visible) y, si el núcleo no lo admite o devuelve un valor no estándar,
/// pregunta a la unidad con `TEST UNIT READY` y `READ TOC`. Así se distingue
/// entre lector vacío, lector aún no preparado, medio desconocido y error de
/// comunicación.
pub fn probe_drive_state(path: &Path) -> (DriveState, Option<String>) {
    if !path.exists() {
        return (
            DriveState::Unavailable,
            Some("el nodo de dispositivo no existe".into()),
        );
    }
    let dev = match Device::open(path) {
        Ok(d) => d,
        Err(BackendError::Open(msg)) => {
            let text = if msg.to_lowercase().contains("permission") || msg.contains("Permiso") {
                "sin permisos de lectura sobre el dispositivo".to_string()
            } else {
                msg
            };
            return (DriveState::NoPermission, Some(text));
        }
        Err(e) => return (DriveState::Unavailable, Some(e.to_string())),
    };
    match dev.drive_status() {
        Some(CDS_DISC_OK) => (DriveState::Ready, None),
        Some(CDS_NO_DISC) => (DriveState::NoDisc, None),
        Some(CDS_TRAY_OPEN) => (DriveState::TrayOpen, None),
        Some(CDS_DRIVE_NOT_READY) => (
            DriveState::NotReady,
            Some("la unidad está arrancando o asimilando un cambio de medio".into()),
        ),
        Some(otro) => {
            let (state, detail) = probe_by_scsi(&dev);
            (
                state,
                detail.or(Some(format!(
                    "CDROM_DRIVE_STATUS devolvió un estado no estándar ({otro})"
                ))),
            )
        }
        None => probe_by_scsi(&dev),
    }
}

/// Comprueba con `TEST UNIT READY` si la unidad está lista y hay medio.
fn test_unit_ready(dev: &Device) -> Result<(), Failure> {
    let cdb = [0u8; 6];
    let mut buf: [u8; 0] = [];
    // SAFETY: descriptor abierto; búfer vacío => SG_DXFER_NONE.
    match unsafe { sg_io(dev.raw_fd(), &cdb, &mut buf, TIMEOUT_MS) } {
        Ok(res) if res.ok => Ok(()),
        Ok(res) => Err(classify_failure("TEST UNIT READY", &res)),
        Err(e) => Err(Failure::new(
            FailureKind::CommError,
            None,
            format!("TEST UNIT READY: {e}"),
        )),
    }
}

/// Sonda por SCSI cuando `CDROM_DRIVE_STATUS` no está disponible o da un valor
/// no estándar: `TEST UNIT READY` seguido de `READ TOC`.
fn probe_by_scsi(dev: &Device) -> (DriveState, Option<String>) {
    let mut intentos = 0;
    loop {
        match test_unit_ready(dev) {
            Ok(()) => break,
            Err(f) if f.kind == FailureKind::NotReady && intentos < 1 => {
                // UNIT ATTENTION tras insertar el disco o cerrar la bandeja:
                // suele desaparecer con un segundo intento.
                intentos += 1;
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            Err(f) => return drive_state_from_failure(&f),
        }
    }
    // La unidad responde: la tabla de contenidos dice si hay medio con datos.
    match read_toc_status(dev, false) {
        Ok(toc) if toc.last_lsn > 0 => (DriveState::Ready, None),
        Ok(_) => (
            DriveState::UnknownMedia,
            Some("la unidad está lista pero la tabla de contenidos no indica sectores".into()),
        ),
        Err(f) => drive_state_from_failure(&f),
    }
}

/// Entrada de la tabla de contenidos.
#[derive(Clone, Copy, Debug)]
struct TocEntry {
    track: u8,
    control: u8,
    lsn: u32,
}

struct Toc {
    entries: Vec<TocEntry>,
    /// LSN del lead-out (equivale al número total de sectores).
    last_lsn: u32,
    /// Número de sesiones del formato 1 (READ TOC formato 1), tomado de los
    /// campos First Complete Session / Last Complete Session del encabezado.
    sessions: Option<u8>,
}

/// Parsea la respuesta de `READ TOC` (formatos 0 y 1).
///
/// El campo «TOC Data Length» del encabezado cuenta los bytes que siguen a los
/// dos primeros bytes, de modo que el total útil es `2 + longitud`. Algunos
/// dispositivos informan de la longitud total; en ambos casos se acota a los
/// bytes realmente transferidos (`transferred`).
fn parse_toc(buf: &[u8], transferred: usize, session_format: bool) -> Toc {
    let usable = if buf.len() >= 4 {
        let declared = usize::from(u16::from_be_bytes([buf[0], buf[1]]));
        (declared + 2).min(transferred).min(buf.len())
    } else {
        0
    };
    let mut entries = Vec::new();
    let mut pos = 4usize;
    while pos + 8 <= usable {
        let descriptor = &buf[pos..pos + 8];
        let control = descriptor[1] & 0x0F;
        let track = descriptor[2];
        let lsn = u32::from_be_bytes([descriptor[4], descriptor[5], descriptor[6], descriptor[7]]);
        entries.push(TocEntry {
            track,
            control,
            lsn,
        });
        pos += 8;
    }
    let last_lsn = entries
        .iter()
        .filter(|e| e.track == 0xAA)
        .map(|e| e.lsn)
        .max()
        .unwrap_or(0);
    // Formato 1 (información de sesiones): el encabezado lleva la primera y la
    // última sesión completa (bytes 2 y 3). El número de sesiones es
    // last - first + 1; si el encabezado no es válido se usa el número de
    // descriptores devueltos.
    let sessions = if session_format && buf.len() >= 4 {
        let first = buf[2];
        let last = buf[3];
        if first >= 1 && last >= first {
            Some(last - first + 1)
        } else if !entries.is_empty() {
            Some(u8::try_from(entries.len()).unwrap_or(u8::MAX))
        } else {
            None
        }
    } else {
        None
    };
    Toc {
        entries,
        last_lsn,
        sessions,
    }
}

/// Lee la tabla de contenidos (formato 0) o la información de sesiones (formato 1).
fn read_toc_status(dev: &Device, sessions: bool) -> Result<Toc, Failure> {
    let mut buf = vec![0u8; 804];
    let format = if sessions { 0x01u8 } else { 0x00u8 };
    let alloc = 804u16;
    // READ TOC/PMA/ATIP (0x43): direcciones en formato LBA (cdb[1] bit 1 = 0).
    let cdb = [
        0x43u8,
        0x00,
        format,
        0,
        0,
        0,
        0x00,
        (alloc >> 8) as u8,
        (alloc & 0xFF) as u8,
        0,
        0,
        0,
    ];
    // SAFETY: el descriptor es válido y el búfer está vivo durante la llamada.
    match unsafe { sg_io(dev.raw_fd(), &cdb, &mut buf, TIMEOUT_MS) } {
        Ok(result) if result.ok => Ok(parse_toc(&buf, result.transferred(), sessions)),
        Ok(result) => Err(classify_failure("READ TOC", &result)),
        Err(e) => Err(Failure::new(
            FailureKind::CommError,
            None,
            format!("READ TOC: {e}"),
        )),
    }
}

/// Lee la tabla de contenidos (formato 0) o la información de sesiones (formato 1).
fn read_toc(dev: &Device, sessions: bool) -> Result<Toc, BackendError> {
    read_toc_status(dev, sessions).map_err(Failure::into_backend_error)
}

/// Lee la configuración actual de la unidad (perfil de medio activo).
fn read_current_profile(dev: &Device) -> Option<u16> {
    let mut buf = vec![0u8; 252];
    let cdb = [0x46u8, 0, 0, 0, 0, 0, 0, 0, 0xFC, 0, 0, 0];
    // SAFETY: descriptor y búfer válidos.
    let result = unsafe { sg_io(dev.raw_fd(), &cdb, &mut buf, TIMEOUT_MS) }.ok()?;
    if !result.ok || buf.len() < 8 {
        return None;
    }
    let profile = u16::from_be_bytes([buf[6], buf[7]]);
    if profile == 0 {
        None
    } else {
        Some(profile)
    }
}

/// Lee capacidad y tamaño de bloque lógico con `READ CAPACITY (0x25)`.
fn read_capacity(dev: &Device) -> Option<(u32, u32)> {
    let mut buf = [0u8; 8];
    let cdb = [0x25u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    // SAFETY: descriptor y búfer válidos.
    let result = unsafe { sg_io(dev.raw_fd(), &cdb, &mut buf, TIMEOUT_MS) }.ok()?;
    if !result.ok {
        return None;
    }
    let last_lba = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let block = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]);
    Some((last_lba, block))
}

/// Lectura lógica de bloques de 2048 bytes con `READ(10)`, con diagnóstico completo.
fn read_logical_status(dev: &Device, lba: u32, count: u16) -> Result<Vec<u8>, Failure> {
    let len = usize::from(count) * LOGICAL_SECTOR;
    let mut buf = vec![0u8; len];
    let cdb = [
        0x28u8,
        0,
        (lba >> 24) as u8,
        (lba >> 16) as u8,
        (lba >> 8) as u8,
        lba as u8,
        0,
        (count >> 8) as u8,
        (count & 0xFF) as u8,
        0,
        0,
    ];
    // SAFETY: descriptor y búfer válidos.
    match unsafe { sg_io(dev.raw_fd(), &cdb, &mut buf, TIMEOUT_MS) } {
        Ok(result) if result.ok => {
            if result.transferred() < len {
                return Err(Failure::new(
                    FailureKind::CommError,
                    result.sense,
                    format!(
                        "READ(10): transferencia incompleta ({} de {len} bytes; {})",
                        result.transferred(),
                        result.summary()
                    ),
                ));
            }
            Ok(buf)
        }
        Ok(result) => Err(classify_failure("READ(10)", &result)),
        Err(e) => Err(Failure::new(
            FailureKind::CommError,
            None,
            format!("READ(10): {e}"),
        )),
    }
}

/// Lectura lógica de bloques de 2048 bytes con `READ(10)`.
fn read_logical(dev: &Device, lba: u32, count: u16) -> Result<Vec<u8>, BackendError> {
    read_logical_status(dev, lba, count).map_err(Failure::into_backend_error)
}

/// Lectura cruda de CD mediante `READ CD (0xBE)` con 2352 bytes por sector.
fn read_cd_raw(dev: &Device, lsn: u32, count: u16) -> ReadOutcome {
    let len = usize::from(count) * CD_RAW_SECTOR;
    let mut buf = vec![0u8; len];
    let cdb = [
        0xBEu8,
        0x00, // tipo de sector esperado: cualquiera
        (lsn >> 24) as u8,
        (lsn >> 16) as u8,
        (lsn >> 8) as u8,
        lsn as u8,
        0u8, // longitud de transferencia: byte alto (siempre 0 con count <= 65535)
        (count >> 8) as u8,
        (count & 0xFF) as u8,
        0xF8, // sync + cabecera + datos de usuario + EDC/ECC
        0x00, // sin subcanal
        0x00,
    ];
    // SAFETY: descriptor y búfer válidos.
    match unsafe { sg_io(dev.raw_fd(), &cdb, &mut buf, TIMEOUT_MS) } {
        Ok(result) if result.ok && result.transferred() >= len => ReadOutcome::ok(buf),
        Ok(result) if result.ok => {
            // Transferencia corta: se conserva el residuo informado por el núcleo.
            let restante = i64::from(result.resid).clamp(0, len as i64);
            ReadOutcome::failed(len, restante, None)
        }
        Ok(result) => {
            let failure = classify_failure("READ CD", &result);
            let restante = i64::from(result.resid).clamp(0, len as i64);
            ReadOutcome::failed(len, restante, failure.sense)
        }
        Err(e) => {
            let sense = match &e {
                BackendError::NoMedia(_) => Some(SenseInfo {
                    key: 2,
                    asc: 0x3A,
                    ascq: 0x00,
                }),
                BackendError::NotReady(_) => Some(SenseInfo {
                    key: 2,
                    asc: 0x04,
                    ascq: 0x01,
                }),
                _ => None,
            };
            ReadOutcome::failed(len, len as i64, sense)
        }
    }
}

/// Fuente de lectura sobre una unidad óptica real.
pub struct LinuxSource {
    dev: Device,
    media: MediaInfo,
    /// Límite de bytes por orden `SG_IO` impuesto por el núcleo
    /// (`/sys/class/block/srN/queue/max_sectors_kb`). Las peticiones mayores se
    /// dividen en varias órdenes; el bloque SG_IO del núcleo rechaza con EIO
    /// las transferencias que superan este límite.
    max_xfer_bytes: Option<usize>,
}

/// Límite de transferencia por orden del dispositivo de bloques indicado, leído
/// de sysfs. Devuelve `None` si no se puede consultar.
fn max_transfer_bytes(dev_path: &Path) -> Option<usize> {
    let name = dev_path.file_name()?.to_str()?;
    let raw = fs::read_to_string(
        Path::new("/sys/class/block")
            .join(name)
            .join("queue/max_sectors_kb"),
    )
    .ok()?;
    let kb: usize = raw.trim().parse().ok()?;
    if kb == 0 {
        None
    } else {
        Some(kb * 1024)
    }
}

/// Divide `count` sectores en tramos que no superen el límite de transferencia.
/// Sin límite (o si cabe entero) devuelve un único tramo.
fn split_transfer(count: u16, sector_size: usize, max_xfer: Option<usize>) -> Vec<u16> {
    let Some(limit) = max_xfer else {
        return vec![count];
    };
    let per = limit.checked_div(sector_size).unwrap_or(0);
    if per == 0 || per >= usize::from(count) {
        return vec![count];
    }
    let mut parts = Vec::new();
    let mut left = count;
    while left > 0 {
        let n = left.min(per as u16);
        parts.push(n);
        left -= n;
    }
    parts
}

impl LinuxSource {
    /// Abre la unidad, detecta el medio y construye sus metadatos.
    pub fn open(path: &Path) -> Result<Self, BackendError> {
        let dev = Device::open(path)?;
        match dev.drive_status() {
            Some(CDS_NO_DISC) => {
                return Err(BackendError::NoMedia("unidad sin soporte".into()));
            }
            Some(CDS_TRAY_OPEN) => {
                return Err(BackendError::NoMedia("bandeja abierta".into()));
            }
            Some(CDS_DRIVE_NOT_READY) => {
                return Err(BackendError::NotReady(
                    "la unidad todavía no está preparada (arranque o cambio de medio)".into(),
                ));
            }
            Some(otro) if otro != CDS_DISC_OK => {
                // Estado no estándar: se confirma con TEST UNIT READY.
                if let Err(f) = test_unit_ready(&dev) {
                    return Err(f.into_backend_error());
                }
            }
            _ => {}
        }
        let toc = read_toc(&dev, false)?;
        // El formato 1 de READ TOC informa de la primera y la última sesión
        // completa en su encabezado.
        let sessions = read_toc(&dev, true).ok().and_then(|toc_s| toc_s.sessions);
        let profile = read_current_profile(&dev);
        let capacity = read_capacity(&dev);

        let data_tracks: Vec<&TocEntry> = toc.entries.iter().filter(|e| e.track != 0xAA).collect();
        let has_audio = data_tracks.iter().any(|e| e.control & 0x04 == 0);
        let has_data = data_tracks.iter().any(|e| e.control & 0x04 != 0);

        let mut notes = Vec::new();
        let kind = classify_kind(profile, has_audio, has_data);
        let total_sectors = if toc.last_lsn > 0 {
            toc.last_lsn
        } else {
            capacity
                .map(|(last, _)| last.saturating_add(1))
                .unwrap_or(0)
        };
        if total_sectors == 0 {
            return Err(BackendError::NoMedia(
                "la unidad no informa de sectores".into(),
            ));
        }

        // Construye la lista de pistas con sus intervalos.
        let mut tracks = Vec::new();
        for (idx, entry) in data_tracks.iter().enumerate() {
            let next_start = data_tracks
                .get(idx + 1)
                .map(|e| e.lsn)
                .unwrap_or(total_sectors);
            tracks.push(TrackInfo {
                number: entry.track,
                kind: if entry.control & 0x04 != 0 {
                    TrackKind::Data
                } else {
                    TrackKind::Audio
                },
                start_lsn: entry.lsn,
                end_lsn: next_start,
            });
        }

        let is_cd_family = matches!(
            kind,
            MediaKind::CdRom | MediaKind::CdAudio | MediaKind::MixedMode
        );
        let sector_size: u16 = if is_cd_family {
            CD_RAW_SECTOR as u16
        } else {
            LOGICAL_SECTOR as u16
        };
        let block_size = capacity.map(|(_, b)| b).unwrap_or(LOGICAL_SECTOR as u32);

        let mut supported = true;
        let mut unsupported_reason = None;
        let mut sector_mode: Option<u8> = None;

        // Comprobación del modo de sector en CD: READ CD de un sector del área de datos.
        if is_cd_family && matches!(kind, MediaKind::CdRom) {
            let probe_lsn = 16u32.min(total_sectors.saturating_sub(1));
            let outcome = read_cd_raw(&dev, probe_lsn, 1);
            if outcome.ok {
                sector_mode = sector::sector_mode(&outcome.data);
                match sector_mode {
                    Some(1) => {}
                    Some(2) => {
                        supported = false;
                        unsupported_reason = Some(
                            "CD-ROM Mode 2 / CD-XA no está soportado en la versión 0.1.0".into(),
                        );
                        notes.push("El sector 16 tiene cabecera Mode 2".into());
                    }
                    other => {
                        notes.push(format!(
                            "Cabecera de sector no reconocida en el sector 16 (modo {:?})",
                            other
                        ));
                    }
                }
            } else {
                notes.push(format!(
                    "No se pudo leer en crudo el sector 16 durante la detección: {}",
                    outcome
                        .sense
                        .map(|s| s.describe())
                        .unwrap_or_else(|| "sin información sense".into())
                ));
            }
        }

        // ISO 9660: PVD y directorio raíz mediante lectura lógica.
        let iso = probe_iso(&dev, total_sectors);
        let label = iso.as_ref().and_then(|i| i.volume_id.clone());
        let filesystem = iso.as_ref().map(|i| {
            if i.has_joliet {
                "ISO 9660 + Joliet".to_string()
            } else {
                "ISO 9660".to_string()
            }
        });
        let volume_space_sectors = iso.as_ref().and_then(|i| i.volume_space_sectors);

        if matches!(kind, MediaKind::CdAudio) {
            supported = false;
            unsupported_reason =
                Some("disco de audio (CD-DA): no está soportado en la versión 0.1.0".into());
        } else if matches!(kind, MediaKind::MixedMode) {
            supported = false;
            unsupported_reason = Some(
                "disco de modo mixto (datos + audio): no está soportado en la versión 0.1.0".into(),
            );
        }
        if supported {
            if let Some(reason) = multisession_reason(sessions) {
                supported = false;
                unsupported_reason = Some(reason);
            }
        }
        if matches!(kind, MediaKind::Unknown) && supported {
            supported = false;
            unsupported_reason = Some("no se ha podido determinar el tipo de medio".into());
        }
        if matches!(kind, MediaKind::DvdRom)
            && profile.map(|p| p >= 0x0040).unwrap_or(false)
            && supported
        {
            supported = false;
            unsupported_reason =
                Some("Blu-ray y HD DVD no están soportados en la versión 0.1.0".into());
        }
        if supported && matches!(kind, MediaKind::DvdRom) && block_size != LOGICAL_SECTOR as u32 {
            supported = false;
            unsupported_reason = Some(format!(
                "tamaño de bloque lógico no soportado ({block_size} bytes)"
            ));
        }

        if iso.is_none() && supported {
            notes.push("No se ha podido leer un volumen ISO 9660 en el sector 16".into());
        }

        let media = MediaInfo {
            kind,
            label,
            total_sectors,
            sector_size,
            sector_mode,
            block_size,
            tracks,
            sessions,
            filesystem,
            volume_space_sectors,
            iso,
            supported,
            unsupported_reason,
            notes,
        };
        Ok(LinuxSource {
            dev,
            media,
            max_xfer_bytes: max_transfer_bytes(path),
        })
    }

    fn read_logical_chunk(&self, lsn: u32, count: u16) -> ReadOutcome {
        let len = usize::from(count) * LOGICAL_SECTOR;
        match read_logical_status(&self.dev, lsn, count) {
            Ok(data) => ReadOutcome::ok(data),
            Err(failure) => ReadOutcome::failed(len, len as i64, failure.sense),
        }
    }
}

/// Motivo por el que un disco con `sessions` sesiones no está soportado.
///
/// Solo una sesión confirmada (`Some(1)`) se acepta como disco de una sola
/// sesión. Más de una se rechaza como multisesión y un número desconocido
/// (lectura del formato 1 fallida o encabezado no válido) tampoco se acepta:
/// no se puede descartar que el disco sea multisesión.
fn multisession_reason(sessions: Option<u8>) -> Option<String> {
    match sessions {
        Some(1) => None,
        Some(s) if s > 1 => Some(format!(
            "disco multisesión ({s} sesiones): soporte no incluido en la versión 0.1.0"
        )),
        _ => Some(
            "no se ha podido determinar el número de sesiones: no se puede descartar que el disco sea multisesión y no está soportado en la versión 0.1.0"
                .into(),
        ),
    }
}

/// Clasifica el medio a partir del perfil informado y de las pistas.
fn classify_kind(profile: Option<u16>, has_audio: bool, has_data: bool) -> MediaKind {
    if has_audio && has_data {
        return MediaKind::MixedMode;
    }
    if has_audio && !has_data {
        return MediaKind::CdAudio;
    }
    match profile {
        // CD-ROM, CD-R, CD-RW, DVD-ROM, DVD-R, DVD-RW, DVD-RAM, DVD+RW, DVD+R...
        Some(0x0008) | Some(0x0009) | Some(0x000A) => MediaKind::CdRom,
        Some(0x0010) | Some(0x0011) | Some(0x0012) | Some(0x001A) | Some(0x001B) => {
            MediaKind::DvdRom
        }
        Some(0x002A) | Some(0x002B) => MediaKind::DvdRom,
        // BD-ROM/BD-R/BD-RE/HD DVD: se marcan como DVD-ROM no soportado por el perfil.
        Some(p) if p >= 0x0040 => MediaKind::DvdRom,
        _ => MediaKind::Unknown,
    }
}

/// Lee PVD y entradas de la raíz si hay un volumen ISO 9660 accesible.
fn probe_iso(dev: &Device, total_sectors: u32) -> Option<IsoSummary> {
    if total_sectors < 18 {
        return None;
    }
    let header = read_logical(dev, 16, 2).ok()?;
    if header.len() < 2 * LOGICAL_SECTOR {
        return None;
    }
    let pvd_bytes = &header[..LOGICAL_SECTOR];
    let mut pvd: Pvd = iso9660::parse_pvd(pvd_bytes)?;
    let terminator = &header[LOGICAL_SECTOR..2 * LOGICAL_SECTOR];
    let joliet = iso9660::is_joliet(terminator);
    pvd.has_joliet = joliet;
    // Entradas del directorio raíz (como máximo 8 sectores para acotar el coste).
    let mut root_entries: Vec<DirEntry> = Vec::new();
    if pvd.root_extent > 0 && pvd.root_size > 0 {
        let blocks = (pvd.root_size.div_ceil(LOGICAL_SECTOR as u32)).clamp(1, 8);
        if let Ok(dir_data) = read_logical(dev, pvd.root_extent, blocks as u16) {
            root_entries = iso9660::parse_dir_entries(&dir_data);
        }
    }
    Some(iso9660::summarize(&pvd, &root_entries))
}

impl SectorSource for LinuxSource {
    fn sector_size(&self) -> usize {
        usize::from(self.media.sector_size)
    }

    fn total_sectors(&self) -> u32 {
        self.media.total_sectors
    }

    fn is_raw_cd(&self) -> bool {
        self.media.is_raw_cd()
    }

    fn media(&self) -> &MediaInfo {
        &self.media
    }

    fn read(&mut self, lsn: u32, count: u16) -> ReadOutcome {
        let sector_size = self.sector_size();
        let parts = split_transfer(count, sector_size, self.max_xfer_bytes);
        if parts.len() == 1 {
            return if self.media.is_raw_cd() {
                read_cd_raw(&self.dev, lsn, count)
            } else {
                self.read_logical_chunk(lsn, count)
            };
        }
        let mut data = Vec::with_capacity(usize::from(count) * sector_size);
        let mut done = 0u16;
        for n in parts {
            let outcome = if self.media.is_raw_cd() {
                read_cd_raw(&self.dev, lsn + u32::from(done), n)
            } else {
                self.read_logical_chunk(lsn + u32::from(done), n)
            };
            if !outcome.ok {
                let len = usize::from(count) * sector_size;
                let faltan = i64::from(count - done) * sector_size as i64;
                return ReadOutcome::failed(len, faltan, outcome.sense);
            }
            data.extend_from_slice(&outcome.data);
            done += n;
        }
        ReadOutcome::ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tamano_de_sg_io_hdr() {
        // En LP64 (GNU/Linux x86-64) sizeof(sg_io_hdr_t) = 88 bytes.
        assert_eq!(std::mem::size_of::<SgIoHdr>(), 88);
    }

    #[test]
    fn nombres_de_bloque_opticos() {
        assert!(is_sr_name("sr0"));
        assert!(is_sr_name("sr12"));
        assert!(!is_sr_name("sda"));
        assert!(!is_sr_name("sr"));
        assert!(!is_sr_name("sr0a"));
        assert!(!is_sr_name("nvme0n1"));
    }

    #[test]
    fn sense_formato_fijo() {
        let sb = [0x70, 0, 0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x11, 0x05, 0, 0];
        let s = parse_sense(&sb).unwrap();
        assert_eq!(s.key, 3);
        assert_eq!(s.asc, 0x11);
        assert_eq!(s.ascq, 0x05);
        assert!(s.describe().contains("MEDIUM ERROR"));
    }

    #[test]
    fn sense_formato_descriptor() {
        let sb = [0x72, 0x03, 0, 0, 0x11, 0x05, 0, 0, 0, 0, 0, 0, 0, 0];
        let s = parse_sense(&sb).unwrap();
        assert_eq!((s.key, s.asc, s.ascq), (3, 0x11, 0x05));
    }

    #[test]
    fn clasificacion_de_medios() {
        assert_eq!(classify_kind(Some(0x0008), false, true), MediaKind::CdRom);
        assert_eq!(classify_kind(Some(0x0010), false, true), MediaKind::DvdRom);
        assert_eq!(classify_kind(Some(0x0008), true, false), MediaKind::CdAudio);
        assert_eq!(
            classify_kind(Some(0x0008), true, true),
            MediaKind::MixedMode
        );
        assert_eq!(classify_kind(None, false, true), MediaKind::Unknown);
    }

    #[test]
    fn escaneo_sysfs_solo_acepta_sr_de_tipo_5() {
        let tmp = std::env::temp_dir().join(format!(
            "discarium-sysfs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let block = tmp.join("class/block");
        // sr0: óptico válido (dispositivo ausente en /dev -> Unavailable).
        fs::create_dir_all(block.join("sr0/device")).unwrap();
        fs::write(block.join("sr0/device/type"), "5\n").unwrap();
        fs::write(block.join("sr0/device/vendor"), "TSSTcorp\n").unwrap();
        fs::write(block.join("sr0/device/model"), "CDDVDW SE-208GB\n").unwrap();
        // sr1: declara tipo 0 (disco duro): debe descartarse.
        fs::create_dir_all(block.join("sr1/device")).unwrap();
        fs::write(block.join("sr1/device/type"), "0\n").unwrap();
        // sda y nvme0n1: nunca deben aparecer.
        fs::create_dir_all(block.join("sda/device")).unwrap();
        fs::write(block.join("sda/device/type"), "0\n").unwrap();
        fs::create_dir_all(block.join("nvme0n1/device")).unwrap();
        fs::write(block.join("nvme0n1/device/type"), "5\n").unwrap();

        let drives = scan_optical_drives(&tmp);
        fs::remove_dir_all(&tmp).ok();
        assert_eq!(drives.len(), 1);
        assert_eq!(drives[0].path, "/dev/sr0");
        assert_eq!(drives[0].model, "CDDVDW SE-208GB");
        assert_eq!(drives[0].vendor, "TSSTcorp");
        assert!(!drives[0].simulated);
    }

    #[test]
    fn raiz_sysfs_inexistente_no_falla() {
        let drives = scan_optical_drives(Path::new("/nonexistent-sysfs"));
        assert!(drives.is_empty());
    }

    #[test]
    fn unidad_ausente_queda_como_no_disponible() {
        let (state, detail) = probe_drive_state(Path::new("/dev/sr-no-existe"));
        assert_eq!(state, DriveState::Unavailable);
        assert!(detail.is_some());
    }

    #[test]
    fn division_de_transferencias_segun_limite_del_nucleo() {
        // Con max_sectors_kb = 120: 122.880 / 2352 = 52 sectores por orden.
        assert_eq!(split_transfer(64, 2352, Some(120 * 1024)), vec![52, 12]);
        assert_eq!(split_transfer(16, 2352, Some(120 * 1024)), vec![16]);
        assert_eq!(split_transfer(64, 2352, None), vec![64]);
        // Un límite menor que un sector no provoca bucles: no se divide.
        assert_eq!(split_transfer(10, 2352, Some(1024)), vec![10]);
        assert_eq!(split_transfer(5, 2048, Some(2048)), vec![1, 1, 1, 1, 1]);
        assert_eq!(split_transfer(5, 0, Some(2048)), vec![5]);
    }

    /// Respuesta real de READ TOC (formato 0) de un CD de una pista capturada
    /// del lector TSSTcorp SE-208GB: cabecera, pista 1 y lead-out.
    #[test]
    fn toc_real_de_una_pista() {
        let buf: [u8; 20] = [
            0x00, 0x12, 0x01, 0x01, 0x00, 0x14, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x14,
            0xAA, 0x00, 0x00, 0x05, 0x23, 0x50,
        ];
        let toc = parse_toc(&buf, 20, false);
        assert_eq!(toc.entries.len(), 2);
        assert_eq!(toc.entries[0].track, 1);
        assert_eq!(toc.entries[0].control & 0x04, 0x04); // pista de datos
        assert_eq!(toc.entries[0].lsn, 0);
        assert_eq!(toc.entries[1].track, 0xAA);
        assert_eq!(toc.last_lsn, 336_720);
    }

    /// Respuesta real de READ TOC (formato 1, sesiones) del mismo lector:
    /// encabezado con primera y última sesión = 1.
    #[test]
    fn toc_de_sesiones() {
        let buf: [u8; 12] = [
            0x00, 0x0A, 0x01, 0x01, 0x00, 0x14, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        let toc = parse_toc(&buf, 12, true);
        assert_eq!(toc.entries.len(), 1);
        assert_eq!(toc.last_lsn, 0);
        assert_eq!(toc.sessions, Some(1));
    }

    /// READ TOC formato 1 sintético con dos y tres sesiones completas.
    #[test]
    fn toc_de_varias_sesiones() {
        // Dos sesiones: cabecera len 18 (0x0012), primera 1, última 2 y dos
        // descriptores de 8 bytes (total 20 bytes).
        let mut dos = vec![0u8; 20];
        dos[0..2].copy_from_slice(&0x0012u16.to_be_bytes());
        dos[2] = 1;
        dos[3] = 2;
        dos[4..12].copy_from_slice(&[0x00, 0x14, 0x01, 0x00, 0, 0, 0, 0]);
        dos[12..20].copy_from_slice(&[0x01, 0x14, 0x03, 0x00, 0, 0x01, 0xD0, 0x00]);
        let toc = parse_toc(&dos, 20, true);
        assert_eq!(toc.entries.len(), 2);
        assert_eq!(toc.sessions, Some(2));
        assert_eq!(
            multisession_reason(toc.sessions).as_deref(),
            Some("disco multisesión (2 sesiones): soporte no incluido en la versión 0.1.0")
        );

        // Tres sesiones: cabecera len 26 (0x001a), primera 1, última 3.
        let mut tres = vec![0u8; 28];
        tres[0..2].copy_from_slice(&0x001Au16.to_be_bytes());
        tres[2] = 1;
        tres[3] = 3;
        let toc = parse_toc(&tres, 28, true);
        assert_eq!(toc.sessions, Some(3));
        assert!(multisession_reason(toc.sessions)
            .unwrap()
            .contains("3 sesiones"));

        // Encabezado inválido (0,0): se usa el número de descriptores.
        let mut invalido = vec![0u8; 12];
        invalido[0..2].copy_from_slice(&0x000Au16.to_be_bytes());
        invalido[4..12].copy_from_slice(&[0x00, 0x14, 0x01, 0x00, 0, 0, 0, 0]);
        let toc = parse_toc(&invalido, 12, true);
        assert_eq!(toc.sessions, Some(1));

        // Una sola sesión confirmada: se acepta. Desconocida o sin sentido: se
        // rechaza para no clasificar como monosesión lo que podría ser multisesión.
        assert_eq!(multisession_reason(Some(1)), None);
        assert!(multisession_reason(None)
            .unwrap()
            .contains("determinar el número de sesiones"));
        assert!(multisession_reason(Some(0))
            .unwrap()
            .contains("determinar el número de sesiones"));
    }

    #[test]
    fn toc_vacio_o_truncado_no_panica() {
        let toc = parse_toc(&[0u8; 4], 0, false);
        assert!(toc.entries.is_empty());
        assert_eq!(toc.last_lsn, 0);
        assert_eq!(toc.sessions, None);
        let toc = parse_toc(&[], 0, false);
        assert!(toc.entries.is_empty());
    }

    #[test]
    fn exito_sg_io_con_residuo_positivo() {
        // Éxito con transferencia corta (READ TOC de 20 bytes en búfer de 804).
        assert!(sg_success(0, 0, 0));
        let res = SgResult {
            ok: true,
            status: 0,
            host_status: 0,
            driver_status: 0,
            sb_len_wr: 0,
            resid: 784,
            dxfer_len: 804,
            duration: 5,
            sense: None,
        };
        assert_eq!(res.transferred(), 20);
        assert!(!res.comm_error());
        // Check condition con sentido válido no es error de comunicación.
        assert!(!sg_success(2, 0, DRIVER_SENSE));
        assert!(sg_success(0, 0, DRIVER_SENSE));
        // Error de host o de driver sí lo es.
        assert!(!sg_success(0, 0x03, 0));
        assert!(!sg_success(0, 0, 0x01));
    }

    #[test]
    fn clasificacion_de_fallos_scsi() {
        let base = SgResult {
            ok: false,
            status: 2,
            host_status: 0,
            driver_status: DRIVER_SENSE,
            sb_len_wr: 14,
            resid: 0,
            dxfer_len: 804,
            duration: 3,
            sense: None,
        };
        let con = |sense: Option<SenseInfo>| SgResult {
            sense,
            ..base.clone()
        };
        let f = classify_failure(
            "TEST UNIT READY",
            &con(Some(SenseInfo {
                key: 2,
                asc: 0x3A,
                ascq: 0x00,
            })),
        );
        assert_eq!(f.kind, FailureKind::NoMedia);
        assert_eq!(drive_state_from_failure(&f).0, DriveState::NoDisc);

        let f = classify_failure(
            "TEST UNIT READY",
            &con(Some(SenseInfo {
                key: 2,
                asc: 0x04,
                ascq: 0x01,
            })),
        );
        assert_eq!(f.kind, FailureKind::NotReady);
        assert_eq!(drive_state_from_failure(&f).0, DriveState::NotReady);

        let f = classify_failure(
            "TEST UNIT READY",
            &con(Some(SenseInfo {
                key: 6,
                asc: 0x28,
                ascq: 0x00,
            })),
        );
        assert_eq!(f.kind, FailureKind::NotReady);

        let f = classify_failure(
            "READ TOC",
            &con(Some(SenseInfo {
                key: 5,
                asc: 0x24,
                ascq: 0x00,
            })),
        );
        assert_eq!(f.kind, FailureKind::UnknownMedia);
        assert_eq!(drive_state_from_failure(&f).0, DriveState::UnknownMedia);
        assert!(f.detail.contains("status=0x02"));
        assert!(f.detail.contains("resid="));

        // Error de host sin sentido: error de comunicación.
        let host = SgResult {
            ok: false,
            status: 0,
            host_status: 0x03,
            driver_status: 0,
            sb_len_wr: 0,
            resid: 0,
            dxfer_len: 0,
            duration: 0,
            sense: None,
        };
        let f = classify_failure("READ TOC", &host);
        assert_eq!(f.kind, FailureKind::CommError);
        assert_eq!(drive_state_from_failure(&f).0, DriveState::Unavailable);
        assert!(f.detail.contains("DID_TIME_OUT"));
        assert!(f.detail.contains("sin información sense"));

        // Estado SCSI sin sentido: error de comunicación, no del medio.
        let sin_sentido = SgResult {
            status: 2,
            sense: None,
            ..host
        };
        assert_eq!(
            classify_failure("READ TOC", &sin_sentido).kind,
            FailureKind::CommError
        );
    }
}

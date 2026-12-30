//! Fuente de sectores simulada y generador de imágenes sintéticas.
//!
//! Se usa para las pruebas automatizadas y para probar la interfaz sin hardware
//! (`DISCARIUM_SIMULATE_IMAGE`). No escribe nunca en la imagen de origen.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::{BackendError, ReadOutcome, SectorSource, SenseInfo};
use crate::core::iso9660::{self, DirEntry};
use crate::core::model::{
    DriveInfo, DriveState, IsoSummary, MediaInfo, MediaKind, TrackInfo, TrackKind,
};
use crate::core::sector::{self, CD_RAW_SECTOR, LOGICAL_SECTOR};

/// Tipo de error inyectado en un sector simulado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InjectedError {
    /// `MEDIUM ERROR`: la unidad no entrega datos (el motor rellena con ceros).
    Unreadable,
    /// La unidad entrega datos, pero el sector tiene el EDC alterado.
    CorruptData,
}

/// Error inyectado sobre un LSN concreto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimulatedError {
    pub lsn: u32,
    pub kind: InjectedError,
}

/// Especificación de una imagen de CD-ROM sintética (Mode 1, 2352 B/sector).
#[derive(Clone, Debug)]
pub struct SyntheticSpec {
    pub volume_id: String,
    /// Archivos de la raíz: (nombre sin «;1», contenido).
    pub files: Vec<(String, Vec<u8>)>,
    /// Número de sectores de post-gap tras el espacio del volumen.
    pub post_gap_sectors: u32,
    /// Si es `true`, los sectores de datos se construyen con cabecera Mode 2.
    pub mode2: bool,
}

impl SyntheticSpec {
    /// Imagen mínima con un único archivo de texto.
    pub fn simple(volume_id: &str) -> Self {
        SyntheticSpec {
            volume_id: volume_id.to_string(),
            files: vec![(
                "LEEME.TXT".to_string(),
                b"Discarium: imagen sintetica de prueba.\r\n".to_vec(),
            )],
            post_gap_sectors: 150,
            mode2: false,
        }
    }

    pub fn with_file(mut self, name: &str, content: &[u8]) -> Self {
        self.files.push((name.to_string(), content.to_vec()));
        self
    }
}

/// Construye una imagen de CD-ROM sintética completa (2352 B por sector).
///
/// Distribución: sectores 0–15 área de sistema, 16 PVD, 17 terminador, 18
/// tabla de rutas L, 19 tabla de rutas M, 20 directorio raíz, 21… archivos y,
/// al final, los sectores de post-gap.
pub fn build_cd_image(spec: &SyntheticSpec) -> Vec<u8> {
    const ROOT_LSN: u32 = 20;
    const PATH_TABLE_L_LSN: u32 = 18;
    const PATH_TABLE_M_LSN: u32 = 19;
    let mut sectors: Vec<[u8; CD_RAW_SECTOR]> = Vec::new();
    let zero_sector = |lsn: u32, mode2: bool| -> [u8; CD_RAW_SECTOR] {
        let mut s = sector::build_mode1_sector(lsn, &[0u8; LOGICAL_SECTOR]);
        if mode2 {
            s[15] = 2;
            let edc = crate::core::edc::edc_compute(&s[..2064]);
            s[2064..2068].copy_from_slice(&edc.to_le_bytes());
        }
        s
    };

    for lsn in 0..16u32 {
        sectors.push(zero_sector(lsn, spec.mode2));
    }

    // Asigna extensión a cada archivo.
    let mut next_lsn: u32 = ROOT_LSN + 1;
    let mut entries: Vec<DirEntry> = Vec::new();
    let mut file_sectors: Vec<(u32, Vec<u8>)> = Vec::new();
    for (name, content) in &spec.files {
        let len = content.len().max(1);
        let blocks = len.div_ceil(LOGICAL_SECTOR) as u32;
        let mut padded = content.clone();
        padded.resize(blocks as usize * LOGICAL_SECTOR, 0);
        entries.push(DirEntry {
            // Los nombres ISO 9660 llevan el sufijo de versión «;1».
            name: format!("{};1", name.to_ascii_uppercase()),
            extent: next_lsn,
            size: content.len() as u32,
            is_dir: false,
        });
        file_sectors.push((next_lsn, padded));
        next_lsn += blocks;
    }
    let volume_space = next_lsn;

    let mut root_dir: Vec<DirEntry> = vec![
        DirEntry {
            name: ".".into(),
            extent: ROOT_LSN,
            size: LOGICAL_SECTOR as u32,
            is_dir: true,
        },
        DirEntry {
            name: "..".into(),
            extent: ROOT_LSN,
            size: LOGICAL_SECTOR as u32,
            is_dir: true,
        },
    ];
    root_dir.extend(entries);

    // PVD (sector 16) y terminador (17).
    let pvd = iso9660::build_pvd(
        &spec.volume_id,
        volume_space,
        LOGICAL_SECTOR as u32,
        ROOT_LSN,
        LOGICAL_SECTOR as u32,
        PATH_TABLE_L_LSN,
    );
    let mut pvd_sector = zero_sector(16, spec.mode2);
    pvd_sector[16..16 + LOGICAL_SECTOR].copy_from_slice(&pvd);
    let edc = crate::core::edc::edc_compute(&pvd_sector[..2064]);
    pvd_sector[2064..2068].copy_from_slice(&edc.to_le_bytes());
    sectors.push(pvd_sector);

    let terminator = iso9660::build_terminator();
    let mut term_sector = zero_sector(17, spec.mode2);
    term_sector[16..16 + LOGICAL_SECTOR].copy_from_slice(&terminator);
    let edc = crate::core::edc::edc_compute(&term_sector[..2064]);
    term_sector[2064..2068].copy_from_slice(&edc.to_le_bytes());
    sectors.push(term_sector);

    // Tablas de rutas L (little-endian) y M (big-endian) con la entrada raíz.
    for (pt_lsn, big_endian) in [(PATH_TABLE_L_LSN, false), (PATH_TABLE_M_LSN, true)] {
        let record = iso9660::build_root_path_table_record(ROOT_LSN, big_endian);
        let mut pt_sector = zero_sector(pt_lsn, spec.mode2);
        pt_sector[16..16 + record.len()].copy_from_slice(&record);
        let edc = crate::core::edc::edc_compute(&pt_sector[..2064]);
        pt_sector[2064..2068].copy_from_slice(&edc.to_le_bytes());
        sectors.push(pt_sector);
    }

    let dir_data = iso9660::build_dir_sector(&root_dir);
    let mut dir_sector = zero_sector(ROOT_LSN, spec.mode2);
    let n = dir_data.len().min(LOGICAL_SECTOR);
    dir_sector[16..16 + n].copy_from_slice(&dir_data[..n]);
    let edc = crate::core::edc::edc_compute(&dir_sector[..2064]);
    dir_sector[2064..2068].copy_from_slice(&edc.to_le_bytes());
    sectors.push(dir_sector);

    for (start, data) in &file_sectors {
        for (i, block) in data.chunks(LOGICAL_SECTOR).enumerate() {
            let lsn = start + i as u32;
            let mut s = sector::build_mode1_sector(lsn, block);
            if spec.mode2 {
                s[15] = 2;
                let edc = crate::core::edc::edc_compute(&s[..2064]);
                s[2064..2068].copy_from_slice(&edc.to_le_bytes());
            }
            sectors.push(s);
        }
    }
    // Rellena hasta `volume_space` con sectores vacíos válidos si hiciera falta.
    while (sectors.len() as u32) < volume_space {
        let lsn = sectors.len() as u32;
        sectors.push(zero_sector(lsn, spec.mode2));
    }
    // Post-gap: la sesión se cierra con `post_gap_sectors` adicionales.
    let total = volume_space + spec.post_gap_sectors;
    while (sectors.len() as u32) < total {
        let lsn = sectors.len() as u32;
        sectors.push(zero_sector(lsn, spec.mode2));
    }

    let mut out = Vec::with_capacity(sectors.len() * CD_RAW_SECTOR);
    for s in sectors {
        out.extend_from_slice(&s);
    }
    out
}

/// Analiza un especificador de errores como «12,40-45» y devuelve los LSN.
pub fn parse_error_spec(spec: &str) -> Vec<SimulatedError> {
    let mut out = Vec::new();
    for part in spec.split([',', ';', ' ']) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((a, b)) = part.split_once('-') {
            if let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
                out.extend((a..=b).map(|lsn| SimulatedError {
                    lsn,
                    kind: InjectedError::Unreadable,
                }));
                continue;
            }
        }
        if let Ok(lsn) = part.parse::<u32>() {
            out.push(SimulatedError {
                lsn,
                kind: InjectedError::Unreadable,
            });
        }
    }
    out
}

/// Descripción de la unidad simulada que se muestra en la interfaz.
pub fn simulated_drive_info(image: &Path) -> DriveInfo {
    let (state, detail) = if image.is_file() {
        (
            DriveState::Ready,
            Some(format!("imagen local: {}", image.display())),
        )
    } else {
        (
            DriveState::Unavailable,
            Some(format!("no existe la imagen {}", image.display())),
        )
    };
    DriveInfo {
        path: format!("sim:{}", image.display()),
        vendor: "Discarium".into(),
        model: "Unidad simulada".into(),
        state,
        media_present: state == DriveState::Ready,
        simulated: true,
        detail,
    }
}

enum SourceData {
    Memory(Vec<u8>),
    File(File),
}

/// Fuente de sectores respaldada por una imagen en memoria o en archivo.
pub struct SimulatedSource {
    data: SourceData,
    sector_size: usize,
    total_sectors: u32,
    media: MediaInfo,
    errors: HashMap<u32, InjectedError>,
    /// Cuando está definido, a partir de este número de sectores leídos la
    /// unidad empieza a responder «no hay soporte» (retirada de disco simulada).
    disconnect_after: Option<u32>,
    sectors_read: u32,
}

impl SimulatedSource {
    /// Crea una fuente a partir de una imagen cruda en memoria.
    pub fn from_raw(
        raw: Vec<u8>,
        sector_size: usize,
        errors: Vec<SimulatedError>,
    ) -> Result<Self, BackendError> {
        if sector_size != CD_RAW_SECTOR && sector_size != LOGICAL_SECTOR {
            return Err(BackendError::InvalidSource(format!(
                "tamaño de sector no admitido: {sector_size}"
            )));
        }
        if raw.is_empty() || raw.len() % sector_size != 0 {
            return Err(BackendError::InvalidSource(
                "la imagen no es múltiplo exacto del tamaño de sector".into(),
            ));
        }
        let total_sectors = (raw.len() / sector_size) as u32;
        let media = build_media_info(&raw, sector_size, total_sectors);
        let mut map = HashMap::new();
        for e in errors {
            if e.lsn < total_sectors {
                map.insert(e.lsn, e.kind);
            }
        }
        Ok(SimulatedSource {
            data: SourceData::Memory(raw),
            sector_size,
            total_sectors,
            media,
            errors: map,
            disconnect_after: None,
            sectors_read: 0,
        })
    }

    /// Crea una fuente desde un archivo de imagen (2352 B/sector o 2048 B/sector).
    pub fn from_image_file(path: &Path, error_spec: &str) -> Result<Self, BackendError> {
        let mut file = File::open(path).map_err(|e| {
            BackendError::InvalidSource(format!("no se puede abrir {}: {e}", path.display()))
        })?;
        let len = file
            .metadata()
            .map_err(|e| BackendError::InvalidSource(e.to_string()))?
            .len();
        let sector_size = if len % CD_RAW_SECTOR as u64 == 0 && len > 0 {
            CD_RAW_SECTOR
        } else if len % LOGICAL_SECTOR as u64 == 0 && len > 0 {
            LOGICAL_SECTOR
        } else {
            return Err(BackendError::InvalidSource(
                "el tamaño de la imagen no es múltiplo de 2352 ni de 2048".into(),
            ));
        };
        let total_sectors = (len / sector_size as u64) as u32;
        let mut head = vec![0u8; (total_sectors as usize).min(24) * sector_size];
        file.read_exact(&mut head)
            .map_err(|e| BackendError::InvalidSource(e.to_string()))?;
        let media = build_media_info(&head, sector_size, total_sectors);
        let mut map = HashMap::new();
        for e in parse_error_spec(error_spec) {
            if e.lsn < total_sectors {
                map.insert(e.lsn, e.kind);
            }
        }
        Ok(SimulatedSource {
            data: SourceData::File(file),
            sector_size,
            total_sectors,
            media,
            errors: map,
            disconnect_after: None,
            sectors_read: 0,
        })
    }

    /// Simula la retirada del soporte tras leer `sectors` sectores.
    pub fn with_disconnect_after(mut self, sectors: u32) -> Self {
        self.disconnect_after = Some(sectors);
        self
    }

    /// Añade errores arbitrarios (además de los del constructor).
    pub fn with_error_at(mut self, lsn: u32, kind: InjectedError) -> Self {
        if lsn < self.total_sectors {
            self.errors.insert(lsn, kind);
        }
        self
    }

    fn read_chunk(&mut self, lsn: u32, count: u16) -> Result<Vec<u8>, BackendError> {
        let count_usize = usize::from(count);
        match &mut self.data {
            SourceData::Memory(bytes) => {
                let start = lsn as usize * self.sector_size;
                let end = start + count_usize * self.sector_size;
                if end > bytes.len() {
                    return Err(BackendError::Io("lectura fuera de la imagen".into()));
                }
                Ok(bytes[start..end].to_vec())
            }
            SourceData::File(file) => {
                let start = u64::from(lsn) * self.sector_size as u64;
                file.seek(SeekFrom::Start(start))
                    .map_err(|e| BackendError::Io(e.to_string()))?;
                let mut buf = vec![0u8; count_usize * self.sector_size];
                file.read_exact(&mut buf)
                    .map_err(|e| BackendError::Io(e.to_string()))?;
                Ok(buf)
            }
        }
    }
}

/// Construye los metadatos del medio a partir de los primeros sectores de la imagen.
fn build_media_info(raw: &[u8], sector_size: usize, total_sectors: u32) -> MediaInfo {
    let is_raw = sector_size == CD_RAW_SECTOR;
    let logical = |lsn: u32| -> Option<&[u8]> {
        let start = lsn as usize * sector_size;
        if start + sector_size > raw.len() {
            return None;
        }
        let chunk = &raw[start..start + sector_size];
        sector::user_data(chunk)
    };
    let mut iso = None;
    let mut supported = true;
    let mut unsupported_reason = None;
    let mut notes = Vec::new();
    let mut sector_mode: Option<u8> = None;

    if let (Some(pvd_bytes), Some(term_bytes)) = (logical(16), logical(17)) {
        if let Some(mut pvd) = iso9660::parse_pvd(pvd_bytes) {
            pvd.has_joliet = iso9660::is_joliet(term_bytes);
            // Raíz: como se construyó en la imagen sintética (sector 18) o en su extensión.
            let mut entries: Vec<DirEntry> = Vec::new();
            if let Some(dir_bytes) = logical(pvd.root_extent) {
                entries = iso9660::parse_dir_entries(dir_bytes);
            }
            iso = Some(iso9660::summarize(&pvd, &entries));
        }
    }

    if is_raw {
        sector_mode = sector::sector_mode(&raw[16 * sector_size..17 * sector_size]);
        if let Some(mode) = sector_mode {
            if mode == 2 {
                supported = false;
                unsupported_reason =
                    Some("CD-ROM Mode 2 / CD-XA no está soportado en la versión 0.1.0".into());
                notes.push("Los sectores tienen cabecera Mode 2".into());
            }
        } else {
            notes.push("No se ha podido leer la cabecera del sector 16".into());
            supported = false;
            unsupported_reason = Some("imagen sin cabeceras de sector reconocibles".into());
        }
    }

    if iso.is_none() && supported {
        supported = false;
        unsupported_reason =
            Some("la imagen no contiene un volumen ISO 9660 reconocible en el sector 16".into());
    }

    let label = iso.as_ref().and_then(|i| i.volume_id.clone());
    let volume_space_sectors = iso.as_ref().and_then(|i| i.volume_space_sectors);
    MediaInfo {
        kind: MediaKind::CdRom,
        label,
        total_sectors,
        sector_size: sector_size as u16,
        sector_mode,
        block_size: LOGICAL_SECTOR as u32,
        tracks: vec![TrackInfo {
            number: 1,
            kind: TrackKind::Data,
            start_lsn: 0,
            end_lsn: total_sectors,
        }],
        sessions: Some(1),
        filesystem: iso.as_ref().map(|i: &IsoSummary| {
            if i.has_joliet {
                "ISO 9660 + Joliet".to_string()
            } else {
                "ISO 9660".to_string()
            }
        }),
        volume_space_sectors,
        iso,
        supported,
        unsupported_reason,
        notes,
    }
}

impl SectorSource for SimulatedSource {
    fn sector_size(&self) -> usize {
        self.sector_size
    }

    fn total_sectors(&self) -> u32 {
        self.total_sectors
    }

    fn is_raw_cd(&self) -> bool {
        self.sector_size == CD_RAW_SECTOR
    }

    fn media(&self) -> &MediaInfo {
        &self.media
    }

    fn read(&mut self, lsn: u32, count: u16) -> ReadOutcome {
        let len = usize::from(count) * self.sector_size;
        // Retirada de soporte simulada.
        if let Some(limit) = self.disconnect_after {
            if self.sectors_read >= limit {
                return ReadOutcome::failed(
                    len,
                    len as i64,
                    Some(SenseInfo {
                        key: 2,
                        asc: 0x3A,
                        ascq: 0x00,
                    }),
                );
            }
        }
        if lsn >= self.total_sectors
            || u64::from(lsn) + u64::from(count) > u64::from(self.total_sectors)
        {
            return ReadOutcome::failed(
                len,
                len as i64,
                Some(SenseInfo {
                    key: 5,
                    asc: 0x21,
                    ascq: 0x00,
                }),
            );
        }
        // Si algún sector del bloque es ilegible, el dispositivo devuelve el
        // error completo sin transferir datos (comportamiento observado en el
        // lector TSSTcorp de los proyectos anteriores).
        if (lsn..lsn + u32::from(count))
            .any(|s| self.errors.get(&s) == Some(&InjectedError::Unreadable))
        {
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
        let mut data = match self.read_chunk(lsn, count) {
            Ok(d) => d,
            Err(_) => {
                return ReadOutcome::failed(
                    len,
                    len as i64,
                    Some(SenseInfo {
                        key: 3,
                        asc: 0x11,
                        ascq: 0x05,
                    }),
                )
            }
        };
        // Corrupción de datos entregados: un byte de la zona de usuario cambiado.
        let mut ok = true;
        for k in 0..u32::from(count) {
            let s = lsn + k;
            if self.errors.get(&s) == Some(&InjectedError::CorruptData) {
                let offset = k as usize * self.sector_size + sector::MODE1_DATA_OFFSET;
                if offset < data.len() {
                    data[offset] ^= 0x5A;
                }
                ok = false;
            }
        }
        self.sectors_read += u32::from(count);
        let mut outcome = ReadOutcome::ok(data);
        if !ok {
            // El dispositivo entregó los bytes pero informó de un error recuperado.
            outcome.ok = true;
            outcome.sense = Some(SenseInfo {
                key: 1,
                asc: 0x11,
                ascq: 0x00,
            });
        }
        outcome
    }
}

/// Ruta auxiliar para pruebas: imagen temporal en `std::env::temp_dir`.
pub fn temp_image_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "discarium-{}-{}-{}.bin",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imagen_sin_volumen_iso_no_es_soportada() {
        // Imagen lógica de 2048 B/sector llena de ceros: no hay PVD.
        let raw = vec![0u8; 2048 * 32];
        let src = SimulatedSource::from_raw(raw, 2048, vec![]).unwrap();
        assert!(!src.media().supported);
        assert!(src
            .media()
            .unsupported_reason
            .as_deref()
            .unwrap_or("")
            .contains("ISO 9660"));
    }

    #[test]
    fn tamano_o_sector_invalido_es_error_de_fuente() {
        assert!(SimulatedSource::from_raw(vec![0u8; 100], 2352, vec![]).is_err());
        assert!(SimulatedSource::from_raw(vec![0u8; 4704], 1234, vec![]).is_err());
    }

    #[test]
    fn imagen_sintetica_tiene_volumen_valido() {
        let spec = SyntheticSpec::simple("DISCARIUM_TEST").with_file("DATOS.BIN", &[7u8; 3000]);
        let raw = build_cd_image(&spec);
        assert_eq!(raw.len() % CD_RAW_SECTOR, 0);
        let src = SimulatedSource::from_raw(raw, CD_RAW_SECTOR, vec![]).unwrap();
        let m = src.media();
        assert_eq!(m.kind, MediaKind::CdRom);
        assert_eq!(m.label.as_deref(), Some("DISCARIUM_TEST"));
        assert!(m.supported);
        assert!(m.filesystem.as_deref().unwrap().contains("ISO 9660"));
        let iso = m.iso.as_ref().unwrap();
        assert!(iso.root_entries.contains(&"LEEME.TXT".to_string()));
        assert!(iso.root_entries.contains(&"DATOS.BIN".to_string()));
        // Raíz en LSN 20; LEEME en 21 y DATOS en 22–23 -> espacio de volumen 24 + 150 de post-gap.
        assert_eq!(m.volume_space_sectors, Some(24));
        assert_eq!(m.total_sectors, 174);
    }

    #[test]
    fn errores_inyectados_a_nivel_de_bloque() {
        let raw = build_cd_image(&SyntheticSpec::simple("ERR"));
        let mut src = SimulatedSource::from_raw(
            raw,
            CD_RAW_SECTOR,
            vec![SimulatedError {
                lsn: 20,
                kind: InjectedError::Unreadable,
            }],
        )
        .unwrap();
        let r = src.read(16, 8);
        assert!(!r.ok);
        assert_eq!(r.sense.unwrap().key, 3);
        let r = src.read(21, 4);
        assert!(r.ok);
    }

    #[test]
    fn corrupcion_produce_edc_invalido() {
        let raw = build_cd_image(&SyntheticSpec::simple("COR"));
        let mut src = SimulatedSource::from_raw(
            raw,
            CD_RAW_SECTOR,
            vec![SimulatedError {
                lsn: 19,
                kind: InjectedError::CorruptData,
            }],
        )
        .unwrap();
        let r = src.read(19, 1);
        assert!(r.ok);
        let check = crate::core::edc::check_mode1_sector(&r.data, 19);
        assert!(!check.edc_ok);
        assert!(check.sync_ok);
    }

    #[test]
    fn desconexion_simulada_devuelve_not_ready() {
        let raw = build_cd_image(&SyntheticSpec::simple("DISC"));
        let mut src = SimulatedSource::from_raw(raw, CD_RAW_SECTOR, vec![])
            .unwrap()
            .with_disconnect_after(4);
        assert!(src.read(0, 4).ok);
        let r = src.read(4, 4);
        assert!(!r.ok);
        assert_eq!(r.sense.unwrap().key, 2);
    }

    #[test]
    fn parseo_de_especificacion_de_errores() {
        let errs = parse_error_spec("5,10-12, 20");
        let lsns: Vec<u32> = errs.iter().map(|e| e.lsn).collect();
        assert_eq!(lsns, vec![5, 10, 11, 12, 20]);
        assert!(errs.iter().all(|e| e.kind == InjectedError::Unreadable));
    }

    #[test]
    fn fuente_desde_archivo() {
        let path = temp_image_path("file");
        let raw = build_cd_image(&SyntheticSpec::simple("ARCHIVO"));
        std::fs::write(&path, &raw).unwrap();
        let mut src = SimulatedSource::from_image_file(&path, "19").unwrap();
        assert_eq!(src.total_sectors(), (raw.len() / CD_RAW_SECTOR) as u32);
        assert_eq!(src.media().label.as_deref(), Some("ARCHIVO"));
        assert!(!src.read(19, 1).ok);
        assert!(src.read(0, 4).ok);
        std::fs::remove_file(&path).ok();
    }
}

//! Lectura mínima del sistema de archivos ISO 9660 (volumen primario y
//! directorio raíz). No es un lector completo: solo obtiene lo que Discarium
//! necesita para identificar el disco y buscar firmas de protección.

use super::model::IsoSummary;

/// Tamaño del descriptor de volumen primario (un sector lógico).
const PVD_OFFSET: usize = 16;

/// Descriptor de volumen primario analizado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pvd {
    pub volume_id: String,
    pub volume_space_size: u32,
    pub logical_block_size: u32,
    pub root_extent: u32,
    pub root_size: u32,
    pub has_joliet: bool,
    pub app_use_nonzero: bool,
}

/// Entrada de directorio ISO 9660.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub extent: u32,
    pub size: u32,
    pub is_dir: bool,
}

/// Posición fija del descriptor primario dentro de la imagen lógica.
pub const PVD_SECTOR: u32 = PVD_OFFSET as u32;

fn le16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn le32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// Comprueba la firma «CD001» de un descriptor de volumen.
pub fn is_volume_descriptor(sector: &[u8]) -> bool {
    sector.len() >= 2048 && &sector[1..6] == b"CD001"
}

/// Devuelve `true` si el descriptor es el terminador del conjunto de volúmenes.
pub fn is_terminator(sector: &[u8]) -> bool {
    is_volume_descriptor(sector) && sector[0] == 0xFF
}

/// Devuelve `true` si el descriptor es un volumen suplementario Joliet.
pub fn is_joliet(sector: &[u8]) -> bool {
    is_volume_descriptor(sector) && sector[0] == 2 && sector[88..91] == [0x25, 0x2F, 0x45]
    // "%/E"
}

fn trim_padded(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .rposition(|&b| b != b' ' && b != 0)
        .map(|i| i + 1)
        .unwrap_or(0);
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

/// Analiza el descriptor de volumen primario (sector lógico 16).
pub fn parse_pvd(sector: &[u8]) -> Option<Pvd> {
    if !is_volume_descriptor(sector) || sector[0] != 1 {
        return None;
    }
    let volume_id = trim_padded(&sector[40..72]);
    let volume_space_size = le32(&sector[80..84]);
    let logical_block_size = le16(&sector[128..130]) as u32;
    let root_extent = le32(&sector[156 + 2..156 + 6]);
    let root_size = le32(&sector[156 + 10..156 + 14]);
    // Un ISO 9660 estándar deja a cero «Application Use» (883–1394) y «Reserved» (1395–2047).
    let app_use_nonzero = sector[883..2048].iter().any(|&b| b != 0);
    Some(Pvd {
        volume_id,
        volume_space_size,
        logical_block_size,
        root_extent,
        root_size,
        has_joliet: false,
        app_use_nonzero,
    })
}

/// Construye un descriptor de volumen primario mínimo pero válido (para pruebas y
/// utilidades de diagnóstico). Los campos no esenciales quedan a cero o espacios.
///
/// `path_table_lba` es el sector lógico donde se coloca la tabla de rutas
/// (registro único de la raíz); se usa la misma dirección para la tabla L y la M.
pub fn build_pvd(
    volume_id: &str,
    volume_space_size: u32,
    logical_block_size: u32,
    root_extent: u32,
    root_size: u32,
    path_table_lba: u32,
) -> [u8; 2048] {
    let mut s = [0u8; 2048];
    s[0] = 1;
    s[1..6].copy_from_slice(b"CD001");
    s[6] = 1;
    // Identificador del sistema (32 bytes, relleno con espacios).
    s[8..40].fill(b' ');
    // Identificador del volumen (32 bytes).
    s[40..72].fill(b' ');
    let vid = volume_id.as_bytes();
    let n = vid.len().min(32);
    s[40..40 + n].copy_from_slice(&vid[..n]);
    // Espacio de volumen: ambas representaciones (LE y BE).
    s[80..84].copy_from_slice(&volume_space_size.to_le_bytes());
    s[84..88].copy_from_slice(&volume_space_size.to_be_bytes());
    // Tamaño del conjunto y número de secuencia del volumen.
    s[120..122].copy_from_slice(&1u16.to_le_bytes());
    s[122..124].copy_from_slice(&1u16.to_be_bytes());
    s[124..126].copy_from_slice(&1u16.to_le_bytes());
    s[126..128].copy_from_slice(&1u16.to_be_bytes());
    // Tamaño de bloque lógico.
    s[128..130].copy_from_slice(&(logical_block_size as u16).to_le_bytes());
    s[130..132].copy_from_slice(&(logical_block_size as u16).to_be_bytes());
    // Tamaño de la tabla de rutas (una entrada raíz de 10 bytes) y sus direcciones.
    s[132..136].copy_from_slice(&10u32.to_le_bytes());
    s[136..140].copy_from_slice(&10u32.to_be_bytes());
    s[140..144].copy_from_slice(&path_table_lba.to_le_bytes()); // tabla L
    s[144..148].copy_from_slice(&path_table_lba.to_le_bytes()); // L opcional
    s[148..152].copy_from_slice(&path_table_lba.to_be_bytes()); // tabla M
    s[152..156].copy_from_slice(&path_table_lba.to_be_bytes()); // M opcional
                                                                // Directorio raíz (registro de 34 bytes en el desplazamiento 156).
    let rec = &mut s[156..190];
    rec[0] = 34;
    rec[2..6].copy_from_slice(&root_extent.to_le_bytes());
    rec[6..10].copy_from_slice(&root_extent.to_be_bytes());
    rec[10..14].copy_from_slice(&root_size.to_le_bytes());
    rec[14..18].copy_from_slice(&root_size.to_be_bytes());
    rec[25] = 0x02; // banderas: directorio
    rec[28..30].copy_from_slice(&1u16.to_le_bytes());
    rec[30..32].copy_from_slice(&1u16.to_be_bytes());
    rec[32] = 1;
    rec[33] = 0;
    // Campos de fechas: se dejan a cero (no se usan en el diagnóstico).
    // Versión de la estructura de archivos ISO 9660.
    s[881] = 1;
    s
}

/// Registro de la tabla de rutas para el directorio raíz (10 bytes).
///
/// `big_endian` selecciona la tabla M (true) o la tabla L (false).
pub fn build_root_path_table_record(root_extent: u32, big_endian: bool) -> [u8; 10] {
    let mut rec = [0u8; 10];
    rec[0] = 1; // longitud del identificador de directorio
    rec[1] = 0; // extensión de atributos
    if big_endian {
        rec[2..6].copy_from_slice(&root_extent.to_be_bytes());
        rec[6..8].copy_from_slice(&1u16.to_be_bytes());
    } else {
        rec[2..6].copy_from_slice(&root_extent.to_le_bytes());
        rec[6..8].copy_from_slice(&1u16.to_le_bytes());
    }
    rec[8] = 0; // identificador del directorio raíz
    rec[9] = 0; // relleno
    rec
}

/// Convierte un registro de directorio ISO 9660 en una entrada legible.
pub fn parse_dir_record(rec: &[u8]) -> Option<DirEntry> {
    if rec.is_empty() || rec[0] < 34 || rec.len() < 34 {
        return None;
    }
    let len = rec[0] as usize;
    if rec.len() < len {
        return None;
    }
    let extent = le32(&rec[2..6]);
    let size = le32(&rec[10..14]);
    let flags = rec[25];
    let name_len = rec[32] as usize;
    if 33 + name_len > len {
        return None;
    }
    let raw_name = &rec[33..33 + name_len];
    let name = if raw_name == [0] {
        ".".to_string()
    } else if raw_name == [1] {
        "..".to_string()
    } else {
        // ISO 9660 nivel 1 usa mayúsculas y «;1» para la versión del archivo.
        let text = String::from_utf8_lossy(raw_name).to_string();
        let text = text.split(';').next().unwrap_or("").to_string();
        // Quita el punto final que ISO 9660 añade a los archivos sin extensión.
        let text = if let Some(stripped) = text.strip_suffix('.') {
            stripped.to_string()
        } else {
            text
        };
        text
    };
    Some(DirEntry {
        name,
        extent,
        size,
        is_dir: flags & 0x02 != 0,
    })
}

/// Analiza un directorio ISO 9660 completo (sus datos de extensión).
pub fn parse_dir_entries(dir_data: &[u8]) -> Vec<DirEntry> {
    let mut entries = Vec::new();
    let mut pos = 0usize;
    while pos < dir_data.len() {
        let len = dir_data[pos] as usize;
        if len == 0 {
            // El resto del bloque hasta el siguiente sector no contiene registros.
            let next_block = (pos / 2048 + 1) * 2048;
            if next_block <= pos {
                break;
            }
            pos = next_block;
            continue;
        }
        if pos + len > dir_data.len() {
            break;
        }
        if let Some(entry) = parse_dir_record(&dir_data[pos..pos + len]) {
            entries.push(entry);
        }
        pos += len;
    }
    entries
}

/// Construye un directorio ISO 9660 con las entradas indicadas, listo para
/// colocarse en un sector lógico (uso en pruebas y generación de imágenes sintéticas).
pub fn build_dir_sector(entries: &[DirEntry]) -> Vec<u8> {
    let mut out = Vec::new();
    for entry in entries {
        let mut rec = Vec::new();
        let name_bytes: Vec<u8> = match entry.name.as_str() {
            "." => vec![0],
            ".." => vec![1],
            other => other.as_bytes().to_vec(),
        };
        let rec_len = 33 + name_bytes.len() + if name_bytes.len() % 2 == 0 { 1 } else { 0 };
        let rec_len = if rec_len % 2 == 1 {
            rec_len + 1
        } else {
            rec_len
        };
        rec.push(rec_len as u8);
        rec.push(0);
        rec.extend_from_slice(&entry.extent.to_le_bytes());
        rec.extend_from_slice(&entry.extent.to_be_bytes());
        rec.extend_from_slice(&entry.size.to_le_bytes());
        rec.extend_from_slice(&entry.size.to_be_bytes());
        rec.extend_from_slice(&[0u8; 7]); // fecha de grabación (sin usar)
        rec.push(if entry.is_dir { 0x02 } else { 0x00 });
        rec.push(0);
        rec.push(0);
        rec.extend_from_slice(&1u16.to_le_bytes());
        rec.extend_from_slice(&1u16.to_be_bytes());
        rec.push(name_bytes.len() as u8);
        rec.extend_from_slice(&name_bytes);
        if name_bytes.len() % 2 == 0 {
            rec.push(0);
        }
        rec.resize(rec_len, 0);
        out.extend_from_slice(&rec);
    }
    // Los registros de un directorio no pueden cruzar un límite de sector lógico.
    // Para directorios de prueba pequeños basta con un solo sector.
    out
}

/// Construye el resumen ISO que acompaña a `MediaInfo`.
pub fn summarize(pvd: &Pvd, root_entries: &[DirEntry]) -> IsoSummary {
    IsoSummary {
        pvd_ok: true,
        volume_id: if pvd.volume_id.is_empty() {
            None
        } else {
            Some(pvd.volume_id.clone())
        },
        volume_space_sectors: Some(pvd.volume_space_size),
        logical_block_size: Some(pvd.logical_block_size),
        has_joliet: pvd.has_joliet,
        root_entries: root_entries
            .iter()
            .filter(|e| e.name != "." && e.name != "..")
            .take(64)
            .map(|e| e.name.clone())
            .collect(),
        pvd_extra_nonzero: pvd.app_use_nonzero,
    }
}

/// Construye un descriptor de terminador de volumen.
pub fn build_terminator() -> [u8; 2048] {
    let mut s = [0u8; 2048];
    s[0] = 0xFF;
    s[1..6].copy_from_slice(b"CD001");
    s[6] = 1;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pvd_ida_y_vuelta() {
        let pvd_bytes = build_pvd("DISCARIUM_PRUEBA", 300, 2048, 20, 2048, 18);
        let pvd = parse_pvd(&pvd_bytes).expect("PVD válido");
        assert_eq!(pvd.volume_id, "DISCARIUM_PRUEBA");
        assert_eq!(pvd.volume_space_size, 300);
        assert_eq!(pvd.logical_block_size, 2048);
        assert_eq!(pvd.root_extent, 20);
        assert_eq!(pvd.root_size, 2048);
        assert!(!pvd.app_use_nonzero);
    }

    #[test]
    fn entradas_de_directorio() {
        let entries = vec![
            DirEntry {
                name: ".".into(),
                extent: 18,
                size: 2048,
                is_dir: true,
            },
            DirEntry {
                name: "..".into(),
                extent: 18,
                size: 2048,
                is_dir: true,
            },
            DirEntry {
                name: "LEEME.TXT;1".into(),
                extent: 20,
                size: 1234,
                is_dir: false,
            },
            DirEntry {
                name: "00000001.TMP;1".into(),
                extent: 21,
                size: 2048,
                is_dir: false,
            },
        ];
        let sector = build_dir_sector(&entries);
        let parsed = parse_dir_entries(&sector);
        let names: Vec<_> = parsed.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec![".", "..", "LEEME.TXT", "00000001.TMP"]);
        assert_eq!(parsed[2].extent, 20);
        assert_eq!(parsed[2].size, 1234);
        assert!(!parsed[3].is_dir);
    }

    #[test]
    fn terminador() {
        let t = build_terminator();
        assert!(is_terminator(&t));
        assert!(!is_terminator(&build_pvd("X", 1, 2048, 20, 2048, 18)));
    }
}

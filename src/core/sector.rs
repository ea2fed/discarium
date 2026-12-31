//! Utilidades sobre sectores CD-ROM (2352 B) y DVD (2048 B):
//! sincronismo, cabecera MSF y extracción de datos de usuario.

/// Tamaño de un sector crudo de CD-ROM.
pub const CD_RAW_SECTOR: usize = 2352;
/// Tamaño de un sector lógico (datos de usuario).
pub const LOGICAL_SECTOR: usize = 2048;
/// Desplazamiento de los datos de usuario dentro de un sector CD Mode 1.
pub const MODE1_DATA_OFFSET: usize = 16;

/// Patrón de sincronismo de un sector CD: 00 FF×10 00.
pub const SYNC_PATTERN: [u8; 12] = [
    0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00,
];

/// Convierte un LSN (0 = primer sector de datos) a MSF en BCD, con la base de 150 sectores.
pub fn lsn_to_msf_bcd(lsn: u32) -> [u8; 3] {
    let lba = lsn + 150;
    let frames = lba % 75;
    let seconds = (lba / 75) % 60;
    let minutes = lba / 4500;
    [to_bcd(minutes), to_bcd(seconds), to_bcd(frames)]
}

/// Convierte un MSF en BCD a LSN, restando la base de 150 sectores.
pub fn msf_bcd_to_lsn(msf: [u8; 3]) -> u32 {
    let minutes = u32::from(from_bcd(msf[0]));
    let seconds = u32::from(from_bcd(msf[1]));
    let frames = u32::from(from_bcd(msf[2]));
    let lba = (minutes * 60 + seconds) * 75 + frames;
    lba.saturating_sub(150)
}

/// Formatea un LSN como `MM:SS:FF` en decimal (para informes y CSV).
pub fn format_msf(lsn: u32) -> String {
    let lba = lsn + 150;
    format!("{:02}:{:02}:{:02}", lba / 4500, (lba / 75) % 60, lba % 75)
}

fn to_bcd(value: u32) -> u8 {
    let value = value % 100;
    (((value / 10) << 4) | (value % 10)) as u8
}

fn from_bcd(value: u8) -> u8 {
    (value >> 4) * 10 + (value & 0x0F)
}

/// Extrae los 2048 bytes de datos de usuario de un sector de 2352 bytes.
///
/// En un sector CD-ROM Mode 1 los datos están en el desplazamiento 16.
/// En Mode 2 Form 1 estarían en el 24, pero ese modo no está soportado.
pub fn user_data(raw: &[u8]) -> Option<&[u8]> {
    if raw.len() >= CD_RAW_SECTOR {
        Some(&raw[MODE1_DATA_OFFSET..MODE1_DATA_OFFSET + LOGICAL_SECTOR])
    } else if raw.len() >= LOGICAL_SECTOR {
        Some(&raw[..LOGICAL_SECTOR])
    } else {
        None
    }
}

/// Bloque de 2048 bytes para la imagen ISO derivada de un sector crudo.
///
/// Solo se extraen datos de usuario si la cabecera declara Mode 1; cualquier
/// otro caso (sector con error, sin sincronismo o con modo desconocido) se
/// convierte en ceros para no inventar contenido. Es el mismo criterio que la
/// Aplicación de escritorio: 2048 bytes de datos de usuario por sector Mode 1
/// a partir del desplazamiento 16 de cada sector crudo.
pub fn iso_user_block(raw: &[u8]) -> &[u8] {
    static ZEROS: [u8; LOGICAL_SECTOR] = [0u8; LOGICAL_SECTOR];
    if sector_mode(raw) == Some(1) {
        if let Some(user) = user_data(raw) {
            return user;
        }
    }
    &ZEROS
}

/// Construye un sector CD-ROM Mode 1 válido (sync, cabecera, datos y EDC).
///
/// Los bytes de ECC se dejan a cero: la comprobación EDC no los cubre y este
/// constructor se usa solo para generar imágenes sintéticas de prueba.
pub fn build_mode1_sector(lsn: u32, data: &[u8]) -> [u8; CD_RAW_SECTOR] {
    let mut sector = [0u8; CD_RAW_SECTOR];
    sector[..12].copy_from_slice(&SYNC_PATTERN);
    sector[12..15].copy_from_slice(&lsn_to_msf_bcd(lsn));
    sector[15] = 1;
    let len = data.len().min(LOGICAL_SECTOR);
    sector[MODE1_DATA_OFFSET..MODE1_DATA_OFFSET + len].copy_from_slice(&data[..len]);
    let edc = super::edc::edc_compute(&sector[..2064]);
    sector[2064..2068].copy_from_slice(&edc.to_le_bytes());
    sector
}

/// Devuelve `true` si los 12 primeros bytes son el patrón de sincronismo.
pub fn sync_ok(raw: &[u8]) -> bool {
    raw.len() >= 12 && raw[..12] == SYNC_PATTERN
}

/// Modo del sector según el byte 15 (1 o 2 en sectores con cabecera válida).
pub fn sector_mode(raw: &[u8]) -> Option<u8> {
    if raw.len() >= 16 && sync_ok(raw) {
        Some(raw[15])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msf_roundtrip() {
        for lsn in [0u32, 1, 74, 75, 4499, 4500, 343_027, 343_028] {
            let msf = lsn_to_msf_bcd(lsn);
            assert_eq!(msf_bcd_to_lsn(msf), lsn, "LSN {lsn}");
        }
    }

    #[test]
    fn msf_conocidos() {
        // LSN 0 equivale a MSF 00:02:00 (base de 150 sectores).
        assert_eq!(lsn_to_msf_bcd(0), [0x00, 0x02, 0x00]);
        assert_eq!(format_msf(0), "00:02:00");
        // 76:15:53 en MSF decimal corresponde a 343.028 sectores.
        assert_eq!(msf_bcd_to_lsn([0x76, 0x15, 0x53]), 343_028);
    }

    #[test]
    fn construir_sector_valido() {
        let data = vec![0xABu8; 2048];
        let sector = build_mode1_sector(31_207, &data);
        assert!(sync_ok(&sector));
        assert_eq!(sector_mode(&sector), Some(1));
        assert!(super::super::edc::check_mode1_sector(&sector, 31_207).edc_ok);
        assert_eq!(sector[12], 0x06); // 31207 + 150 = 31357 -> 06:58:07 -> BCD
        assert_eq!(sector[13], 0x58);
        assert_eq!(sector[14], 0x07);
        assert_eq!(user_data(&sector).unwrap(), &data[..]);
    }
}

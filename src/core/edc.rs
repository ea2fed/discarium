//! Comprobación de integridad EDC de sectores CD-ROM Mode 1.
//!
//! El EDC es un CRC-32 con polinomio 0x8001801B (reflejado como 0xD8018001)
//! calculado sobre los primeros 2064 bytes del sector (sincronismo, cabecera y
//! 2048 bytes de datos) y almacenado en los bytes 2064–2067.
//!
//! Nota: el EDC no cubre los bytes de ECC (2076–2351). Un byte de ECC alterado
//! no se detecta con este control; por eso la verificación ECC completa queda
//! documentada como limitación de la versión 0.1.0.

use super::sector::{self, CD_RAW_SECTOR};

const fn make_edc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut edc = i as u32;
        let mut j = 0;
        while j < 8 {
            edc = if edc & 1 != 0 {
                (edc >> 1) ^ 0xD801_8001
            } else {
                edc >> 1
            };
            j += 1;
        }
        table[i] = edc;
        i += 1;
    }
    table
}

static EDC_TABLE: [u32; 256] = make_edc_table();

/// Calcula el EDC de un bloque de datos.
pub fn edc_compute(data: &[u8]) -> u32 {
    let mut edc: u32 = 0;
    for byte in data {
        edc = (edc >> 8) ^ EDC_TABLE[((edc ^ u32::from(*byte)) & 0xFF) as usize];
    }
    edc
}

/// Resultado de comprobar un sector crudo de 2352 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectorCheck {
    pub sync_ok: bool,
    /// Modo declarado en la cabecera (1 o 2); `None` si no hay sincronismo.
    pub mode: Option<u8>,
    /// La dirección MSF de la cabecera coincide con el LSN esperado.
    pub msf_ok: bool,
    /// El EDC almacenado coincide con el calculado.
    pub edc_ok: bool,
}

impl SectorCheck {
    /// Sector válido como datos Mode 1: sincronismo, modo 1, MSF y EDC correctos.
    pub fn is_valid_mode1(&self) -> bool {
        self.sync_ok && self.mode == Some(1) && self.msf_ok && self.edc_ok
    }
}

/// Comprueba sincronismo, coherencia de dirección y EDC de un sector Mode 1.
///
/// Para un sector todo a ceros (hueco sintético) devuelve sincronismo y EDC
/// inválidos, que es exactamente lo que debe verse en el mapa de errores.
pub fn check_mode1_sector(raw: &[u8], lsn: u32) -> SectorCheck {
    if raw.len() < CD_RAW_SECTOR {
        return SectorCheck {
            sync_ok: false,
            mode: None,
            msf_ok: false,
            edc_ok: false,
        };
    }
    let sync = sector::sync_ok(raw);
    let mode = sector::sector_mode(raw);
    let msf_ok = if sync {
        let expected = sector::lsn_to_msf_bcd(lsn);
        raw[12..15] == expected
    } else {
        false
    };
    let stored = u32::from_le_bytes([raw[2064], raw[2065], raw[2066], raw[2067]]);
    let computed = edc_compute(&raw[..2064]);
    let edc_ok = sync && stored == computed;
    SectorCheck {
        sync_ok: sync,
        mode,
        msf_ok,
        edc_ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edc_de_sector_conocido() {
        // Verifica el algoritmo contra el resultado del verificador histórico edc_check.c.
        let mut sector = [0u8; CD_RAW_SECTOR];
        sector[..12].copy_from_slice(&sector::SYNC_PATTERN);
        sector[12] = 0x00;
        sector[13] = 0x02;
        sector[14] = 0x00;
        sector[15] = 0x01;
        let edc = edc_compute(&sector[..2064]);
        // Valor calculado de forma independiente con el verificador histórico edc_check.c.
        assert_eq!(edc, 0x2B68_13C5);

        let raw = sector::build_mode1_sector(100, &[0x55; 2048]);
        assert_eq!(edc_compute(&raw[..2064]), 0x6F76_3CE6);
        assert_eq!(raw[2064..2068], 0x6F76_3CE6u32.to_le_bytes());
    }

    #[test]
    fn detecta_corrupcion_de_datos() {
        let mut raw = sector::build_mode1_sector(100, &[0x55; 2048]);
        assert!(check_mode1_sector(&raw, 100).is_valid_mode1());
        raw[100] ^= 0x01;
        let check = check_mode1_sector(&raw, 100);
        assert!(check.sync_ok);
        assert!(!check.edc_ok);
        assert!(!check.is_valid_mode1());
    }

    #[test]
    fn detecta_direccion_incorrecta() {
        let raw = sector::build_mode1_sector(100, &[0; 2048]);
        assert!(!check_mode1_sector(&raw, 101).msf_ok);
    }

    #[test]
    fn ceros_no_son_validos() {
        let raw = [0u8; CD_RAW_SECTOR];
        let check = check_mode1_sector(&raw, 0);
        assert!(!check.sync_ok);
        assert!(!check.edc_ok);
        assert_eq!(check.mode, None);
    }
}

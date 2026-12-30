//! Pruebas de regresión contra las imágenes maestras históricas del laboratorio.
//!
//! Están marcadas `#[ignore]` porque dependen de archivos que no se incluyen en
//! el repositorio (imágenes de discos originales). Se ejecutan a mano, en modo
//! de solo lectura, indicando la imagen con variables de entorno:
//!
//! ```text
//! DISCARIUM_REGRESSION_IMAGE=/ruta/maestra_raw2352.bin \
//! DISCARIUM_REGRESSION_SECTORS=341401 \
//! DISCARIUM_REGRESSION_SYNC_BAD=2396 \
//! DISCARIUM_REGRESSION_MSF_BAD=0 \
//! DISCARIUM_REGRESSION_EDC_BAD=1 \
//! DISCARIUM_REGRESSION_ISO_SECTORS=341101 \
//! DISCARIUM_REGRESSION_ISO_SHA256=a7aa56a1... \
//! cargo test --test regression_historical -- --ignored --nocapture
//! ```
//!
//! La derivación de la ISO replica la del proyecto anterior (`raw2iso.py`):
//! 2048 bytes de datos de usuario por sector (desplazamiento 16) para los
//! sectores indicados.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use discarium::core::edc;
use discarium::core::sector::{self, CD_RAW_SECTOR};

fn env_num(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

fn env_str(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

#[test]
#[ignore = "requiere una imagen maestra local (variable DISCARIUM_REGRESSION_IMAGE)"]
fn maestra_historica_coincide_con_su_informe() {
    let path = PathBuf::from(
        env_str("DISCARIUM_REGRESSION_IMAGE").expect("defina DISCARIUM_REGRESSION_IMAGE"),
    );
    let file = File::open(&path).expect("abrir la imagen maestra en solo lectura");
    let total_bytes = file.metadata().expect("metadatos").len();
    assert_eq!(
        total_bytes % CD_RAW_SECTOR as u64,
        0,
        "tamaño no múltiplo de 2352"
    );
    let total_sectors = (total_bytes / CD_RAW_SECTOR as u64) as u32;
    if let Some(expected) = env_num("DISCARIUM_REGRESSION_SECTORS") {
        assert_eq!(u64::from(total_sectors), expected, "número de sectores");
    }

    let mut reader = BufReader::with_capacity(4 * 1024 * 1024, file);
    let mut buf = vec![0u8; CD_RAW_SECTOR * 256];
    let mut lsn = 0u32;
    let (mut sync_bad, mut msf_bad, mut edc_bad, mut ok, mut mode2) =
        (0u64, 0u64, 0u64, 0u64, 0u64);

    let iso_sectors = env_num("DISCARIUM_REGRESSION_ISO_SECTORS").map(|v| v as u32);
    let mut iso_hasher = Sha256::new();
    let mut iso_written = 0u32;

    loop {
        let mut filled = 0usize;
        while filled < buf.len() {
            let n = reader.read(&mut buf[filled..]).expect("leer imagen");
            if n == 0 {
                break;
            }
            filled += n;
        }
        if filled == 0 {
            break;
        }
        let sectors = filled / CD_RAW_SECTOR;
        for i in 0..sectors {
            let raw = &buf[i * CD_RAW_SECTOR..(i + 1) * CD_RAW_SECTOR];
            let check = edc::check_mode1_sector(raw, lsn);
            if !check.sync_ok {
                sync_bad += 1;
            } else {
                if !check.msf_ok {
                    msf_bad += 1;
                }
                if check.mode == Some(2) {
                    mode2 += 1;
                }
                if check.edc_ok && check.mode == Some(1) && check.msf_ok {
                    ok += 1;
                }
                if !check.edc_ok {
                    edc_bad += 1;
                }
            }
            if let Some(limit) = iso_sectors {
                if lsn < limit {
                    let user = sector::iso_user_block(raw);
                    iso_hasher.update(user);
                    iso_written += 1;
                }
            }
            lsn += 1;
        }
        if filled < buf.len() {
            break;
        }
    }

    println!(
        "imagen: {} | sectores: {} | sync mal: {} | MSF mal: {} | EDC mal: {} | Mode 2: {} | OK: {}",
        path.display(),
        total_sectors,
        sync_bad,
        msf_bad,
        edc_bad,
        mode2,
        ok
    );
    if let Some(expected) = env_num("DISCARIUM_REGRESSION_SYNC_BAD") {
        assert_eq!(sync_bad, expected, "sectores sin sincronismo");
    }
    if let Some(expected) = env_num("DISCARIUM_REGRESSION_MSF_BAD") {
        assert_eq!(msf_bad, expected, "sectores con MSF incoherente");
    }
    if let Some(expected) = env_num("DISCARIUM_REGRESSION_EDC_BAD") {
        assert_eq!(edc_bad, expected, "sectores con EDC inválido");
    }
    if let Some(expected) = env_num("DISCARIUM_REGRESSION_OK") {
        assert_eq!(ok, expected, "sectores Mode 1 válidos");
    }
    if let Some(expected) = env_num("DISCARIUM_REGRESSION_MODE2") {
        assert_eq!(mode2, expected, "sectores Mode 2");
    }
    if let (Some(limit), Some(expected_sha)) =
        (iso_sectors, env_str("DISCARIUM_REGRESSION_ISO_SHA256"))
    {
        assert_eq!(iso_written, limit, "sectores derivados a ISO");
        let digest = iso_hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        println!("ISO derivada: {iso_written} sectores, SHA-256 {hex}");
        assert_eq!(
            hex, expected_sha,
            "la ISO derivada debe coincidir con la histórica"
        );
    }
}

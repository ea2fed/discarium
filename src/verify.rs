//! Verificación posterior a la escritura.
//!
//! Comprueba los archivos ya cerrados en disco: tamaños, SHA-256 recalculados
//! desde disco, coherencia de formatos, cobertura del mapa de sectores y EDC de
//! la imagen cruda. Distingue la integridad del archivo generado de la
//! completitud de la adquisición física.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::core::edc;
use crate::core::model::{
    CoverageStats, FileVerification, MediaInfo, OutputFile, SectorState, VerificationSummary,
};
use crate::core::sector::{self, CD_RAW_SECTOR, LOGICAL_SECTOR};

/// Calcula el SHA-256 de un archivo y devuelve (tamaño, hash hex).
pub fn hash_file(path: &Path) -> std::io::Result<(u64, String)> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(1024 * 1024, file);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, to_hex(&hasher.finalize())))
}

/// Convierte un resumen en cadena hexadecimal en minúsculas.
pub fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

/// Argumentos de la verificación.
pub struct VerifyRequest<'a> {
    pub directory: &'a Path,
    /// Archivos esperados con su tamaño y hash calculados durante la escritura.
    pub files: &'a [OutputFile],
    /// Nombre del archivo de imagen cruda (si existe) para comprobar EDC.
    pub raw_bin: Option<&'a str>,
    /// Nombre de la imagen lógica (ISO).
    pub iso_name: Option<&'a str>,
    /// Nombre del manifiesto SHA256SUMS, si debe comprobarse en esta pasada.
    /// El motor escribe el manifiesto después de `metadata.json` y lo comprueba
    /// aparte con [`check_manifest`].
    pub manifest: Option<&'a str>,
    pub media: &'a MediaInfo,
    /// Estados del mapa de sectores para contrastar la cobertura.
    pub states: &'a [SectorState],
    /// Cancela la verificación si se activa.
    pub cancel: &'a std::sync::atomic::AtomicBool,
    /// Progreso opcional (0.0–1.0).
    pub progress: &'a mut dyn FnMut(f32),
}

/// Ejecuta la verificación completa. Devuelve `Err` solo si no se puede leer
/// el directorio; los problemas de integridad se reflejan en el resumen.
pub fn verify_outputs(req: VerifyRequest<'_>) -> Result<VerificationSummary, String> {
    let mut summary = VerificationSummary::default();
    let total_steps = (req.files.len() + 1) as f32;
    let mut step = 0.0f32;

    // 1. Tamaños y hashes recalculados desde disco.
    for expected in req.files {
        if req.cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let path = req.directory.join(&expected.name);
        let (size, hash) = hash_file(&path)
            .map_err(|e| format!("no se puede leer «{}» para verificar: {e}", expected.name))?;
        let size_ok = size == expected.size;
        let hash_ok = hash == expected.sha256 && !expected.sha256.is_empty();
        if !size_ok || !hash_ok {
            summary.notes.push(format!(
                "Discrepancia en {}: tamaño esperado {} y real {}; hash {}",
                expected.name,
                expected.size,
                size,
                if hash_ok { "coincide" } else { "NO coincide" }
            ));
        }
        summary.files.push(FileVerification {
            name: expected.name.clone(),
            expected_size: expected.size,
            actual_size: size,
            sha256: hash,
            size_ok,
            hash_ok,
        });
        step += 1.0;
        (req.progress)((step / total_steps).min(1.0));
    }
    summary.all_files_ok = !summary.files.is_empty()
        && summary
            .files
            .iter()
            .all(|f| f.size_ok && f.hash_ok && f.sha256.len() == 64);

    // 2. EDC de la imagen cruda, releyendo los bytes definitivos del archivo.
    if let Some(bin_name) = req.raw_bin {
        let path = req.directory.join(bin_name);
        let (checked, invalid, skipped) = edc_pass(&path, req.cancel)?;
        summary.edc_checked = checked;
        summary.edc_invalid = invalid;
        summary.edc_skipped_empty = skipped;
        let expected_notver = req
            .states
            .iter()
            .filter(|s| **s == SectorState::NotVerifiable)
            .count() as u32;
        let expected_unread = req
            .states
            .iter()
            .filter(|s| **s == SectorState::Unreadable)
            .count() as u32;
        let expected_unexamined = req
            .states
            .iter()
            .filter(|s| **s == SectorState::Unexamined)
            .count() as u32;
        if checked + skipped != req.states.len() as u32 {
            summary.notes.push(format!(
                "La comprobación EDC recorrió {} sectores ({} con cabecera, {} sin datos) y el mapa tiene {}",
                checked + skipped,
                checked,
                skipped,
                req.states.len()
            ));
        }
        if invalid != expected_notver {
            summary.notes.push(format!(
                "EDC inválido en {invalid} sectores, pero el mapa marca {expected_notver} como no verificables"
            ));
        }
        let _ = (expected_unread, expected_unexamined);
    }
    step += 1.0;
    (req.progress)((step / total_steps).min(1.0));

    // 3. Coherencia de formatos y tamaños.
    let mut consistency = Vec::new();
    let mut consistency_ok = true;

    if let Some(raw_bin) = req.raw_bin {
        let bin_path = req.directory.join(raw_bin);
        if let Ok(meta) = std::fs::metadata(&bin_path) {
            let expected = u64::from(req.media.total_sectors) * CD_RAW_SECTOR as u64;
            let ok = meta.len() == expected;
            consistency.push(format!(
                "Imagen cruda: {} bytes; esperado {} × 2352 = {} bytes",
                meta.len(),
                req.media.total_sectors,
                expected
            ));
            consistency_ok &= ok;
        }
    }
    if let Some(iso_name) = req.iso_name {
        let iso_path = req.directory.join(iso_name);
        if let Ok(meta) = std::fs::metadata(&iso_path) {
            let max_expected = u64::from(req.media.total_sectors) * LOGICAL_SECTOR as u64;
            let mut ok = meta.len() % LOGICAL_SECTOR as u64 == 0 && meta.len() <= max_expected;
            let vol = req
                .media
                .iso
                .as_ref()
                .and_then(|i| i.volume_space_sectors)
                .or(req.media.volume_space_sectors);
            if let Some(vol) = vol {
                let expected = u64::from(vol) * LOGICAL_SECTOR as u64;
                ok &= meta.len() == expected;
                consistency.push(format!(
                    "Imagen lógica: {} bytes; esperado {} × 2048 = {} bytes (espacio de volumen del PVD)",
                    meta.len(),
                    vol,
                    expected
                ));
            } else {
                consistency.push(format!(
                    "Imagen lógica: {} bytes ({} sectores de 2048; sin PVD para fijar el tamaño esperado)",
                    meta.len(),
                    meta.len() / LOGICAL_SECTOR as u64
                ));
            }
            consistency_ok &= ok;
        }
    }
    // La cobertura del mapa debe sumar exactamente el total de sectores.
    let coverage = CoverageStats::from_states(req.states);
    let coverage_ok = coverage.total
        == coverage.recovered + coverage.unreadable + coverage.not_verifiable + coverage.unexamined;
    consistency.push(format!(
        "Mapa de sectores: {} = {} recuperados + {} ilegibles + {} no verificables + {} no examinados",
        coverage.total,
        coverage.recovered,
        coverage.unreadable,
        coverage.not_verifiable,
        coverage.unexamined
    ));
    consistency_ok &= coverage_ok && coverage.total == req.media.total_sectors;

    // 4. Manifiesto SHA256SUMS (opcional en esta pasada): se relee del disco y
    // se contrasta con los hashes reales.
    let manifest_ok = match req.manifest {
        Some(name) => {
            let expected: Vec<(String, String)> = summary
                .files
                .iter()
                .map(|f| (f.name.clone(), f.sha256.clone()))
                .collect();
            let ok = check_manifest(&req.directory.join(name), &expected);
            if !ok {
                summary.notes.push(format!(
                    "El manifiesto {} no coincide con los hashes recalculados",
                    name
                ));
            }
            ok
        }
        None => false,
    };

    summary.consistency = consistency;
    summary.consistency_ok = consistency_ok;
    summary.manifest_ok = manifest_ok;
    Ok(summary)
}

/// Resultado de verificar una carpeta de preservación ya existente.
#[derive(Clone, Debug)]
pub struct FolderReport {
    pub metadata: crate::output::Metadata,
    pub files: Vec<FileVerification>,
    pub edc_checked: u32,
    pub edc_invalid: u32,
    pub edc_skipped: u32,
    pub manifest_ok: bool,
    pub all_ok: bool,
    pub notes: Vec<String>,
}

/// Verifica una carpeta generada por Discarium leyendo su `metadata.json` y
/// recalculando desde disco los hashes, el manifiesto y el EDC.
pub fn verify_preservation_dir(dir: &Path) -> Result<FolderReport, String> {
    let meta_path = dir.join("metadata.json");
    let text = std::fs::read_to_string(&meta_path)
        .map_err(|e| format!("no se puede leer {}: {e}", meta_path.display()))?;
    let metadata: crate::output::Metadata =
        serde_json::from_str(&text).map_err(|e| format!("metadata.json no es válido: {e}"))?;
    let mut files = Vec::new();
    let mut notes = Vec::new();
    for expected in &metadata.archivos {
        let path = dir.join(&expected.name);
        let (size, hash) =
            hash_file(&path).map_err(|e| format!("no se puede leer «{}»: {e}", expected.name))?;
        let size_ok = size == expected.size;
        let hash_ok = hash == expected.sha256;
        if !size_ok || !hash_ok {
            notes.push(format!(
                "{}: tamaño {} (esperado {}), hash {}",
                expected.name,
                size,
                expected.size,
                if hash_ok { "coincide" } else { "NO coincide" }
            ));
        }
        files.push(FileVerification {
            name: expected.name.clone(),
            expected_size: expected.size,
            actual_size: size,
            sha256: hash,
            size_ok,
            hash_ok,
        });
    }
    let (mut edc_checked, mut edc_invalid, mut edc_skipped) = (0, 0, 0);
    if let Some(raw) = metadata.archivos.iter().find(|f| f.role == "imagen_cruda") {
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let (c, i, s) = edc_pass(&dir.join(&raw.name), &cancel)?;
        edc_checked = c;
        edc_invalid = i;
        edc_skipped = s;
        if edc_invalid != metadata.cobertura.not_verifiable {
            notes.push(format!(
                "EDC inválido en {edc_invalid} sectores; los metadatos declaran {} no verificables",
                metadata.cobertura.not_verifiable
            ));
        }
    }
    let mut expected: Vec<(String, String)> = files
        .iter()
        .map(|f| (f.name.clone(), f.sha256.clone()))
        .collect();
    if metadata.manifiesto_con_metadata {
        // Los manifiestos nuevos deben cubrir también metadata.json: si falta
        // su entrada o no coincide con el archivo real, la verificación falla.
        let actual = hash_file(&meta_path).map(|(_, h)| h).unwrap_or_default();
        expected.push(("metadata.json".to_string(), actual));
    }
    let manifest_ok = check_manifest(&dir.join("SHA256SUMS"), &expected);
    if !manifest_ok {
        notes.push("SHA256SUMS no coincide con los hashes recalculados".into());
    }
    let all_ok = files.iter().all(|f| f.size_ok && f.hash_ok) && manifest_ok && notes.is_empty();
    Ok(FolderReport {
        metadata,
        files,
        edc_checked,
        edc_invalid,
        edc_skipped,
        manifest_ok,
        all_ok,
        notes,
    })
}

/// Recorre la imagen cruda y comprueba sincronismo y EDC de cada sector.
///
/// Devuelve (sectores con cabecera comprobados, con EDC inválido, sin datos).
fn edc_pass(
    path: &Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(u32, u32, u32), String> {
    let file = File::open(path)
        .map_err(|e| format!("no se puede abrir la imagen cruda para verificar EDC: {e}"))?;
    let mut reader = BufReader::with_capacity(1024 * 1024, file);
    let mut buf = vec![0u8; CD_RAW_SECTOR * 64];
    let mut checked = 0u32;
    let mut invalid = 0u32;
    let mut skipped = 0u32;
    let mut lsn_base = 0u32;
    loop {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let mut filled = 0usize;
        while filled < buf.len() {
            let n = reader
                .read(&mut buf[filled..])
                .map_err(|e| format!("error leyendo la imagen cruda: {e}"))?;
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
            let lsn = lsn_base + i as u32;
            if !sector::sync_ok(raw) {
                skipped += 1;
                continue;
            }
            checked += 1;
            let check = edc::check_mode1_sector(raw, lsn);
            if !check.edc_ok || !check.msf_ok || check.mode != Some(1) {
                invalid += 1;
            }
        }
        lsn_base += sectors as u32;
        if filled < buf.len() {
            break;
        }
    }
    Ok((checked, invalid, skipped))
}

/// Comprueba un manifiesto `SHA256SUMS`.
///
/// `expected` contiene los pares (nombre, sha256) de los archivos que deben
/// estar cubiertos. Se exige que **todos** aparezcan listados con su hash y que
/// cada entrada del manifiesto coincida con el archivo real que hay en disco
/// (incluidas las entradas adicionales, como `metadata.json`).
pub fn check_manifest(path: &Path, expected: &[(String, String)]) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let mut listed: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((hash, name)) = line.split_once("  ") else {
            return false;
        };
        let name = name.trim().to_string();
        let hash = hash.trim().to_string();
        if name.is_empty() || hash.len() != 64 {
            return false;
        }
        listed.push((name, hash));
    }
    if listed.is_empty() {
        return false;
    }
    // Cobertura: todos los archivos esperados están en el manifiesto con su hash.
    for (name, hash) in expected {
        if !listed.iter().any(|(n, h)| n == name && h == hash) {
            return false;
        }
    }
    // Integridad: cada entrada coincide con el archivo real del directorio.
    let dir = path.parent().unwrap_or(Path::new("."));
    for (name, hash) in &listed {
        match hash_file(&dir.join(name)) {
            Ok((_, real)) if &real == hash => {}
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_de_fichero_conocido() {
        let dir = std::env::temp_dir().join(format!("discarium-hash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vacio.txt");
        std::fs::write(&path, b"").unwrap();
        let (size, hash) = hash_file(&path).unwrap();
        assert_eq!(size, 0);
        assert_eq!(
            hash,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        std::fs::write(&path, b"abc").unwrap();
        let (size, hash) = hash_file(&path).unwrap();
        assert_eq!(size, 3);
        assert_eq!(
            hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn manifiesto_exige_cobertura_y_coincidencia() {
        let dir = std::env::temp_dir().join(format!("discarium-manif-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"hola").unwrap();
        std::fs::write(dir.join("b.txt"), b"adios").unwrap();
        std::fs::write(dir.join("meta.json"), b"{}").unwrap();
        let (_, ha) = hash_file(&dir.join("a.txt")).unwrap();
        let (_, hb) = hash_file(&dir.join("b.txt")).unwrap();
        let (_, hm) = hash_file(&dir.join("meta.json")).unwrap();
        let manifest = dir.join("SHA256SUMS");
        let expected = vec![
            ("a.txt".to_string(), ha.clone()),
            ("b.txt".to_string(), hb.clone()),
        ];

        // Manifiesto completo con una entrada adicional (metadata.json): vale.
        std::fs::write(
            &manifest,
            format!("{ha}  a.txt\n{hb}  b.txt\n{hm}  meta.json\n"),
        )
        .unwrap();
        assert!(check_manifest(&manifest, &expected));

        // Si falta un archivo esperado, no hay cobertura completa: no vale.
        std::fs::write(&manifest, format!("{ha}  a.txt\n{hm}  meta.json\n")).unwrap();
        assert!(!check_manifest(&manifest, &expected));

        // Si una entrada adicional no coincide con el archivo real: no vale.
        std::fs::write(
            &manifest,
            format!("{ha}  a.txt\n{hb}  b.txt\n{ha}  meta.json\n"),
        )
        .unwrap();
        assert!(!check_manifest(&manifest, &expected));

        // Si cambia un archivo en disco: no vale.
        std::fs::write(
            &manifest,
            format!("{ha}  a.txt\n{hb}  b.txt\n{hm}  meta.json\n"),
        )
        .unwrap();
        std::fs::write(dir.join("a.txt"), b"otra cosa").unwrap();
        assert!(!check_manifest(&manifest, &expected));
        std::fs::remove_dir_all(&dir).ok();
    }
}

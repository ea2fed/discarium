//! Diagnóstico automático del perfil de preservación a partir del mapa de
//! lectura y de la información del volumen.
//!
//! Los criterios son de familia (geometría del patrón), nunca posiciones fijas
//! ni cantidades específicas de un juego concreto. Los umbrales se documentan
//! en `docs/PERFILES.md`.

use super::model::{
    format_percent_es, format_thousands, Confidence, CoverageStats, IsoSummary, ProfileAssessment,
    ProfileKind, SectorRun, SectorState,
};

/// Longitud mínima de una banda continua para considerarla compatible con un
/// anillo de fabricación (FX Rings). Los anillos documentados rondan los 2.000
/// sectores; se acepta desde 700 como mínimo para «identificada».
pub const RING_IDENTIFIED_MIN: u32 = 700;
/// Longitud mínima para una evidencia «probable» de anillo.
pub const RING_PROBABLE_MIN: u32 = 128;
/// Ventana inicial donde SafeDisc coloca sus sectores débiles (10.000 sectores
/// documentados; se admite hasta 12.000 por variantes de prensado).
pub const SAFEDISC_WINDOW_SECTORS: u32 = 12_000;
/// Número mínimo de sectores ilegibles dispersos para apreciar patrón SafeDisc.
pub const SAFEDISC_MIN_ERRORS: u32 = 50;
/// Longitud máxima de un intervalo de error atribuible a SafeDisc estándar.
pub const SAFEDISC_MAX_RUN: u32 = 2;
/// Umbrales de confianza de la ventana SafeDisc como fracción de la ventana.
const SAFEDISC_MIN_DENSITY: f64 = 0.01;
const SAFEDISC_MAX_DENSITY: f64 = 0.25;

/// Agrupa sectores consecutivos que cumplen `pred` en intervalos.
pub fn runs_of(states: &[SectorState], pred: impl Fn(SectorState) -> bool) -> Vec<SectorRun> {
    let mut runs = Vec::new();
    let mut iter = states.iter().enumerate();
    let mut current: Option<(u32, u32)> = None;
    for (idx, state) in iter.by_ref() {
        let lsn = idx as u32;
        if pred(*state) {
            match &mut current {
                Some((start, len)) if *start + *len == lsn => *len += 1,
                _ => {
                    if let Some((start, len)) = current {
                        runs.push(SectorRun { start, len });
                    }
                    current = Some((lsn, 1));
                }
            }
        } else if let Some((start, len)) = current.take() {
            runs.push(SectorRun { start, len });
        }
    }
    if let Some((start, len)) = current {
        runs.push(SectorRun { start, len });
    }
    runs
}

/// ¿El nombre de una entrada raíz tiene forma de archivo de firma SafeDisc?
fn is_safedisc_signature_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    if upper == "00000001.TMP" || upper == "00000002.TMP" {
        return true;
    }
    if upper == "E.DLL" || upper == "DRVMGT.DLL" || upper == "SECDRV.SYS" {
        return true;
    }
    // Patrón 00000809.16 / 00000809.256 (identificador de idioma + variante).
    if upper.len() >= 10 && upper.as_bytes()[..8].iter().all(|b| b.is_ascii_digit()) {
        if let Some((_, ext)) = upper.split_once('.') {
            if ext == "16" || ext == "256" {
                return true;
            }
        }
    }
    false
}

struct RingCandidate {
    /// Banda continua limpia de extensión suficiente: es la evidencia más
    /// fuerte posible con solo el mapa de lectura, pero sigue siendo una
    /// clasificación probable (la geometría no demuestra la causa).
    strong: bool,
    probable: bool,
    evidence: Vec<String>,
}

fn assess_ring(hard_runs: &[SectorRun], coverage: &CoverageStats) -> RingCandidate {
    let mut evidence = Vec::new();
    if hard_runs.is_empty() {
        return RingCandidate {
            strong: false,
            probable: false,
            evidence,
        };
    }
    // La banda candidata es el intervalo continuo más largo. Los intervalos son
    // disjuntos, así que su proporción sobre el total de ilegibles es directa.
    let band = *hard_runs
        .iter()
        .max_by_key(|r| r.len)
        .expect("hay al menos un intervalo");
    let total_hard = u64::from(coverage.unreadable);
    let in_band = u64::from(band.len);
    let share = if total_hard > 0 {
        in_band as f64 / total_hard as f64
    } else {
        0.0
    };
    let longest_other = hard_runs
        .iter()
        .filter(|r| !band.contains(r.start))
        .map(|r| r.len)
        .max()
        .unwrap_or(0);
    let other_runs = hard_runs.len().saturating_sub(1);

    let single_band = share >= 0.95 && longest_other <= 16;
    let clean_edc = coverage.not_verifiable == 0;

    evidence.push(format!(
        "Banda continua de {} sectores ilegibles (LSN {}–{}, MSF {})",
        format_thousands(u64::from(band.len)),
        format_thousands(u64::from(band.start)),
        format_thousands(u64::from(band.end())),
        super::sector::format_msf(band.start)
    ));
    evidence.push(format!(
        "El {} de los sectores ilegibles cae dentro de la banda; {} intervalo(s) fuera de ella (el mayor, {} sectores)",
        format_percent_es(share * 100.0, 1),
        other_runs,
        longest_other
    ));
    evidence.push(if clean_edc {
        "Ningún sector leído presenta EDC inválido".to_string()
    } else {
        format!(
            "{} sector(es) leídos con EDC inválido fuera del patrón",
            format_thousands(u64::from(coverage.not_verifiable))
        )
    });

    let strong = single_band
        && clean_edc
        && band.len >= RING_IDENTIFIED_MIN
        && coverage.unreadable >= band.len;
    let probable = !strong && band.len >= RING_PROBABLE_MIN && (single_band || share >= 0.80);

    RingCandidate {
        strong,
        probable,
        evidence,
    }
}

struct SafeDiscCandidate {
    /// Patrón disperso junto con firmas de archivo o huella en el PVD: la
    /// evidencia más fuerte disponible, sin llegar a una identificación
    /// definitiva de la protección.
    strong: bool,
    probable: bool,
    evidence: Vec<String>,
}

fn assess_safedisc(
    hard_runs: &[SectorRun],
    coverage: &CoverageStats,
    iso: Option<&IsoSummary>,
    total_sectors: u32,
) -> SafeDiscCandidate {
    let mut evidence = Vec::new();
    let window = SAFEDISC_WINDOW_SECTORS.min(total_sectors.max(1));
    let in_window: Vec<&SectorRun> = hard_runs.iter().filter(|r| r.start < window).collect();
    let errors_in_window: u32 = in_window.iter().map(|r| r.len).sum();
    let errors_outside: u32 = coverage.unreadable.saturating_sub(errors_in_window);
    let max_run = in_window.iter().map(|r| r.len).max().unwrap_or(0);

    // Dispersión: número de bloques de 1.000 sectores de la ventana con algún error.
    let buckets = (window / 1000).max(1) as usize;
    let mut bucket_hits = vec![false; buckets];
    for run in &in_window {
        for lsn in run.start..(run.start + run.len) {
            let b = (lsn / 1000) as usize;
            if b < buckets {
                bucket_hits[b] = true;
            }
        }
    }
    let buckets_with_errors = bucket_hits.iter().filter(|h| **h).count();
    let density = f64::from(errors_in_window) / f64::from(window);

    let spread_pattern = errors_in_window >= SAFEDISC_MIN_ERRORS
        && max_run <= SAFEDISC_MAX_RUN
        && errors_outside == 0
        && in_window.len() >= 10
        && buckets_with_errors * 2 >= buckets
        && (SAFEDISC_MIN_DENSITY..=SAFEDISC_MAX_DENSITY).contains(&density);

    let signatures: Vec<String> = iso
        .map(|i| {
            i.root_entries
                .iter()
                .filter(|n| is_safedisc_signature_name(n))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let pvd_extra = iso.map(|i| i.pvd_extra_nonzero).unwrap_or(false);

    if spread_pattern {
        evidence.push(format!(
            "{} sectores ilegibles dispersos en los primeros {} sectores (densidad {})",
            format_thousands(u64::from(errors_in_window)),
            format_thousands(u64::from(window)),
            format_percent_es(density * 100.0, 1)
        ));
        evidence.push(format!(
            "{} intervalos, el mayor de {} sector(es); {} presentes en {} de {} bloques de 1.000 sectores",
            format_thousands(in_window.len() as u64),
            max_run,
            if errors_outside == 0 {
                "sin errores fuera de la ventana".to_string()
            } else {
                format!("{} errores fuera de la ventana", format_thousands(u64::from(errors_outside)))
            },
            buckets_with_errors,
            buckets
        ));
    }
    if !signatures.is_empty() {
        evidence.push(format!(
            "Archivos de firma en la raíz del volumen: {}",
            signatures.join(", ")
        ));
    }
    if pvd_extra {
        evidence.push(
            "El PVD contiene datos distintos de cero en zonas reservadas (huella habitual de SafeDisc)"
                .to_string(),
        );
    }

    let strong = spread_pattern && (!signatures.is_empty() || pvd_extra);
    let probable =
        !strong && (spread_pattern || (!signatures.is_empty() && coverage.unreadable == 0));

    SafeDiscCandidate {
        strong,
        probable,
        evidence,
    }
}

/// Analiza el mapa de lectura y la información ISO para clasificar el disco.
///
/// `states` debe tener una entrada por sector físico (o lógico en DVD).
pub fn assess(
    states: &[SectorState],
    iso: Option<&IsoSummary>,
    total_sectors: u32,
) -> ProfileAssessment {
    let coverage = CoverageStats::from_states(states);
    let hard_runs = runs_of(states, |s| s.is_unreadable());
    let notver_runs = runs_of(states, |s| s == SectorState::NotVerifiable);

    let ring = assess_ring(&hard_runs, &coverage);
    let safedisc = assess_safedisc(&hard_runs, &coverage, iso, total_sectors);

    let mut evidence = Vec::new();
    let mut anomalies = Vec::new();

    // Sin ningún sector examinado no hay evidencia para clasificar el disco.
    if coverage.unexamined == coverage.total {
        evidence.push(
            "No se examinó ningún sector: no hay evidencia para clasificar el disco".to_string(),
        );
        return ProfileAssessment {
            profile: ProfileKind::Generico,
            confidence: Confidence::Desconocida,
            evidence,
            unreadable_runs: hard_runs,
            not_verifiable_runs: notver_runs,
            anomalies,
        };
    }

    // Ninguna clasificación de protección se presenta como identificación
    // definitiva: se basa en evidencia geométrica y de nombres de archivo, no
    // en una comprobación del mecanismo. Solo el perfil convencional (ausencia
    // de anomalías) puede ser «identificada».
    let (profile, confidence) = if safedisc.strong {
        evidence.extend(safedisc.evidence.iter().cloned());
        anomalies.push(
            "Dispersión uniforme de sectores aislados al principio del disco junto con archivos de firma o huella en el PVD: compatible con protección SafeDisc (clasificación probable; no se ha verificado el mecanismo)"
                .to_string(),
        );
        (ProfileKind::SafeDisc, Confidence::Probable)
    } else if ring.strong {
        evidence.extend(ring.evidence.iter().cloned());
        anomalies.push(
            "Banda continua de bordes nítidos sin errores fuera de ella: compatible con un anillo de fabricación (FX Rings), no con un defecto accidental (clasificación probable; la geometría no demuestra la causa)"
                .to_string(),
        );
        (ProfileKind::AnilloFx, Confidence::Probable)
    } else if safedisc.probable {
        evidence.extend(safedisc.evidence.iter().cloned());
        anomalies.push(
            "Patrón disperso compatible con SafeDisc, sin firmas de archivo que lo confirmen"
                .to_string(),
        );
        (ProfileKind::SafeDisc, Confidence::Probable)
    } else if ring.probable {
        evidence.extend(ring.evidence.iter().cloned());
        anomalies.push(
            "Banda continua compatible con un anillo FX, aunque de extensión o limpieza atípicas"
                .to_string(),
        );
        (ProfileKind::AnilloFx, Confidence::Probable)
    } else if coverage.unreadable == 0 && coverage.not_verifiable == 0 {
        evidence.push(format!(
            "{} sectores leídos sin errores de lectura ni EDC inválidos",
            format_thousands(u64::from(coverage.recovered))
        ));
        (ProfileKind::Convencional, Confidence::Identificada)
    } else {
        evidence.push(format!(
            "{} sectores ilegibles en {} intervalo(s) y {} no verificables en {} intervalo(s)",
            format_thousands(u64::from(coverage.unreadable)),
            hard_runs.len(),
            format_thousands(u64::from(coverage.not_verifiable)),
            notver_runs.len()
        ));
        if !hard_runs.is_empty() {
            evidence.push(format!(
                "Intervalo ilegible más largo: LSN {}–{} ({} sectores)",
                format_thousands(u64::from(hard_runs[0].start)),
                format_thousands(u64::from(hard_runs[0].end())),
                format_thousands(u64::from(hard_runs[0].len))
            ));
        }
        anomalies.push(
            "Sin patrón atribuible a una familia conocida: los errores se documentan sin suponer su causa (puede tratarse de deterioro accidental, suciedad o una variante no identificada)"
                .to_string(),
        );
        (ProfileKind::Generico, Confidence::Desconocida)
    };

    // Un trabajo incompleto no puede sostener el mismo grado de confianza que uno completo.
    let confidence = if coverage.unexamined > 0
        && profile == ProfileKind::Convencional
        && confidence == Confidence::Identificada
    {
        Confidence::Probable
    } else {
        confidence
    };
    if coverage.unexamined > 0 {
        let examined = coverage.recovered + coverage.unreadable + coverage.not_verifiable;
        evidence.push(format!(
            "Clasificación basada en {} de {} sectores examinados (trabajo incompleto)",
            format_thousands(u64::from(examined)),
            format_thousands(u64::from(coverage.total))
        ));
    }

    ProfileAssessment {
        profile,
        confidence,
        evidence,
        unreadable_runs: hard_runs,
        not_verifiable_runs: notver_runs,
        anomalies,
    }
}

/// Clasificación de anomalías para un mapa dado (para informes y pruebas).
pub fn classify_anomalies(assessment: &ProfileAssessment, coverage: &CoverageStats) -> String {
    if coverage.unreadable == 0 && coverage.not_verifiable == 0 {
        "Ninguna: el disco no presenta anomalías de lectura".to_string()
    } else {
        assess_anomaly_kind(assessment)
    }
}

fn assess_anomaly_kind(assessment: &ProfileAssessment) -> String {
    match assessment.profile {
        ProfileKind::AnilloFx => {
            "Probablemente de fabricación (protección física tipo anillo FX)".to_string()
        }
        ProfileKind::SafeDisc => "Probablemente deliberada (protección SafeDisc)".to_string(),
        ProfileKind::Convencional => "Ninguna".to_string(),
        ProfileKind::Generico => {
            "Indeterminada (posible deterioro accidental o anomalía no clasificada)".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states_with_unreadable(total: usize, lsn: &[u32]) -> Vec<SectorState> {
        let mut v = vec![SectorState::Recovered; total];
        for &s in lsn {
            v[s as usize] = SectorState::Unreadable;
        }
        v
    }

    #[test]
    fn runs_contiguos() {
        let runs = runs_of(
            &[
                SectorState::Recovered,
                SectorState::Unreadable,
                SectorState::Unreadable,
                SectorState::Recovered,
                SectorState::Unreadable,
            ],
            |s| s == SectorState::Unreadable,
        );
        assert_eq!(
            runs,
            vec![
                SectorRun { start: 1, len: 2 },
                SectorRun { start: 4, len: 1 }
            ]
        );
    }

    #[test]
    fn disco_limpio_es_convencional() {
        let states = vec![SectorState::Recovered; 500];
        let a = assess(&states, None, 500);
        assert_eq!(a.profile, ProfileKind::Convencional);
        assert_eq!(a.confidence, Confidence::Identificada);
        assert!(a.unreadable_runs.is_empty());
    }

    #[test]
    fn banda_continua_es_anillo() {
        let lsns: Vec<u32> = (2000..4100).collect();
        let states = states_with_unreadable(10_000, &lsns);
        let a = assess(&states, None, 10_000);
        assert_eq!(a.profile, ProfileKind::AnilloFx);
        // La geometría de la banda permite clasificarlo como compatible, pero
        // no identifica la protección de forma definitiva.
        assert_eq!(a.confidence, Confidence::Probable);
        assert_eq!(
            a.unreadable_runs,
            vec![SectorRun {
                start: 2000,
                len: 2100
            }]
        );
    }

    #[test]
    fn sectors_en_bloque_cuentan_como_ilegibles() {
        let mut states = vec![SectorState::Recovered; 10_000];
        for s in 2000..4100u32 {
            states[s as usize] = SectorState::UnreadableBlock;
        }
        let cov = CoverageStats::from_states(&states);
        assert_eq!(cov.unreadable, 2100);
        assert_eq!(cov.unreadable_in_block, 2100);
        assert_eq!(cov.unreadable_confirmed(), 0);
        let a = assess(&states, None, 10_000);
        assert_eq!(a.profile, ProfileKind::AnilloFx);
        assert_eq!(a.confidence, Confidence::Probable);
        assert_eq!(a.unreadable_runs.len(), 1);
        assert_eq!(a.unreadable_runs[0].len, 2100);
    }

    fn safedisc_states(total: usize) -> Vec<SectorState> {
        // 400 sectores sueltos repartidos por los primeros 8.000.
        let mut lsns = Vec::new();
        let mut lsn = 120u32;
        while lsn < 7_900 && lsns.len() < 400 {
            lsns.push(lsn);
            lsn += if lsns.len() % 5 == 0 { 21 } else { 18 };
        }
        states_with_unreadable(total, &lsns)
    }

    #[test]
    fn dispersion_con_firmas_es_safedisc_probable() {
        let states = safedisc_states(50_000);
        let iso = IsoSummary {
            pvd_ok: true,
            volume_id: Some("JUEGO".into()),
            root_entries: vec![
                "00000001.TMP".into(),
                "00000002.TMP".into(),
                "00000809.16".into(),
                "LEEME.TXT".into(),
            ],
            ..Default::default()
        };
        let a = assess(&states, Some(&iso), 50_000);
        assert_eq!(a.profile, ProfileKind::SafeDisc);
        // Patrón más firmas: evidencia fuerte, pero clasificación probable.
        assert_eq!(a.confidence, Confidence::Probable);
        assert!(a.evidence.iter().any(|e| e.contains("00000001.TMP")));
    }

    #[test]
    fn dispersion_sin_firmas_es_probable() {
        let states = safedisc_states(50_000);
        let a = assess(&states, None, 50_000);
        assert_eq!(a.profile, ProfileKind::SafeDisc);
        assert_eq!(a.confidence, Confidence::Probable);
    }

    #[test]
    fn errores_agrupados_raros_son_generico() {
        let lsns: Vec<u32> = (3000..3040).chain(9000..9015).collect();
        let states = states_with_unreadable(20_000, &lsns);
        let a = assess(&states, None, 20_000);
        assert_eq!(a.profile, ProfileKind::Generico);
        assert_eq!(a.confidence, Confidence::Desconocida);
    }

    #[test]
    fn firma_sin_errores_es_probable() {
        let states = vec![SectorState::Recovered; 20_000];
        let iso = IsoSummary {
            pvd_ok: true,
            root_entries: vec!["00000001.TMP".into()],
            ..Default::default()
        };
        let a = assess(&states, Some(&iso), 20_000);
        assert_eq!(a.profile, ProfileKind::SafeDisc);
        assert_eq!(a.confidence, Confidence::Probable);
    }

    #[test]
    fn nada_examinado_no_se_clasifica() {
        let states = vec![SectorState::Unexamined; 500];
        let a = assess(&states, None, 500);
        assert_eq!(a.profile, ProfileKind::Generico);
        assert_eq!(a.confidence, Confidence::Desconocida);
        assert!(a.evidence[0].contains("No se examinó ningún sector"));
    }

    #[test]
    fn trabajo_incompleto_baja_la_confianza() {
        let mut states = vec![SectorState::Recovered; 300];
        states.extend(vec![SectorState::Unexamined; 200]);
        let a = assess(&states, None, 500);
        assert_eq!(a.profile, ProfileKind::Convencional);
        assert_eq!(a.confidence, Confidence::Probable);
        assert!(a.evidence.iter().any(|e| e.contains("300 de 500")));
    }

    #[test]
    fn detector_de_nombres_de_firma() {
        assert!(is_safedisc_signature_name("00000001.TMP"));
        assert!(is_safedisc_signature_name("00000809.256"));
        assert!(is_safedisc_signature_name("E.dll"));
        assert!(is_safedisc_signature_name("drvmgt.dll"));
        assert!(!is_safedisc_signature_name("LEEME.TXT"));
        assert!(!is_safedisc_signature_name("00000001.TXT"));
    }
}

//! Textos de la interfaz en español de España (idioma principal) e inglés
//! (idioma secundario). La estructura es una tabla de cadenas por idioma:
//! añadir un idioma consiste en crear otra constante `Strings`.
//!
//! El informe de preservación y los metadatos se generan siempre en español;
//! el inglés cubre la interfaz gráfica y la línea de órdenes.

/// Idiomas disponibles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

impl Lang {
    pub fn code(&self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
        }
    }
    pub fn from_code(code: &str) -> Lang {
        match code.to_ascii_lowercase().as_str() {
            "en" => Lang::En,
            _ => Lang::Es,
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            Lang::Es => "ES",
            Lang::En => "EN",
        }
    }
    pub fn other(&self) -> Lang {
        match self {
            Lang::Es => Lang::En,
            Lang::En => Lang::Es,
        }
    }
}

/// Cadenas de la interfaz para un idioma.
pub struct Strings {
    pub subtitle: &'static str,
    pub section_drive: &'static str,
    pub refresh: &'static str,
    pub no_drives: &'static str,
    pub no_drives_hint: &'static str,
    pub drive_device: &'static str,
    pub drive_model: &'static str,
    pub drive_state: &'static str,
    pub state_ready: &'static str,
    pub state_nodisc: &'static str,
    pub state_tray: &'static str,
    pub state_notready: &'static str,
    pub state_unknown_media: &'static str,
    pub state_noperm: &'static str,
    pub state_unavailable: &'static str,
    pub simulated: &'static str,
    pub section_media: &'static str,
    pub no_media_title: &'static str,
    pub no_media_body: &'static str,
    pub probing: &'static str,
    pub probe_failed: &'static str,
    pub label: &'static str,
    pub no_label: &'static str,
    pub media_type: &'static str,
    pub capacity: &'static str,
    pub sectors: &'static str,
    pub tracks: &'static str,
    pub sessions: &'static str,
    pub track_one: &'static str,
    pub track_many: &'static str,
    pub session_one: &'static str,
    pub session_many: &'static str,
    pub filesystem: &'static str,
    pub sector_format: &'static str,
    pub sector_mode1: &'static str,
    pub not_supported: &'static str,
    pub partial_support: &'static str,
    pub section_destination: &'static str,
    pub choose_folder: &'static str,
    pub destination_placeholder: &'static str,
    pub dest_empty: &'static str,
    pub dest_not_dir: &'static str,
    pub dest_invalid: &'static str,
    pub dest_no_space: &'static str,
    pub needed_space: &'static str,
    pub available_space: &'static str,
    pub output_folder: &'static str,
    pub no_overwrite_note: &'static str,
    pub start: &'static str,
    pub cancel: &'static str,
    pub cancel_requested: &'static str,
    pub phase_preparing: &'static str,
    pub phase_reading: &'static str,
    pub phase_derived: &'static str,
    pub phase_verifying: &'static str,
    pub phase_report: &'static str,
    pub phase_finished: &'static str,
    pub speed: &'static str,
    pub remaining: &'static str,
    pub elapsed: &'static str,
    pub result_title: &'static str,
    pub status_completed: &'static str,
    pub status_partial: &'static str,
    pub status_cancelled: &'static str,
    pub status_failed: &'static str,
    pub status_unsupported: &'static str,
    pub open_folder: &'static str,
    pub open_report: &'static str,
    pub preserved_in: &'static str,
    pub recovered: &'static str,
    pub unreadable: &'static str,
    pub unreadable_checked: &'static str,
    pub unreadable_blocks: &'static str,
    pub partial_note: &'static str,
    pub theme_switch_light: &'static str,
    pub theme_switch_dark: &'static str,
    pub theme_tip_light: &'static str,
    pub theme_tip_dark: &'static str,
    pub not_verifiable: &'static str,
    pub unexamined: &'static str,
    pub profile: &'static str,
    pub confidence: &'static str,
    pub duration: &'static str,
    pub details: &'static str,
    pub profile_convencional: &'static str,
    pub profile_fx: &'static str,
    pub profile_safedisc: &'static str,
    pub profile_generic: &'static str,
    pub conf_identified: &'static str,
    pub conf_probable: &'static str,
    pub conf_unknown: &'static str,
    pub evidence: &'static str,
    pub anomalies: &'static str,
    pub log: &'static str,
    pub log_empty: &'static str,
    pub scan: &'static str,
    pub simulated_badge: &'static str,
}

pub const ES: Strings = Strings {
    subtitle: "Preservación digital de soportes ópticos",
    section_drive: "Unidad óptica",
    refresh: "Actualizar",
    no_drives: "No se detectan unidades ópticas",
    no_drives_hint: "Conecte un lector de CD/DVD interno o USB y pulse «Actualizar».",
    drive_device: "Dispositivo",
    drive_model: "Modelo",
    drive_state: "Estado",
    state_ready: "Lista",
    state_nodisc: "Sin disco",
    state_tray: "Bandeja abierta",
    state_notready: "No preparada",
    state_unknown_media: "Medio desconocido",
    state_noperm: "Sin permisos",
    state_unavailable: "No disponible",
    simulated: "Simulada",
    section_media: "Disco detectado",
    no_media_title: "Sin soporte",
    no_media_body: "Inserte un CD-ROM o DVD-ROM de datos en la unidad seleccionada.",
    probing: "Analizando el medio…",
    probe_failed: "No se pudo analizar el medio",
    label: "Etiqueta",
    no_label: "Sin etiqueta",
    media_type: "Tipo",
    capacity: "Capacidad",
    sectors: "Sectores",
    tracks: "Pistas",
    sessions: "Sesiones",
    track_one: "pista",
    track_many: "pistas",
    session_one: "sesión",
    session_many: "sesiones",
    filesystem: "Sistema de archivos",
    sector_format: "Sectores",
    sector_mode1: "Mode 1 · 2352 B",
    not_supported: "Formato no soportado",
    partial_support: "Soporte parcial",
    section_destination: "Carpeta de destino",
    choose_folder: "Elegir carpeta…",
    destination_placeholder: "/ruta/donde guardar la preservación",
    dest_empty: "Elija la carpeta donde se creará la preservación.",
    dest_not_dir: "La carpeta de destino no existe o no es un directorio.",
    dest_invalid: "La carpeta de destino no es válida.",
    dest_no_space: "Espacio insuficiente en el destino.",
    needed_space: "Necesario",
    available_space: "Disponible",
    output_folder: "Carpeta que se creará",
    no_overwrite_note: "Se creará una carpeta nueva sin sobrescribir nada.",
    start: "Iniciar digitalización",
    cancel: "Cancelar",
    cancel_requested: "Cancelando…",
    phase_preparing: "Preparando el trabajo…",
    phase_reading: "Leyendo el disco…",
    phase_derived: "Generando descriptores y mapa de sectores…",
    phase_verifying: "Verificando los archivos generados…",
    phase_report: "Redactando el informe…",
    phase_finished: "Trabajo finalizado",
    speed: "Velocidad",
    remaining: "Restante",
    elapsed: "Transcurrido",
    result_title: "Resultado",
    status_completed: "Preservación completada",
    status_partial: "Preservación parcial con errores documentados",
    status_cancelled: "Operación cancelada",
    status_failed: "Error de preservación",
    status_unsupported: "Formato no soportado",
    open_folder: "Abrir carpeta",
    open_report: "Abrir informe",
    preserved_in: "Carpeta generada",
    recovered: "Recuperados",
    unreadable: "Ilegibles",
    unreadable_checked: "· Comprobados individualmente",
    unreadable_blocks: "· Marcados por bloques",
    partial_note:
        "Los sectores sin datos se rellenan con ceros sintéticos; su contenido no se ha recuperado.",
    theme_switch_light: "Claro",
    theme_switch_dark: "Oscuro",
    theme_tip_light: "Modo claro",
    theme_tip_dark: "Modo oscuro",
    not_verifiable: "No verificables",
    unexamined: "No examinados",
    profile: "Perfil",
    confidence: "Confianza",
    duration: "Duración",
    details: "Detalles técnicos y registro",
    profile_convencional: "Disco convencional",
    profile_fx: "Disco FX con anillo físico",
    profile_safedisc: "Disco con patrón SafeDisc",
    profile_generic: "Perfil genérico",
    conf_identified: "identificada",
    conf_probable: "probable",
    conf_unknown: "desconocida",
    evidence: "Evidencias",
    anomalies: "Clasificación de anomalías",
    log: "Registro",
    log_empty: "Sin mensajes todavía.",
    scan: "Detectando unidades…",
    simulated_badge: "Unidad simulada (imagen de prueba)",
};

pub const EN: Strings = Strings {
    subtitle: "Digital preservation of optical media",
    section_drive: "Optical drive",
    refresh: "Refresh",
    no_drives: "No optical drives detected",
    no_drives_hint: "Connect an internal or USB CD/DVD drive and press “Refresh”.",
    drive_device: "Device",
    drive_model: "Model",
    drive_state: "Status",
    state_ready: "Ready",
    state_nodisc: "No disc",
    state_tray: "Tray open",
    state_notready: "Not ready",
    state_unknown_media: "Media unknown",
    state_noperm: "No permission",
    state_unavailable: "Unavailable",
    simulated: "Simulated",
    section_media: "Detected disc",
    no_media_title: "No disc",
    no_media_body: "Insert a data CD-ROM or DVD-ROM into the selected drive.",
    probing: "Analysing media…",
    probe_failed: "Could not analyse the media",
    label: "Label",
    no_label: "Unlabelled",
    media_type: "Type",
    capacity: "Capacity",
    sectors: "Sectors",
    tracks: "Tracks",
    sessions: "Sessions",
    track_one: "track",
    track_many: "tracks",
    session_one: "session",
    session_many: "sessions",
    filesystem: "File system",
    sector_format: "Sectors",
    sector_mode1: "Mode 1 · 2352 B",
    not_supported: "Unsupported format",
    partial_support: "Partial support",
    section_destination: "Destination folder",
    choose_folder: "Choose folder…",
    destination_placeholder: "/path/where/to/save/the/preservation",
    dest_empty: "Choose the folder where the preservation will be created.",
    dest_not_dir: "The destination folder does not exist or is not a directory.",
    dest_invalid: "The destination folder is not valid.",
    dest_no_space: "Not enough free space in the destination.",
    needed_space: "Needed",
    available_space: "Available",
    output_folder: "Folder to be created",
    no_overwrite_note: "A new folder is created; nothing is ever overwritten.",
    start: "Start digitisation",
    cancel: "Cancel",
    cancel_requested: "Cancelling…",
    phase_preparing: "Preparing the job…",
    phase_reading: "Reading the disc…",
    phase_derived: "Writing descriptors and sector map…",
    phase_verifying: "Verifying the generated files…",
    phase_report: "Writing the report…",
    phase_finished: "Job finished",
    speed: "Speed",
    remaining: "Remaining",
    elapsed: "Elapsed",
    result_title: "Result",
    status_completed: "Preservation completed",
    status_partial: "Partial preservation with documented errors",
    status_cancelled: "Operation cancelled",
    status_failed: "Preservation error",
    status_unsupported: "Unsupported format",
    open_folder: "Open folder",
    open_report: "Open report",
    preserved_in: "Generated folder",
    recovered: "Recovered",
    unreadable: "Unreadable",
    unreadable_checked: "· Checked individually",
    unreadable_blocks: "· Marked in blocks",
    partial_note: "Sectors without data are zero-filled; their content was not recovered.",
    theme_switch_light: "Light",
    theme_switch_dark: "Dark",
    theme_tip_light: "Light mode",
    theme_tip_dark: "Dark mode",
    not_verifiable: "Not verifiable",
    unexamined: "Unexamined",
    profile: "Profile",
    confidence: "Confidence",
    duration: "Duration",
    details: "Technical details and log",
    profile_convencional: "Standard disc",
    profile_fx: "FX disc with physical ring",
    profile_safedisc: "SafeDisc-pattern disc",
    profile_generic: "Generic profile",
    conf_identified: "identified",
    conf_probable: "probable",
    conf_unknown: "unknown",
    evidence: "Evidence",
    anomalies: "Anomaly classification",
    log: "Log",
    log_empty: "No messages yet.",
    scan: "Detecting drives…",
    simulated_badge: "Simulated drive (test image)",
};

/// Devuelve la tabla de textos del idioma indicado.
pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::Es => &ES,
        Lang::En => &EN,
    }
}

/// «Sector 12.345 de 343.028».
pub fn sector_progress(done: u32, total: u32, es: bool) -> String {
    let fmt = |v: u32| {
        if es {
            crate::output::format_thousands(u64::from(v))
        } else {
            v.to_string()
        }
    };
    if es {
        format!("Sector {} de {}", fmt(done), fmt(total))
    } else {
        format!("Sector {} of {}", fmt(done), fmt(total))
    }
}

/// Petición de confirmación de cancelación.
pub fn verification_detail(s: &Strings, detail: &str) -> String {
    format!("{}: {detail}", s.phase_verifying)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todos_los_idiomas_tienen_textos() {
        for lang in [Lang::Es, Lang::En] {
            let s = strings(lang);
            assert!(!s.start.is_empty());
            assert!(!s.subtitle.is_empty());
            assert!(!s.status_completed.is_empty());
        }
    }

    #[test]
    fn codigos_de_idioma() {
        assert_eq!(Lang::from_code("es"), Lang::Es);
        assert_eq!(Lang::from_code("EN"), Lang::En);
        assert_eq!(Lang::from_code("otro"), Lang::Es);
        assert_eq!(Lang::Es.other(), Lang::En);
    }
}

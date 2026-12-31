//! Interfaz de línea de órdenes de Discarium (herramienta de apoyo y pruebas).
//!
//! Uso:
//!   discarium-cli list
//!   discarium-cli probe  (--device /dev/sr0 | --simulate-image IMAGEN [--simulate-errors LSNES])
//!   discarium-cli image  --out CARPETA (--device /dev/sr0 | --simulate-image IMAGEN ...)
//!   discarium-cli verify CARPETA
//!
//! Códigos de salida de `image`: 0 completada, 2 parcial con errores, 3 cancelada,
//! 4 error de preservación, 5 formato no soportado, 1 error de uso o de E/S.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use discarium::backend::{Backend, SectorSource};
use discarium::core::model::{DriveInfo, DriveState, JobStatus, ProgressEvent, ReadPolicy};
use discarium::engine::run_job;
use discarium::output::{format_bytes, format_thousands, status_text_es};
use discarium::verify::verify_preservation_dir;

struct Args {
    command: String,
    device: Option<String>,
    simulate_image: Option<PathBuf>,
    simulate_errors: Option<String>,
    out: Option<PathBuf>,
    chunk: Option<u16>,
    retries: Option<u8>,
    sector_retries: Option<u8>,
    label: Option<String>,
    sectors: Option<u32>,
    mode2: bool,
    free: Vec<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        command: String::new(),
        device: None,
        simulate_image: None,
        simulate_errors: None,
        out: None,
        chunk: None,
        retries: None,
        sector_retries: None,
        label: None,
        sectors: None,
        mode2: false,
        free: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    if let Some(cmd) = it.next() {
        args.command = cmd;
    }
    while let Some(arg) = it.next() {
        let mut take_value = |name: &str, inline: Option<&str>| -> Result<String, String> {
            match inline {
                Some(v) => Ok(v.to_string()),
                None => it.next().ok_or_else(|| format!("falta el valor de {name}")),
            }
        };
        let (key, inline) = match arg.split_once('=') {
            Some((k, v)) => (k.to_string(), Some(v.to_string())),
            None => (arg.clone(), None),
        };
        match key.as_str() {
            "--device" => args.device = Some(take_value("--device", inline.as_deref())?),
            "--simulate-image" => {
                args.simulate_image = Some(PathBuf::from(take_value(
                    "--simulate-image",
                    inline.as_deref(),
                )?))
            }
            "--simulate-errors" => {
                args.simulate_errors = Some(take_value("--simulate-errors", inline.as_deref())?)
            }
            "--out" => args.out = Some(PathBuf::from(take_value("--out", inline.as_deref())?)),
            "--chunk" => {
                args.chunk = Some(
                    take_value("--chunk", inline.as_deref())?
                        .parse()
                        .map_err(|_| "--chunk debe ser un número".to_string())?,
                )
            }
            "--retries" => {
                args.retries = Some(
                    take_value("--retries", inline.as_deref())?
                        .parse()
                        .map_err(|_| "--retries debe ser un número".to_string())?,
                )
            }
            "--sector-retries" => {
                args.sector_retries = Some(
                    take_value("--sector-retries", inline.as_deref())?
                        .parse()
                        .map_err(|_| "--sector-retries debe ser un número".to_string())?,
                )
            }
            "--label" => args.label = Some(take_value("--label", inline.as_deref())?),
            "--sectors" => {
                args.sectors = Some(
                    take_value("--sectors", inline.as_deref())?
                        .parse()
                        .map_err(|_| "--sectors debe ser un número".to_string())?,
                )
            }
            "--mode2" => args.mode2 = true,
            "-h" | "--help" | "help" => {
                args.command = "help".into();
            }
            other => {
                if other.starts_with("--") {
                    return Err(format!("opción desconocida: {other}"));
                }
                args.free.push(other.to_string());
            }
        }
    }
    Ok(args)
}

fn print_help() {
    println!(
        "Discarium CLI {}\n\n\
         Órdenes:\n  \
         list                                    Enumera unidades ópticas detectadas\n  \
         probe  [opciones de unidad]             Analiza el medio y muestra su información\n  \
         image  --out CARPETA [opciones]         Digitaliza el medio en una carpeta nueva\n  \
         verify CARPETA                          Verifica una carpeta de preservación\n\n\
         Utilidades:\n  \
         fixture --out IMAGEN [--sectors N] [--label ETIQUETA] [--mode2]\n                                          Crea una imagen de CD sintética para pruebas\n\n\
         Opciones de unidad:\n  \
         --device RUTA                           Dispositivo óptico (p. ej. /dev/sr0)\n  \
         --simulate-image IMAGEN                 Usa una imagen local como unidad simulada\n  \
         --simulate-errors LSNES                 LSN ilegibles simulados (p. ej. 12,40-45)\n\n\
         Opciones de lectura (image):\n  \
         --chunk N        Sectores por petición (1–64, por defecto 16)\n  \
         --retries N      Intentos por bloque (por defecto 2)\n  \
         --sector-retries N  Intentos por sector (por defecto 3)\n\n\
         Códigos de salida de image: 0 completada, 2 parcial, 3 cancelada, 4 error, 5 no soportado.",
        discarium::APP_VERSION
    );
}

fn build_backend(args: &Args) -> Backend {
    match &args.simulate_image {
        Some(img) => Backend::with_sysfs_root("/sys")
            .with_simulated_image(img.clone(), args.simulate_errors.clone()),
        None => Backend::with_sysfs_root("/sys"),
    }
}

fn open_source(
    backend: &Backend,
    args: &Args,
) -> Result<(DriveInfo, Box<dyn SectorSource>), String> {
    if let Some(img) = &args.simulate_image {
        let drive = backend
            .list_drives()
            .into_iter()
            .find(|d| d.simulated)
            .ok_or_else(|| "no se pudo preparar la unidad simulada".to_string())?;
        let _ = img;
        let source = backend.open_source(&drive).map_err(|e| e.to_string())?;
        return Ok((drive, source));
    }
    let device = args
        .device
        .clone()
        .ok_or_else(|| "indique --device RUTA o --simulate-image IMAGEN".to_string())?;
    let backend = Backend::with_sysfs_root("/sys");
    let drive = backend
        .list_drives()
        .into_iter()
        .find(|d| d.path == device)
        .unwrap_or(DriveInfo {
            path: device.clone(),
            vendor: String::new(),
            model: String::new(),
            state: DriveState::Ready,
            media_present: true,
            simulated: false,
            detail: None,
        });
    let source = backend.open_source(&drive).map_err(|e| e.to_string())?;
    Ok((drive, source))
}

fn describe_media(source: &dyn SectorSource) -> String {
    let m = source.media();
    let mut out = String::new();
    out.push_str(&format!(
        "  Etiqueta        : {}\n",
        m.label.clone().unwrap_or_else(|| "(sin etiqueta)".into())
    ));
    out.push_str(&format!("  Tipo            : {:?}\n", m.kind));
    out.push_str(&format!(
        "  Sectores        : {} ({} bytes cada uno)\n",
        format_thousands(u64::from(m.total_sectors)),
        m.sector_size
    ));
    out.push_str(&format!(
        "  Capacidad       : {}\n",
        format_bytes(m.user_capacity_bytes())
    ));
    out.push_str(&format!(
        "  Pistas/sesiones : {} / {}\n",
        m.tracks.len(),
        m.sessions
            .map(|s| s.to_string())
            .unwrap_or_else(|| "(desconocido)".into())
    ));
    out.push_str(&format!("  Bloque lógico   : {} bytes\n", m.block_size));
    if let Some(mode) = m.sector_mode {
        out.push_str(&format!("  Modo de sector  : Mode {mode}\n"));
    }
    out.push_str(&format!(
        "  Sistema archivos: {}\n",
        m.filesystem
            .clone()
            .unwrap_or_else(|| "(desconocido)".into())
    ));
    out.push_str(&format!(
        "  Soportado       : {}{}\n",
        if m.supported { "sí" } else { "no" },
        m.unsupported_reason
            .as_ref()
            .map(|r| format!(" — {r}"))
            .unwrap_or_default()
    ));
    for n in &m.notes {
        out.push_str(&format!("  Nota            : {n}\n"));
    }
    out
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(1);
        }
    };
    match args.command.as_str() {
        "help" | "--help" | "-h" | "" => {
            print_help();
            ExitCode::SUCCESS
        }
        "list" => {
            let backend = build_backend(&args);
            let drives = backend.list_drives();
            if drives.is_empty() {
                println!("No se detectan unidades ópticas.");
            }
            for d in drives {
                println!(
                    "{}  model={} vendor={} state={:?} media={} simulated={}",
                    d.path, d.model, d.vendor, d.state, d.media_present, d.simulated
                );
                if let Some(detail) = &d.detail {
                    println!("  detalle: {detail}");
                }
            }
            ExitCode::SUCCESS
        }
        "probe" => {
            let backend = build_backend(&args);
            match open_source(&backend, &args) {
                Ok((drive, source)) => {
                    println!("Unidad: {} {} ({})", drive.vendor, drive.model, drive.path);
                    print!("{}", describe_media(source.as_ref()));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::from(1)
                }
            }
        }
        "image" => {
            let Some(out) = args.out.clone() else {
                eprintln!("error: indique --out CARPETA");
                return ExitCode::from(1);
            };
            let backend = build_backend(&args);
            let (drive, mut source) = match open_source(&backend, &args) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(1);
                }
            };
            let mut policy = ReadPolicy::default();
            if let Some(c) = args.chunk {
                policy.chunk_sectors = c.clamp(1, 64);
            }
            if let Some(r) = args.retries {
                policy.chunk_attempts = r.max(1);
            }
            if let Some(r) = args.sector_retries {
                policy.sector_attempts = r.max(1);
            }
            let cancel = AtomicBool::new(false);
            let mut last_percent = -1i32;
            let result = run_job(
                source.as_mut(),
                &drive,
                &out,
                &policy,
                &cancel,
                &mut |event| match event {
                    ProgressEvent::Log(text) => println!("  · {text}"),
                    ProgressEvent::Phase(phase) => println!("[fase] {phase:?}"),
                    ProgressEvent::Reading {
                        sectors_done,
                        total,
                        speed_bytes_s,
                        ..
                    } => {
                        if total > 0 {
                            let percent = (i64::from(sectors_done) * 100 / i64::from(total)) as i32;
                            if percent != last_percent && percent % 10 == 0 {
                                last_percent = percent;
                                println!(
                                    "  {percent:3} % — {} / {} sectores — {}/s",
                                    format_thousands(u64::from(sectors_done)),
                                    format_thousands(u64::from(total)),
                                    format_bytes(speed_bytes_s.max(0.0) as u64)
                                );
                            }
                        }
                    }
                    ProgressEvent::Verifying { fraction, detail } => {
                        if let Some(f) = fraction {
                            println!("  verificación {:.0} % — {detail}", f * 100.0);
                        }
                    }
                },
            );
            match result {
                Ok(job) => {
                    println!("\nEstado   : {}", status_text_es(job.status));
                    println!("Carpeta  : {}", job.output_dir.display());
                    println!(
                        "Sectores : {} recuperados, {} ilegibles, {} no verificables, {} no examinados",
                        job.coverage.recovered,
                        job.coverage.unreadable,
                        job.coverage.not_verifiable,
                        job.coverage.unexamined
                    );
                    println!(
                        "Perfil   : {:?} ({:?})",
                        job.profile.profile, job.profile.confidence
                    );
                    for f in &job.files {
                        println!("  {}  {}  {}", f.sha256, f.size, f.name);
                    }
                    let code = match job.status {
                        JobStatus::Completed => 0,
                        JobStatus::PartialWithErrors => 2,
                        JobStatus::Cancelled => 3,
                        JobStatus::Failed => 4,
                        JobStatus::Unsupported => 5,
                    };
                    ExitCode::from(code)
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    let code = match e {
                        discarium::engine::JobError::Unsupported(_) => 5,
                        _ => 1,
                    };
                    ExitCode::from(code)
                }
            }
        }
        "fixture" => {
            let Some(out) = args.out.clone() else {
                eprintln!("error: indique --out IMAGEN");
                return ExitCode::from(1);
            };
            let label = args
                .label
                .clone()
                .unwrap_or_else(|| "DISCARIUM_DEMO".into());
            let sectors = args.sectors.unwrap_or(3000).max(64);
            let mut spec = discarium::backend::simulated::SyntheticSpec::simple(&label);
            // Un archivo de relleno que ocupa casi todo el espacio solicitado.
            let payload_sectors = sectors.saturating_sub(200).max(16);
            spec.files.push((
                "DATOS.BIN".to_string(),
                vec![0x5Au8; payload_sectors as usize * 2048],
            ));
            spec.mode2 = args.mode2;
            let raw = discarium::backend::simulated::build_cd_image(&spec);
            // `create_new` (O_CREAT|O_EXCL): nunca sobrescribe una imagen existente.
            let mut file = match OpenOptions::new().write(true).create_new(true).open(&out) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    eprintln!("error: ya existe un archivo en {}", out.display());
                    return ExitCode::from(1);
                }
                Err(e) => {
                    eprintln!("error creando {}: {e}", out.display());
                    return ExitCode::from(1);
                }
            };
            if let Err(e) = file.write_all(&raw) {
                eprintln!("error escribiendo {}: {e}", out.display());
                return ExitCode::from(1);
            }
            let mode = if spec.mode2 { "Mode 2" } else { "Mode 1" };
            println!(
                "Imagen sintética creada: {} ({} sectores {}, etiqueta {})",
                out.display(),
                raw.len() / 2352,
                mode,
                label
            );
            ExitCode::SUCCESS
        }
        "verify" => {
            let Some(dir) = args.free.first().map(PathBuf::from) else {
                eprintln!("error: indique la carpeta a verificar");
                return ExitCode::from(1);
            };
            match verify_preservation_dir(&dir) {
                Ok(report) => {
                    println!("Carpeta: {}", dir.display());
                    println!("Estado declarado: {}", report.metadata.trabajo.estado_texto);
                    for f in &report.files {
                        println!(
                            "  {}  {}  tamaño={} hash={}  {}",
                            if f.size_ok && f.hash_ok { "OK " } else { "MAL" },
                            f.name,
                            f.actual_size,
                            if f.hash_ok { "ok" } else { "NO" },
                            f.sha256
                        );
                    }
                    if report.edc_checked + report.edc_skipped > 0 {
                        println!(
                            "EDC: {} sectores comprobados, {} inválidos, {} sin datos",
                            report.edc_checked, report.edc_invalid, report.edc_skipped
                        );
                    }
                    println!(
                        "Manifiesto SHA256SUMS: {}",
                        if report.manifest_ok {
                            "correcto"
                        } else {
                            "INCORRECTO"
                        }
                    );
                    for n in &report.notes {
                        println!("  aviso: {n}");
                    }
                    if report.all_ok {
                        println!("Verificación correcta.");
                        ExitCode::SUCCESS
                    } else {
                        println!("Verificación con discrepancias.");
                        ExitCode::from(2)
                    }
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::from(1)
                }
            }
        }
        other => {
            eprintln!("orden desconocida: {other}");
            print_help();
            ExitCode::from(1)
        }
    }
}

//! Discarium — preservación digital local de soportes ópticos originales.
//!
//! Esta biblioteca contiene el motor de preservación (lectura en solo lectura,
//! relleno documentado, verificación y expediente) y los componentes de
//! diagnóstico. La aplicación gráfica está en `src/ui/` y usa esta misma
//! biblioteca.
//!
//! - [`core`]: modelo, sectores, EDC, ISO 9660 y perfiles (independiente del SO).
//! - [`backend`]: acceso a unidades ópticas (Linux por `SG_IO`, más fuente simulada).
//! - [`engine`]: motor de preservación.
//! - [`output`]: carpeta de preservación, metadatos, informe y manifiesto.
//! - [`verify`]: verificación posterior a la escritura.
//! - [`i18n`]: textos en español e inglés.

pub mod backend;
pub mod core;
pub mod engine;
pub mod i18n;
pub mod output;
pub mod verify;

pub use core::model::{APP_NAME, APP_VERSION};

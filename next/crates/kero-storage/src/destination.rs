//! Validación del destino: nunca escribir en una ruta protegida (el origen, las carpetas de juego),
//! dentro de ella ni en una carpeta que la contenga.
//!
//! Las carpetas se comparan por su **identidad en disco** ([`crate::fileid`]), no por el texto de
//! la ruta: así se detectan alias por mayúsculas, enlaces simbólicos, *junctions* y nombres cortos,
//! sin suponer si el sistema de archivos distingue mayúsculas.
//!
//! Para un destino que aún no existe se compara su antecesor existente más profundo: la parte que
//! falta se creará dentro de él. Si algo no se puede comprobar, el destino se rechaza.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::fileid::{file_id, FileId};
use crate::StoreError;

/// Comprueba el destino y devuelve su forma resuelta (absoluta, con enlaces resueltos).
///
/// Rechaza el destino si es la misma carpeta que alguna ruta protegida, está dentro de ella o la
/// contiene. Las rutas protegidas que no existen se ignoran (no hay nada que sobrescribir).
/// No crea nada.
pub fn validate_destination(dest: &Path, forbidden: &[PathBuf]) -> Result<PathBuf, StoreError> {
    let forbid = |reason: String| StoreError::ForbiddenDestination {
        path: dest.to_path_buf(),
        reason,
    };
    let unverifiable = |what: &Path, e: io::Error| {
        forbid(format!(
            "no se pudo comprobar que esté separado de las carpetas protegidas \
             ({}: {e}); por seguridad no se escribe",
            what.display()
        ))
    };

    if dest.as_os_str().is_empty() {
        return Err(forbid("la ruta está vacía".into()));
    }
    if dest.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(forbid("no se admiten componentes «..»".into()));
    }
    let absolute = if dest.is_absolute() {
        dest.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| StoreError::io(dest, e))?
            .join(dest)
    };

    // Antecesor existente más profundo y lo que falta por crear.
    let (existing, tail) = split_existing(&absolute).map_err(|(p, e)| unverifiable(&p, e))?;
    let existing = canonical(&existing).map_err(|e| {
        forbid(format!(
            "no se pudo resolver {} ({e}); ¿enlace roto?",
            existing.display()
        ))
    })?;
    match fs::metadata(&existing) {
        Ok(m) if m.is_dir() => {}
        Ok(_) if tail.is_empty() => return Err(forbid("existe y no es una carpeta".into())),
        Ok(_) => {
            return Err(forbid(format!(
                "{} existe y no es una carpeta",
                existing.display()
            )))
        }
        Err(e) => return Err(unverifiable(&existing, e)),
    }
    let mut resolved = existing.clone();
    for name in &tail {
        resolved.push(name);
    }

    // Identidad de la carpeta existente y de cada antecesor.
    let mut chain: Vec<FileId> = Vec::new();
    for a in existing.ancestors() {
        chain.push(file_id(a).map_err(|e| unverifiable(a, e))?);
    }

    for f in forbidden {
        let fid = match file_id(f) {
            Ok(id) => id,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(unverifiable(f, e)),
        };
        // ¿El destino es la carpeta protegida o está dentro de ella?
        if chain.contains(&fid) {
            return Err(forbid(format!(
                "es {} o está dentro de ella (comparado en disco: enlaces y mayúsculas incluidos)",
                f.display()
            )));
        }
        // ¿El destino (si ya existe) contiene la carpeta protegida?
        if tail.is_empty() {
            let fc = canonical(f).map_err(|e| unverifiable(f, e))?;
            for a in fc.ancestors() {
                if file_id(a).map_err(|e| unverifiable(a, e))? == chain[0] {
                    return Err(forbid(format!("contiene {}", f.display())));
                }
            }
        }
    }
    Ok(resolved)
}

/// Separa la parte existente más profunda de la ruta y los nombres que faltan.
/// Solo «no existe» cuenta como que falta; cualquier otro error impide comprobar.
type Split = (PathBuf, Vec<std::ffi::OsString>);

fn split_existing(absolute: &Path) -> Result<Split, (PathBuf, io::Error)> {
    let mut existing = absolute.to_path_buf();
    let mut rest = Vec::new();
    loop {
        match fs::symlink_metadata(&existing) {
            Ok(_) => break,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let Some(name) = existing.file_name().map(|n| n.to_os_string()) else {
                    return Err((existing, e));
                };
                rest.push(name);
                if !existing.pop() {
                    return Err((existing, e));
                }
            }
            Err(e) => return Err((existing, e)),
        }
    }
    rest.reverse();
    Ok((existing, rest))
}

/// `fs::canonicalize` sin el prefijo `\\?\` de Windows, para que las rutas guardadas y
/// mostradas sean las de siempre (`C:\...`, `\\servidor\recurso\...`). En otros sistemas es
/// igual que `fs::canonicalize`.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    let p = fs::canonicalize(path)?;
    if cfg!(windows) {
        let s = p.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return Ok(PathBuf::from(format!(r"\\{rest}")));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            let b = rest.as_bytes();
            if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
                return Ok(PathBuf::from(rest));
            }
        }
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_and_empty() {
        assert!(validate_destination(Path::new(""), &[]).is_err());
        assert!(validate_destination(Path::new("a/../b"), &[]).is_err());
    }

    #[test]
    fn nesting_by_identity() {
        let base = std::env::temp_dir().join(format!("kero-dest-{}", std::process::id()));
        let src = base.join("src");
        fs::create_dir_all(src.join("inner")).unwrap();
        let forbidden = [src.clone()];
        for bad in [
            src.clone(),
            src.join("inner"),
            src.join("nuevo").join("mas"),
            base.clone(),
        ] {
            assert!(
                validate_destination(&bad, &forbidden).is_err(),
                "{}",
                bad.display()
            );
        }
        for ok in [base.join("src2"), base.join("otro").join("next")] {
            assert!(
                validate_destination(&ok, &forbidden).is_ok(),
                "{}",
                ok.display()
            );
        }
        fs::remove_dir_all(&base).unwrap();
    }
}

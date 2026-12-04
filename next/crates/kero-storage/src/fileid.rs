//! Identidad real de un archivo o carpeta en disco, para saber si dos rutas son la misma carpeta
//! aunque se escriban distinto (mayúsculas, enlaces, *junctions*, nombres cortos 8.3…).
//!
//! - Unix: (dispositivo, inodo) de `stat`.
//! - Windows: (número de serie del volumen, índice del archivo) de `GetFileInformationByHandle`.
//!
//! No se compara texto ni se pasa nada a minúsculas: así funciona igual en sistemas de archivos
//! que distinguen mayúsculas y en los que no.
//!
//! Límite conocido: en ReFS el índice de 64 bits puede no ser único (ReFS usa ID de 128 bits).

use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileId {
    volume: u64,
    index: u64,
}

/// Identidad de `path` (siguiendo enlaces). Falla si no existe o no se puede abrir.
pub fn file_id(path: &Path) -> io::Result<FileId> {
    imp::file_id(path)
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    pub fn file_id(path: &Path) -> io::Result<FileId> {
        let m = std::fs::metadata(path)?;
        Ok(FileId {
            volume: m.dev(),
            index: m.ino(),
        })
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    /// Necesario para abrir carpetas.
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;
    const FILE_SHARE_DELETE: u32 = 0x4;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct ByHandleFileInformation {
        dwFileAttributes: u32,
        ftCreationTime: [u32; 2],
        ftLastAccessTime: [u32; 2],
        ftLastWriteTime: [u32; 2],
        dwVolumeSerialNumber: u32,
        nFileSizeHigh: u32,
        nFileSizeLow: u32,
        nNumberOfLinks: u32,
        nFileIndexHigh: u32,
        nFileIndexLow: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(
            file: *mut std::ffi::c_void,
            info: *mut ByHandleFileInformation,
        ) -> i32;
    }

    pub fn file_id(path: &Path) -> io::Result<FileId> {
        // Sin permisos de lectura ni escritura: solo consulta de atributos.
        let file = std::fs::OpenOptions::new()
            .access_mode(0)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        let mut info = std::mem::MaybeUninit::<ByHandleFileInformation>::zeroed();
        // SAFETY: el handle es válido mientras `file` vive y `info` apunta a memoria propia del
        // tamaño correcto (estructura BY_HANDLE_FILE_INFORMATION de la API de Windows).
        let ok =
            unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, info.as_mut_ptr()) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: la llamada tuvo éxito y rellenó la estructura.
        let info = unsafe { info.assume_init() };
        Ok(FileId {
            volume: u64::from(info.dwVolumeSerialNumber),
            index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_dir_same_id_and_different_dirs_differ() {
        let base = std::env::temp_dir().join(format!("kero-fileid-{}", std::process::id()));
        let a = base.join("a");
        let b = base.join("b");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        assert_eq!(file_id(&a).unwrap(), file_id(&a.join(".")).unwrap());
        assert_ne!(file_id(&a).unwrap(), file_id(&b).unwrap());
        assert!(file_id(&base.join("no-existe")).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }
}

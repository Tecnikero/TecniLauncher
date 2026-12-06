//! Sistema y arquitectura, con los nombres que usan los manifiestos de Mojang.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    X86,
    Aarch64,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Platform {
    pub os: Os,
    pub arch: Arch,
}

impl Platform {
    /// El equipo actual. `None` en sistemas que Next no soporta.
    pub fn current() -> Option<Self> {
        let os = if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(target_os = "linux") {
            Os::Linux
        } else {
            return None;
        };
        let arch = if cfg!(target_arch = "x86_64") {
            Arch::X86_64
        } else if cfg!(target_arch = "x86") {
            Arch::X86
        } else if cfg!(target_arch = "aarch64") {
            Arch::Aarch64
        } else {
            Arch::Other
        };
        Some(Self { os, arch })
    }

    /// Nombre en las reglas de los JSON de versión (`os.name`).
    pub fn rule_os(self) -> &'static str {
        match self.os {
            Os::Windows => "windows",
            Os::MacOs => "osx",
            Os::Linux => "linux",
        }
    }

    /// Nombre en las reglas (`os.arch`).
    pub fn rule_arch(self) -> &'static str {
        match self.arch {
            Arch::X86_64 => "x86_64",
            Arch::X86 => "x86",
            Arch::Aarch64 => "arm64",
            Arch::Other => "other",
        }
    }

    /// Clave del sistema en la lista de Java de Mojang. `None` si Mojang no publica Java aquí.
    pub fn runtime_key(self) -> Option<&'static str> {
        Some(match (self.os, self.arch) {
            (Os::Windows, Arch::X86_64) => "windows-x64",
            (Os::Windows, Arch::Aarch64) => "windows-arm64",
            (Os::Windows, Arch::X86) => "windows-x86",
            (Os::MacOs, Arch::X86_64) => "mac-os",
            (Os::MacOs, Arch::Aarch64) => "mac-os-arm64",
            (Os::Linux, Arch::X86_64) => "linux",
            (Os::Linux, Arch::X86) => "linux-i386",
            _ => return None,
        })
    }

    /// Ruta del ejecutable de Java dentro del runtime de Mojang.
    pub fn java_relative_path(self) -> &'static str {
        match self.os {
            // javaw: sin ventana de consola.
            Os::Windows => "bin/javaw.exe",
            Os::MacOs => "jre.bundle/Contents/Home/bin/java",
            Os::Linux => "bin/java",
        }
    }

    pub fn classpath_separator(self) -> &'static str {
        match self.os {
            Os::Windows => ";",
            _ => ":",
        }
    }
}

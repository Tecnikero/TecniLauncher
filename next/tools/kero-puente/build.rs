// Icono de KeroLauncher en el exe: los accesos directos del WPF apuntan a él.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("kero.ico");
        res.set("FileDescription", "KeroLauncher");
        res.set("ProductName", "KeroLauncher");
        if let Err(e) = res.compile() {
            println!("cargo:warning=sin icono: {e}");
        }
    }
}

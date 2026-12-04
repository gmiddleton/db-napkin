// On Windows, gives the .exe its icon and the details Explorer shows.
// Elsewhere there is nothing to do.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=packaging/windows/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/windows/icon.ico");
        res.set("ProductName", "DB Napkin");
        res.set("FileDescription", "DB Napkin");
        // The program still works without its icon, so don't fail the build.
        if let Err(e) = res.compile() {
            println!("cargo:warning=couldn't add the icon to the .exe: {e}");
        }
    }
}

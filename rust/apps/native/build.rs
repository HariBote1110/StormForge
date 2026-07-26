fn main() {
    slint_build::compile("ui/main.slint").expect("failed to compile main.slint");

    #[cfg(windows)]
    {
        // Embed the .exe icon and version info (product name, company, copyright,
        // version) so the binary looks native in Explorer/Task Manager and the
        // installer can surface consistent metadata.
        let version = env!("CARGO_PKG_VERSION");

        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../../build/icon.ico");
        res.set("ProductName", "StormForge Native");
        res.set("FileDescription", "StormForge Native");
        res.set("CompanyName", "HariBote1110");
        res.set("LegalCopyright", "Copyright (c) 2025 HariBote1110");
        res.set("ProductVersion", version);
        res.set("FileVersion", version);

        res.compile().expect("failed to embed Windows resources");
    }
}

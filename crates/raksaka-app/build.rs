fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../../assets/icon.ico");
        res.set("ProductName", "Raksaka Code");
        res.set("FileDescription", "Local-First AI Coding & Defensive Security Agent");
        res.set("FileVersion", "1.0.2");
        res.set("ProductVersion", "1.0.2");
        res.set("OriginalFilename", "raksaka.exe");
        res.set("CompanyName", "Raksaka Code");
        res.set("LegalCopyright", "MIT License");
        res.set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <assemblyIdentity version="1.0.2.0" processorArchitecture="*" name="RaksakaCode.App" type="win32"/>
  <description>Raksaka Code</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>"#,
        );
        if let Err(err) = res.compile() {
            println!("cargo:warning=winres compile failed: {err}");
        }
    }
}

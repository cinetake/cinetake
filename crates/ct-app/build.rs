//! Windows resources of both executables: the application icon
//! (`ct_brand::APP_ICON_ICO`) and the version information (product name,
//! publisher, licence) that signing policies check.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../ct-brand/assets/app-icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("../ct-brand/assets/app-icon.ico")
            .set("ProductName", ct_brand::APP_NAME)
            .set("FileDescription", ct_brand::APP_NAME)
            .set("CompanyName", ct_brand::APP_ORGANIZATION)
            .set("LegalCopyright", ct_brand::LICENSE_SPDX)
            .set("InternalName", ct_brand::APP_ID)
            .set("OriginalFilename", "");
        resource
            .compile()
            .expect("could not compile the Windows resources (icon and version information)");
    }
}

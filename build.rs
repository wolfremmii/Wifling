//! Adds the icon and the version details to the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/icon.ico");
    // Task Manager and the firewall prompt show the description as the name of the program.
    resource.set("FileDescription", "Wifling");
    resource.set("ProductName", "Wifling");
    if let Err(error) = resource.compile() {
        println!("cargo:warning=the program will have no icon: {error}");
    }
}

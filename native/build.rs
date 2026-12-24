fn main() {
    winresource::WindowsResource::new()
        .set_icon("../app/app.ico")
        // Shown by Windows and antivirus when they ask about the app.
        .set("CompanyName", "Samarchy")
        .set("ProductName", "Samarchy")
        .set("FileDescription", "Samarchy theme picker")
        .set(
            "LegalCopyright",
            "MIT License, https://github.com/SameerJain/samarchy",
        )
        .set("OriginalFilename", "Samarchy.exe")
        .compile()
        .unwrap();
}

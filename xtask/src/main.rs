use std::process::Command;
use std::path::Path;

fn main() {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask must live one level below the workspace root");

    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "qemu" {
        // Verificar que el ISO booteable existe
        let iso_path = workspace_root.join("image/microkernelia.iso");
        if !iso_path.exists() {
            eprintln!(
                "ERROR: No se encontró el archivo {}. Ejecuta 'cargo make image-iso' primero.",
                iso_path.display()
            );
            std::process::exit(1);
        }

        // Ejecutar QEMU booteando desde ISO (BIOS)
        let status = Command::new("qemu-system-x86_64")
            .args([
                "-m", "512M",
                "-cdrom",
                iso_path.to_str().expect("ISO path must be valid UTF-8"),
                "-boot",
                "d",
                // Single stdio backend, shared by COM1 and debugcon.
                "-chardev",
                "stdio,id=char0,mux=on,signal=off",
                // COM1
                "-serial",
                "chardev:char0",
                // QEMU debug console (port 0xE9)
                "-device",
                "isa-debugcon,chardev=char0,iobase=0xe9",
                "-display", "none",
                "-no-reboot",
                "-no-shutdown",
            ])
            .status()
            .expect("falló al lanzar QEMU (¿está instalado qemu-system-x86_64?)");
        if !status.success() {
            eprintln!("QEMU falló con código de salida {:?}", status.code());
            std::process::exit(1);
        }
        return;
    }
    let status = Command::new("cargo")
        .args(["build", "--release", "--target", "x86_64-unknown-none"])
        .status()
        .expect("falló el build del kernel");
    if !status.success() {
        eprintln!("Build fallido");
        std::process::exit(1);
    }
    println!("Build kernel OK");
}

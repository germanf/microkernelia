# Guía de arranque bare-metal

Esta guía describe cómo construir la imagen ISO de Limine y probarla con QEMU o un medio USB booteable.

## Estado actual

- Bootloader principal: Limine
- Protocolo de arranque: entry point de Limine
- Probado en este repositorio: arranque BIOS desde QEMU
- BIOS legado: soportado mediante la ISO
- UEFI: planificado, pero aún no garantizado por el build actual

No se debe asumir que la ISO es una imagen EFI completa. La tarea `image-iso` actual genera una imagen Limine BIOS/ISO.

## Requisitos previos

Instala estas herramientas en Linux o WSL:

```sh
rustup toolchain install nightly
rustup default nightly
rustup target add x86_64-unknown-none
cargo install cargo-make
```

Herramientas necesarias:

- Rust nightly y el target `x86_64-unknown-none`
- LLVM/Clang/LLD, especialmente `ld.lld`
- GNU Make y una toolchain C
- `xorriso`
- Código fuente de Limine en `limine/`
- QEMU para validación

En Debian o Ubuntu se pueden instalar con:

```sh
sudo apt update
sudo apt install -y build-essential clang lld xorriso qemu-system-x86
```

Los nombres de los paquetes pueden variar según la distribución.

## Construir la ISO

Desde la raiz del repositorio:

```sh
cargo make link-elf
cargo make image-iso
```

`image-iso` crea:

- `target/kernel.elf`
- `image/microkernelia.iso`
- Contenido temporal en `image/iso_root/`

Para construir y iniciar el kernel en QEMU:

```sh
cargo make qemu
```

La tarea de QEMU arranca la ISO en modo BIOS. La salida serial y la consola debug compartirán la terminal.

## Arrancar desde USB

Escribe la ISO en un dispositivo USB después de identificar su nombre:

```sh
lsblk
sudo umount /dev/sdX1 2>/dev/null || true
sudo dd if=image/microkernelia.iso of=/dev/sdX bs=4M conv=fsync status=progress
sudo eject /dev/sdX
```

Reemplaza `/dev/sdX` por el disco USB real, no por una partición como `/dev/sdX1`. La ISO debe escribirse directamente al disco.

En Windows puedes usar Rufus o balenaEtcher. Verifica el disco de destino antes de escribir.

## Procedimiento en hardware real

1. Inserta el disco USB.
2. Abre el menú de arranque del firmware.
3. Selecciona el dispositivo USB en modo legacy/BIOS CSM si el firmware lo ofrece.
4. Usa la consola serial con una velocidad de `115200`.
5. Confirma las entradas de arranque:
   - `MicrokernelIA`
   - `Limine`

El arranque en firmware exclusivamente UEFI no está confirmado hasta implementar y validar la generación de la imagen UEFI.

## Consola serial

Conecta un adaptador UART/USB-serie al puerto COM seleccionado:

- Dirección COM1: `0x3F8`
- Velocidad: `115200`
- Bits de datos: `8`
- Paridad: ninguna
- Bits de parada: `1`
- Control de flujo: ninguno

Ejemplo de conexion en Linux:

```sh
screen /dev/ttyUSB0 115200
```

Sale de `screen` con `Ctrl-A`, y luego `K`.

## Validación en QEMU

Validacion de la ISO BIOS:

```sh
qemu-system-x86_64 \
  -m 512M \
  -cdrom image/microkernelia.iso \
  -boot d \
  -serial stdio \
  -display none \
  -no-reboot \
  -no-shutdown
```

Con QEMU confirma que:

- Limine muestra la entrada `MicrokernelIA`.
- El kernel muestra su banner o salida serial.
- El flujo serial es legible a `115200`.
- El proceso no hace triple fault ni reinicia inesperadamente.

Para revisar CPU, registros y paginación, consulta [DEBUG.md](../../DEBUG.md).

## Resolución de problemas

- Falta el código o binario de `limine`: la tarea ISO intenta preparar Limine localmente si el directorio fuente está disponible.
- `ld.lld: command not found`: instala LLVM/LLD y verifica que `ld.lld` esté en `PATH`.
- `xorriso: command not found`: instala el paquete `xorriso`.
- El dispositivo USB no aparece: revisa el arranque USB y el soporte legacy/CSM del firmware.
- El kernel no inicia: compara la salida serial con QEMU, verifica la entrada Limine y confirma que existe `target/kernel.elf`.

## Issue relacionada

- [germanf/microkernelia#28 — Documentation for bare-metal boot](https://github.com/germanf/microkernelia/issues/28)

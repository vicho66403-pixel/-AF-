<div align="center">
  <img src="android/app/src/main/res/drawable-nodpi/af_launcher_disc.png" alt="Logotipo (AF) de Air Frecuency" width="128">
  <h1>Air Frecuency</h1>
  <p><strong>Cliente independiente de YouTube Music para Android.</strong></p>
</div>

Air Frecuency permite escuchar música, organizar tu biblioteca y descubrir qué poner después. La aplicación está desarrollada en Rust con egui y se basa en el port para Android de Juan Souza Couto y en el proyecto ytm-rs de grapedjuice. [Port para Android](https://github.com/americanoow/ytm-android) · [ytm-rs](https://github.com/grapedjuice/ytm-rs)

## Qué puedes hacer

- **4U.** Escucha una selección diaria basada en tu actividad. Si te gusta, puedes guardar la edición con una portada que muestra el número del día del año.
- **Slowdown.** Escucha un álbum del día en orden, con un reproductor propio, letras cuando estén disponibles y una marca en cada pista que hayas terminado.
- **Descubrimiento.** Vuelve a lo que escuchaste recientemente, explora álbumes y visita perfiles de artistas. Activa la sección de pódcasts en Ajustes.
- **Reproducción en Android.** Usa el widget de inicio y los controles de reproducción en la pantalla de bloqueo y el panel rápido. Las letras sincronizadas aparecen cuando hay una fuente disponible.
- **Listas de reproducción.** Consulta el BPM estimado y la tonalidad Camelot cuando estén disponibles. Importa listas públicas de Spotify por enlace para buscar las canciones correspondientes en YouTube Music.

## Compilar e instalar

Los APK ARM64 de esta edición requieren Android 11 o posterior. Para compilar el proyecto, necesitas JDK 17, el SDK de Android con API 37, el NDK r28 o posterior, Rust y `cargo-ndk`.

<a name="building-from-source"></a>

Desde la raíz del repositorio, ejecuta estos comandos para preparar las bibliotecas nativas y compilar la variante de Air Frecuency.

```sh
rustup target add aarch64-linux-android
cargo install cargo-ndk
bash android/build.sh arm64-v8a
(cd android && sh ./gradlew --no-daemon assembleWidgetEdition)
```

El APK de la variante se genera en `android/app/build/outputs/apk/widgetEdition/`. Para ver la configuración del SDK, la firma y la instalación, consulta la [guía de compilación para Android](android/README.md#building).

## Servicios y privacidad

Air Frecuency es un proyecto comunitario independiente. YouTube Music proporciona el catálogo y la reproducción. Spotify se usa al importar listas. La disponibilidad de las funciones puede variar según el catálogo, la cuenta y los cambios de esos servicios.

Las funciones de letras y las integraciones opcionales pueden consultar servicios externos. La información sobre esas integraciones se documenta en la [guía de privacidad del proyecto base](PRIVACY.md).

## Créditos

- **ytm-rs.** Proyecto original creado por grapedjuice y desarrollado junto a sus colaboradores. [Proyecto original](https://github.com/grapedjuice/ytm-rs) · [Colaboradores](https://github.com/grapedjuice/ytm-rs/graphs/contributors)
- **Port para Android.** Juan Souza Couto (americanoow) adaptó ytm-rs a celulares y tablets e integró la reproducción y los controles de Android. [Código del port](https://github.com/americanoow/ytm-android)
- **Air Frecuency.** Adaptación para esta edición, funciones propias e identidad (AF). [vicho66403-pixel](https://github.com/vicho66403-pixel)
- **Interfaz y audio.** egui, rodio y Symphonia. [egui](https://github.com/emilk/egui) · [rodio](https://github.com/RustAudio/rodio) · [Symphonia](https://github.com/pdeljanov/Symphonia)
- **Letras, fondos y temas.** Better Lyrics y sus proveedores de letras, entre ellos LRCLIB. El fondo animado deriva de Kawarp y los temas acreditan a sus autores. [Better Lyrics](https://github.com/better-lyrics) · [LRCLIB](https://lrclib.net/)
- **Componentes y recursos.** EJS de yt-dlp, SongRec, Lucide y las tipografías Barlow Condensed, DM Sans, Figtree, Google Sans Flex, Instrument Sans e Inter. [EJS](https://github.com/yt-dlp/ejs) · [SongRec](https://github.com/marin-m/SongRec) · [Lucide](https://lucide.dev/) · [Licencias de tipografías](assets/fonts/)

## Licencia

El código se distribuye bajo la licencia [GPL-3.0](LICENSE) y conserva los avisos de autoría del proyecto original. Los componentes de terceros conservan sus propias licencias. Las marcas, portadas, letras y grabaciones corresponden a sus respectivos titulares..

# ytm-rs on Android

The app is the same Rust code as on the desktop, loaded as a library by a small Java
project: `app/src/main/java` (window and keyboard, playback service, sign-in) and
`../src/android/` (the Rust side of the bridge). What isn't there yet is listed in
[ANDROID_PARITY.md](../ANDROID_PARITY.md).

Needs Android 11 or later; built for Android 17 (API 37).

## Building

You need a JDK 17, the Android SDK with `platforms/android-37.0` and an NDK (r28 or
later), Rust with the target, and cargo-ndk:

```sh
rustup target add aarch64-linux-android
cargo install cargo-ndk
bash android/build.sh
```

The APK is at `android/app/build/outputs/apk/release/app-release.apk`. It is signed with
your debug key unless `ANDROID_KEYSTORE`, `ANDROID_KEYSTORE_PASSWORD`,
`ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD` say otherwise.

On Windows, run it from Git Bash. It also needs the MSVC Rust toolchain with the same
target (`rustup toolchain install stable-x86_64-pc-windows-msvc -t aarch64-linux-android`),
the SDK's `cmake` package, and libclang (`pip install --user libclang`).

For the emulator, add the `x86_64-linux-android` target and run
`bash android/build.sh x86_64`.

## Installing and logs

```sh
adb install -r android/app/build/outputs/apk/release/app-release.apk
adb logcat -s ytm-rs
```

Or copy the APK to the phone and open it, allowing installs from that app. On Samsung
phones, turn off Auto Blocker (Settings › Security and privacy) if it refuses.

Tap Search to open the search field and keyboard together. In a song list, swipe a row
to the right to play that song immediately after the current track.

## Home screen widget

Long-press an empty spot on the Android home screen and add the player from Widgets.
The left half shows the cover, track and artist. The right half shows the current and
upcoming lyric lines when a source has timestamps. Tap the card to open Now playing.
Use the heart to save the current track to Liked Music when signed in.

To use the cover colors on your phone, open Settings › Appearance › Song wallpaper and
apply it to the screens you want in the Android picker. Under Photo when paused you can
choose a picture to display between listening sessions. Until you choose a photo, the
wallpaper uses a neutral gradient when paused.

Library › Downloads opens to album covers. Tap a cover to choose a downloaded track or
select Songs for the original list.

The regular build includes these features. To build the separately installable
**ytm-rs Widget** edition, run the normal ARM64 build to produce the native libraries,
then run `sh ./gradlew assembleWidgetEdition` from the `android` directory.
The separate edition uses the application ID `io.github.grapedjuice.ytmrs.widget`
and has its own sign-in, settings and download index.

Based on [americanoow/ytm-android](https://github.com/americanoow/ytm-android)
at commit `96ad60a6c337a79e27dc848223e8580360f8fac7`.
The app and modifications are GPL-3.0.

## Signing in

**Sign in** opens Google's own sign-in page in a web view, where you give the account, its
password and any second step. Once YouTube Music loads, the app keeps that session's
cookies in its private folder and clears the view. Google can refuse sign-ins from a web
view at any time. Moving playlists from Spotify asks for its `sp_dc` cookie, pasted from a
browser: it's as good as the password, so don't send it through anything you don't trust.


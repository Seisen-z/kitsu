# BUGS

## BUG-001: `flutter run` (debug) fails at cargokit plugin, `For input string: "37.0"`

- Category: mobile (build / integration)
- Device: Infinix X6885, `assembleDebug`
- Status: fixed and verified (cargokit `plugin.gradle` patched; `flutter build apk --debug` succeeds).

### Symptom
```
A problem occurred configuring project ':rust_lib_kitsu'.
> Failed to notify project evaluation listener.
   > For input string: "37.0"   (NumberFormatException)
at Kitsu Mobile\rust_builder\cargokit\gradle\plugin.gradle line 173
```

### Where
`Kitsu Mobile/rust_builder/cargokit/gradle/plugin.gradle`, line 173:
```groovy
compileSdkVersion = plugin.project.android.compileSdkVersion.substring(8) as int
```
Line 172 (`minSdkVersion ... .apiLevel as int`) is fine.

### Root cause (confirmed)
- Reproduced with `./gradlew.bat :rust_lib_kitsu:tasks` in `Kitsu Mobile/android`: same `For input string: "37.0"` at `plugin.gradle` line 173.
- cargokit assumes `compileSdkVersion` is `"android-NN"`. `substring(8)` strips `android-`, and `as int` parses the rest.
- The app now sets `compileSdk = 37` (uncommitted, `Kitsu Mobile/android/app/build.gradle.kts`; notifications and androidx need it). With AGP 9.3.1 and Gradle 9.5.0 the value is reported as `"android-37.0"`, so `substring(8)` gives `"37.0"` and `as int` throws `NumberFormatException`.
- Older whole-number values (34, 36) came out as `android-NN`, which is why it worked before the SDK 37 change.

### Reproduce
In `Kitsu Mobile`, run `flutter run -d <Infinix X6885>` or `cd android; ./gradlew assembleDebug`. The failure happens at configuration time, before any compile starts.

### Fix applied
`rust_builder/cargokit/gradle/plugin.gradle` line 173 now keeps only the integer part:
```groovy
compileSdkVersion = plugin.project.android.compileSdkVersion.substring(8).tokenize('.')[0] as int // "android-37.0" -> 37
```
`compileSdk = 37` is kept. `rust_builder/cargokit` is vendored, so re-apply this patch if cargokit is updated.

### Verification
- `./gradlew.bat :rust_lib_kitsu:tasks`: BUILD SUCCESSFUL (configuration passes).
- `flutter build apk --debug --target-platform android-arm64` in `Kitsu Mobile`: built `buildpp\outputslutter-apkpp-debug.apk`. Only a warning that `workmanager_android` applies the Kotlin Gradle Plugin. No new errors.

### Notes
- Subtitle code is not involved and was not touched.

### QA re-test (BUG-001)
- Date: 2026-12-11. Result: PASS, fix verified.
- `flutter build apk --debug --target-platform android-arm64` (in `Kitsu Mobile`): exit code 0. Gradle `assembleDebug` 62.5s, rust_lib_kitsu built for aarch64, i686 and x86_64 with no `NumberFormatException`. `build/app/outputs/flutter-apk/app-debug.apk` exists (237,940,748 bytes). Only a KGP warning from `workmanager_android` (not an error).
- `flutter run -d 1480270576011200 --debug` (Infinix X6885, Android 16): got past Gradle (assembleDebug 135.3s), installed the APK (10.8s), synced files and the Dart VM service came up. The app ran and took touch input. The session ended with "Lost connection to device" and the run process had exited (exit code 0, no errors). No Gradle or cargokit errors.
- No source or config files were changed.

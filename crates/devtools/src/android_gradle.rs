//! Generates a self-contained Gradle + `GameActivity` project (`android/<Name>/`) for building, testing, and
//! publishing any Linterna game on the Google Play Store.

use crate::android::{AndroidVersion, application_id_from_metadata};
use crate::android_services::AndroidServices;
use crate::ios::{Orientation, cargo_metadata, display_name, package_entry};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ANDROID_GITIGNORE: &str = "signing.properties
local.properties
.gradle/
build/
app/build/
app/src/main/jniLibs/
app/src/main/assets/videos/
rust/target/
*.keystore
*.jks
";

const GRADLE_PROPERTIES: &str = "android.useAndroidX=true
org.gradle.jvmargs=-Xmx2048m -Dfile.encoding=UTF-8
";

const SETTINGS_GRADLE_KTS: &str = "pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = \"{NAME}\"
include(\":app\")
";

const ROOT_BUILD_GRADLE_KTS: &str = "plugins {
    id(\"com.android.application\") version \"9.2.0\" apply false
}
";

const GRADLE_WRAPPER_PROPERTIES: &str = "distributionBase=GRADLE_USER_HOME
distributionPath=wrapper/dists
distributionUrl=https\\://services.gradle.org/distributions/gradle-9.4.1-bin.zip
networkTimeout=10000
validateDistributionUrl=true
zipStoreBase=GRADLE_USER_HOME
zipStorePath=wrapper/dists
";

const SIGNING_PROPERTIES_EXAMPLE: &str = "# Copy to signing.properties (ignored by git) to sign release APKs and Google Play AABs.
# Keep the upload keystore outside the repository (keystores here are ignored by git too). Create one with:
#   keytool -genkeypair -v -keystore ~/.android/upload.keystore -alias upload -keyalg RSA -keysize 2048 -validity 10000
# storeFile takes an absolute path; Gradle does not expand ~.
storeFile=/Users/you/.android/upload.keystore
storePassword=CHANGE_ME
keyAlias=upload
keyPassword=CHANGE_ME
";

const APP_BUILD_GRADLE_KTS: &str = "import java.util.Properties

plugins {
    id(\"com.android.application\")
}

val requestedAbis: List<String> = (project.findProperty(\"linternaAbis\") as String?)
    ?.split(\",\")
    ?.map { it.trim() }
    ?.filter { it.isNotEmpty() }
    ?: listOf(\"arm64-v8a\")

val signingPropsFile = rootProject.file(\"signing.properties\")
val signingProps = Properties()
val hasReleaseSigning = signingPropsFile.isFile.also { exists ->
    if (exists) {
        signingPropsFile.inputStream().use { signingProps.load(it) }
    }
}

android {
    namespace = \"{ID}\"
    compileSdk = 36

    defaultConfig {
        applicationId = \"{ID}\"
        minSdk = 26
        targetSdk = 36
        versionCode = {VERSION_CODE}
        versionName = \"{VERSION_NAME}\"
        ndk {
            abiFilters += requestedAbis
        }
    }

    signingConfigs {
        if (hasReleaseSigning) {
            create(\"release\") {
                storeFile = rootProject.file(signingProps.getProperty(\"storeFile\"))
                storePassword = signingProps.getProperty(\"storePassword\")
                keyAlias = signingProps.getProperty(\"keyAlias\")
                keyPassword = signingProps.getProperty(\"keyPassword\")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile(\"proguard-android-optimize.txt\"),
                \"proguard-rules.pro\"
            )
            if (hasReleaseSigning) {
                signingConfig = signingConfigs.getByName(\"release\")
            }
        }
        debug {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }
}

dependencies {
    implementation(\"androidx.appcompat:appcompat:1.7.0\")
    implementation(\"androidx.games:games-activity:4.4.0\")
    implementation(\"androidx.core:core-ktx:1.18.0\")
{SERVICE_LIBRARIES}}

val buildRustDebug = tasks.register<Exec>(\"buildRustDebug\") {
    workingDir = rootProject.projectDir
    commandLine(\"bash\", \"./build-rust.sh\", \"debug\", requestedAbis.joinToString(\",\"))
}

val buildRustRelease = tasks.register<Exec>(\"buildRustRelease\") {
    workingDir = rootProject.projectDir
    commandLine(\"bash\", \"./build-rust.sh\", \"release\", requestedAbis.joinToString(\",\"))
}

tasks.matching { it.name == \"preDebugBuild\" || it.name == \"mergeDebugJniLibFolders\" }.configureEach {
    dependsOn(buildRustDebug)
}

tasks.matching { it.name == \"preReleaseBuild\" || it.name == \"mergeReleaseJniLibFolders\" }.configureEach {
    dependsOn(buildRustRelease)
}
";

const PROGUARD_RULES: &str = "-keep class {ID}.MainActivity { *; }
-keepclassmembers class {ID}.MainActivity {
    native <methods>;
    public void vibrate(int, int);
    public void haptic(int, int, int);
    public void onNativeReady();
}
-keep class com.google.androidgamesdk.** { *; }
-dontwarn com.google.androidgamesdk.**
";

const ANDROID_MANIFEST: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">
    <uses-permission android:name=\"android.permission.VIBRATE\" />
    <uses-feature android:glEsVersion=\"0x00030000\" android:required=\"true\" />
    <uses-feature android:name=\"android.hardware.touchscreen\" android:required=\"false\" />
    <uses-feature android:name=\"android.hardware.gamepad\" android:required=\"false\" />

    <application
{SERVICE_APPLICATION}        android:allowBackup=\"false\"
        android:icon=\"@mipmap/ic_launcher\"
        android:label=\"@string/app_name\"
        android:roundIcon=\"@mipmap/ic_launcher_round\"
        android:supportsRtl=\"true\"
        android:theme=\"@style/Theme.Linterna\">
{SERVICE_DATA}        <activity
            android:name=\".MainActivity\"
            android:configChanges=\"orientation|screenSize|smallestScreenSize|screenLayout|keyboard|keyboardHidden|navigation|uiMode|density\"
            android:exported=\"true\"
            android:launchMode=\"singleTask\"
            android:resizeableActivity=\"true\"
            android:screenOrientation=\"{SCREEN_ORIENTATION}\">
            <meta-data
                android:name=\"android.app.lib_name\"
                android:value=\"linterna_game\" />
            <intent-filter>
                <action android:name=\"android.intent.action.MAIN\" />
                <category android:name=\"android.intent.category.LAUNCHER\" />
            </intent-filter>
        </activity>
    </application>
</manifest>
";

const STRINGS_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<resources>
    <string name=\"app_name\">{DISPLAY}</string>
{SERVICE_STRINGS}</resources>
";

const THEMES_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<resources>
    <style name=\"Theme.Linterna\" parent=\"Theme.AppCompat.NoActionBar\">
        <item name=\"android:windowFullscreen\">true</item>
        <item name=\"android:windowBackground\">@android:color/black</item>
    </style>
</resources>
";

const IC_LAUNCHER_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<adaptive-icon xmlns:android=\"http://schemas.android.com/apk/res/android\">
    <background android:drawable=\"@drawable/ic_launcher_background\" />
    <foreground android:drawable=\"@drawable/ic_launcher_foreground\" />
</adaptive-icon>
";

const IC_LAUNCHER_BACKGROUND_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<vector xmlns:android=\"http://schemas.android.com/apk/res/android\"
    android:width=\"108dp\"
    android:height=\"108dp\"
    android:viewportWidth=\"108\"
    android:viewportHeight=\"108\">
    <path
        android:fillColor=\"#141824\"
        android:pathData=\"M0,0h108v108h-108z\" />
</vector>
";

const IC_LAUNCHER_FOREGROUND_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<vector xmlns:android=\"http://schemas.android.com/apk/res/android\"
    android:width=\"108dp\"
    android:height=\"108dp\"
    android:viewportWidth=\"108\"
    android:viewportHeight=\"108\">
    <path
        android:fillColor=\"#FFB347\"
        android:pathData=\"M54,28 L66,44 L66,68 L42,68 L42,44 Z\" />
    <path
        android:fillColor=\"#FFF3D1\"
        android:pathData=\"M54,36 L60,46 L60,62 L48,62 L48,46 Z\" />
    <path
        android:fillColor=\"#8B95A8\"
        android:pathData=\"M38,68 L70,68 L70,74 L38,74 Z\" />
    <path
        android:fillColor=\"#8B95A8\"
        android:pathData=\"M44,24 L64,24 L64,28 L44,28 Z\" />
</vector>
";

const MAIN_ACTIVITY_KT: &str = "package {ID}

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.hardware.input.InputManager
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.WindowManager
import androidx.annotation.Keep
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.google.androidgamesdk.GameActivity

class MainActivity : GameActivity() {
    companion object {
        init {
            System.loadLibrary(\"linterna_game\")
        }
    }

    private external fun nativeSetInsets(top: Int, bottom: Int, left: Int, right: Int)
    private external fun nativeOnAudioEvent(code: Int)
    private external fun nativeUpdatePad(
        id: Int,
        name: String,
        buttons: Int,
        lx: Float,
        ly: Float,
        rx: Float,
        ry: Float,
        lt: Float,
        rt: Float
    )
    private external fun nativeRemovePad(id: Int)
    private external fun nativeMotion(sensor: Int, rotation: Int, x: Float, y: Float, z: Float, nanos: Long)
{SERVICE_FIELDS}
    private data class PadState(
        var buttons: Int = 0,
        var lx: Float = 0f,
        var ly: Float = 0f,
        var rx: Float = 0f,
        var ry: Float = 0f,
        var lt: Float = 0f,
        var rt: Float = 0f
    )

    private val pads = HashMap<Int, PadState>()
    private var inputManager: InputManager? = null
    private var audioManager: AudioManager? = null
    private var noisyReceiverRegistered = false
    private var lastSecondaryAudio = false
    // Native methods are registered by the Rust side once android_main starts, on its own thread. Until it calls
    // onNativeReady, no native method may be called: an unregistered one throws UnsatisfiedLinkError.
    private var nativeReady = false
    private var lastInsets = intArrayOf(0, 0, 0, 0)
    // The motion sensors run only while the game wants them and the activity is in front.
    private var motionWanted = false
    private var inFront = false

    private val motionListener = object : SensorEventListener {
        override fun onSensorChanged(event: SensorEvent) {
            val sensor = when (event.sensor.type) {
                Sensor.TYPE_GRAVITY -> 0
                Sensor.TYPE_GYROSCOPE -> 1
                Sensor.TYPE_LINEAR_ACCELERATION -> 2
                else -> 3
            }
            val v = event.values
            if (nativeReady) nativeMotion(sensor, screenRotation(), v[0], v[1], v[2], event.timestamp)
        }

        override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit
    }

    private val inputDeviceListener = object : InputManager.InputDeviceListener {
        override fun onInputDeviceAdded(deviceId: Int) = Unit
        override fun onInputDeviceChanged(deviceId: Int) = Unit
        override fun onInputDeviceRemoved(deviceId: Int) {
            if (pads.remove(deviceId) != null && nativeReady) {
                nativeRemovePad(deviceId)
            }
        }
    }

    private val noisyReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (nativeReady && intent?.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) {
                nativeOnAudioEvent(3)
            }
        }
    }

    private val audioDeviceCallback = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) {
            if (nativeReady && addedDevices?.any { it.isSink } == true) {
                nativeOnAudioEvent(3)
            }
        }

        override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) {
            if (nativeReady && removedDevices?.any { it.isSink } == true) {
                nativeOnAudioEvent(3)
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        WindowCompat.setDecorFitsSystemWindows(window, false)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
        hideSystemBars()

        ViewCompat.setOnApplyWindowInsetsListener(window.decorView) { _, windowInsets ->
            // The camera, and the title bar of a window in desktop or freeform mode.
            val covered = windowInsets.getInsets(
                WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.captionBar()
            )
            lastInsets = intArrayOf(covered.top, covered.bottom, covered.left, covered.right)
            if (nativeReady) {
                nativeSetInsets(covered.top, covered.bottom, covered.left, covered.right)
            }
            windowInsets
        }
        ViewCompat.requestApplyInsets(window.decorView)

        inputManager = (getSystemService(Context.INPUT_SERVICE) as? InputManager)?.also { mgr ->
            mgr.registerInputDeviceListener(inputDeviceListener, null)
        }
        audioManager = (getSystemService(Context.AUDIO_SERVICE) as? AudioManager)?.also { mgr ->
            mgr.registerAudioDeviceCallback(audioDeviceCallback, null)
        }
        val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(noisyReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            registerReceiver(noisyReceiver, filter)
        }
        noisyReceiverRegistered = true
    }

    override fun onResume() {
        super.onResume()
        hideSystemBars()
        reportSecondaryAudio()
        inFront = true
        listenToMotion()
{SERVICE_RESUME}    }

    override fun onPause() {
        inFront = false
        listenToMotion()
        super.onPause()
    }

    /** Called by the Rust side, on its thread, when a game starts or stops taking motion. */
    @Keep
    fun setMotion(on: Boolean) {
        runOnUiThread {
            motionWanted = on
            listenToMotion()
        }
    }

    private fun listenToMotion() {
        val manager = getSystemService(Context.SENSOR_SERVICE) as? SensorManager ?: return
        manager.unregisterListener(motionListener)
        if (!motionWanted || !inFront) return
        val gravity = manager.getDefaultSensor(Sensor.TYPE_GRAVITY)
        val push = manager.getDefaultSensor(Sensor.TYPE_LINEAR_ACCELERATION)
        val held = if (gravity != null && push != null) {
            listOf(gravity, push)
        } else {
            listOfNotNull(manager.getDefaultSensor(Sensor.TYPE_ACCELEROMETER))
        }
        for (sensor in held + listOfNotNull(manager.getDefaultSensor(Sensor.TYPE_GYROSCOPE))) {
            // 60 a second, in microseconds between events; no permission is needed up to 200.
            manager.registerListener(motionListener, sensor, 16_667)
        }
    }

    private fun screenRotation(): Int {
        val screen = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            display
        } else {
            @Suppress(\"DEPRECATION\")
            windowManager.defaultDisplay
        }
        return screen?.rotation ?: 0
    }

    private fun reportSecondaryAudio() {
        val secondary = audioManager?.isMusicActive == true
        if (nativeReady && secondary != lastSecondaryAudio) {
            lastSecondaryAudio = secondary
            nativeOnAudioEvent(if (secondary) 4 else 5)
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            hideSystemBars()
        }
    }

    override fun onDestroy() {
        inputManager?.unregisterInputDeviceListener(inputDeviceListener)
        audioManager?.unregisterAudioDeviceCallback(audioDeviceCallback)
        if (noisyReceiverRegistered) {
            unregisterReceiver(noisyReceiver)
            noisyReceiverRegistered = false
        }
{SERVICE_DESTROY}        super.onDestroy()
    }

    private fun hideSystemBars() {
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.hide(WindowInsetsCompat.Type.systemBars())
    }

    /** Called once by the Rust side, on its thread, after it registers the native methods. */
    @Keep
    fun onNativeReady() {
        runOnUiThread {
            nativeReady = true
            nativeSetInsets(lastInsets[0], lastInsets[1], lastInsets[2], lastInsets[3])
            reportSecondaryAudio()
        }
    }

    @Keep
    fun vibrate(amplitude: Int, durationMs: Int) {
        if (amplitude <= 0 || durationMs <= 0) return
        val amp = amplitude.coerceIn(1, 255)
        vibrator()?.vibrate(VibrationEffect.createOneShot(durationMs.toLong(), amp))
    }

    /** Plays a predefined effect, or a timed vibration before API 29 and where the phone says it has no such effect. */
    @Keep
    fun haptic(effect: Int, amplitude: Int, durationMs: Int) {
        val vibrator = vibrator() ?: return
        val missing = Build.VERSION.SDK_INT < Build.VERSION_CODES.Q ||
            (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
                vibrator.areAllEffectsSupported(effect) == Vibrator.VIBRATION_EFFECT_SUPPORT_NO)
        if (missing) {
            vibrate(amplitude, durationMs)
        } else {
            vibrator.vibrate(VibrationEffect.createPredefined(effect))
        }
    }

    private fun vibrator(): Vibrator? {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            (getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager)?.defaultVibrator
        } else {
            @Suppress(\"DEPRECATION\")
            getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
        }
    }

    private fun isGamepadSource(source: Int): Boolean {
        return (source and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD ||
            (source and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK
    }

    private fun buttonBit(keyCode: Int): Int? = when (keyCode) {
        KeyEvent.KEYCODE_BUTTON_A -> 1 shl 0
        KeyEvent.KEYCODE_BUTTON_B -> 1 shl 1
        KeyEvent.KEYCODE_BUTTON_X -> 1 shl 2
        KeyEvent.KEYCODE_BUTTON_Y -> 1 shl 3
        KeyEvent.KEYCODE_BUTTON_L1 -> 1 shl 4
        KeyEvent.KEYCODE_BUTTON_R1 -> 1 shl 5
        KeyEvent.KEYCODE_BUTTON_SELECT -> 1 shl 6
        KeyEvent.KEYCODE_BUTTON_START -> 1 shl 7
        KeyEvent.KEYCODE_DPAD_UP -> 1 shl 8
        KeyEvent.KEYCODE_DPAD_DOWN -> 1 shl 9
        KeyEvent.KEYCODE_DPAD_LEFT -> 1 shl 10
        KeyEvent.KEYCODE_DPAD_RIGHT -> 1 shl 11
        KeyEvent.KEYCODE_BUTTON_THUMBL -> 1 shl 12
        KeyEvent.KEYCODE_BUTTON_THUMBR -> 1 shl 13
        else -> null
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val bit = buttonBit(event.keyCode)
        val device = event.device
        if (bit != null && device != null && isGamepadSource(event.source)) {
            val state = pads.getOrPut(event.deviceId) { PadState() }
            state.buttons = when (event.action) {
                KeyEvent.ACTION_DOWN -> state.buttons or bit
                KeyEvent.ACTION_UP -> state.buttons and bit.inv()
                else -> return super.dispatchKeyEvent(event)
            }
            if (nativeReady) nativeUpdatePad(
                event.deviceId,
                device.name ?: \"Gamepad\",
                state.buttons,
                state.lx,
                state.ly,
                state.rx,
                state.ry,
                state.lt,
                state.rt
            )
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
        val device = event.device
        if (device != null &&
            (event.source and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK &&
            event.action == MotionEvent.ACTION_MOVE
        ) {
            val state = pads.getOrPut(event.deviceId) { PadState() }
            state.lx = event.getAxisValue(MotionEvent.AXIS_X)
            state.ly = -event.getAxisValue(MotionEvent.AXIS_Y)
            state.rx = event.getAxisValue(MotionEvent.AXIS_Z)
            state.ry = -event.getAxisValue(MotionEvent.AXIS_RZ)
            val lTrigger = event.getAxisValue(MotionEvent.AXIS_LTRIGGER)
                .coerceAtLeast(event.getAxisValue(MotionEvent.AXIS_BRAKE))
            val rTrigger = event.getAxisValue(MotionEvent.AXIS_RTRIGGER)
                .coerceAtLeast(event.getAxisValue(MotionEvent.AXIS_GAS))
            state.lt = lTrigger
            state.rt = rTrigger
            val hatX = event.getAxisValue(MotionEvent.AXIS_HAT_X)
            val hatY = event.getAxisValue(MotionEvent.AXIS_HAT_Y)
            var buttons = state.buttons and (0xF shl 8).inv()
            if (hatY < -0.5f) buttons = buttons or (1 shl 8)
            if (hatY > 0.5f) buttons = buttons or (1 shl 9)
            if (hatX < -0.5f) buttons = buttons or (1 shl 10)
            if (hatX > 0.5f) buttons = buttons or (1 shl 11)
            state.buttons = buttons
            if (nativeReady) nativeUpdatePad(
                event.deviceId,
                device.name ?: \"Gamepad\",
                state.buttons,
                state.lx,
                state.ly,
                state.rx,
                state.ry,
                state.lt,
                state.rt
            )
            return true
        }
        return super.dispatchGenericMotionEvent(event)
    }
}
";

const RUST_CARGO_TOML: &str = "[workspace]

[package]
name = \"linterna_game\"
version = \"{VERSION_NAME}\"
edition = \"2024\"
publish = false

[lib]
name = \"linterna_game\"
crate-type = [\"cdylib\"]

[dependencies]
{PACKAGE} = { path = {PACKAGE_PATH}{PACKAGE_FEATURES} }
linterna = { {ENGINE_SOURCE}, default-features = false, features = [\"window\"] }
";

const RUST_LIB_RS: &str =
    "//! Android cdylib bridge generated by `cargo xtask android {PACKAGE} --gradle`.

// android-activity declares `extern \"Rust\" { fn android_main(app: AndroidApp); }`, so this keeps the Rust ABI.
#[unsafe(no_mangle)]
pub fn android_main(app: linterna::android_native::AndroidApp) {
    linterna::android_native::app::start(app, {CRATE_IDENT}::play);
}
";

const BUILD_RUST_SH: &str = "#!/usr/bin/env bash
# Builds liblinterna_game.so for Android ABIs with 16 KB ELF page alignment and places it into
# app/src/main/jniLibs/<abi>/liblinterna_game.so.
set -euo pipefail

PROFILE=\"${1:-debug}\"
ABIS=\"${2:-arm64-v8a}\"
SCRIPT_DIR=\"$(cd \"$(dirname \"${BASH_SOURCE[0]}\")\" && pwd)\"
MANIFEST=\"$SCRIPT_DIR/rust/Cargo.toml\"

find_sdk() {
    for d in \"${ANDROID_HOME:-}\" \"${ANDROID_SDK_ROOT:-}\" \"$HOME/Library/Android/sdk\" \"$HOME/Android/Sdk\"; do
        if [ -n \"$d\" ] && [ -d \"$d\" ]; then
            echo \"$d\"
            return 0
        fi
    done
    return 1
}

find_ndk() {
    if [ -n \"${ANDROID_NDK_HOME:-}\" ] && [ -d \"$ANDROID_NDK_HOME\" ]; then
        echo \"$ANDROID_NDK_HOME\"
        return 0
    fi
    local sdk
    sdk=\"$(find_sdk)\" || return 1
    if [ -d \"$sdk/ndk\" ]; then
        local latest
        latest=\"$(ls -1d \"$sdk/ndk/\"* 2>/dev/null | sort -V | tail -n 1 || true)\"
        if [ -n \"$latest\" ] && [ -d \"$latest\" ]; then
            echo \"$latest\"
            return 0
        fi
    fi
    if [ -d \"$sdk/ndk-bundle\" ]; then
        echo \"$sdk/ndk-bundle\"
        return 0
    fi
    return 1
}

NDK_HOME=\"$(find_ndk)\" || {
    echo \"error: Android NDK not found; set ANDROID_NDK_HOME or install NDK under ANDROID_HOME/ndk/\" >&2
    exit 1
}

HOST_TAG=\"\"
for tag in darwin-arm64 darwin-x86_64 linux-x86_64; do
    if [ -d \"$NDK_HOME/toolchains/llvm/prebuilt/$tag/bin\" ]; then
        HOST_TAG=\"$tag\"
        break
    fi
done
if [ -z \"$HOST_TAG\" ]; then
    echo \"error: unsupported NDK prebuilt host under $NDK_HOME/toolchains/llvm/prebuilt\" >&2
    exit 1
fi
NDK_BIN=\"$NDK_HOME/toolchains/llvm/prebuilt/$HOST_TAG/bin\"

CARGO_ARGS=()
TARGET_SUBDIR=\"debug\"
if [ -f \"$SCRIPT_DIR/rust/Cargo.lock\" ] && [ -z \"${LINTERNA_ONLINE:-}\" ]; then
    CARGO_ARGS+=(--offline)
fi
if [ \"$PROFILE\" = \"release\" ]; then
    CARGO_ARGS+=(--release)
    TARGET_SUBDIR=\"release\"
fi

IFS=',' read -ra ABI_LIST <<< \"$ABIS\"
for abi in \"${ABI_LIST[@]}\"; do
    abi=\"$(echo \"$abi\" | xargs)\"
    [ -z \"$abi\" ] && continue
    case \"$abi\" in
        arm64-v8a)
            triple=\"aarch64-linux-android\"
            env_triple=\"AARCH64_LINUX_ANDROID\"
            cc_triple=\"aarch64-linux-android26\"
            ;;
        x86_64)
            triple=\"x86_64-linux-android\"
            env_triple=\"X86_64_LINUX_ANDROID\"
            cc_triple=\"x86_64-linux-android26\"
            ;;
        armeabi-v7a)
            triple=\"armv7-linux-androideabi\"
            env_triple=\"ARMV7_LINUX_ANDROIDEABI\"
            cc_triple=\"armv7a-linux-androideabi26\"
            ;;
        *)
            echo \"error: unsupported Android ABI '$abi'\" >&2
            exit 1
            ;;
    esac

    export \"CC_${triple//-/_}=$NDK_BIN/${cc_triple}-clang\"
    export \"CXX_${triple//-/_}=$NDK_BIN/${cc_triple}-clang++\"
    export \"AR_${triple//-/_}=$NDK_BIN/llvm-ar\"
    export \"CARGO_TARGET_${env_triple}_LINKER=$NDK_BIN/${cc_triple}-clang\"
    export RUSTFLAGS=\"-C link-arg=-Wl,-z,max-page-size=16384 ${LINTERNA_RUSTFLAGS:-}\"

    PATH=\"$HOME/.cargo/bin:$PATH\" cargo build --manifest-path \"$MANIFEST\" --target-dir \"$SCRIPT_DIR/rust/target\" --target \"$triple\" ${CARGO_ARGS[@]+\"${CARGO_ARGS[@]}\"}

    src_so=\"$SCRIPT_DIR/rust/target/$triple/$TARGET_SUBDIR/liblinterna_game.so\"
    out_dir=\"$SCRIPT_DIR/app/src/main/jniLibs/$abi\"
    mkdir -p \"$out_dir\"
    cp \"$src_so\" \"$out_dir/liblinterna_game.so\"
    if [ \"$PROFILE\" = \"release\" ] && [ -x \"$NDK_BIN/llvm-strip\" ]; then
        \"$NDK_BIN/llvm-strip\" --strip-unneeded \"$out_dir/liblinterna_game.so\"
    fi
done
";

/// Rendered Gradle + Rust `cdylib` project files for one Linterna game.
pub struct AndroidProject {
    package: String,
    crate_ident: String,
    name: String,
    display: String,
    application_id: String,
    orientation: Orientation,
    version: AndroidVersion,
    package_path: String,
    /// The place the engine comes from, as manifest keys (see [`crate::engine_source`]).
    engine_source: String,
    has_window_feature: bool,
    services: AndroidServices,
}

impl AndroidProject {
    /// Builds a project description from explicit paths (useful in tests and fixture checks).
    pub fn new(
        package: &str,
        application_id: &str,
        package_path: &Path,
        linterna_path: &Path,
        has_window_feature: bool,
    ) -> AndroidProject {
        let display = display_name(package);
        AndroidProject {
            package: package.to_string(),
            crate_ident: package.replace('-', "_"),
            name: display
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect(),
            display,
            application_id: application_id.to_string(),
            orientation: Orientation::Landscape,
            version: AndroidVersion {
                name: env!("CARGO_PKG_VERSION").to_string(),
                code: 1,
            },
            package_path: package_path.to_string_lossy().replace('\\', "/"),
            engine_source: format!(
                "path = {:?}",
                linterna_path.to_string_lossy().replace('\\', "/")
            ),
            has_window_feature,
            services: AndroidServices::default(),
        }
    }

    pub fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn with_version(mut self, version: AndroidVersion) -> Self {
        self.version = version;
        self
    }

    /// Takes the engine from `source`, as `cargo metadata` gives it for the game's own `linterna`. `None` keeps the path.
    pub fn with_engine_source(mut self, source: Option<&str>) -> Result<Self> {
        if source.is_some() {
            self.engine_source = crate::engine_source::keys(source, "")?;
        }
        Ok(self)
    }

    /// The same project with the services the game asks for.
    pub fn with_services(mut self, services: AndroidServices) -> Self {
        self.services = services;
        self
    }

    /// Project folder name (`coin_rush` -> `CoinRush`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Java/Android application ID (`dev.seriousbusiness.coin_rush`).
    pub fn application_id(&self) -> &str {
        &self.application_id
    }

    fn fill(&self, template: &str) -> String {
        let screen_orientation = match self.orientation {
            Orientation::Landscape => "sensorLandscape",
            Orientation::Portrait => "sensorPortrait",
        };
        let package_features = if self.has_window_feature {
            ", features = [\"window\"]"
        } else {
            ""
        };
        self.services
            .fill(template)
            .replace("{NAME}", &self.name)
            .replace("{DISPLAY}", &self.display)
            .replace("{PACKAGE}", &self.package)
            .replace("{CRATE_IDENT}", &self.crate_ident)
            .replace("{ID}", &self.application_id)
            .replace("{VERSION_NAME}", &self.version.name)
            .replace("{VERSION_CODE}", &self.version.code.to_string())
            .replace("{SCREEN_ORIENTATION}", screen_orientation)
            .replace("{PACKAGE_PATH}", &format!("{:?}", self.package_path))
            .replace("{ENGINE_SOURCE}", &self.engine_source)
            .replace("{PACKAGE_FEATURES}", package_features)
    }

    /// Relative path inside `app/src/main/kotlin/` for `MainActivity.kt`.
    pub fn main_activity_rel_path(&self) -> PathBuf {
        let mut p = PathBuf::from("app/src/main/kotlin");
        for seg in self.application_id.split('.') {
            p.push(seg);
        }
        p.push("MainActivity.kt");
        p
    }

    pub fn root_gitignore(&self) -> String {
        ANDROID_GITIGNORE.to_string()
    }

    pub fn gradle_properties(&self) -> String {
        GRADLE_PROPERTIES.to_string()
    }

    pub fn settings_gradle_kts(&self) -> String {
        self.fill(SETTINGS_GRADLE_KTS)
    }

    pub fn root_build_gradle_kts(&self) -> String {
        ROOT_BUILD_GRADLE_KTS.to_string()
    }

    pub fn gradle_wrapper_properties(&self) -> String {
        GRADLE_WRAPPER_PROPERTIES.to_string()
    }

    pub fn signing_properties_example(&self) -> String {
        SIGNING_PROPERTIES_EXAMPLE.to_string()
    }

    pub fn app_build_gradle_kts(&self) -> String {
        self.fill(APP_BUILD_GRADLE_KTS)
    }

    pub fn proguard_rules(&self) -> String {
        self.fill(PROGUARD_RULES)
    }

    pub fn android_manifest(&self) -> String {
        self.fill(ANDROID_MANIFEST)
    }

    pub fn strings_xml(&self) -> String {
        self.fill(STRINGS_XML)
    }

    pub fn themes_xml(&self) -> String {
        THEMES_XML.to_string()
    }

    pub fn main_activity_kt(&self) -> String {
        self.fill(MAIN_ACTIVITY_KT)
    }

    pub fn rust_cargo_toml(&self) -> String {
        self.fill(RUST_CARGO_TOML)
    }

    pub fn rust_lib_rs(&self) -> String {
        self.fill(RUST_LIB_RS)
    }

    pub fn build_rust_sh(&self) -> String {
        BUILD_RUST_SH.to_string()
    }

    /// Writes the complete project tree into `dir`.
    pub fn write_to(&self, dir: &Path) -> Result<()> {
        let files: [(PathBuf, String); 18] = [
            (PathBuf::from(".gitignore"), self.root_gitignore()),
            (PathBuf::from("gradle.properties"), self.gradle_properties()),
            (
                PathBuf::from("settings.gradle.kts"),
                self.settings_gradle_kts(),
            ),
            (
                PathBuf::from("build.gradle.kts"),
                self.root_build_gradle_kts(),
            ),
            (
                PathBuf::from("gradle/wrapper/gradle-wrapper.properties"),
                self.gradle_wrapper_properties(),
            ),
            (
                PathBuf::from("signing.properties.example"),
                self.signing_properties_example(),
            ),
            (
                PathBuf::from("app/build.gradle.kts"),
                self.app_build_gradle_kts(),
            ),
            (
                PathBuf::from("app/proguard-rules.pro"),
                self.proguard_rules(),
            ),
            (
                PathBuf::from("app/src/main/AndroidManifest.xml"),
                self.android_manifest(),
            ),
            (
                PathBuf::from("app/src/main/res/values/strings.xml"),
                self.strings_xml(),
            ),
            (
                PathBuf::from("app/src/main/res/values/themes.xml"),
                self.themes_xml(),
            ),
            (
                PathBuf::from("app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml"),
                IC_LAUNCHER_XML.to_string(),
            ),
            (
                PathBuf::from("app/src/main/res/mipmap-anydpi-v26/ic_launcher_round.xml"),
                IC_LAUNCHER_XML.to_string(),
            ),
            (
                PathBuf::from("app/src/main/res/drawable/ic_launcher_background.xml"),
                IC_LAUNCHER_BACKGROUND_XML.to_string(),
            ),
            (
                PathBuf::from("app/src/main/res/drawable/ic_launcher_foreground.xml"),
                IC_LAUNCHER_FOREGROUND_XML.to_string(),
            ),
            (self.main_activity_rel_path(), self.main_activity_kt()),
            (PathBuf::from("rust/Cargo.toml"), self.rust_cargo_toml()),
            (PathBuf::from("rust/src/lib.rs"), self.rust_lib_rs()),
        ];

        for (rel, contents) in files {
            let path = dir.join(&rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, contents).with_context(|| format!("writing {}", path.display()))?;
        }

        if let Some(folder) = dir.join(self.main_activity_rel_path()).parent() {
            self.services.write_sources(folder, &self.application_id)?;
        }

        let script = dir.join("build-rust.sh");
        fs::write(&script, self.build_rust_sh())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    }
}

fn full_cargo_metadata(root: &Path) -> Result<serde_json::Value> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args(["metadata", "--format-version", "1"])
        .stderr(Stdio::inherit())
        .output()
        .context("could not start cargo metadata")?;
    if !output.status.success() {
        bail!("cargo metadata failed ({})", output.status);
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// The folder of the crate called `name`, and where cargo took it from (`None` for a path).
fn crate_from_metadata(
    metadata: &serde_json::Value,
    name: &str,
) -> Option<(PathBuf, Option<String>)> {
    let all = metadata["packages"].as_array()?;
    let found = all.iter().find(|p| p["name"] == name)?;
    let dir = Path::new(found["manifest_path"].as_str()?).parent()?;
    Some((
        dir.to_path_buf(),
        found["source"].as_str().map(String::from),
    ))
}

/// Resolves metadata for `package` under `root` and writes the Gradle + Rust `cdylib` project to `out` (default
/// `android/<Name>/`). Returns the project folder.
pub fn write_project(root: &Path, package: &str, out: Option<&Path>) -> Result<PathBuf> {
    let no_deps = cargo_metadata(root)?;
    let entry = package_entry(&no_deps, package)?;
    let package_manifest = entry["manifest_path"]
        .as_str()
        .map(PathBuf::from)
        .with_context(|| format!("cargo did not report {package}'s manifest_path"))?;
    let package_dir = package_manifest
        .parent()
        .context("package manifest has no parent")?
        .to_path_buf();
    let has_window_feature = entry["features"]
        .as_object()
        .is_some_and(|f| f.contains_key("window"));
    let orientation = Orientation::from_metadata(&no_deps, package)?;
    let version = AndroidVersion::from_metadata(&no_deps, package)?;
    let app_id = application_id_from_metadata(&no_deps, package)?;

    let (linterna_dir, source) = {
        let local = root.join("crates/linterna");
        if local.join("Cargo.toml").is_file() {
            (fs::canonicalize(local)?, None)
        } else {
            let full = full_cargo_metadata(root)?;
            crate_from_metadata(&full, "linterna")
                .context("could not locate `linterna` crate in cargo metadata")?
        }
    };

    let name = display_name(package)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>();
    let dir = match out {
        Some(out) if out.is_absolute() => out.to_path_buf(),
        Some(out) => root.join(out),
        None => root.join("android").join(&name),
    };

    let project = AndroidProject::new(
        package,
        &app_id,
        &package_dir,
        &linterna_dir,
        has_window_feature,
    )
    .with_orientation(orientation)
    .with_version(version)
    .with_services(AndroidServices::of(&entry["metadata"]["linterna"])?)
    .with_engine_source(source.as_deref())?;
    project.write_to(&dir)?;
    // Generated and ignored: emptied first, so a clip that left the manifest is not shipped.
    let videos = dir.join("app/src/main/assets/videos");
    if videos.exists() {
        fs::remove_dir_all(&videos).with_context(|| format!("removing {}", videos.display()))?;
    }
    crate::assets::copy_videos(root, package, &videos)?;
    let root_lock = root.join("Cargo.lock");
    let rust_lock = dir.join("rust/Cargo.lock");
    if root_lock.is_file() && !rust_lock.exists() {
        fs::copy(&root_lock, &rust_lock).with_context(|| {
            format!("copying {} to {}", root_lock.display(), rust_lock.display())
        })?;
    }
    Ok(dir)
}

/// Writes the project for `package` into `android/<Name>/` (or `out`) and prints its location.
pub fn generate(root: &Path, package: &str, out: Option<&Path>) -> Result<PathBuf> {
    let dir = write_project(root, package, out)?;
    println!("wrote {}", dir.display());
    Ok(dir)
}

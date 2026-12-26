package {ID}

// Written by `cargo xtask android`. Change the generator's copy, devtools/src/android/LinternaService.kt, rather than
// this file.

/** The half in Kotlin of one service the game asks for. All of it runs on the main thread. */
interface LinternaService {
    /** One line of JSON from the Rust side. */
    fun take(message: String)

    /** The activity is in front again. */
    fun resumed() = Unit

    fun close() = Unit
}

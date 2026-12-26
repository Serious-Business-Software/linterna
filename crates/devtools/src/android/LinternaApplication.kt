package {ID}

import android.app.Application
import com.google.android.gms.games.PlayGamesSdk

// Written by `cargo xtask android`. Change the generator's copy, devtools/src/android/LinternaApplication.kt, rather
// than this file.

/** Starts Google Play Games where Google asks for it: before anything else of the app. */
class LinternaApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        PlayGamesSdk.initialize(this)
    }
}

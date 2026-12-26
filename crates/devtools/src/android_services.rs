//! What a game that sells something (GS-17) or has leaderboards (GS-19) needs in its Android project: Google's library,
//! the Kotlin file that speaks to it, and the hooks in `MainActivity` that carry messages between that file and the
//! game. A game asks for them with `services = ["store", "social"]` under `[package.metadata.linterna]`. The project of
//! any other game has none of it, byte for byte.

use crate::android_social::PlayGames;
use crate::apple_store;
use anyhow::{Context, Result};
use serde_json::Value;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// One service: the name both sides know it by, its Kotlin class and source, and the library it needs.
struct Part {
    name: &'static str,
    class: &'static str,
    source: &'static str,
    library: &'static str,
}

const INTERFACE: &str = include_str!("android/LinternaService.kt");
const STORE: Part = Part {
    name: "google-play",
    class: "LinternaStore",
    source: include_str!("android/LinternaStore.kt"),
    library: "com.android.billingclient:billing:9.2.1",
};
const PLAY_GAMES: Part = Part {
    name: "play-games",
    class: "LinternaPlayGames",
    source: include_str!("android/LinternaPlayGames.kt"),
    library: "com.google.android.gms:play-services-games-v2:22.1.0",
};
const ALL: [Part; 2] = [STORE, PLAY_GAMES];
/// Google Play Games starts with the app, before its activity.
const APPLICATION: &str = include_str!("android/LinternaApplication.kt");
const APPLICATION_NAME: &str = "        android:name=\".LinternaApplication\"\n";
const APPLICATION_DATA: &str = "        <meta-data
            android:name=\"com.google.android.gms.games.APP_ID\"
            android:value=\"@string/play_games_app_id\" />\n";

const FIELDS: &str = "
    private external fun nativeServiceMessage(service: String, message: String)

    // The half in Kotlin of each service this game asks for, by the name the Rust side knows it by.
    private val services = lazy {
        mapOf<String, LinternaService>(
{ENTRIES}        )
    }

    /** Called by the Rust side, on its thread, before it uses a service. */
    @Keep
    fun hasService(service: String): Boolean = service in setOf({NAMES})

    /** Called by the Rust side, on its thread. The answers come back through nativeServiceMessage. */
    @Keep
    fun serviceSend(service: String, message: String) {
        runOnUiThread { services.value[service]?.take(message) }
    }
";
const RESUME: &str =
    "        if (services.isInitialized()) services.value.values.forEach { it.resumed() }\n";
const DESTROY: &str =
    "        if (services.isInitialized()) services.value.values.forEach { it.close() }\n";

/// The services a game asks for that have a half in Kotlin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AndroidServices {
    pub store: bool,
    pub play_games: Option<PlayGames>,
}

impl AndroidServices {
    /// Read from a game's `[package.metadata.linterna]`.
    pub fn of(settings: &Value) -> Result<AndroidServices> {
        Ok(AndroidServices {
            store: apple_store::sells(settings.get("services")),
            play_games: PlayGames::of(settings)?,
        })
    }

    fn has(&self, part: &Part) -> bool {
        if part.name == STORE.name {
            self.store
        } else {
            self.play_games.is_some()
        }
    }

    fn parts(&self) -> impl Iterator<Item = &'static Part> {
        ALL.iter().filter(move |part| self.has(part))
    }

    /// Fills in the services' lines of a template, which are empty for a game without any.
    pub fn fill(&self, template: &str) -> String {
        let (mut entries, mut libraries) = (String::new(), String::new());
        let mut names = Vec::new();
        for Part {
            name,
            class,
            library,
            ..
        } in self.parts()
        {
            // Writing into a String cannot fail.
            let _ = writeln!(
                entries,
                "            \"{name}\" to {class}(this) {{ nativeServiceMessage(\"{name}\", it) }},"
            );
            let _ = writeln!(libraries, "    implementation(\"{library}\")");
            names.push(format!("\"{name}\""));
        }
        let any = |text: &'static str| if names.is_empty() { "" } else { text };
        let fields = any(FIELDS)
            .replace("{ENTRIES}", &entries)
            .replace("{NAMES}", &names.join(", "));
        let games = |text: &'static str| if self.play_games.is_some() { text } else { "" };
        let string = self.play_games.as_ref().map(|games| {
            // Text rather than a number, which Android would round.
            let id = &games.app_id;
            format!("    <string name=\"play_games_app_id\" translatable=\"false\">{id}</string>\n")
        });
        template
            .replace("{SERVICE_APPLICATION}", games(APPLICATION_NAME))
            .replace("{SERVICE_DATA}", games(APPLICATION_DATA))
            .replace("{SERVICE_STRINGS}", &string.unwrap_or_default())
            .replace("{SERVICE_FIELDS}", &fields)
            .replace("{SERVICE_RESUME}", any(RESUME))
            .replace("{SERVICE_DESTROY}", any(DESTROY))
            .replace("{SERVICE_LIBRARIES}", &libraries)
    }

    /// Writes the Kotlin files of `application_id` into `folder`, beside `MainActivity.kt`, and removes those an
    /// earlier run wrote for a service the game no longer asks for.
    pub fn write_sources(&self, folder: &Path, application_id: &str) -> Result<()> {
        let interface = self.parts().next().map(|_| INTERFACE);
        let ids = self.play_games.as_ref().map(PlayGames::ids_kt);
        let mut files = vec![
            ("LinternaService", interface),
            ("LinternaPlayGamesIds", ids.as_deref()),
            ("LinternaApplication", ids.as_ref().map(|_| APPLICATION)),
        ];
        files.extend(
            ALL.iter()
                .map(|p| (p.class, self.has(p).then_some(p.source))),
        );
        for (name, source) in files {
            let path = folder.join(format!("{name}.kt"));
            match source {
                Some(source) => fs::write(&path, source.replace("{ID}", application_id)),
                None if path.is_file() => fs::remove_file(&path),
                None => Ok(()),
            }
            .with_context(|| format!("writing {}", path.display()))?;
        }
        Ok(())
    }
}

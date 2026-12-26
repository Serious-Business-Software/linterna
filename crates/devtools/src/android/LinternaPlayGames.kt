package {ID}

import android.app.Activity
import android.content.Intent
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult
import androidx.activity.result.contract.ActivityResultContracts.StartIntentSenderForResult
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.CommonStatusCodes
import com.google.android.gms.games.FriendsResolutionRequiredException
import com.google.android.gms.games.GamesClientStatusCodes
import com.google.android.gms.games.PlayGames
import com.google.android.gms.games.leaderboard.LeaderboardVariant
import com.google.android.gms.tasks.Task
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

// The Google Play Games half of the game's leaderboards and achievements, written by `cargo xtask android`. Change the
// generator's copy, devtools/src/android/LinternaPlayGames.kt, rather than this file.
//
// The Rust side passes it one line of JSON for each request (social::bridge); each answer goes back the same way
// through `say`. The rules (who earned what, sending again, what waits) are all in Rust. Google's tasks answer on the
// main thread. No name, player id or text of Google's goes into a reason, since those reach the developer's log.
class LinternaPlayGames(private val activity: ComponentActivity, private val say: (String) -> Unit) :
    LinternaService {

    private val players = PlayGames.getPlayersClient(activity)
    private val achievements = PlayGames.getAchievementsClient(activity)
    private val boards = PlayGames.getLeaderboardsClient(activity)
    private var closed = false
    private var covered = false
    /** The list that waits for the player to let the game see their friends. */
    private var asked: JSONObject? = null

    private val screen: ActivityResultLauncher<Intent> =
        activity.activityResultRegistry.register("linterna-games", StartActivityForResult()) { uncover() }
    private val consent: ActivityResultLauncher<IntentSenderRequest> =
        activity.activityResultRegistry.register("linterna-friends", StartIntentSenderForResult()) { result ->
            val again = asked
            asked = null
            when {
                again == null -> Unit
                result.resultCode == Activity.RESULT_OK -> load(again, false)
                else -> none(again, "denied")
            }
        }

    override fun take(message: String) {
        val request = JSONTokener(message).nextValue()
        if (request is JSONObject) {
            request.optJSONObject("achievement")?.let { earned(it) }
            request.optJSONObject("score")?.let { scored(it) }
            request.optJSONObject("show")?.let { show(it.getString("screen"), it.optString("table")) }
            request.optJSONObject("load")?.let { load(it, true) }
            return
        }
        when (request) {
            "start" -> start()
            "sign_in" -> signIn()
        }
    }

    // The screens are other activities, so the game is in front again only once they are gone.
    override fun resumed() = uncover()

    override fun close() {
        closed = true
        screen.unregister()
        consent.unregister()
    }

    private fun uncover() {
        if (covered) tell("covered", false)
        covered = false
    }

    private fun answer(line: String) {
        if (!closed) say(line)
    }

    private fun tell(key: String, value: Any) = answer(JSONObject().put(key, value).toString())

    private fun ended(asked: String, outcome: String) =
        tell("ended", JSONObject().put("asked", asked).put("outcome", outcome))

    private fun none(list: JSONObject, outcome: String) =
        tell("no_rows", JSONObject().put("ticket", list.getInt("ticket")).put("outcome", outcome))

    private fun code(error: Exception?) = (error as? ApiException)?.statusCode

    private fun reason(error: Exception?) = "status ${code(error) ?: "unknown"}"

    // The player

    /**
     * The library signs in by itself when the app starts; this hears how that went. Only Google's own word means that
     * nobody is signed in: after an error nobody knows, and what was earned must wait rather than go to the last player.
     */
    private fun start() {
        PlayGames.getGamesSignInClient(activity).isAuthenticated().addOnCompleteListener { task ->
            when {
                !task.isSuccessful -> tell("unavailable", reason(task.exception))
                task.result.isAuthenticated -> player {}
                else -> answer("\"signed_out\"")
            }
        }
    }

    private fun signIn() {
        PlayGames.getGamesSignInClient(activity).signIn().addOnCompleteListener { task ->
            when {
                !task.isSuccessful -> ended("sign_in", "failed")
                !task.result.isAuthenticated -> ended("sign_in", "cancelled")
                else -> player { known -> ended("sign_in", if (known) "done" else "failed") }
            }
        }
    }

    private fun player(then: (Boolean) -> Unit) {
        players.currentPlayer.addOnCompleteListener { task ->
            if (task.isSuccessful) {
                val player = task.result
                tell("player", JSONObject().put("key", player.playerId).put("name", player.displayName))
            } else {
                tell("unavailable", reason(task.exception))
            }
            then(task.isSuccessful)
        }
    }

    // What was earned

    /** Runs `work` if the player who earned it is the one signed in at this moment. */
    private fun sending(sent: JSONObject, work: () -> Task<*>) {
        val ticket = sent.getInt("ticket")
        players.currentPlayerId.addOnCompleteListener { task ->
            if (!task.isSuccessful) {
                failed(ticket, task.exception)
            } else if (task.result != sent.getString("player")) {
                later(ticket, "another player")
            } else {
                work().addOnCompleteListener { done ->
                    if (done.isSuccessful) tell("taken", ticket) else failed(ticket, done.exception)
                }
            }
        }
    }

    private fun earned(sent: JSONObject) {
        val ticket = sent.getInt("ticket")
        val id = linternaAchievementIds[sent.getString("id")] ?: return refuse(ticket, "no id in the manifest")
        val target = sent.getLong("target")
        val done = sent.getBoolean("done")
        if (target <= 1) {
            if (!done) return tell("taken", ticket)
            return sending(sent) { achievements.unlockImmediate(id) }
        }
        // Google counts to 10,000 at most, and the last step is what unlocks it.
        val steps = target.coerceAtMost(MOST_STEPS)
        val reached = if (done) steps else (sent.getLong("progress") * steps / target).coerceAtMost(steps - 1)
        if (reached <= 0) return tell("taken", ticket)
        sending(sent) { achievements.setStepsImmediate(id, reached.toInt()) }
    }

    private fun scored(sent: JSONObject) {
        val id = linternaBoardIds[sent.getString("table")]
            ?: return refuse(sent.getInt("ticket"), "no id in the manifest")
        sending(sent) { boards.submitScoreImmediate(id, sent.getLong("score")) }
    }

    private fun later(ticket: Int, why: String) = tell("later", JSONObject().put("ticket", ticket).put("why", why))

    private fun refuse(ticket: Int, why: String) = tell("refused", JSONObject().put("ticket", ticket).put("why", why))

    private fun failed(ticket: Int, error: Exception?) = when {
        code(error) == GamesClientStatusCodes.ACHIEVEMENT_UNLOCKED -> tell("taken", ticket)
        refused(error) -> refuse(ticket, reason(error))
        else -> later(ticket, reason(error))
    }

    /** Whether it can't work until the game or its setup in Play Console is changed. */
    private fun refused(error: Exception?) = code(error) in listOf(
        CommonStatusCodes.DEVELOPER_ERROR,
        GamesClientStatusCodes.APP_MISCONFIGURED,
        GamesClientStatusCodes.GAME_NOT_FOUND,
        GamesClientStatusCodes.LICENSE_CHECK_FAILED,
        GamesClientStatusCodes.ACHIEVEMENT_UNKNOWN,
        GamesClientStatusCodes.ACHIEVEMENT_NOT_INCREMENTAL,
    )

    // Google's screens and lists

    private fun show(name: String, table: String) {
        val intent = when (name) {
            "boards" -> boards.allLeaderboardsIntent
            "board" -> linternaBoardIds[table]?.let { boards.getLeaderboardIntent(it) }
            "achievements" -> achievements.achievementsIntent
            else -> null
        } ?: return ended("show", "unavailable")
        intent.addOnCompleteListener { task ->
            if (closed) return@addOnCompleteListener
            if (!task.isSuccessful) return@addOnCompleteListener ended("show", outcome(task.exception))
            covered = true
            tell("covered", true)
            screen.launch(task.result)
            ended("show", "done")
        }
    }

    private fun outcome(error: Exception?) =
        if (code(error) == CommonStatusCodes.SIGN_IN_REQUIRED) "unavailable" else "failed"

    /** `first` is false for the one more try after the player let the game see their friends. */
    private fun load(list: JSONObject, first: Boolean) {
        val kind = list.getString("list")
        if (kind == "friend_list") {
            return listed(players.loadFriends(MOST_ROWS, false), list, first) { data ->
                val friends = data.get() ?: return@listed JSONArray()
                val rows = JSONArray()
                friends.forEach { rows.put(JSONObject().put("name", it.displayName)) }
                friends.release()
                rows
            }
        }
        val id = linternaBoardIds[list.optString("table")] ?: return none(list, "unavailable")
        val span = LeaderboardVariant.TIME_SPAN_ALL_TIME
        val everyone = LeaderboardVariant.COLLECTION_PUBLIC
        players.currentPlayerId.addOnCompleteListener { me ->
            if (!me.isSuccessful) return@addOnCompleteListener none(list, outcome(me.exception))
            val scores = when (kind) {
                "around" -> boards.loadPlayerCenteredScores(id, span, everyone, MOST_ROWS)
                "friends" -> boards.loadTopScores(id, span, LeaderboardVariant.COLLECTION_FRIENDS, MOST_ROWS)
                else -> boards.loadTopScores(id, span, everyone, MOST_ROWS)
            }
            listed(scores, list, first) { data ->
                val found = data.get() ?: return@listed JSONArray()
                val rows = JSONArray()
                found.scores.forEach {
                    rows.put(
                        JSONObject().put("rank", it.displayRank).put("name", it.scoreHolderDisplayName)
                            .put("score", it.displayScore).put("you", it.scoreHolder?.playerId == me.result)
                    )
                }
                found.release()
                rows
            }
        }
    }

    private fun <T> listed(task: Task<T>, list: JSONObject, first: Boolean, rows: (T) -> JSONArray) {
        task.addOnCompleteListener { done ->
            val error = done.exception
            when {
                closed -> Unit
                done.isSuccessful ->
                    tell("rows", JSONObject().put("ticket", list.getInt("ticket")).put("rows", rows(done.result)))
                first && error is FriendsResolutionRequiredException -> {
                    asked = list
                    consent.launch(IntentSenderRequest.Builder(error.resolution.intentSender).build())
                }
                error is FriendsResolutionRequiredException -> none(list, "denied")
                else -> none(list, outcome(error))
            }
        }
    }

    private companion object {
        const val MOST_STEPS = 10_000L
        const val MOST_ROWS = 25
    }
}

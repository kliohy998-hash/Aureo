package PKG

import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import org.json.JSONArray
import org.json.JSONObject

/**
 * What waits for Allow or Cancel, as notifications. They are there only while the app is not in
 * front, where a card says the same, and go as soon as one of the two is answered.
 */
object PilotAsks {
    private const val TAG = "ask"
    /** So long out of front before they come: a permission dialog hides the app for a moment too. */
    private const val AFTER_MS = 500L
    /** Tells this run of the app from an earlier one, whose numbers began at the same place. */
    private val run = System.currentTimeMillis()
    private var open = listOf<JSONObject>()
    private val shown = mutableSetOf<Int>()
    private var fresh = true
    private val post = Runnable { show() }

    /** On the main thread, as everything here. */
    fun set(all: JSONArray) {
        open = (0 until all.length()).map { all.getJSONObject(it) }
        sync()
    }

    fun sync() {
        Pilot.main.removeCallbacks(post)
        val notices = Pilot.app.getSystemService(NotificationManager::class.java)
        if (fresh) {
            // What an earlier run left behind can be answered by nobody.
            fresh = false
            notices.activeNotifications.filter { it.tag == TAG }.forEach { notices.cancel(TAG, it.id) }
        }
        val there = if (Pilot.atHome()) emptySet() else open.map { number(it) }.toSet()
        (shown - there).forEach { notices.cancel(TAG, it) }
        shown.retainAll(there)
        if (!Pilot.atHome() && open.any { number(it) !in shown }) Pilot.main.postDelayed(post, AFTER_MS)
    }

    private fun number(ask: JSONObject) = (ask.getString("id").toLong() % 1_000_000L).toInt()

    private fun show() {
        if (Pilot.atHome()) return
        val c = Pilot.app
        if (Build.VERSION.SDK_INT >= 33 && !Pilot.allowed("android.permission.POST_NOTIFICATIONS")) return
        for (ask in open) {
            if (!shown.add(number(ask))) continue
            c.getSystemService(NotificationManager::class.java).notify(TAG, number(ask), notice(c, ask))
        }
    }

    private fun notice(c: Context, ask: JSONObject): Notification {
        val title = ask.getString("title")
        val text = ask.getString("text")
        val offer = ask.optBoolean("offer")
        val tap = c.packageManager.getLaunchIntentForPackage(c.packageName) ?: Intent()
        tap.putExtra("go", ask.getString("go"))
        val b = PilotNotice.builder(c, "aureo_asks", "Questions to allow something", NotificationManager.IMPORTANCE_HIGH)
            .setSmallIcon(com.aureo.ai.R.drawable.ic_stat_aureo).setContentTitle(title)
            .setStyle(Notification.BigTextStyle().bigText(text.ifEmpty { title }))
            .setContentText(text)
            .setContentIntent(PendingIntent.getActivity(c, 2_000_000 + number(ask), tap, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            .setVisibility(Notification.VISIBILITY_PRIVATE).setOnlyAlertOnce(true).setAutoCancel(false)
        b.addAction(action(c, ask, "no", if (offer) "Not now" else "Cancel"))
        if (ask.optBoolean("always")) b.addAction(action(c, ask, "always", "Always allow"))
        b.addAction(action(c, ask, "yes", if (offer) "Open" else "Allow"))
        return b.build()
    }

    @Suppress("DEPRECATION")
    private fun action(c: Context, ask: JSONObject, say: String, label: String): Notification.Action {
        val id = ask.getString("id")
        val intent = Intent(c, PilotNoticeTap::class.java).setAction("decide:$run:$id:$say")
            .putExtra("what", "decide").putExtra("go", ask.getString("go")).putExtra("say", "$say $id").putExtra("run", run)
        val tap = PendingIntent.getBroadcast(c, 0, intent, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val b = Notification.Action.Builder(0, label, tap)
        // On a locked phone only no can be said without unlocking it.
        if (say != "no" && Build.VERSION.SDK_INT >= 31) b.setAuthenticationRequired(true)
        return b.build()
    }

    fun tapped(c: Context, go: String, say: String, from: Long) {
        val yes = !say.startsWith("no ")
        // Flora cannot say yes to the app: a gesture of hers may land where this slid in.
        if (yes && PilotOverlay.gesturing()) return
        if (yes && Build.VERSION.SDK_INT < 31 && Pilot.locked()) return Pilot.openApp(go)
        // The work it asked for ended together with the app.
        if (from != run) {
            sync()
            return Pilot.openApp(go)
        }
        val id = say.substringAfter(' ')
        // Gone at once; the app takes a moment.
        c.getSystemService(NotificationManager::class.java).cancel(TAG, (id.toLong() % 1_000_000L).toInt())
        Pilot.push("decide", "say", say)
    }
}

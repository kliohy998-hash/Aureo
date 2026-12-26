package PKG

/** Speaking with the voice chosen in the app. Each `say` ends in one `spoke`. */
object PilotVoice {
    private var speaking = false
    private var mayCut = false
    private var generation = 0
    /** It can be heard, as opposed to being made ready. */
    @Volatile private var sounding = false
    @Volatile private var now = ""
    @Volatile private var before = ""
    private var ended = 0L
    /** How long it lets somebody finish who is in the middle of a sentence. */
    private const val POLITE_MS = 5_000L
    private var watchdog: Runnable? = null
    /** Sentences said after the one that is being spoken. */
    private val queue = ArrayDeque<Pair<String, Boolean>>()

    /** `after`: when something is being said, wait for its end instead of cutting it off.
     *  `cut`: the person may cut in by speaking. */
    fun say(text: String, after: Boolean, cut: Boolean) {
        Pilot.main.post {
            if (after && speaking) {
                queue.addLast(text to cut)
                return@post
            }
            hush()
            begin(text, cut)
        }
    }

    private fun begin(text: String, cut: Boolean) {
        PilotEars.quiet()
        speaking = true
        mayCut = cut
        if (text.isBlank()) {
            finish()
            return
        }
        val mine = generation
        before = if (android.os.SystemClock.elapsedRealtime() - ended < 3_000L) now else ""
        now = text
        watchdog = Runnable { if (mine == generation) finish() }
        Pilot.main.postDelayed(watchdog!!, (20_000L + text.length * 150L).coerceAtMost(600_000L))
        speak(text, mine, android.os.SystemClock.elapsedRealtime() + POLITE_MS)
    }

    private fun speak(text: String, mine: Int, latest: Long) {
        if (mine != generation) return
        if (PilotLine.hearing() && android.os.SystemClock.elapsedRealtime() < latest) {
            Pilot.main.postDelayed({ speak(text, mine, latest) }, 150)
            return
        }
        AureoVoice.say(
            Pilot.app, AureoVoice.PILOT, text, fresh = true,
            started = {
                if (mine == generation) {
                    sounding = true
                    if (mayCut) PilotCut.start()
                }
            },
            done = { if (mine == generation) finish() },
        )
    }

    fun busy() = speaking

    fun sounds() = sounding

    fun mayCut() = mayCut

    /** What it says, and what it said just before, which may still hang in the room. */
    fun words() = "$before $now"

    fun stop() {
        Pilot.main.post { hush() }
    }

    /** Main thread only. The ears open now; an answer follows soon, so the voice gets ready for it. */
    fun silence() {
        hush()
        AureoVoice.warm(Pilot.app)
    }

    /** Whoever waits for the end of the sentence still hears of it. */
    private fun hush() {
        val unsaid = queue.size
        queue.clear()
        if (speaking) finish() else cut()
        repeat(unsaid) { Pilot.push("spoke") }
    }

    private fun cut() {
        generation++
        PilotCut.stop()
        speaking = false
        sounding = false
        ended = android.os.SystemClock.elapsedRealtime()
        watchdog?.let { Pilot.main.removeCallbacks(it) }
        AureoVoice.stop(AureoVoice.PILOT)
    }

    private fun finish() {
        if (!speaking) return
        cut()
        Pilot.push("spoke")
        queue.removeFirstOrNull()?.let { begin(it.first, it.second) }
    }
}

package PKG

/**
 * Who has the word in a conversation: when somebody begins to speak, when they are done, and whether
 * it was only the pilot's own voice coming back. Pure rules, fed piece by piece with how sure the
 * phone is that a voice is heard.
 */
class PilotTurns {
    enum class Step { NONE, BEGAN, ENDED }

    /** Somebody speaks. */
    var open = false
        private set
    /** The pilot was talking when they began. */
    var over = false
        private set
    private var began = 0L
    private var voiced = 0L
    private val last = ArrayDeque<Boolean>()
    /** How loud what is left of her own voice was in the last seconds. */
    private val echo = ArrayDeque<Float>()

    /**
     * `sure` from 0 to 1 and `loud` (the square root of the mean square) for this piece, `hers` while the
     * pilot talks, `words` as understood so far.
     */
    fun hear(sure: Float, loud: Float, now: Long, hers: Boolean, words: String): Step {
        if (open) {
            if (sure >= STAYS) voiced = now
            if (now - voiced < patience(words, over) && now - began < LONGEST) return Step.NONE
            reset()
            return Step.ENDED
        }
        // What is left of her own voice sounds like a voice too, so more is asked for meanwhile.
        if (!hers) echo.clear()
        last.addLast(if (hers) sure >= SURE_OVER && echo.size >= LEARN && loud > maxOf(LEAST, own() * TIMES) else sure >= SURE)
        if (hers && sure >= SURE) {
            echo.addLast(loud)
            if (echo.size > KNOWN) echo.removeFirst()
        }
        while (last.size > if (hers) WINDOW_OVER else WINDOW) last.removeFirst()
        if (last.count { it } < if (hers) ENOUGH_OVER else ENOUGH) return Step.NONE
        open = true
        over = hers
        began = now
        voiced = now
        last.clear()
        return Step.BEGAN
    }

    /** Louder than nearly all of it. */
    private fun own() = echo.sorted()[(echo.size - 1) * 85 / 100]

    fun reset() {
        open = false
        last.clear()
    }

    companion object {
        /** One piece is 32 ms. */
        private const val SURE = 0.5f
        private const val SURE_OVER = 0.7f
        private const val STAYS = 0.35f
        private const val WINDOW = 7
        private const val ENOUGH = 4
        private const val WINDOW_OVER = 10
        private const val ENOUGH_OVER = 5
        /** Pieces of her own voice that are kept, and those that must be known first. */
        private const val KNOWN = 90
        private const val LEARN = 10
        private const val TIMES = 1.8f
        private const val LEAST = 0.004f
        private const val LONGEST = 45_000L

        private const val SHORT_MS = 550L
        private const val DONE_MS = 850L
        private const val BLANK_MS = 1_300L
        private const val OPEN_MS = 1_900L

        /** Whole sentences that need nothing after them. */
        private val WHOLE = ("stop|stop it|wait|no|no no|yes|yeah|okay|ok|cancel|hold on|never mind|thanks|thank you|go on|continue|done|" +
            "ruko|ruk jao|bas|haan|nahi|nahin|theek hai|rehne do|aage badho|" +
            "रुको|रुक जाओ|बस|हाँ|हां|नहीं|ठीक है|रहने दो|आगे बढ़ो").split('|').toSet()
        /** After these somebody only thinks of the next word. */
        private val LEADS = ("and|or|but|to|the|a|an|for|with|of|in|on|at|from|then|that|is|my|your|his|her|because|so|if|when|about|like|um|uh|" +
            "send|call|open|write|say|tell|search|find|play|message|" +
            "aur|ya|lekin|par|ko|ka|ki|ke|se|me|mein|phir|ki|agar|toh|to|matlab|" +
            "और|या|लेकिन|पर|को|का|की|के|से|में|फिर|कि|अगर|तो|मतलब").split('|').toSet()
        /** They end or hold what she does, so they count also when she said such a word herself. */
        private val HALTS = ("stop|wait|no|cancel|hold|flora|listen|ruko|ruk|bas|nahi|nahin|suno|रुको|रुक|बस|नहीं|सुनो|फ्लोरा").split('|').toSet()

        fun plain(words: String): List<String> =
            words.lowercase().map { if (it.isLetterOrDigit() || Character.getType(it) in MARKS) it else ' ' }.joinToString("")
                .split(' ').filter { it.isNotEmpty() }

        private val MARKS = setOf(Character.NON_SPACING_MARK.toInt(), Character.COMBINING_SPACING_MARK.toInt())

        /** How long a silence is still part of the sentence. */
        fun patience(words: String, over: Boolean = false): Long {
            val all = plain(words)
            return when {
                all.isEmpty() -> BLANK_MS
                all.joinToString(" ") in WHOLE || all.all { it == all[0] } && all[0] in WHOLE -> SHORT_MS
                all.last() in LEADS -> OPEN_MS
                over && all.size <= 2 -> BLANK_MS
                else -> DONE_MS
            }
        }

        /** Whether these words are the person's, although the pilot was just saying `hers`. */
        fun counts(heard: String, hers: String): Boolean {
            val all = plain(heard)
            if (all.isEmpty()) return false
            if (hers.isBlank()) return true
            val own = plain(hers)
            if (all.size <= 3 && all.any { it in HALTS } && !holds(own, all)) return true
            if (holds(own, all)) return false
            // "... when it swims stop": the last word follows on nothing she says.
            if (all.size in 2..6 && all.last() in HALTS && !holds(own, all.takeLast(2))) return true
            // "No, the second one" is a correction, whatever she named herself.
            if (all[0] in HALTS && all[0] !in own) return true
            // Half understood, her sentence comes back with pieces of words, or with others that sound alike.
            val said = all.joinToString("")
            if (all.size <= 2) return all.none { it in own } && said !in own.joinToString("")
            return apart(said, own.joinToString("")) > said.length * 45 / 100
        }

        /** What the person said, without the end of her own sentence that was caught with it. */
        fun yours(heard: String, hers: String): String {
            val own = plain(hers)
            val parts = heard.trim().split(Regex("\\s+"))
            for (n in parts.size - 1 downTo 2) {
                val first = plain(parts.take(n).joinToString(" "))
                if (first.isNotEmpty() && holds(own, first)) return parts.drop(n).joinToString(" ")
            }
            return heard.trim()
        }

        /** How many letters have to change until `part` stands somewhere in `whole`. */
        private fun apart(part: String, whole: String): Int {
            var row = IntArray(whole.length + 1)
            for (i in 1..part.length) {
                val next = IntArray(whole.length + 1)
                next[0] = i
                for (j in 1..whole.length) {
                    next[j] = minOf(row[j - 1] + if (part[i - 1] == whole[j - 1]) 0 else 1, row[j] + 1, next[j - 1] + 1)
                }
                row = next
            }
            return row.min()
        }

        /** These words stand in this order in what she says. A lone word of command does not count as that. */
        private fun holds(own: List<String>, all: List<String>): Boolean {
            if (all.size == 1 && all[0] in HALTS) return false
            return own.windowed(all.size).any { it == all }
        }
    }
}

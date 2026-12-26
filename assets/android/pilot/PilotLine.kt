package PKG

import android.annotation.SuppressLint
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.media.audiofx.NoiseSuppressor
import android.os.Build
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import com.k2fsa.sherpa.onnx.Vad
import com.k2fsa.sherpa.onnx.VadModelConfig
import java.io.File
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlin.math.sqrt

/**
 * One open line for a whole conversation. The microphone stays on while the pilot thinks, works and
 * talks; a small model on the phone tells when somebody speaks, and only then the recogniser gets to
 * hear it, from a moment before the first word. So nothing said between two rounds is lost, and the
 * person can cut in at any time.
 *
 * Each sentence ends in one `heard`. `silence` comes when words were awaited and none came, `line`
 * when the line was opened or closed. From Android 13 on; before that `PilotEars` listens in rounds.
 */
object PilotLine {
    private const val RATE = 16_000
    /** 32 ms, as the model wants it. */
    private const val PIECE = 512
    /** What was heard before the voice was noticed: about a second. */
    private const val BEFORE = 32
    private const val BEFORE_OVER = 14
    /** Awaited words come within this, or `silence` is told. */
    private const val AWAIT_MS = 9_000L
    /** Her voice hangs in the room, and in the sound output, a little longer than it is spoken. */
    private const val TAIL_MS = 450L
    /** Nobody spoke and nothing was asked of the line for so long. */
    private const val IDLE_MS = 180_000L
    /** The recogniser never came back with an end. */
    private const val STUCK_MS = 6_000L
    /** Sentences in a row that the recogniser refused before the line is given up. */
    private const val REFUSED = 3
    /** Rounds of the recogniser for one sentence. */
    private const val MOST = 8
    /** How loud she is while somebody may be cutting in. */
    private const val QUIET = 0.22f

    /** A sentence on its way to the recogniser. Main thread only, but for `sound`. */
    private class Said(val over: Boolean, val awaited: Boolean, val hers: String) {
        val sound = LinkedBlockingQueue<ByteArray>()
        @Volatile var ended = false
        var endedAt = 0L
        /** What earlier rounds of the recogniser made of it. */
        var before = ""
        var part = ""
        var rounds = 0
        /** Her voice fell silent for it. */
        var cut = false
        fun words() = listOf(before, part).filter { it.isNotBlank() }.joinToString(" ")
    }

    @Volatile var on = false
        private set
    @Volatile private var turn = 0
    @Volatile private var words = ""
    @Volatile private var hersUntil = 0L
    @Volatile private var used = 0L
    @Volatile private var said: Said? = null
    private val next = ArrayDeque<Said>()
    private var recognizer: SpeechRecognizer? = null
    private var owner: android.content.Context? = null
    private var round = 0
    private var refused = 0
    /** Words are awaited, and until when. */
    @Volatile private var awaited = false
    private var until = 0L
    /** A task goes on meanwhile, and the bar shows it until something is said. */
    private var beside = false
    @Volatile private var broken = false
    private var quieter: AudioFocusRequest? = null

    fun fits() = Build.VERSION.SDK_INT >= 33 && !broken && Pilot.mayListen() && PilotCall.fits(Pilot.app) &&
        AcousticEchoCanceler.isAvailable() && SpeechRecognizer.isRecognitionAvailable(Pilot.app)

    /** False where this phone cannot do it. From any thread. */
    @Synchronized
    fun open(): Boolean {
        if (on) return true
        if (!fits() || Pilot.locked() || inCall()) return false
        on = true
        used = SystemClock.elapsedRealtime()
        val mine = ++turn
        thread(name = "pilot-line") {
            try {
                android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_AUDIO)
                run(mine)
            } catch (e: Throwable) {
                android.util.Log.w("PilotLine", "closed", e)
                broken = true
            }
            Pilot.main.post { if (mine == turn) close() }
        }
        return true
    }

    /** From any thread. */
    fun close() {
        Pilot.main.post {
            if (!on) return@post
            on = false
            turn++
            val waits = awaited || said?.cut == true
            forget()
            loud()
            if (waits) Pilot.push("silence")
            Pilot.push("line", "on", false)
        }
    }

    /** Main thread only. Someone is to say something now; the bar shows it unless a task goes on. */
    fun await(beside: Boolean) {
        val now = SystemClock.elapsedRealtime()
        used = now
        this.beside = beside
        awaited = true
        until = now + AWAIT_MS
        quieten()
        Pilot.push("listening")
        if (!beside) PilotPill.show("listening", said?.words().orEmpty())
        Pilot.main.postDelayed({ late() }, AWAIT_MS + 50)
    }

    /** Somebody is in the middle of a sentence. */
    fun hearing() = on && said?.let { !it.ended && !it.over && it.words().isNotBlank() } == true

    /** Main thread only. Nobody waits for words any more; what is said is still heard. */
    fun rest() {
        awaited = false
        loud()
    }

    private fun late() {
        if (!on || !awaited || said != null) return
        if (SystemClock.elapsedRealtime() < until) return
        rest()
        Pilot.push("silence")
    }

    private fun inCall() = Pilot.app.getSystemService(AudioManager::class.java).mode != AudioManager.MODE_NORMAL

    /** A film or a song talks too. Then only words with her name count, unless an answer is awaited. */
    private fun elsewhere() = !PilotVoice.busy() && SystemClock.elapsedRealtime() > hersUntil && PilotEars.playing()

    /** A song goes on more quietly while words are awaited. */
    private fun quieten() {
        if (quieter != null) return
        quieter = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK).setAudioAttributes(
            AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANT).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build(),
        ).build().also { Pilot.app.getSystemService(AudioManager::class.java).requestAudioFocus(it) }
    }

    private fun loud() {
        quieter?.let { Pilot.app.getSystemService(AudioManager::class.java).abandonAudioFocusRequest(it) }
        quieter = null
    }

    // The microphone, on a thread of its own.

    private fun model(): Vad {
        val file = File(Pilot.app.noBackupFilesDir, "voice-now.onnx")
        val bytes = Pilot.app.assets.open("aureo/call/vad.onnx").use { it.readBytes() }
        if (!file.exists() || file.length() != bytes.size.toLong()) file.writeBytes(bytes)
        return Vad(VadModelConfig().apply { sileroVadModelConfig.model = file.absolutePath })
    }

    @SuppressLint("MissingPermission", "NewApi")
    private fun run(mine: Int) {
        val mono = AudioFormat.CHANNEL_IN_MONO
        val pcm = AudioFormat.ENCODING_PCM_16BIT
        val least = AudioRecord.getMinBufferSize(RATE, mono, pcm)
        val vad = model()
        val audio = Pilot.app.getSystemService(AudioManager::class.java)
        // Others that listen already do not count; one that begins now needs the microphone more.
        val others = audio.activeRecordingConfigurations.size
        val record = AudioRecord.Builder().setAudioSource(MediaRecorder.AudioSource.VOICE_COMMUNICATION)
            .setAudioFormat(AudioFormat.Builder().setSampleRate(RATE).setChannelMask(mono).setEncoding(pcm).build())
            .setBufferSizeInBytes(maxOf(least * 2, RATE * 2)).setPrivacySensitive(false).build()
        var echo: AcousticEchoCanceler? = null
        var noise: NoiseSuppressor? = null
        try {
            check(record.state == AudioRecord.STATE_INITIALIZED) { "no microphone" }
            echo = AcousticEchoCanceler.create(record.audioSessionId)?.apply { enabled = true }
            noise = if (NoiseSuppressor.isAvailable()) NoiseSuppressor.create(record.audioSessionId)?.apply { enabled = true } else null
            record.startRecording()
            val rules = PilotTurns()
            val last = ArrayDeque<ByteArray>()
            var now: Said? = null
            var count = 0
            val piece = ShortArray(PIECE)
            while (mine == turn) {
                var got = 0
                while (got < PIECE) {
                    val n = record.read(piece, got, PIECE - got)
                    check(n > 0) { "microphone $n" }
                    got += n
                }
                val at = SystemClock.elapsedRealtime()
                // Once a second: a call, another app that records, a dark screen, or nobody there.
                if (++count % 31 == 0 && (inCall() || Pilot.locked() || audio.activeRecordingConfigurations.size > others + 1 || idle(at))) return
                val busy = PilotVoice.sounds()
                if (busy) hersUntil = at + TAIL_MS
                val hers = at < hersUntil
                if (busy && !PilotVoice.mayCut()) {
                    // Her own voice must never answer a question for leave.
                    rules.reset()
                    last.clear()
                    now?.let { end(it) }
                    now = null
                    continue
                }
                val sound = FloatArray(PIECE) { piece[it] / 32768f }
                val bytes = bytes(piece)
                last.addLast(bytes)
                if (last.size > BEFORE) last.removeFirst()
                val sure = vad.compute(sound)
                val level = sqrt(sound.sumOf { (it * it).toDouble() } / PIECE).toFloat()
                when (rules.hear(sure, level, at, hers, words)) {
                    PilotTurns.Step.BEGAN -> {
                        words = ""
                        now = Said(hers, awaited, PilotVoice.words()).also { s ->
                            // While she talks, less of what came before: that was her.
                            last.drop(if (hers) maxOf(0, last.size - BEFORE_OVER) else 0).forEach { s.sound.add(it) }
                            Pilot.main.post { if (mine == turn) begin(s) }
                        }
                    }
                    PilotTurns.Step.ENDED -> {
                        now?.let { it.sound.add(bytes); end(it) }
                        now = null
                    }
                    else -> now?.sound?.add(bytes)
                }
                if (now != null && count % 3 == 0) Pilot.main.post { PilotPill.level((level * 12f).coerceIn(0f, 1f)) }
            }
        } finally {
            echo?.release()
            noise?.release()
            try {
                record.stop()
            } catch (e: IllegalStateException) {
            }
            record.release()
            vad.release()
        }
    }

    private fun idle(at: Long): Boolean {
        val quiet = at - used
        // "Hey Flora" listens on for less while a song is on.
        return !awaited && said == null && !PilotSwitch.busy() && (quiet > IDLE_MS || quiet > 8_000L && PilotCall.wanted() && PilotEars.playing())
    }

    private fun end(s: Said) {
        s.ended = true
        Pilot.main.post { if (s.endedAt == 0L) s.endedAt = SystemClock.elapsedRealtime() }
    }

    private fun bytes(piece: ShortArray): ByteArray {
        val out = ByteArray(piece.size * 2)
        for (i in piece.indices) {
            out[2 * i] = piece[i].toInt().toByte()
            out[2 * i + 1] = (piece[i].toInt() shr 8).toByte()
        }
        return out
    }

    // The sentences, on the main thread.

    private fun begin(s: Said) {
        used = SystemClock.elapsedRealtime()
        // One at a time: the recogniser is still busy with the end of the one before.
        if (said != null) {
            next.addLast(s)
            return
        }
        said = s
        // She lowers her voice at once, and falls silent when it really is the person.
        if (s.over) AureoVoice.lower(QUIET)
        hand(s)
    }

    private fun drop() {
        try {
            recognizer?.destroy()
        } catch (e: Exception) {
        }
        recognizer = null
        owner = null
    }

    private fun forget() {
        round++
        said = null
        next.clear()
        awaited = false
        AureoVoice.lower(1f)
        try {
            recognizer?.cancel()
        } catch (e: Exception) {
        }
    }

    /** Lets the recogniser hear the sentence, or what is left of it. */
    @SuppressLint("NewApi")
    private fun hand(s: Said) {
        val mine = ++round
        try {
            val context = PilotService.instance ?: Pilot.app
            if (owner !== context) drop()
            val r = recognizer ?: SpeechRecognizer.createSpeechRecognizer(context).also {
                recognizer = it
                owner = context
            }
            val (reader, writer) = ParcelFileDescriptor.createPipe()
            r.setRecognitionListener(listener(s, mine))
            r.startListening(
                Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                    .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                    .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                    .putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, Pilot.app.packageName)
                    // When a sentence is over is decided here.
                    .putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS, 4_000L)
                    .putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_POSSIBLY_COMPLETE_SILENCE_LENGTH_MILLIS, 4_000L)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, reader)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT, 1)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING, AudioFormat.ENCODING_PCM_16BIT)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, RATE),
            )
            thread(name = "pilot-line-out", isDaemon = true) {
                try {
                    ParcelFileDescriptor.AutoCloseOutputStream(writer).use { out ->
                        while (mine == round) {
                            val piece = s.sound.poll(50, TimeUnit.MILLISECONDS)
                            if (piece != null) out.write(piece) else if (s.ended) break
                        }
                    }
                } catch (e: Exception) {
                    // The recogniser has heard enough and closed its end.
                }
                Pilot.main.postDelayed({
                    if (mine == round && s.ended) try {
                        r.stopListening()
                    } catch (e: Exception) {
                    }
                    try {
                        reader.close()
                    } catch (e: Exception) {
                    }
                }, 200)
            }
            watch(s, mine)
        } catch (e: Exception) {
            refuse(s)
        }
    }

    /** Some recognisers die without saying anything. */
    private fun watch(s: Said, mine: Int) {
        Pilot.main.postDelayed({
            if (mine == round && said === s) {
                if (s.endedAt != 0L && SystemClock.elapsedRealtime() - s.endedAt > STUCK_MS) {
                    drop()
                    over(s)
                } else watch(s, mine)
            }
        }, 1_000)
    }

    private fun refuse(s: Said) {
        drop()
        if (++refused >= REFUSED) {
            // This recogniser does not take sound that is handed to it.
            broken = true
            close()
            return
        }
        over(s)
    }

    /** One round of the recogniser is over; the sentence may still go on. */
    private fun part(s: Said) {
        s.before = s.words()
        s.part = ""
        if (s.ended && s.sound.isEmpty() || ++s.rounds > MOST) over(s) else hand(s)
    }

    private fun over(s: Said) {
        round++
        if (said === s) said = null
        words = ""
        used = SystemClock.elapsedRealtime()
        AureoVoice.lower(1f)
        val whole = s.words()
        val mine = s.cut || !s.over || PilotTurns.counts(whole, s.hers)
        val all = if (s.over) PilotTurns.yours(whole, s.hers) else whole
        val named = PilotCall.names(all)
        val ask = PilotCall.request(all)
        val meant = all.isNotBlank() && mine && (named || s.awaited || awaited || s.cut || !elsewhere())
        val behind = next.removeFirstOrNull()
        if (meant && ask.isBlank()) {
            // Only her name: she listens.
            PilotVoice.stop()
            Pilot.push("wake")
            await(false)
        } else if (meant) {
            val waits = awaited
            rest()
            Pilot.push("heard", "text", ask)
            // The buttons of a question stay when it was said beside it.
            if (waits && !beside || !PilotPill.asks()) PilotPill.show("thinking", ask)
        } else {
            if (PilotPill.listens() && !awaited) PilotPill.show("thinking", "")
            if (s.cut) Pilot.push("silence")
            else if (awaited) {
                // It was nothing; the time to say something begins anew.
                until = used + AWAIT_MS
                Pilot.main.postDelayed({ late() }, AWAIT_MS + 50)
            }
        }
        behind?.let { begin(it) }
    }

    private fun listener(s: Said, mine: Int) = object : RecognitionListener {
        private fun read(b: Bundle?) = b?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty()

        override fun onResults(results: Bundle?) {
            if (mine != round) return
            refused = 0
            s.part = read(results).ifBlank { s.part }
            words = s.words()
            part(s)
        }

        override fun onPartialResults(partialResults: Bundle?) {
            if (mine != round) return
            s.part = read(partialResults).ifBlank { return }
            refused = 0
            words = s.words()
            val all = if (s.over) PilotTurns.yours(words, s.hers) else words
            if (s.over && !s.cut) {
                if (!PilotTurns.counts(words, s.hers)) return
                s.cut = true
                // Told first, so that what she was saying is kept.
                Pilot.push("cut")
                PilotVoice.stop()
            } else if (!s.awaited && !awaited && !PilotCall.names(all) && elsewhere()) return
            val ask = PilotCall.request(all)
            if (ask.isBlank()) return
            Pilot.push("partial", "text", ask)
            // The buttons of a question stay where they are.
            if (!PilotPill.asks() && !PilotPill.listens()) PilotPill.show("listening", ask)
            PilotPill.heard(ask)
        }

        override fun onError(error: Int) {
            if (mine != round) return
            when (error) {
                SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> {
                    refused = 0
                    if (s.ended) over(s) else part(s)
                }
                SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> {
                    broken = true
                    close()
                }
                SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT, SpeechRecognizer.ERROR_SERVER -> {
                    drop()
                    over(s)
                }
                else -> if (s.words().isNotBlank()) {
                    drop()
                    over(s)
                } else refuse(s)
            }
        }

        override fun onReadyForSpeech(params: Bundle?) {}
        override fun onBeginningOfSpeech() {}
        override fun onRmsChanged(rmsdB: Float) {}
        override fun onBufferReceived(buffer: ByteArray?) {}
        override fun onEndOfSpeech() {}
        override fun onEvent(eventType: Int, params: Bundle?) {}
    }
}

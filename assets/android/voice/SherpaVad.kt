package com.k2fsa.sherpa.onnx

// The classes that libsherpa-onnx-jni.so 1.13.8 reads by name to tell a voice from other sound, after
// the project's own Vad.kt (https://github.com/k2-fsa/sherpa-onnx, Apache-2.0). Names and types must
// stay as they are: the library looks them up, and a missing one makes it fail.

class SileroVadModelConfig {
    @JvmField var model = ""
    @JvmField var threshold = 0.5f
    @JvmField var minSilenceDuration = 0.25f
    @JvmField var minSpeechDuration = 0.25f
    @JvmField var windowSize = 512
    @JvmField var maxSpeechDuration = 5f
}

class TenVadModelConfig {
    @JvmField var model = ""
    @JvmField var threshold = 0.5f
    @JvmField var minSilenceDuration = 0.25f
    @JvmField var minSpeechDuration = 0.25f
    @JvmField var windowSize = 256
    @JvmField var maxSpeechDuration = 5f
}

class VadModelConfig {
    @JvmField var sileroVadModelConfig = SileroVadModelConfig()
    @JvmField var tenVadModelConfig = TenVadModelConfig()
    @JvmField var sampleRate = 16000
    @JvmField var numThreads = 1
    @JvmField var provider = "cpu"
    @JvmField var debug = false
}

/** Opened from a file on the phone. */
class Vad(config: VadModelConfig) {
    private var ptr: Long

    init {
        System.loadLibrary("sherpa-onnx-jni")
        ptr = newFromFile(config)
        require(ptr != 0L) { "the model could not be opened" }
    }

    /** How sure it is, from 0 to 1, that these 512 samples hold a voice. */
    fun compute(samples: FloatArray): Float = compute(ptr, samples)

    fun release() {
        if (ptr != 0L) delete(ptr)
        ptr = 0
    }

    private external fun newFromFile(config: VadModelConfig): Long
    private external fun delete(ptr: Long)
    private external fun compute(ptr: Long, samples: FloatArray): Float
}

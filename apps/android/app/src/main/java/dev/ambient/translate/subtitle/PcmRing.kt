package dev.ambient.translate.subtitle

/**
 * P10 B8 bounded PCM ring buffer: PCM lives in memory only, the
 * capacity is fixed, and overflow DROPS OLDEST data (never grows, so
 * RAM is bounded by construction).
 */
class PcmRing(private val capacityFrames: Int = 16000) { // 1s @ 16k default

    private val buf = ShortArray(capacityFrames)
    private var head = 0
    private var size = 0
    private val lock = Any()

    var droppedFrames: Long = 0
        private set

    val capacity: Int get() = capacityFrames

    fun write(frames: ShortArray, count: Int = frames.size) {
        synchronized(lock) {
            if (count > capacity) {
                droppedFrames += (count - capacity)
                val offset = count - capacity
                writeAll(frames, offset, count)
                return
            }
            if (size + count > capacity) {
                val drop = size + count - capacity
                head = (head + drop) % capacity
                size -= drop
                droppedFrames += drop
            }
            for (i in 0 until count) {
                buf[(head + size + i) % capacity] = frames[i]
            }
            size += count
        }
    }

    private fun writeAll(frames: ShortArray, from: Int, to: Int) {
        size = 0
        head = 0
        for (i in from until to) buf[i - from] = frames[i]
        size = to - from
    }

    /** Read up to [max] frames; zero-copy none — returns a fresh array. */
    fun read(max: Int): ShortArray {
        synchronized(lock) {
            val n = minOf(max, size)
            if (n <= 0) return ShortArray(0)
            val out = ShortArray(n)
            for (i in 0 until n) {
                out[i] = buf[(head + i) % capacity]
            }
            head = (head + n) % capacity
            size -= n
            return out
        }
    }

    val available: Int get() = synchronized(lock) { size }
}

/**
 * P10 B8 linear resampler (48k -> 16k for the capture path). Keeps
 * the last input sample between calls so chunks concatenate cleanly.
 * Pure DSP, unit-tested against an analytic sine.
 */
class PcmResampler(private val inputRate: Int, private val outputRate: Int) {

    private var lastSample = 0.0
    private var pos = 0.0 // fractional position within input stream

    private val step = inputRate.toDouble() / outputRate.toDouble()

    fun process(input: ShortArray, count: Int = input.size): ShortArray {
        if (inputRate == outputRate) return input.copyOf(count)
        val out = ArrayList<Int>((count * outputRate / inputRate) + 8)
        var idx = 0
        while (pos < count) {
            val i0 = pos.toInt()
            val frac = pos - i0
            val s0 = if (i0 - 1 >= 0) input[i0 - 1].toDouble() else lastSample
            val s1 = if (i0 < count) input[i0].toDouble() else input[count - 1].toDouble()
            val v = s0 + (s1 - s0) * frac
            val clamped = v.coerceIn(-32768.0, 32767.0)
            out.add(clamped.toInt())
            pos += step
            idx++
        }
        pos -= count
        lastSample = if (count > 0) input[count - 1].toDouble() else lastSample
        val result = ShortArray(out.size)
        for (i in out.indices) result[i] = out[i].toShort()
        return result
    }

    fun reset() {
        lastSample = 0.0
        pos = 0.0
    }
}

package com.h1dr0n.tinyparley

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.MediaMuxer
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** Turns the recorded WAV (16 bit, mono) into AAC in an M4A file. */
object Encoder {
  fun encode(wav: File, out: File) = RandomAccessFile(wav, "r").use { f ->
    fun block(n: Int) = ByteBuffer.wrap(ByteArray(n).also(f::readFully)).order(ByteOrder.LITTLE_ENDIAN)
    val head = String(block(12).array(), Charsets.ISO_8859_1)
    check(head.startsWith("RIFF") && head.endsWith("WAVE")) { "unexpected recording format" }
    var rate = 0
    var left: Long
    while (true) {
      val h = block(8)
      val size = h.getInt(4).toLong() and 0xffffffffL
      val name = String(h.array(), 0, 4, Charsets.ISO_8859_1)
      if (name == "data") {
        left = minOf(size, f.length() - f.filePointer)
        break
      }
      val body = block(size.toInt())
      if (name == "fmt ") {
        check(body.getShort(2).toInt() == 1 && body.getShort(14).toInt() == 16) { "unexpected recording format" }
        rate = body.getInt(4)
      }
    }

    val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, rate, 1).apply {
      setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
      setInteger(MediaFormat.KEY_BIT_RATE, 96_000)
      setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, 1 shl 16)
    }
    val codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
    val muxer = MediaMuxer(out.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
    try {
      codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
      codec.start()
      val info = MediaCodec.BufferInfo()
      var track = -1
      var samples = 0L
      var fed = false
      while (true) {
        val i = if (fed) -1 else codec.dequeueInputBuffer(5_000)
        if (i >= 0) {
          val b = codec.getInputBuffer(i)!!
          val a = ByteArray(minOf(b.capacity().toLong(), left).toInt() / 2 * 2)
          f.readFully(a)
          b.put(a)
          left -= a.size
          fed = left < 2
          codec.queueInputBuffer(i, 0, a.size, samples * 1_000_000 / rate, if (fed) MediaCodec.BUFFER_FLAG_END_OF_STREAM else 0)
          samples += a.size / 2
        }
        val o = codec.dequeueOutputBuffer(info, if (fed) 5_000 else 0)
        if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
          track = muxer.addTrack(codec.outputFormat)
          muxer.start()
        } else if (o >= 0) {
          if (info.size > 0 && info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG == 0) {
            muxer.writeSampleData(track, codec.getOutputBuffer(o)!!, info)
          }
          codec.releaseOutputBuffer(o, false)
          if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
        }
      }
      codec.stop()
      muxer.stop()
    } finally {
      codec.release()
      runCatching { muxer.release() }
    }
  }
}

package com.h1dr0n.tinyparley

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.MediaRecorder
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.activity.result.ActivityResult
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.graphics.Insets
import androidx.core.view.WindowCompat
import java.io.File
import java.security.KeyStore
import java.util.Locale
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** What the native part asks of Android. Called from its threads, never from the main one, so waiting is fine. */
@SuppressLint("StaticFieldLeak") // the activity is let go in detach
object Phone {
  @Volatile lateinit var app: Context
  @Volatile private var activity: MainActivity? = null
  @Volatile var insets: Insets = Insets.NONE

  /** Language of the interface, for the notification. */
  @Volatile var vietnamese = false

  private val main = Handler(Looper.getMainLooper())

  init {
    System.loadLibrary("tiny_parley_lib")
  }

  @JvmStatic external fun init()

  /** The Stop button of the notification. */
  @JvmStatic external fun stopRecordings()

  @JvmStatic
  fun call(name: String, a: Array<String>): String? {
    when (name) {
      "prepare" -> prepare(a[0] == "1", a[1] == "1")
      "allow" -> allow(a[0] == "1", a[1] == "1")
      "unused" -> unused()
      "cancel" -> work { if (tickets > 0) { tickets--; jobs-- } }
      "hold" -> work { if (tickets > 0) tickets-- else jobs++ }
      "release" -> work { jobs-- }
      "ended" -> work { if (tickets == 0) { recording = false; uses = 0; endProjection() } }
      "paused" -> work { paused = a[0] == "1" }
      "mics" -> return microphones()
      "open" -> return open(a[0], a[1])
      "close" -> close(a[0].toInt())
      "silenced" -> return if (recorders[a[0].toInt()]?.activeRecordingConfiguration?.isClientSilenced == true) "1" else null
      "encode" -> Encoder.encode(File(a[0]), File(a[1]))
      "extract" -> extract(a[0], File(a[1]))
      "key" -> return key(a[0])
      "setKey" -> setKey(a[0], a[1])
      "pick" -> return pick(File(a[0]))
      "save" -> return save(File(a[0]), a[1])
      "share" -> share(File(a[0]), a[1])
      "web" -> start(Intent(Intent.ACTION_VIEW, Uri.parse(a[0])))
      "permissions" -> start(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", app.packageName, null)))
      "look" -> look(a[0], a[1] == "vi")
      "insets" -> return insetsText()
      "leave" -> main.post { activity?.moveTaskToBack(true) }
      "libraries" -> return app.applicationInfo.nativeLibraryDir
      else -> throw IllegalArgumentException("unknown call $name")
    }
    return null
  }

  // The activity: permissions and the system's own screens

  private lateinit var asking: ActivityResultLauncher<Array<String>>
  private lateinit var opening: ActivityResultLauncher<Intent>
  @Volatile private var asked: CompletableFuture<Boolean>? = null
  @Volatile private var opened: CompletableFuture<ActivityResult?>? = null
  private val oneScreen = Any()

  fun attach(a: MainActivity) {
    app = a.applicationContext
    activity = a
    asking = a.registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { r ->
      asked?.complete(r.isNotEmpty() && r.values.all { it })
    }
    opening = a.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { opened?.complete(it) }
    init()
  }

  fun detach(a: MainActivity) {
    if (activity !== a) return
    activity = null
    asked?.complete(false)
    opened?.complete(null)
  }

  private fun <T> CompletableFuture<T>.await(): T = try {
    get()
  } catch (e: ExecutionException) {
    throw e.cause ?: e
  }

  private fun ask(permission: String): Boolean {
    if (ContextCompat.checkSelfPermission(app, permission) == PackageManager.PERMISSION_GRANTED) return true
    synchronized(oneScreen) {
      if (activity == null) return false
      val answer = CompletableFuture<Boolean>()
      asked = answer
      main.post { runCatching { asking.launch(arrayOf(permission)) }.onFailure { answer.complete(false) } }
      return answer.await()
    }
  }

  private fun show(intent: Intent): ActivityResult? {
    synchronized(oneScreen) {
      if (activity == null) return null
      val answer = CompletableFuture<ActivityResult?>()
      opened = answer
      main.post { runCatching { opening.launch(intent) }.onFailure { answer.completeExceptionally(it) } }
      return answer.await()
    }
  }

  private fun start(intent: Intent) {
    val a = checkNotNull(activity) { "the app is not on screen" }
    val answer = CompletableFuture<Unit>()
    main.post {
      runCatching { a.startActivity(intent) }.onSuccess { answer.complete(Unit) }.onFailure { answer.completeExceptionally(it) }
    }
    answer.await()
  }

  // The service that keeps recordings and the work after them alive

  private const val PROCESSING = ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC

  /** Recordings, from their start until their documents are written, and downloads. */
  private var jobs = 0

  /** Jobs that were announced by prepare and have not begun. */
  private var tickets = 0

  /** What is being recorded, as service types. */
  @Volatile private var uses = 0
  val types get() = if (uses == 0) PROCESSING else uses
  @Volatile var recording = false
    private set
  @Volatile var paused = false
    private set

  /** For the clock in the notification. */
  @Volatile var since = 0L
    private set
  @Volatile private var shown = CompletableFuture<Unit>()
  private var awake: PowerManager.WakeLock? = null

  @SuppressLint("WakelockTimeout") // as long as the work takes
  @Synchronized
  private fun work(change: () -> Unit) {
    change()
    val service = Intent(app, RecordService::class.java)
    if (jobs > 0) {
      if (awake == null) {
        awake = app.getSystemService(PowerManager::class.java)
          .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "tinyparley:recording").apply { acquire() }
      }
      // refused when the app is not on screen: the work goes on, only without protection
      runCatching { app.startForegroundService(service) }
    } else {
      app.stopService(service)
      awake?.release()
      awake = null
      uses = 0
      recording = false
      paused = false
      endProjection()
    }
  }

  /** Called by the service once Android has accepted it, or not. */
  fun serviceShown(problem: Throwable?) {
    if (problem == null) shown.complete(Unit) else shown.completeExceptionally(problem)
  }

  private const val MICROPHONE = ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
  private const val PROJECTION = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION

  /** Asks for whatever the chosen sources need and puts up the notification. */
  private fun prepare(mic: Boolean, system: Boolean) {
    val consent = consent(system)
    serve(mic, system, consent) {
      if (!recording) {
        since = System.currentTimeMillis()
        recording = true
      }
      tickets++
      jobs++
    }
  }

  /** The same for a source that is turned on during a recording. */
  private fun allow(mic: Boolean, system: Boolean) {
    val consent = consent(system)
    serve(mic, system, consent) { check(recording) { "the recording has ended" } }
  }

  /** The answer to the system's question about recording other apps, when it had to be asked. */
  private fun consent(system: Boolean): ActivityResult? {
    // recording what other apps play needs this one too
    if (!ask(Manifest.permission.RECORD_AUDIO)) throw SecurityException("microphone not allowed")
    // recording works without it, only the notification stays hidden
    if (Build.VERSION.SDK_INT >= 33) ask(Manifest.permission.POST_NOTIFICATIONS)
    if (!system || projection != null) return null
    val m = app.getSystemService(MediaProjectionManager::class.java)
    val r = show(
      if (Build.VERSION.SDK_INT >= 34) m.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
      else m.createScreenCaptureIntent()
    )
    if (r?.resultCode != Activity.RESULT_OK || r.data == null) throw SecurityException("phone audio not allowed")
    return r
  }

  /** Android wants the service to name what is recorded before a device is opened. */
  private fun serve(mic: Boolean, system: Boolean, consent: ActivityResult?, begin: () -> Unit) {
    val began = CompletableFuture<Unit>()
    var before = Triple(0, 0, 0)
    var changed = false
    try {
      work {
        val now = Triple(uses, tickets, jobs)
        begin()
        before = now
        changed = true
        if (mic) uses = uses or MICROPHONE
        if (system) uses = uses or PROJECTION
        shown = began
      }
      began.get(8, TimeUnit.SECONDS)
      if (consent != null) startProjection(consent)
    } catch (e: Exception) {
      if (changed) work {
        // only what was added here: another recording may have ended meanwhile
        uses = uses and before.first
        if (tickets > before.second) { tickets--; jobs-- }
        if (jobs > 0 && recorders.isEmpty() && tickets == 0) recording = false
      }
      throw IllegalStateException("the recording service did not start: ${(e.cause ?: e).message}")
    }
  }

  /** After a source was turned off: the screen is not shared longer than needed. */
  private fun unused() = work {
    if (fromPhone.isEmpty() && uses and MICROPHONE != 0) {
      uses = uses and PROJECTION.inv()
      endProjection()
    }
  }

  // Recording

  private val recorders = ConcurrentHashMap<Int, AudioRecord>()
  private val fromPhone: MutableSet<Int> = ConcurrentHashMap.newKeySet()
  private val next = AtomicInteger(1)
  @Volatile private var projection: MediaProjection? = null

  private fun startProjection(consent: ActivityResult) {
    val p = checkNotNull(
      app.getSystemService(MediaProjectionManager::class.java).getMediaProjection(consent.resultCode, consent.data!!)
    )
    p.registerCallback(object : MediaProjection.Callback() {
      override fun onStop() {
        if (projection !== p) return
        projection = null
        // Android refuses the service this type from now on
        work { uses = uses and PROJECTION.inv() }
      }
    }, main)
    projection = p
  }

  private fun endProjection() {
    val p = projection
    projection = null
    p?.stop()
  }

  private fun inputs() = app.getSystemService(AudioManager::class.java).getDevices(AudioManager.GET_DEVICES_INPUTS)
    .filter {
      it.type == AudioDeviceInfo.TYPE_BUILTIN_MIC || it.type == AudioDeviceInfo.TYPE_WIRED_HEADSET ||
        it.type == AudioDeviceInfo.TYPE_USB_HEADSET || it.type == AudioDeviceInfo.TYPE_USB_DEVICE
    }
    .distinctBy { id(it) }

  private fun id(d: AudioDeviceInfo) = if (d.type == AudioDeviceInfo.TYPE_BUILTIN_MIC) "builtin" else "${d.type}:${d.productName}"

  /** One per line, id and name apart by a tab. Nothing when only the phone's own is there. */
  private fun microphones(): String {
    val all = inputs()
    if (all.size < 2) return ""
    return all.joinToString("\n") { d ->
      val name = when (d.type) {
        AudioDeviceInfo.TYPE_BUILTIN_MIC -> if (vietnamese) "Micro của điện thoại" else "Phone Microphone"
        AudioDeviceInfo.TYPE_WIRED_HEADSET -> if (vietnamese) "Tai nghe có dây" else "Wired Headset"
        else -> d.productName.toString()
      }
      "${id(d)}\t$name"
    }
  }

  @SuppressLint("MissingPermission") // asked for in prepare
  private fun open(kind: String, device: String): String {
    val rate = 48_000
    val format = AudioFormat.Builder().setSampleRate(rate).setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
      .setChannelMask(AudioFormat.CHANNEL_IN_MONO).build()
    // half a second, so that a busy phone loses nothing
    val b = AudioRecord.Builder().setAudioFormat(format).setBufferSizeInBytes(rate * 4 / 2)
    if (kind == "system") {
      val p = checkNotNull(projection) { "phone audio stopped" }
      b.setAudioPlaybackCaptureConfig(
        AudioPlaybackCaptureConfiguration.Builder(p)
          .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
          .addMatchingUsage(AudioAttributes.USAGE_GAME)
          .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
          .build()
      )
    } else {
      b.setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION)
    }
    val r = b.build()
    try {
      if (device.isNotEmpty()) {
        r.preferredDevice = checkNotNull(inputs().firstOrNull { id(it) == device }) { "the microphone is not connected" }
      }
      r.startRecording()
      check(r.recordingState == AudioRecord.RECORDSTATE_RECORDING) { "the microphone could not be started" }
    } catch (e: Exception) {
      r.release()
      throw e
    }
    val n = next.getAndIncrement()
    recorders[n] = r
    if (kind == "system") fromPhone += n
    return n.toString()
  }

  /** Everything collected since the last call, without waiting. */
  @JvmStatic
  fun read(n: Int, most: Int): FloatArray {
    val r = checkNotNull(recorders[n]) { "the recorder is closed" }
    check(n !in fromPhone || projection != null) { "phone audio stopped" }
    val a = FloatArray(most)
    val got = r.read(a, 0, most, AudioRecord.READ_NON_BLOCKING)
    check(got >= 0) { "the audio device failed ($got)" }
    return if (got == most) a else a.copyOf(got)
  }

  private fun close(n: Int) {
    fromPhone -= n
    val r = recorders.remove(n) ?: return
    runCatching { r.stop() }
    r.release()
  }

  // Files

  /** Copies a folder of the app package to disk, once per installed version: the models are read as files. */
  private fun extract(from: String, to: File) {
    val stamp = File(to, "version.txt")
    val version = app.packageManager.getPackageInfo(app.packageName, 0).lastUpdateTime.toString()
    if (stamp.isFile && stamp.readText() == version) return
    fun copy(path: String, out: File) {
      val inside = app.assets.list(path).orEmpty()
      if (inside.isNotEmpty()) return inside.forEach { copy("$path/$it", File(out, it)) }
      out.parentFile!!.mkdirs()
      app.assets.open(path).use { i -> out.outputStream().use { i.copyTo(it, 1 shl 18) } }
    }
    to.deleteRecursively()
    copy(from, to)
    stamp.writeText(version)
  }

  /** Null when the person went back without choosing a place. */
  private fun save(file: File, type: String): String? {
    val r = show(
      Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type).putExtra(Intent.EXTRA_TITLE, file.name)
    )
    val to = r?.data?.data?.takeIf { r.resultCode == Activity.RESULT_OK } ?: return null
    val out = checkNotNull(app.contentResolver.openOutputStream(to, "wt")) { "the file could not be written" }
    out.use { o -> file.inputStream().use { it.copyTo(o, 1 shl 18) } }
    return "1"
  }

  /** Copies of the chosen files, one path per line, each with its own name and date. */
  private fun pick(into: File): String? {
    val r = show(
      Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
        .putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("audio/*", "video/*", "application/ogg"))
        .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
    )
    val data = r?.data?.takeIf { r.resultCode == Activity.RESULT_OK } ?: return null
    val several = data.clipData?.let { c -> (0 until c.itemCount).map { c.getItemAt(it).uri } }
    return (several ?: listOfNotNull(data.data)).joinToString("\n") { copy(it, into).path }
  }

  private fun copy(from: Uri, into: File): File {
    var name = "Audio"
    var date = 0L
    app.contentResolver.query(from, null, null, null, null)?.use { c ->
      if (c.moveToFirst()) {
        c.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let { i -> c.getString(i)?.let { name = it } }
        c.getColumnIndex(DocumentsContract.Document.COLUMN_LAST_MODIFIED).takeIf { it >= 0 }?.let { date = c.getLong(it) }
      }
    }
    // two files can have the same name
    val dir = File(into, UUID.randomUUID().toString()).apply { mkdirs() }
    val to = File(dir, name.replace(Regex("[/\\p{Cntrl}]"), " "))
    val source = checkNotNull(app.contentResolver.openInputStream(from)) { "the file cannot be opened" }
    source.use { i -> to.outputStream().use { i.copyTo(it, 1 shl 18) } }
    if (date > 0) to.setLastModified(date)
    return to
  }

  private fun share(file: File, type: String) {
    val uri = FileProvider.getUriForFile(app, "${app.packageName}.fileprovider", file)
    val send = Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, uri)
      .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    send.clipData = ClipData.newRawUri(file.name, uri)
    start(Intent.createChooser(send, null))
  }

  // API keys: encrypted with a key that never leaves the Android Keystore

  private val keys get() = app.getSharedPreferences("keys", Context.MODE_PRIVATE)

  private fun secret(): SecretKey {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    (store.getKey("api-keys", null) as? SecretKey)?.let { return it }
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
      init(
        KeyGenParameterSpec.Builder("api-keys", KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
          .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
          .setKeySize(256).build()
      )
      generateKey()
    }
  }

  private fun key(name: String): String? {
    val b = Base64.decode(keys.getString(name, null) ?: return null, Base64.NO_WRAP)
    val c = Cipher.getInstance("AES/GCM/NoPadding")
    c.init(Cipher.DECRYPT_MODE, secret(), GCMParameterSpec(128, b, 0, 12))
    return String(c.doFinal(b, 12, b.size - 12))
  }

  private fun setKey(name: String, value: String) {
    if (value.isEmpty()) return keys.edit().remove(name).apply()
    val c = Cipher.getInstance("AES/GCM/NoPadding")
    c.init(Cipher.ENCRYPT_MODE, secret())
    keys.edit().putString(name, Base64.encodeToString(c.iv + c.doFinal(value.toByteArray()), Base64.NO_WRAP)).apply()
  }

  // Looks

  /** Clock and battery have to be readable over the page. */
  private fun look(theme: String, vi: Boolean) {
    vietnamese = vi
    main.post {
      RecordService.refresh(app)
      val w = activity?.window ?: return@post
      WindowCompat.getInsetsController(w, w.decorView).run {
        isAppearanceLightStatusBars = theme == "light"
        isAppearanceLightNavigationBars = theme == "light"
      }
      w.decorView.setBackgroundColor(if (theme == "light") 0xFFF5F5F7.toInt() else 0xFF1D1D20.toInt())
    }
  }

  /** Left, top, right and bottom in the page's pixels. */
  fun insetsText(): String {
    val d = app.resources.displayMetrics.density
    return listOf(insets.left, insets.top, insets.right, insets.bottom).joinToString(",") { "%.1f".format(Locale.ROOT, it / d) }
  }
}

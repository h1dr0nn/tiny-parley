package com.h1dr0n.tinyparley

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import kotlin.concurrent.thread

/** Tells Android, and the person holding the phone, that the app is recording or finishing a recording. */
class RecordService : Service() {
  override fun onBind(intent: Intent?) = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (intent?.action == STOP) {
      thread { Phone.stopRecordings() }
      return START_NOT_STICKY
    }
    runCatching { ServiceCompat.startForeground(this, 1, notification(this), Phone.types) }
      .onSuccess { Phone.serviceShown(null) }
      .onFailure {
        Phone.serviceShown(it)
        stopSelf()
      }
    return START_NOT_STICKY
  }

  // after six hours of processing Android asks it to go; the work continues for as long as it may
  override fun onTimeout(startId: Int, fgsType: Int) = stopSelf()

  companion object {
    private const val STOP = "stop"
    private const val CHANNEL = "recording"

    /** Shows a new language in a notification that is already there. */
    fun refresh(c: Context) {
      val m = c.getSystemService(NotificationManager::class.java)
      if (m.activeNotifications.any { it.id == 1 }) m.notify(1, notification(c))
    }

    private fun notification(c: Context): Notification {
      val vi = Phone.vietnamese
      c.getSystemService(NotificationManager::class.java).createNotificationChannel(
        NotificationChannel(CHANNEL, if (vi) "Ghi âm" else "Recording", NotificationManager.IMPORTANCE_LOW)
      )
      val open = PendingIntent.getActivity(
        c, 0, Intent(c, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE
      )
      val b = NotificationCompat.Builder(c, CHANNEL).setSmallIcon(R.drawable.ic_recording).setOngoing(true).setSilent(true)
        .setContentIntent(open).setCategory(NotificationCompat.CATEGORY_SERVICE)
        .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
      if (!Phone.recording) return b.setContentTitle(if (vi) "Đang xử lý" else "Working").build()
      val stop = PendingIntent.getService(
        c, 1, Intent(c, RecordService::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE
      )
      b.addAction(0, if (vi) "Dừng" else "Stop", stop)
      if (Phone.paused) return b.setContentTitle(if (vi) "Đã tạm dừng" else "Paused").build()
      return b.setContentTitle(if (vi) "Đang ghi âm" else "Recording").setWhen(Phone.since).setUsesChronometer(true).build()
    }
  }
}

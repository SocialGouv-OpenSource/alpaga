package fr.gouv.social.alpaga

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/**
 * Garde Alpaga actif en arrière-plan tant qu'une session est ouverte : la
 * synchronisation continue, et chaque nouveau message est signalé par une
 * notification locale, sans Firebase ni passerelle de push (#205). En échange,
 * Android exige une notification permanente, discrète, que l'on peut masquer
 * dans les réglages du téléphone.
 */
class SyncService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    getSystemService(NotificationManager::class.java).createNotificationChannel(
      NotificationChannel(CHANNEL, "Connexion", NotificationManager.IMPORTANCE_MIN).apply {
        description = "Alpaga reste connecté pour vous prévenir des nouveaux messages."
        setShowBadge(false)
      }
    )
    val open = PendingIntent.getActivity(
      this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE
    )
    val notification = NotificationCompat.Builder(this, CHANNEL)
      // Petite icône d'Alpaga, blanche sur transparent (#389) : Android n'en garde que la forme.
      .setSmallIcon(R.drawable.ic_stat_alpaga)
      .setContentTitle("Alpaga reste connecté")
      .setContentText("Pour vous prévenir des nouveaux messages.")
      .setContentIntent(open)
      .setOngoing(true)
      .setShowWhen(false)
      .setPriority(NotificationCompat.PRIORITY_MIN)
      .build()
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
      ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
    } else {
      0
    }
    ServiceCompat.startForeground(this, NOTIFICATION_ID, notification, type)
    // Processus arrêté par Android : seul le moteur de l'app synchronise, et il
    // ne tourne plus. La prochaine ouverture d'Alpaga relance le service.
    return START_NOT_STICKY
  }

  companion object {
    private const val CHANNEL = "connexion"
    /** Loin des numéros des notifications de messages. */
    private const val NOTIFICATION_ID = 205_000
    /** Canal des messages : celui du module de notification de Tauri, créé à
     *  chaque lancement de l'app, donc avant tout message. */
    private const val MESSAGES = "default"

    /**
     * Notifie un message quand Alpaga n'a plus d'activité, après un retrait des
     * apps récentes : le module de notification de Tauri passe par l'activité.
     * Même canal et même icône que lui ; un toucher ouvre l'app. Appelé par
     * `notifications.rs`, qui choisit son numéro pour pouvoir la retirer.
     */
    @JvmStatic
    fun showMessage(context: Context, id: Int, title: String, body: String) {
      val manager = context.getSystemService(NotificationManager::class.java)
      if (manager == null || !manager.areNotificationsEnabled()) return
      val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
      val open = PendingIntent.getActivity(context, 0, launch, PendingIntent.FLAG_IMMUTABLE)
      val notification = NotificationCompat.Builder(context, MESSAGES)
        .setSmallIcon(R.drawable.ic_stat_alpaga)
        .setContentTitle(title)
        .setContentText(body)
        .setContentIntent(open)
        .setAutoCancel(true)
        .build()
      manager.notify(id, notification)
    }

    /**
     * Retire une notification de message encore affichée, celle du module de
     * Tauri comme celle de `showMessage` : son salon vient d'être lu, ici ou
     * ailleurs (#491). Le lanceur du téléphone tire sa pastille des
     * notifications affichées : sans elles, elle disparaît. Sans effet si la
     * notification est déjà partie. Appelé par `notifications.rs`.
     */
    @JvmStatic
    fun cancelMessage(context: Context, id: Int) {
      context.getSystemService(NotificationManager::class.java)?.cancel(id)
    }

    /** Démarre ou arrête le service, selon qu'une session est ouverte. */
    fun update(context: Context, signedIn: Boolean) {
      val intent = Intent(context, SyncService::class.java)
      if (!signedIn) {
        context.stopService(intent)
        return
      }
      try {
        ContextCompat.startForegroundService(context, intent)
      } catch (e: IllegalStateException) {
        // Android refuse ce service à une app qui n'est plus au premier plan.
        Log.w("alpaga", "service d'arrière-plan non démarré : ${e.javaClass.simpleName}")
      }
    }
  }
}

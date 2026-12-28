package io.damacus.medtracker

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews
import io.damacus.medtracker.ui.dashboard.TodaySummary
import java.time.Instant

class TodayWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        render(context, current)
    }

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == EXPIRE) render(context, current) else super.onReceive(context, intent)
    }

    companion object {
        const val OPEN = "io.damacus.medtracker.action.TODAY"
        private const val EXPIRE = "io.damacus.medtracker.action.EXPIRE"
        private var current: TodaySummary? = null

        fun render(context: Context, summary: TodaySummary?) {
            val safe = summary?.takeIf { it.expires.isAfter(Instant.now()) }
            current = safe
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(ComponentName(context, TodayWidget::class.java))
            if (ids.isEmpty()) return
            val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
            val open = Intent(context, MainActivity::class.java).setAction(OPEN)
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            val views = RemoteViews(context.packageName, R.layout.today_widget).apply {
                setTextViewText(R.id.today_remaining, safe?.let { context.getString(R.string.widget_remaining, it.remaining) }
                    ?: context.getString(R.string.widget_open))
                setTextViewText(R.id.today_next, safe?.nextTime?.let { context.getString(R.string.widget_next, it) }.orEmpty())
                setOnClickPendingIntent(R.id.today_widget, PendingIntent.getActivity(context, 0, open, flags))
            }
            manager.updateAppWidget(ids, views)
            val alarm = context.getSystemService(AlarmManager::class.java) ?: return
            val expiry = PendingIntent.getBroadcast(context, 0, Intent(context, TodayWidget::class.java).setAction(EXPIRE), flags)
            if (safe == null) alarm.cancel(expiry)
            else alarm.setAndAllowWhileIdle(AlarmManager.RTC, safe.expires.toEpochMilli(), expiry)
        }
    }
}

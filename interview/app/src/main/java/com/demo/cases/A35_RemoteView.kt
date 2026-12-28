package com.demo.cases

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.widget.FrameLayout
import android.widget.RemoteViews
import androidx.core.app.NotificationCompat
import com.demo.*

/**
 * A35 RemoteViews
 * 场景：通知栏里显示充电进度，还带一个按钮。通知栏是系统的进程，我不能直接碰它的 View。
 */
class A35_RemoteView : CasePage() {
    private var percent = 20

    override fun build() {
        val context = requireContext()
        val manager = context.getSystemService(NotificationManager::class.java)
        if (Build.VERSION.SDK_INT >= 26) manager.createNotificationChannel(NotificationChannel("charge", "充电", NotificationManager.IMPORTANCE_DEFAULT))
        val preview = FrameLayout(context).apply { background = round(-1) }
        onClose { manager.cancel(35) }
        onClose(Events.listen("remote") { percent = (percent + 10).coerceAtMost(100); good("通知上的按钮点了，加到 $percent%"); show(context, manager, preview) })

        // ① 显示通知，再点一次就更新
        buttons("显示 / 更新" to { if (Build.VERSION.SDK_INT >= 33) @Suppress("DEPRECATION") requestPermissions(arrayOf("android.permission.POST_NOTIFICATIONS"), 1); show(context, manager, preview); log("看通知栏；下面是同一份 RemoteViews 直接贴在页面里") },
            "加 10%" to { percent = (percent + 10).coerceAtMost(100); show(context, manager, preview) },
            // ② 用了不支持的控件：显示不出来
            "用不支持的控件" to {
                try { RemoteViews(context.packageName, R.layout.a35_wrong).apply(context.applicationContext, preview); good("可以") } catch (e: Exception) { bad("${e.javaClass.simpleName}：${(e.cause ?: e).message?.take(90)}") }
            },
            // ③ 同一份清单，也能放到桌面
            "放到桌面" to {
                val widgets = AppWidgetManager.getInstance(context)
                if (Build.VERSION.SDK_INT >= 26 && widgets.isRequestPinAppWidgetSupported) widgets.requestPinAppWidget(ComponentName(context, ChargeWidget::class.java), null, null) else log("在桌面长按，选小部件，找“开发案例”")
            })
        add(preview)
        text("RemoteViews 不是 View，它是一张清单：“用哪个布局，把哪个 id 的文字改成什么”。清单送到系统进程，由那边照着做。所以只支持少数控件，也不能直接 findViewById。")
    }

    private fun show(context: Context, manager: NotificationManager, preview: FrameLayout) {
        // ④ 先写好清单，再交给系统去显示
        val views = views(context, percent)
        manager.notify(35, NotificationCompat.Builder(context, "charge").setSmallIcon(android.R.drawable.ic_lock_idle_charging).setStyle(NotificationCompat.DecoratedCustomViewStyle()).setCustomContentView(views).build())
        // 系统在它那边做的，就是这一句
        preview.removeAllViews(); preview.addView(views.apply(context.applicationContext, preview))
    }

    companion object {
        fun views(context: Context, percent: Int) = RemoteViews(context.packageName, R.layout.a35_charge).apply {
            // 关键：只是记下来“要做什么”
            setTextViewText(R.id.a35_text, "正在充电 $percent%")
            setProgressBar(R.id.a35_bar, 100, percent, false)
            val click = PendingIntent.getBroadcast(context, 0, Intent(context, RemoteClick::class.java), PendingIntent.FLAG_IMMUTABLE)
            // 关键：点击也不能用监听，要用 PendingIntent
            setOnClickPendingIntent(R.id.a35_button, click)
        }
    }
}

class RemoteClick : android.content.BroadcastReceiver() { override fun onReceive(context: Context, intent: Intent) = Events.send("remote", "") }

/** 桌面小部件，用的也是 RemoteViews */
class ChargeWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) { for (id in ids) manager.updateAppWidget(id, A35_RemoteView.views(context, 66)) }
}

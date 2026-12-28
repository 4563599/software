package com.demo.cases

import android.app.IntentService
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.content.pm.ServiceInfo
import android.os.Binder
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import com.demo.*

/**
 * A06 startService、bindService、前台服务、IntentService
 * 场景：后台下载固件，页面想随时看进度；切到别的 App 时，下载也不能停。
 */
class A06_Services : CasePage() {
    private var service: DownloadService.Door? = null
    private var bound = false

    private val connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName, binder: IBinder) {
            service = binder as DownloadService.Door
            good("绑定成功，可以直接调它的方法了")
        }
        // 自己解绑不会走这里
        override fun onServiceDisconnected(name: ComponentName) { service = null; bad("服务意外断开") }
    }

    override fun build() {
        val context = requireContext()
        onClose(Events.listen("service") { log(it) })
        onClose { if (bound) context.unbindService(connection); context.stopService(Intent(context, DownloadService::class.java)) }
        val intent = Intent(context, DownloadService::class.java)

        title("启动与绑定")
        // ① 启动：每点一次，走一次 onStartCommand
        buttons("startService" to { log("→ startService"); context.startService(intent) },
            // ② 停止：如果还绑着，它不会结束
            "stopService" to { log("→ stopService"); context.stopService(intent) },
            // ③ 绑定：连上以后，会走上面的 onServiceConnected
            "bindService" to { log("→ bindService"); bound = context.bindService(intent, connection, Context.BIND_AUTO_CREATE) },
            // ④ 解绑：两边都放手，它才 onDestroy
            "unbindService" to { if (bound) { log("→ unbindService"); context.unbindService(connection); bound = false; service = null } else bad("还没有绑定") },
            // ⑤ 直接调用服务里的方法
            "问进度" to { service?.let { good("进度 ${it.progress()}%") } ?: bad("没有绑定，问不了") })
        text("试试：先 start 再 bind，这时 stop，它不会结束；还要 unbind 才会 onDestroy。两边都放手，它才走。")

        title("前台服务：切到后台也不容易被系统停掉")
        buttons("开前台服务" to {
            if (Build.VERSION.SDK_INT >= 33) requestPermissions(arrayOf("android.permission.POST_NOTIFICATIONS"), 1)
            // ⑥ 变成前台服务
            if (Build.VERSION.SDK_INT >= 26) context.startForegroundService(Intent(intent).putExtra("front", true)) else context.startService(Intent(intent).putExtra("front", true))
        })
        text("会出现一条关不掉的通知。这是系统认可的“保活”办法；互相拉起、放无声音乐那些，新系统基本都堵死了。")

        title("IntentService：排队做，做完自己结束")
        // ⑦ 连发 3 个，看它怎么排队
        buttons("连发 3 个任务" to { repeat(3) { context.startService(Intent(context, QueueService::class.java).putExtra("task", it + 1)) } })
    }
}

class DownloadService : Service() {
    private val startedAt = now()
    // 把方法开放给页面
    inner class Door : Binder() { fun progress() = ((now() - startedAt) / 100).coerceAtMost(100) }

    override fun onCreate() { super.onCreate(); say("onCreate") }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        say("onStartCommand，第 $startId 次")
        if (intent?.getBooleanExtra("front", false) == true) front()
        // 被系统杀掉后，有内存了再启动一次
        return START_STICKY
    }

    override fun onBind(intent: Intent): IBinder { say("onBind"); return Door() }
    override fun onUnbind(intent: Intent): Boolean { say("onUnbind"); return super.onUnbind(intent) }
    override fun onDestroy() { say("onDestroy"); super.onDestroy() }

    private fun front() {
        if (Build.VERSION.SDK_INT >= 26) getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel("down", "下载", NotificationManager.IMPORTANCE_LOW))
        val notice = NotificationCompat.Builder(this, "down").setSmallIcon(android.R.drawable.stat_sys_download).setContentTitle("正在下载固件").setOngoing(true).build()
        // 关键：5 秒内必须调，不然会崩
        if (Build.VERSION.SDK_INT >= 34) startForeground(1, notice, ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE) else startForeground(1, notice)
        say("变成前台服务了，看通知栏")
    }

    private fun say(text: String) = Events.send("service", "    DownloadService.$text  （线程 ${Thread.currentThread().name}）")
}

@Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
class QueueService : IntentService("排队线程") {
    // 关键：在子线程里，一个做完才做下一个
    override fun onHandleIntent(intent: Intent?) {
        val task = intent?.getIntExtra("task", 0)
        say("任务 $task 开始")
        Thread.sleep(400)
        say("任务 $task 完成")
    }
    override fun onDestroy() { super.onDestroy(); say("没有任务了，自己结束") }
    private fun say(text: String) = Events.send("service", "    QueueService $text  （线程 ${Thread.currentThread().name}）")
}

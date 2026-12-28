package com.demo.cases

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import androidx.core.content.ContextCompat
import androidx.localbroadcastmanager.content.LocalBroadcastManager
import com.demo.*

/**
 * A03 系统广播与本地广播
 * 场景：充电完成后，通知其他页面刷新。
 */
@Suppress("DEPRECATION")
class A03_Broadcasts : CasePage() {
    private var sentAt = 0L; private var total = 0L; private var count = 0
    private var next: (() -> Unit)? = null

    override fun build() {
        val context = requireContext()
        val bars = Bars(context)

        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                total += (System.nanoTime() - sentAt) / 1000
                // 收到一个再发下一个，一共 30 个
                if (++count < 30) { next?.invoke(); return }
                val name = intent.getStringExtra("name") ?: ""
                good("收到 30 个“$name”，平均每个 ${total / 30} 微秒，在 ${Thread.currentThread().name} 线程收到")
                bars.put(name, total / 30.0, "平均 ${total / 30} 微秒", if (name.startsWith("本地")) C.green else C.orange)
            }
        }
        // 关键：Android 13 起要说明别的 App 能不能发给我；不需要就写 NOT_EXPORTED
        ContextCompat.registerReceiver(context, receiver, IntentFilter(ACTION), ContextCompat.RECEIVER_NOT_EXPORTED)
        LocalBroadcastManager.getInstance(context).registerReceiver(receiver, IntentFilter(ACTION))
        // 关键：不注销就泄漏
        onClose { context.unregisterReceiver(receiver); LocalBroadcastManager.getInstance(context).unregisterReceiver(receiver) }

        title("代码里注册的")
        // ① 点“发系统广播”：先送到系统，再送回来
        buttons("发系统广播" to { send("系统广播") { context.sendBroadcast(it.setPackage(context.packageName)) } },
            // ② 点“发本地广播”：只在自己的 App 里传
            "发本地广播" to { send("本地广播") { LocalBroadcastManager.getInstance(context).sendBroadcast(it) } })
        add(bars, top = 14)
        text("系统广播要绕到系统进程再回来；本地广播就在自己进程里，又快又不会被别人看到。它已经不推荐了，新项目用 LiveData 或 Flow，原理差不多。")

        title("清单文件里注册的")
        val stop = Events.listen("broadcast") { good(it) }
        onClose(stop)
        // ③ 点“不写发给谁”：清单里注册的收不到
        buttons("不写发给谁" to { log("发出，等 1 秒…"); context.sendBroadcast(Intent(STATIC)); main.postDelayed({ log("1 秒到了。没收到就对了：Android 8 起，清单里注册的收不到这种") }, 1000) },
            // ④ 点“写明包名”：收得到
            "写明包名" to { log("发出，写明了包名"); context.sendBroadcast(Intent(STATIC).setPackage(context.packageName)) })
    }

    private fun send(name: String, how: (Intent) -> Unit) {
        total = 0; count = 0
        next = { sentAt = System.nanoTime(); how(Intent(ACTION).putExtra("name", name)) }
        // 等按钮的动画做完再测，才准
        main.postDelayed({ next?.invoke() }, 500)
    }

    companion object { const val ACTION = "com.demo.CHARGED"; const val STATIC = "com.demo.STATIC" }
}

class StaticReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = Events.send("broadcast", "清单里注册的接收器收到了")
}

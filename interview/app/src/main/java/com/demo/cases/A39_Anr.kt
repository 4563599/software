package com.demo.cases

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.Process
import com.demo.*
import java.text.SimpleDateFormat
import java.util.Locale

/**
 * A39 ANR、崩溃、Native 崩溃
 * 场景：用户说“点了没反应，然后弹出是否等待”。怎么知道当时主线程在干什么？
 */
class A39_Anr : CasePage() {
    override fun build() {
        title("1. 自己写一个看门狗")
        text("子线程每隔 1 秒，请主线程报个到。超过 2 秒没报到，就把主线程正在执行的代码打印出来。")
        var closed = false
        onClose { closed = true }
        Thread {
            val main = Handler(Looper.getMainLooper())
            while (!closed) {
                var answered = false
                // ① 关键：请主线程报个到；它要是忙着，这条就没人执行
                main.post { answered = true }
                Thread.sleep(2000)
                if (!answered && !closed) {
                    // ② 没报到：看它现在停在哪一行
                    val stack = Looper.getMainLooper().thread.stackTrace.filter { it.className.startsWith("com.demo") && "$" !in it.className && "$" !in it.methodName.substringBefore("\$lambda") }.take(3)
                    bad("主线程 2 秒没反应，它正在：\n" + stack.joinToString("\n") { "          ${it.className.substringAfterLast('.')}.${it.methodName}（第 ${it.lineNumber} 行）" })
                }
            }
        }.start()
        // ③ 自己做太久
        buttons("主线程算 4 秒" to { slowWork(4000) },
            // ④ 在等别人手里的锁
            "主线程等一把锁" to { waitForLock() },
            // ⑤ 真的触发“没有响应”
            "卡 20 秒，这期间多点几下" to { slowWork(20_000) })
        text("第三个会真的触发 ANR：5 秒内没处理完触摸，系统就弹“没有响应”。其他的时限：前台广播 10 秒，前台服务的生命周期 20 秒。")

        title("2. 上次是怎么退出的")
        // ⑥ 两种崩溃，App 会闪退
        buttons("Java 崩溃" to { throw IllegalStateException("案例：故意崩溃") },
            // 11 是 SIGSEGV，就是 C++ 里访问了不该访问的内存
            "Native 崩溃" to { Process.sendSignal(Process.myPid(), 11) },
            // ⑦ 再进来查：上次为什么退出
            "查看退出记录" to { showExits() })
        text("App 会闪退，再打开这个案例，点“查看退出记录”。Native 崩溃要看 tombstone：里面有信号（SIGSEGV）、出错地址、调用栈，再用带符号的 so 和 ndk-stack 换成代码行号。")
    }

    private fun slowWork(ms: Long) { log("主线程开始忙"); val end = now() + ms; while (now() < end) Math.sqrt(end.toDouble()); log("忙完了") }

    private fun waitForLock() {
        val lock = Object()
        // 子线程拿着锁写数据库
        Thread { synchronized(lock) { Thread.sleep(4000) } }.start()
        Thread.sleep(50)
        log("主线程要这把锁")
        // 坏：主线程只能干等
        synchronized(lock) { log("等到了") }
    }

    private fun showExits() {
        if (Build.VERSION.SDK_INT < 30) return log("要 Android 11 以上")
        val manager = requireContext().getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        // 关键：系统帮你记着每次退出的原因，可以上报到服务器
        val list = manager.getHistoricalProcessExitReasons(null, 0, 6)
        if (list.isEmpty()) log("还没有记录")
        for (exit in list) {
            val why = when (exit.reason) {
                ApplicationExitInfo.REASON_ANR -> "ANR"; ApplicationExitInfo.REASON_CRASH -> "Java 崩溃"; ApplicationExitInfo.REASON_CRASH_NATIVE -> "Native 崩溃"
                ApplicationExitInfo.REASON_LOW_MEMORY -> "内存不够被杀"; ApplicationExitInfo.REASON_USER_REQUESTED -> "用户划掉或强行停止"; ApplicationExitInfo.REASON_EXIT_SELF -> "自己退出"; else -> "其他（${exit.reason}）"
            }
            log(SimpleDateFormat("HH:mm:ss", Locale.CHINA).format(exit.timestamp) + " $why ${exit.description?.take(60) ?: ""}")
            if (exit.reason == ApplicationExitInfo.REASON_ANR) exit.traceInputStream?.bufferedReader()?.useLines { lines ->
                lines.dropWhile { !it.startsWith("\"main\"") }.takeWhile { it.isNotBlank() }.filter { "com.demo" in it }.take(3).forEach { log("      ANR 时主线程在：${it.trim()}") }
            }
        }
    }
}

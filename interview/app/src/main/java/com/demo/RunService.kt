package com.demo

import android.app.Service
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.Process
import java.io.ByteArrayOutputStream
import java.io.OutputStream
import java.io.PrintStream
import java.lang.reflect.InvocationTargetException

/**
 * 运行一个 Java、Kotlin 案例的 main 方法，把打印的内容送回 RunPage。
 * 它在单独的进程里（:run），每次运行都换新的，和在电脑上运行一样干净：内存用光、线程没结束，都不影响 App。
 */
class RunService : Service() {
    private var page: Messenger? = null
    private var turn = 0                                    // 第几次运行，RunPage 用它分辨是不是旧的消息
    private val waiting = ByteArrayOutputStream()           // 打印了、还没送走的

    override fun onBind(intent: Intent): IBinder = Messenger(Handler(Looper.getMainLooper()) { message ->
        page = message.replyTo
        turn = message.arg1
        run(message.data.getString("main")!!)
        true
    }).binder

    override fun onUnbind(intent: Intent): Boolean {
        Process.killProcess(Process.myPid())                // 页面关了，或者要重新运行
        return false
    }

    private fun run(name: String) {
        val out = PrintStream(object : OutputStream() {
            override fun write(one: Int) = synchronized(waiting) { waiting.write(one) }
            override fun write(bytes: ByteArray, from: Int, count: Int) = synchronized(waiting) { waiting.write(bytes, from, count) }
        }, true, "UTF-8")
        System.setOut(out)                                  // 关键：System.out.println 打印的都到这里来
        System.setErr(out)
        // 电脑上，某个线程出错只打印一段文字；手机上会让整个进程结束。这里改成和电脑上一样
        Thread.setDefaultUncaughtExceptionHandler { thread, error -> out.print("Exception in thread \"${thread.name}\" "); error.printStackTrace(out) }

        val group = ThreadGroup("case")
        Thread(group, {
            try {
                Class.forName(name).getMethod("main", Array<String>::class.java).invoke(null, arrayOf<String>())
            } catch (e: InvocationTargetException) { throw e.targetException }
        }, "main", 1L shl 20).start()
        Thread {
            while (busy(group)) { send(); Thread.sleep(40) }
            send()
            tell(DONE, "")
        }.start()
    }

    /** main 方法结束了，它开的线程可能还没结束。守护线程不用等 */
    private fun busy(group: ThreadGroup): Boolean {
        val all = arrayOfNulls<Thread>(group.activeCount() + 50)
        group.enumerate(all, true)
        return all.any { it != null && it.isAlive && !it.isDaemon }
    }

    private fun send() {
        val text = synchronized(waiting) {
            val bytes = waiting.toByteArray()
            if (bytes.isEmpty()) return
            // 一个汉字有 3 个字节，只打印了一半的，等下一次再送
            val last = bytes.indexOfLast { it.toInt() and 0xC0 != 0x80 }
            val first = if (last < 0) 0 else bytes[last].toInt() and 0xFF
            val need = if (first >= 0xF0) 4 else if (first >= 0xE0) 3 else if (first >= 0xC0) 2 else 1
            val end = if (last + need > bytes.size) last else bytes.size
            waiting.reset()
            waiting.write(bytes, end, bytes.size - end)
            String(bytes, 0, end, Charsets.UTF_8)
        }
        text.chunked(50_000).forEach { tell(TEXT, it) }     // 一次不能送太多，见案例 A09
    }

    private fun tell(what: Int, text: String) {
        page?.send(Message.obtain(null, what, turn, 0).apply { data = Bundle().apply { putString("text", text) } })
    }

    companion object { const val TEXT = 1; const val DONE = 2 }
}

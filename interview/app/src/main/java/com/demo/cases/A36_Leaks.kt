package com.demo.cases

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import com.demo.*
import java.lang.ref.ReferenceQueue
import java.lang.ref.WeakReference

/**
 * A36 内存泄漏、内存溢出、LeakCanary 的原理
 * 场景：打开一个带 8MB 数据的页面，马上关掉。关掉之后，这 8MB 还在不在？
 */
class A36_Leaks : CasePage() {
    private val names = linkedMapOf("static" to "静态变量拿着页面", "single" to "单例拿着页面的 Context", "handler" to "Handler 延迟消息还没执行", "thread" to "子线程还没做完", "listener" to "监听没有注销", "good" to "正确的写法")

    override fun build() {
        val bars = bars()
        fun memory() = Runtime.getRuntime().let { (it.totalMemory() - it.freeMemory()) / 1048576 }
        fun show() = ui { bars.put("现在用了多少内存", memory().toDouble(), "${memory()} MB", if (MiniCanary.leaked.size > 0) C.red else C.green); bars.put("泄漏的页面", MiniCanary.leaked.size.toDouble(), "${MiniCanary.leaked.size} 个", C.red) }
        MiniCanary.onResult = { name, leaked -> (if (leaked) ::bad else ::good)("${names[name]}：${if (leaked) "页面关了，内存还占着，泄漏！" else "页面被回收了"}"); show() }
        onClose { MiniCanary.onResult = null }
        show()

        title("打开一个页面，它自己会马上关")
        buttons(*names.map { (key, name) -> name to { startActivity(Intent(context, LeakActivity::class.java).putExtra("kind", key)) } }.toTypedArray())
        title("修好它们")
        buttons("把拿着页面的都放手" to {
            LeakActivity.last = null; Manager.context = null; LeakActivity.waiting.forEach { it() }; LeakActivity.waiting.clear()       // 关键：断开引用，就能被回收
            work { MiniCanary.collect(); log("放手之后，还剩 ${MiniCanary.leaked.size} 个没回收"); show() }
        })

        title("内存泄漏 ≠ 内存溢出")
        buttons("一直要内存，直到要不到" to { work {
            val list = ArrayList<ByteArray>()
            try { while (true) list += ByteArray(16 * 1048576) } catch (e: OutOfMemoryError) { val got = list.size; list.clear(); bad("要到第 ${got + 1} 个 16MB 时，OutOfMemoryError") }
            log("这台手机每个 App 最多 ${Runtime.getRuntime().maxMemory() / 1048576} MB")
        } })
        text("泄漏：不用的东西收不回来。溢出：要的太多，给不出了。泄漏一直攒着，最后就会溢出。")
    }
}

/** 迷你 LeakCanary，原理和真的一样，只差最后一步“找出是谁拿着它” */
object MiniCanary {
    class Watched(activity: Activity, val name: String, queue: ReferenceQueue<Activity>) : WeakReference<Activity>(activity, queue)      // 关键 1：弱引用不影响回收；被回收后会自动放进队列
    private val queue = ReferenceQueue<Activity>()
    val leaked = java.util.concurrent.CopyOnWriteArrayList<Watched>()
    var onResult: ((String, Boolean) -> Unit)? = null

    fun watch(activity: Activity, name: String) {                   // 关键 2：页面 onDestroy 时开始盯着。真的 LeakCanary 用 ActivityLifecycleCallbacks，不用自己写
        val item = Watched(activity, name, queue)
        leaked += item
        Thread { Thread.sleep(1200); collect(); onResult?.invoke(name, item in leaked) }.start()
    }

    fun collect() {
        Runtime.getRuntime().gc(); Thread.sleep(150); System.runFinalization(); Runtime.getRuntime().gc(); Thread.sleep(150)      // 关键 3：先催一次回收
        while (true) leaked.remove((queue.poll() ?: break) as Watched)                                                          // 关键 4：队列里有的，说明回收了；剩下的就是泄漏
    }                                                                // 真的 LeakCanary 接着会导出内存快照，找出从 GC Root 到它的最短一条路
}

object Manager { var context: Context? = null }

class LeakActivity : Activity() {
    companion object { var last: Activity? = null; val waiting = ArrayList<() -> Unit>() }
    private val data = ByteArray(8 * 1048576)                        // 带着 8MB
    private val kind by lazy { intent.getStringExtra("kind")!! }

    /** 正确的 Handler：静态的内部类 + 弱引用 */
    private class SafeHandler(page: LeakActivity) : Handler(Looper.getMainLooper()) {
        private val page = WeakReference(page)                       // 关键：不强拿着页面
        fun later() = postDelayed({ page.get()?.use() }, 60_000)
    }
    private var safe: SafeHandler? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        setContentView(label("我带着 8MB 的数据，马上关闭", 18f).apply { gravity = Gravity.CENTER; setBackgroundColor(-1) })
        when (kind) {
            "static" -> last = this                                                                              // 坏
            "single" -> Manager.context = this                                                                   // 坏：应该传 applicationContext
            "handler" -> Handler(Looper.getMainLooper()).let { handler -> val task = Runnable { use() }; handler.postDelayed(task, 60_000); waiting += { handler.removeCallbacks(task) } }     // 坏：消息拿着页面，60 秒后才放手
            "thread" -> Thread { try { Thread.sleep(60_000); use() } catch (_: InterruptedException) {} }.let { it.start(); waiting += { it.interrupt() } }     // 坏：子线程拿着页面
            "listener" -> waiting += Events.listen("nobody") { use() }                                           // 坏：忘了在 onDestroy 里注销
            "good" -> safe = SafeHandler(this).apply { later() }
        }
        window.decorView.postDelayed(::finish, 500)
    }

    private fun use() = data.size

    override fun onDestroy() {
        super.onDestroy()
        safe?.removeCallbacksAndMessages(null)                       // 关键：页面关了，没执行的消息全取消
        MiniCanary.watch(this, kind)
    }
}

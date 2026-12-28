package com.demo.cases

import android.os.AsyncTask
import android.widget.ProgressBar
import android.widget.TextView
import androidx.lifecycle.lifecycleScope
import com.demo.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * A14 AsyncTask
 * 场景：同时下载 4 个文件，每个显示进度。
 */
@Suppress("DEPRECATION")
class A14_AsyncTasks : CasePage() {
    private lateinit var progress: List<ProgressBar>
    private val running = ArrayList<AsyncTask<*, *, *>>()

    inner class Download(private val index: Int, private val startedAt: Long) : AsyncTask<Void, Int, String>() {
        // 主线程
        override fun onPreExecute() { progress[index].progress = 0 }
        // 子线程
        override fun doInBackground(vararg none: Void): String {
            // 关键：cancel 只是打个招呼，要自己检查
            for (i in 1..10) { if (isCancelled) return "取消"; Thread.sleep(60); publishProgress(i * 10) }
            return Thread.currentThread().name
        }
        // 主线程
        override fun onProgressUpdate(vararg value: Int?) { progress[index].progress = value[0]!! }
        override fun onPostExecute(thread: String) = log("文件 ${index + 1} 完成，第 ${now() - startedAt} 毫秒，$thread")
        override fun onCancelled() = bad("文件 ${index + 1} 被取消")
    }

    override fun build() {
        progress = List(4) { add(ProgressBar(context, null, android.R.attr.progressBarStyleHorizontal), 18) }
        // 关键：页面关了要取消，不然它还拿着页面，会泄漏
        onClose { running.forEach { it.cancel(true) } }
        // ① 默认：一个接一个做
        buttons("execute()" to { start("一个接一个做") { it.execute() } },
            // ② 关键：默认是排队的，要一起做得自己指定
            "放进线程池" to { start("4 个一起做") { it.executeOnExecutor(AsyncTask.THREAD_POOL_EXECUTOR) } },
            // ③ 只是打个招呼，doInBackground 里要自己检查
            "全部取消" to { running.forEach { it.cancel(true) } },
            // ④ 现在的写法
            "换成协程" to { coroutine() })
        text("内部是：一个排队用的 SerialExecutor + 一个线程池 + 一个主线程的 Handler。\n缺点：默认排队、容易泄漏、转屏后结果丢掉。Android 11 起已经不推荐，用协程。")
    }

    private fun start(how: String, run: (Download) -> Unit) {
        log("开始：$how")
        val at = now()
        for (i in 0..3) Download(i, at).also { running += it; run(it) }
    }

    /** 同样的事用协程写：页面关了自动取消，不会泄漏 */
    private fun coroutine() {
        log("开始：协程")
        val at = now()
        for (i in 0..3) viewLifecycleOwner.lifecycleScope.launch {
            for (step in 1..10) { withContext(Dispatchers.IO) { delay(60) }; progress[i].progress = step * 10 }
            log("文件 ${i + 1} 完成，第 ${now() - at} 毫秒")
        }
    }
}

package com.demo.cases

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Process
import android.os.SystemClock
import com.demo.*

/**
 * A10 App 的启动流程和优化
 * 场景：点图标后要等一秒多才看到首页，因为 Application 里初始化了一堆东西。
 */
class A10_Startup : CasePage() {
    override val logHeight = 0

    override fun build() {
        val context = requireContext()
        title("这次启动，每一步在第几毫秒")
        val steps = bars()
        fun show() { for ((name, at) in Startup.marks) steps.put(name, at.toDouble(), "$at 毫秒") }
        show()
        main.postDelayed(::show, 1500)                      // 第一帧画得晚一点，过会儿再看一次
        text("从点图标到这里，系统做的事：桌面告诉系统要打开谁 → 系统让 Zygote 复制出一个新进程 → 进程里创建主线程和 Application → 创建 Activity → 测量、布局、画出第一帧。")

        title("四种初始化方式，看到首页要多久")
        val result = bars()
        val saved = context.getSharedPreferences("startup", Context.MODE_PRIVATE)
        for ((key, name) in Startup.modes) saved.getInt(key, 0).let { if (it > 0) result.put(name, it.toDouble(), "$it 毫秒", if (key == "sync") C.red else C.green) }
        buttons(*Startup.modes.map { (key, name) -> "重启：$name" to {
            saved.edit().putString("mode", key).commit()
            val restart = Intent.makeRestartActivityTask(context.packageManager.getLaunchIntentForPackage(context.packageName)!!.component).putExtra("id", "A10").putExtra("measure", true)
            context.startActivity(restart)
            Runtime.getRuntime().exit(0)                    // 杀掉自己，重新冷启动
        } }.toTypedArray())
        text("四个都点一次，就能对比。电脑上也能测：\nadb shell am start -W com.demo.cases/com.demo.MainActivity")
    }
}

object Startup {
    val modes = listOf("none" to "什么都不初始化", "sync" to "主线程初始化 800 毫秒", "async" to "放到子线程", "lazy" to "首页显示后再做")
    val marks = ArrayList<Pair<String, Long>>()
    private var mode = "none"

    fun mark(name: String) {
        val born = if (Build.VERSION.SDK_INT >= 24) Process.getStartElapsedRealtime() else SystemClock.elapsedRealtime()
        if (marks.none { it.first == name }) marks += name to SystemClock.elapsedRealtime() - born     // 从进程创建算起
    }

    private fun work() { val end = SystemClock.elapsedRealtime() + 800; while (SystemClock.elapsedRealtime() < end) { /* 假装在初始化各种 SDK */ } }

    fun initSdk(context: Context) {
        mode = context.getSharedPreferences("startup", Context.MODE_PRIVATE).getString("mode", "none")!!
        when (mode) {
            "sync" -> work()                                // 坏：用户一直看着白屏
            "async" -> Thread { work() }.start()            // 关键：不影响首页的，放到子线程
        }
    }

    fun firstFrame(activity: Activity) {
        if (marks.any { it.first == "第一帧画出来" }) return
        mark("第一帧画出来")
        if (activity.intent.getBooleanExtra("measure", false))                                                 // 只记用按钮重启的，记完就恢复原样
            activity.getSharedPreferences("startup", Context.MODE_PRIVATE).edit().putInt(mode, marks.last().second.toInt()).putString("mode", "none").apply()
        if (mode == "lazy") android.os.Looper.myQueue().addIdleHandler { Thread { work() }.start(); false }    // 关键：等主线程闲下来再做
    }
}

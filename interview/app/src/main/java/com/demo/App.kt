package com.demo

import android.app.Activity
import android.app.Application
import android.content.Context
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import com.demo.cases.HotFix
import com.demo.cases.Startup
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList

/** 案例共用的 Application。记录启动时间（A10）、打热修复补丁（A48）、记录页面的生命周期（A02、A08、A56）。 */
class App : Application() {
    private val name by lazy { if (Build.VERSION.SDK_INT >= 28) getProcessName() else File("/proc/self/cmdline").readText().trim('\u0000') }
    private val onlyRuns get() = name.endsWith(":run")        // 这个进程只用来运行 Java、Kotlin 案例，见 RunService

    override fun attachBaseContext(base: Context) {
        Startup.mark("attachBaseContext")
        super.attachBaseContext(base)
        if (!onlyRuns) HotFix.installIfNeeded(this)        // 一定要赶在有问题的类被加载之前
    }

    override fun onCreate() {
        super.onCreate()
        if (onlyRuns) return
        Startup.mark("Application.onCreate 开始")
        Startup.initSdk(this)
        Startup.mark("Application.onCreate 结束")
        registerActivityLifecycleCallbacks(object : ActivityLifecycleCallbacks {
            private fun tell(activity: Activity, what: String) = Events.send("life", "${activity.javaClass.simpleName}.$what")
            override fun onActivityCreated(activity: Activity, state: Bundle?) { Stack.add(activity); tell(activity, if (state == null) "onCreate" else "onCreate（带着保存的数据）") }
            override fun onActivityStarted(activity: Activity) = tell(activity, "onStart")
            override fun onActivityResumed(activity: Activity) = tell(activity, "onResume")
            override fun onActivityPaused(activity: Activity) = tell(activity, "onPause")
            override fun onActivityStopped(activity: Activity) = tell(activity, "onStop")
            override fun onActivitySaveInstanceState(activity: Activity, state: Bundle) = tell(activity, "onSaveInstanceState")
            override fun onActivityDestroyed(activity: Activity) { Stack.remove(activity); tell(activity, "onDestroy") }
        })
    }
}

/** 最简单的消息通知：服务、页面把发生的事告诉案例页面，好显示在日志里 */
object Events {
    private val listeners = CopyOnWriteArrayList<Pair<String, (String) -> Unit>>()
    fun listen(kind: String, action: (String) -> Unit): () -> Unit {
        val item = kind to action
        listeners += item
        return { listeners -= item }
    }
    fun send(kind: String, text: String) = listeners.forEach { if (it.first == kind) it.second(text) }
}

/** 现在打开着哪些 Activity，在哪个任务栈里 */
object Stack {
    class Item(val activity: Activity, val task: Int, val number: Int)
    val items = ArrayList<Item>()
    private var count = 0
    fun add(activity: Activity) { items += Item(activity, activity.taskId, ++count) }
    fun remove(activity: Activity) { items.removeAll { it.activity === activity } }
    fun number(activity: Activity) = items.firstOrNull { it.activity === activity }?.number ?: 0
    fun text() = items.groupBy { it.task }.entries.joinToString("\n") { (task, list) ->
        "任务栈 $task：" + list.joinToString(" → ") { it.activity.javaClass.simpleName.removeSuffix("Activity") + "#" + it.number }
    }
}

fun now() = SystemClock.uptimeMillis()

package com.demo.cases

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.PowerManager
import android.os.Process
import com.demo.*

/**
 * A58 电量优化
 * 场景：后台想知道“充电完成了没有”。一直问，还是等通知？
 */
class A58_Battery : CasePage() {
    override fun build() {
        val context = requireContext()
        title("1. 一直问（轮询）和等通知")
        val bars = bars()
        buttons("各等 3 秒" to { work {
            fun cpu(work: () -> Int): Pair<Long, Int> { val start = Process.getElapsedCpuTime(); val times = work(); return Process.getElapsedCpuTime() - start to times }
            // ① 错：每 5 毫秒问一次，CPU 一直醒着
            val (a, times) = cpu { var count = 0; val end = now() + 3000; while (now() < end) { context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED)); count++; Thread.sleep(5) }; count }
            // ② 对：睡着等，有事系统会叫醒（关键）
            val (b, _) = cpu { val lock = Object(); synchronized(lock) { lock.wait(3000) }; 0 }
            ui { bars.put("一直问", a.toDouble(), "用了 $a 毫秒 CPU", C.red); bars.put("等通知", b.toDouble(), "用了 $b 毫秒 CPU", C.green) }
            log("一直问：3 秒里醒了 $times 次。CPU 醒着就费电，手机也没法睡觉")
        } })

        title("2. 现在的电量")
        val receiver = object : BroadcastReceiver() { override fun onReceive(context: Context, intent: Intent) { log("系统通知：电量 ${intent.getIntExtra(BatteryManager.EXTRA_LEVEL, 0)}%，${if (intent.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0) "正在充电" else "没有充电"}") } }
        // ③ 登记一次，电量变了系统会通知我
        context.registerReceiver(receiver, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        onClose { context.unregisterReceiver(receiver) }
        val power = context.getSystemService(Context.POWER_SERVICE) as PowerManager
        buttons("系统的省电状态" to { log("省电模式：${power.isPowerSaveMode}，打盹（Doze）：${power.isDeviceIdleMode}，我在白名单里：${power.isIgnoringBatteryOptimizations(context.packageName)}") })

        title("3. 不急的事，攒到一起做")
        onClose(Events.listen("job") { good(it) })
        val jobs = context.getSystemService(Context.JOB_SCHEDULER_SERVICE) as JobScheduler
        buttons("随便什么时候" to { jobs.schedule(JobInfo.Builder(1, ComponentName(context, UploadJob::class.java)).setOverrideDeadline(1000).build()); log("交给系统了，1 秒内做") },
            // ④ 关键：上传日志、备份这类，等充电、连 WiFi 时再做
            "等充电时再做" to { jobs.schedule(JobInfo.Builder(2, ComponentName(context, UploadJob::class.java)).setRequiresCharging(true).build()); log("交给系统了：插上充电器才做") },
            "还有几个在等" to { log("在等的：${jobs.allPendingJobs.map { it.id }}") })
        text("平时用 WorkManager，它里面就是 JobScheduler。\n\n其他费电的：WakeLock 忘了释放（一定要写超时）、定位精度太高、动画停不下来、后台一直联网。\n用 Android Studio 的 Profiler，或者 adb shell dumpsys batterystats 看谁费电。")
    }
}

class UploadJob : JobService() {
    // 在主线程，耗时的要自己开线程
    override fun onStartJob(params: JobParameters): Boolean {
        // 关键：做完要告诉系统，不然它不让手机睡
        Thread { Thread.sleep(200); Events.send("job", "任务 ${params.jobId} 做完了"); jobFinished(params, false) }.start()
        return true
    }
    // 做到一半条件不满足了：返回 true，以后再试
    override fun onStopJob(params: JobParameters) = true
}

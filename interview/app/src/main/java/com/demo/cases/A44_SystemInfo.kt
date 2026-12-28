package com.demo.cases


import android.annotation.SuppressLint
import android.app.ActivityManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.Settings
import android.telephony.TelephonyManager
import com.demo.*
import java.io.File
import java.net.NetworkInterface
import java.util.UUID

/**
 * A44 系统架构、设备唯一 ID、Android 7～10 的变化
 * 场景：升级 targetSdk 之后，以前好好的代码突然崩了。
 */
class A44_SystemInfo : CasePage() {
    @SuppressLint("HardwareIds", "MissingPermission")
    @Suppress("DEPRECATION")
    override fun build() {
        val context = requireContext()
        title("1. 从上到下五层，都在这台手机上找得到")
        val manager = context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        // ① 五层，每一层都从手机里读出来
        text("应用层：我，${context.packageName}\n" +
            "框架层：${manager.javaClass.name}，用 Binder 找系统进程办事\n" +
            "系统库和虚拟机：ART ${System.getProperty("java.vm.version")}，/system/lib64 里有 ${File("/system/lib64").list()?.size ?: "看不到"} 个 so\n" +
            "硬件抽象层：/vendor/lib64/hw ${if (File("/vendor/lib64/hw").exists()) "存在" else "看不到"}，厂商写的驱动接口\n" +
            "Linux 内核：${System.getProperty("os.version")}")
        text("Android ${Build.VERSION.RELEASE}（API ${Build.VERSION.SDK_INT}），CPU ${Build.SUPPORTED_ABIS.first()}，每个 App 最多用 ${manager.memoryClass} MB 内存，写了 largeHeap 是 ${manager.largeMemoryClass} MB。")
        text("虚拟机执行的是 dex，不是 class：${A44_SystemInfo::class.java.classLoader!!.javaClass.simpleName} 从 APK 里的 dex 加载这个类。")

        title("2. 设备唯一 ID：哪些还能拿到")
        buttons("都试一遍" to {
            // Android 10 起，有 READ_PHONE_STATE 权限也拿不到
            // ② 拿不到的：IMEI、序列号
            attempt("IMEI") { (context.getSystemService(Context.TELEPHONY_SERVICE) as TelephonyManager).deviceId }
            attempt("序列号") { if (Build.VERSION.SDK_INT >= 26) Build.getSerial() else Build.SERIAL }
            attempt("MAC 地址") { NetworkInterface.getByName("wlan0")?.hardwareAddress?.joinToString(":") { "%02X".format(it) } ?: throw IllegalStateException("拿到的是空的") }
            // ③ 拿得到：ANDROID_ID，恢复出厂设置才会变
            attempt("ANDROID_ID") { Settings.Secure.getString(context.contentResolver, Settings.Secure.ANDROID_ID).take(6) + "…（同一个签名的 App 才一样，恢复出厂会变）" }
            val saved = context.getSharedPreferences("id", Context.MODE_PRIVATE)
            // ④ 关键：自己生成一个存起来，最简单、最合规，卸载后会变
            val id = saved.getString("uuid", null) ?: UUID.randomUUID().toString().also { saved.edit().putString("uuid", it).apply() }
            good("自己生成的 UUID：${id.take(8)}…")
        })

        title("3. 每个版本的变化，点了就知道")
        buttons("7.0：把 file:// 给别的 App" to {
            // ⑤ Android 7：不能再把真实路径给别的 App
            attempt("分享 file://") { startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(Uri.fromFile(File(context.cacheDir, "a.txt").apply { writeText("a") }), "text/plain")); "打开了" }
            log("改用 FileProvider，把 file:// 换成 content://，再临时授权")
        }, "8.0：不建通知渠道就发通知" to {
            // ⑥ Android 8：没有通知渠道，通知出不来
            context.getSystemService(android.app.NotificationManager::class.java).notify(44, android.app.Notification.Builder(context, "没有这个渠道").setSmallIcon(android.R.drawable.ic_dialog_info).setContentTitle("看得到吗").build())
            bad("不报错，但通知栏里没有。要先 createNotificationChannel")
        }, "9.0：明文 http、反射限制" to { log("看案例 A41 和 A57") },
        "10：往 SD 卡根目录写文件" to {
            // ⑦ Android 10：根目录不能随便写
            attempt("直接写根目录") { File(Environment.getExternalStorageDirectory(), "demo.txt").writeText("a"); "写进去了" }
            // ⑧ 写自己的文件夹：不用权限
            attempt("写自己的文件夹") { File(context.getExternalFilesDir(null), "demo.txt").apply { writeText("a") }.path.substringAfter("/0/") + "，不用权限，卸载会一起删" }
            attempt("用 MediaStore 放进下载") {
                if (Build.VERSION.SDK_INT < 29) throw IllegalStateException("要 Android 10")
                // ⑨ 给用户看的，用 MediaStore
                val uri = context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, ContentValues().apply { put(MediaStore.Downloads.DISPLAY_NAME, "demo.txt") })!!
                context.contentResolver.openOutputStream(uri)!!.use { it.write(97) }
                // 试完就删，不留垃圾
                context.contentResolver.delete(uri, null, null)
                "可以，不用权限（已经删掉了）"
            }
        }, "10：深色模式" to { val dark = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES; log("系统现在是${if (dark) "深色" else "浅色"}。在 res/values-night 里放一份颜色就能适配") },
        "分屏了吗" to { log("7.0 起可以分屏：现在${if (Build.VERSION.SDK_INT >= 24 && requireActivity().isInMultiWindowMode) "是分屏" else "没有分屏"}") })
    }

    private fun attempt(name: String, work: () -> String) = try { good("$name：${work()}") } catch (e: Exception) { bad("$name：${e.javaClass.simpleName} ${e.message?.take(70) ?: ""}") }
}

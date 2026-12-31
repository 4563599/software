package com.demo.cases

import android.content.pm.PackageManager
import android.os.Build
import com.demo.*
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.MessageDigest
import java.util.zip.ZipFile

/**
 * A43 拆开自己的 APK：瘦身、签名、混淆、64k、构建和安装
 * 场景：包太大了，先看看是什么占的地方。
 */
class A43_ApkInside : CasePage() {
    override fun build() {
        val apk = File(requireContext().applicationInfo.sourceDir)
        val info = requireContext().packageManager.getPackageInfo(requireContext().packageName, 0)

        title("1. APK 就是一个 zip，里面有什么")
        val sizes = bars()
        val groups = HashMap<String, Long>(); var methods = 0; val dexes = ArrayList<String>()
        ZipFile(apk).use { zip ->
            for (entry in zip.entries()) {
                val kind = when { entry.name.endsWith(".dex") -> "代码 classes.dex"; entry.name.startsWith("res/") -> "资源 res/"; entry.name == "resources.arsc" -> "资源表 resources.arsc"; entry.name.startsWith("assets/") -> "assets/"; entry.name.startsWith("lib/") -> "so 库 lib/"; else -> "其他" }
                // ① 按种类把大小加起来
                groups[kind] = (groups[kind] ?: 0) + entry.compressedSize
                if (entry.name.matches(Regex("classes\\d*\\.dex"))) {
                    val head = zip.getInputStream(entry).use { input -> ByteArray(112).also { java.io.DataInputStream(input).readFully(it) } }
                    // ② 关键：dex 文件头的第 88 字节，写着有多少个方法
                    val count = ByteBuffer.wrap(head).order(ByteOrder.LITTLE_ENDIAN).getInt(88)
                    methods += count; dexes += "${entry.name} $count"
                }
            }
        }
        for ((kind, size) in groups.entries.sortedByDescending { it.value }) sizes.put(kind, size.toDouble(), "%.0f KB".format(size / 1024.0))
        text("整个包 ${apk.length() / 1024} KB，现在是 ${if (BuildConfig.DEBUG) "debug（没有混淆和瘦身）" else "release（混淆、瘦身过）"}。\n在电脑上运行 gradlew :app:assembleRelease，再装上看一次，就能对比。")

        title("2. 64k 问题")
        text("一个 dex 最多 65536 个方法。这个包一共 $methods 个，分在 ${dexes.size} 个 dex 里：\n${dexes.take(6).joinToString("\n")}${if (dexes.size > 6) "\n…" else ""}\nminSdk 21 以上会自动拆成多个，不用管；21 以下要加 multidex 库。")

        title("3. 混淆：类名还认得出来吗")
        // ③ 混淆以后，工具类的名字变了，写了 keep 的没变
        text("这个类：${javaClass.name}（写了 keep，不变）\n工具类：${Helper::class.java.name}\n它的方法：${Helper::class.java.declaredMethods.joinToString { it.name }}\ndebug 包里能认出 Helper，release 包里变成 a、b 这样的短名字。要反射的、和服务器对应的类，记得写 keep。崩溃日志要用 mapping.txt 还原。")
        Helper.secretPrice(1)

        title("4. 签名")
        // ④ 从包的末尾找出用了哪几种签名
        val found = signBlocks(apk)
        text("找到的签名方式：${found.ifEmpty { listOf("没有") }.joinToString("、")}")
        // ⑤ 证书的指纹，更新时要和旧的一样
        text("证书指纹 SHA-256：${fingerprint().take(32)}…")
        text("v1：每个文件各算一遍，装起来慢，还能往包里偷偷加东西。\nv2（Android 7）：整个包一起算，快，改一个字节都不行。\nv3（Android 9）：可以换密钥。\nv4（Android 11）：边下载边安装用。")

        title("5. 构建和安装")
        text("构建：资源 aapt2 编译 → 生成 R 类 → Kotlin、Java 编译成 class → D8 / R8 变成 dex → 打成 zip → 对齐 → 签名。\n安装：把包放到 data/app → 检查签名 → 解析清单 → 建数据文件夹 → 通知桌面。")
        // ⑥ 装好以后，包放在哪、数据放在哪
        log("包在：$apk")
        log("数据文件夹：${requireContext().dataDir}")
        val time = java.text.SimpleDateFormat("yyyy-MM-dd HH:mm", java.util.Locale.CHINA)
        log("第一次安装：${time.format(info.firstInstallTime)}，最近更新：${time.format(info.lastUpdateTime)}")
        log("系统编译好的代码：${File(apk.parentFile, "oat").let { if (it.exists()) "有 oat 文件夹" else "还没有，先边解释边编译，手机空闲充电时再编译" }}")
    }

    /** 找签名块：在 zip 的目录前面，结尾写着 APK Sig Block 42 */
    private fun signBlocks(apk: File): List<String> {
        val names = ArrayList<String>()
        ZipFile(apk).use { zip -> if (zip.entries().asSequence().any { it.name.startsWith("META-INF/") && it.name.endsWith(".SF") }) names += "v1" }
        RandomAccessFile(apk, "r").use { file ->
            val tail = ByteArray(minOf(65557, file.length().toInt())); file.seek(file.length() - tail.size); file.readFully(tail)
            val buffer = ByteBuffer.wrap(tail).order(ByteOrder.LITTLE_ENDIAN)
            var end = tail.size - 22
            while (end >= 0 && buffer.getInt(end) != 0x06054b50) end--
            // zip 的目录从哪里开始
            val directory = buffer.getInt(end + 16).toLong()
            val foot = ByteArray(24); file.seek(directory - 24); file.readFully(foot)
            if (String(foot, 8, 16) != "APK Sig Block 42") return names
            val size = ByteBuffer.wrap(foot).order(ByteOrder.LITTLE_ENDIAN).getLong(0)
            val block = ByteArray(size.toInt() - 24); file.seek(directory - size); file.readFully(block)
            val pairs = ByteBuffer.wrap(block).order(ByteOrder.LITTLE_ENDIAN)
            while (pairs.remaining() > 12) {
                val length = pairs.getLong(); val id = pairs.getInt()
                when (id) { 0x7109871a -> names += "v2"; 0xf05368c0.toInt() -> names += "v3"; 0x1b93ad61 -> names += "v3.1" }
                pairs.position(pairs.position() + length.toInt() - 4)
            }
        }
        return names
    }

    @Suppress("DEPRECATION")
    private fun fingerprint(): String {
        val manager = requireContext().packageManager; val name = requireContext().packageName
        val signature = if (Build.VERSION.SDK_INT >= 28) manager.getPackageInfo(name, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo!!.apkContentsSigners[0] else manager.getPackageInfo(name, PackageManager.GET_SIGNATURES).signatures!![0]
        return MessageDigest.getInstance("SHA-256").digest(signature.toByteArray()).joinToString("") { "%02X".format(it) }
    }
}

object Helper { fun secretPrice(power: Int) = power * 2 + System.nanoTime() % 2 }

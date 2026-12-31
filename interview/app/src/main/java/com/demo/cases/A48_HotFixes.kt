package com.demo.cases

import android.content.Context
import android.content.Intent
import com.demo.*
import dalvik.system.BaseDexClassLoader
import dalvik.system.DexClassLoader
import dalvik.system.PathClassLoader
import java.io.File

/**
 * A48 热修复、PathClassLoader 与 DexClassLoader
 * 场景：App 发布后发现电费算错了（少除了 60）。不发新版本，下发一个小补丁就修好。
 */
class A48_HotFixes : CasePage() {
    override fun build() {
        val context = requireContext()
        title("1. 看一眼有问题的功能")
        buttons("算一次：120kW 充 30 分钟" to {
            // ① 算一次：有问题的类，结果是错的
            val answer = BuggyPrice().total(120, 30)
            (if (answer.startsWith("60 ")) ::good else ::bad)("得到 $answer（正确的是 60 度）")
        })
        text(if (HotFix.installed) "这次启动已经用上了补丁。" else "现在没有补丁。")

        title("2. 打补丁")
        // ② 把补丁放好，再重启
        buttons("下载补丁，然后重启" to { HotFix.download(context); restart(context) }, "删掉补丁，然后重启" to { HotFix.file(context).delete(); restart(context) })
        text("补丁是 assets/patch.dex，里面只有一个修好的 BuggyPrice（源码在 tools/patch/BuggyPrice.java）。\n类一旦加载过就换不掉，所以要重启，赶在它第一次被用到之前，把补丁放到最前面。")
        text("注意：正式包安装时，系统可能提前编译，把旧代码直接抄进了调用它的地方，只换 dex 就不起作用（用 release 包真的会这样）。Tinker 的办法是换一个新的类加载器，让提前编译的作废。run.bat 装的是 debug 包，没有这个问题。")

        title("3. 原理：找类是按顺序找的")
        buttons("看看顺序" to {
            log("类加载器：${generateSequence(context.classLoader) { it.parent }.joinToString(" → ") { it.javaClass.simpleName }}")
            // ③ 打印现在有哪些 dex，谁排在前面
            HotFix.elements(context.classLoader).forEachIndexed { i, item -> log("    第 ${i + 1} 个：${Regex("[\\w.-]+\\.(dex|apk)").find(item.toString())?.value ?: item}") }
            log("找 BuggyPrice 时，从第 1 个开始，找到就停。补丁排在前面，就用补丁里的")
        })

        title("4. PathClassLoader 和 DexClassLoader")
        buttons("用它们加载同一个补丁" to {
            // 关键：Android 14 起，要加载的 dex 必须是只读的
            val copy = File(context.codeCacheDir, "demo.dex").also { it.delete(); context.assets.open("patch.dex").use { from -> it.outputStream().use { to -> from.copyTo(to) } }; it.setReadOnly() }
            // ④ 两个加载器，加载同一个补丁
            for (loader in listOf(DexClassLoader(copy.path, null, null, ClassLoader.getSystemClassLoader().parent), PathClassLoader(copy.path, ClassLoader.getSystemClassLoader().parent))) {
                val type = loader.loadClass("com.demo.cases.BuggyPrice")
                val answer = type.getMethod("total", Int::class.java, Int::class.java).invoke(type.getDeclaredConstructor().newInstance(), 120, 30)
                log("${loader.javaClass.simpleName} 加载的：$answer，和 App 里的是同一个类吗？${type == BuggyPrice::class.java}")
            }
            log("Android 8 起，两个已经没有区别。以前 DexClassLoader 可以指定优化后的文件放哪")
        })
        text("Tinker 就是这种“换 dex”的办法，要重启；Sophix 能直接换方法，不用重启；美团 Robust 在每个方法前面都插了一句“有没有补丁”。")
    }

    private fun restart(context: Context) {
        context.startActivity(Intent.makeRestartActivityTask(context.packageManager.getLaunchIntentForPackage(context.packageName)!!.component).putExtra("id", "A48"))
        Runtime.getRuntime().exit(0)
    }
}

/** 有问题的类 */
class BuggyPrice { fun total(power: Int, minutes: Int) = "${power * minutes} 度" }

object HotFix {
    var installed = false; private set
    fun file(context: Context) = File(context.codeCacheDir, "patch.dex")
    fun download(context: Context) { file(context).let { it.delete(); context.assets.open("patch.dex").use { from -> it.outputStream().use { to -> from.copyTo(to) } }; it.setReadOnly() } }

    private val pathList = BaseDexClassLoader::class.java.getDeclaredField("pathList").apply { isAccessible = true }
    fun elements(loader: ClassLoader): Array<*> { val list = pathList.get(loader)!!; return list.javaClass.getDeclaredField("dexElements").apply { isAccessible = true }.get(list) as Array<*> }

    fun installIfNeeded(context: Context) {
        val patch = file(context)
        if (!patch.exists()) return
        try {
            val loader = context.classLoader
            // ⑤ 先把补丁变成一个 dex 元素
            val extra = elements(DexClassLoader(patch.path, null, null, loader))
            val old = elements(loader)
            val all = java.lang.reflect.Array.newInstance(old.javaClass.componentType!!, extra.size + old.size)
            // ⑥ 关键：补丁放在最前面
            System.arraycopy(extra, 0, all, 0, extra.size)
            System.arraycopy(old, 0, all, extra.size, old.size)
            val list = pathList.get(loader)!!
            list.javaClass.getDeclaredField("dexElements").apply { isAccessible = true }.set(list, all)
            installed = true
        } catch (e: Exception) { patch.delete() }   // 补丁有问题就删掉，不能让 App 打不开
    }
}

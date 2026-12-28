package com.demo.cases

import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.widget.Button
import com.demo.*

/**
 * A04 Context
 * 场景：都是 Context，有时用 Application 的会崩，有时用 Activity 的会泄漏，怎么选？
 */
class A04_Contexts : CasePage() {
    override fun build() {
        val activity = requireActivity()
        val app: Context = activity.applicationContext

        title("它们是谁")
        text("Activity 的：${activity.javaClass.simpleName}\nApplication 的：${app.javaClass.simpleName}\n里面真正干活的：${generateSequence<Context>(activity) { (it as? android.content.ContextWrapper)?.baseContext }.last().javaClass.simpleName}")

        title("主题不同：同一个 Button，看起来不一样")
        compare("Application 的", Button(app).apply { text = "按钮" }, "Activity 的", Button(activity).apply { text = "按钮" }, 60)

        title("用 Application 的会怎样")
        // ① 用 Application 的弹对话框：崩
        buttons("弹对话框" to { test("用 Application 弹对话框") { AlertDialog.Builder(app).setMessage("你好").show() } },
            // ② 用 Application 的打开页面：崩
            "打开页面" to { test("用 Application 打开页面") { app.startActivity(Intent(app, FilterTargetActivity::class.java)) } },
            // ③ 加上 NEW_TASK 再打开：可以
            "打开页面，加 NEW_TASK" to { test("加了 FLAG_ACTIVITY_NEW_TASK") { app.startActivity(Intent(app, FilterTargetActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) } })
        title("用 Activity 的")
        // ④ 用 Activity 的弹对话框：可以
        buttons("弹对话框 " to { test("用 Activity 弹对话框") { AlertDialog.Builder(activity).setMessage("你好").setPositiveButton("关闭", null).show() } })

        text("怎么选：和界面有关（对话框、创建 View、打开页面）用 Activity；存活时间长的（单例、数据库）用 Application，不然 Activity 关不掉，会泄漏（案例 A36）。")
        log("一共有几个 Context？Activity 数 + Service 数 + 1 个 Application")
    }

    private fun test(name: String, work: () -> Unit) = try { work(); good("$name：可以") } catch (e: Exception) { bad("$name：${e.javaClass.simpleName}\n        ${e.message?.lineSequence()?.first()?.take(90)}") }
}

package com.demo.cases

import android.content.Intent
import android.graphics.PixelFormat
import android.net.Uri
import android.provider.Settings
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.TextView
import com.demo.*

/**
 * A28 Activity、Window、DecorView、WindowManager、悬浮窗
 * 场景：在页面上放一个可以拖的悬浮球。
 */
class A28_Windows : CasePage() {
    override val logHeight = 260
    private var ball: View? = null

    override fun build() {
        val window = requireActivity().window
        val manager = requireActivity().windowManager
        onClose { hide() }

        title("一层套一层")
        // ① 从按钮一直往上找，再倒过来打印
        buttons("从这个按钮往上找爸爸" to {
            clearLog()
            val list = generateSequence<Any>(view) { when (it) { is View -> it.parent; else -> null } }.toList().reversed()
            // 关键：最上面是 ViewRootImpl，它不是 View
            list.forEachIndexed { i, item -> log("${"  ".repeat(i)}${item.javaClass.simpleName}${if (i == 0) "  ← 管测量、布局、画，和系统打交道" else ""}") }
            log("Window 的真正类型：${window.javaClass.simpleName}；DecorView 是它的最外层 View：${window.decorView.javaClass.simpleName}")
        })
        text("Activity 是房子，Window 是窗框，DecorView 是玻璃，setContentView 的内容贴在玻璃上。WindowManager 负责装窗户，ViewRootImpl 负责擦洗（测量、布局、画）。")

        title("自己加一个窗口：悬浮球")
        // ② 挂在这个页面的窗口上：不用权限
        buttons("加一个（不用权限）" to { show(WindowManager.LayoutParams.TYPE_APPLICATION_PANEL, window.decorView.windowToken) },
            // ③ 加到系统上：盖在别的 App 上面，要用户同意
            "加到系统上（要权限）" to {
                if (Settings.canDrawOverlays(context)) { val type = if (android.os.Build.VERSION.SDK_INT >= 26) WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY else @Suppress("DEPRECATION") WindowManager.LayoutParams.TYPE_PHONE; show(type, null); log("按 Home 键回桌面，球还在") }
                else { log("还没有权限，去打开“显示在其他应用上层”"); startActivity(Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:${requireContext().packageName}"))) }
            },
            // ④ 没有权限硬加：直接报错
            "不给权限硬加" to {
                try { manager.addView(TextView(context), WindowManager.LayoutParams(1, 1, 2038, 8, PixelFormat.TRANSLUCENT)); good("加上了（已经有权限）") } catch (e: Exception) { bad("${e.javaClass.simpleName}：${e.message?.take(80)}") }
            // ⑤ 用完要拿掉
            }, "拿掉" to { hide() })
        text("不拿掉就关页面，会报 WindowLeaked。对话框、Toast、输入法，其实都是一个个窗口。")
    }

    private fun show(type: Int, token: android.os.IBinder?) {
        hide()
        val manager = requireActivity().windowManager
        val params = WindowManager.LayoutParams(64.dp, 64.dp, type, WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE, PixelFormat.TRANSLUCENT).apply { gravity = Gravity.TOP or Gravity.START; x = 200.dp; y = 200.dp; this.token = token }
        val view = requireContext().box("拖我", C.orange).apply { background = round(C.orange, 32) }
        var dx = 0f; var dy = 0f
        view.setOnTouchListener { v, event ->
            if (event.actionMasked == 0) { dx = params.x - event.rawX; dy = params.y - event.rawY }
            params.x = (event.rawX + dx).toInt(); params.y = (event.rawY + dy).toInt()
            // 关键：移动的是整个窗口
            manager.updateViewLayout(v, params)
            true
        }
        manager.addView(view, params)
        ball = view
        good("加上了，它是另一个窗口：它的最外层就是自己，${(view as View).rootView === view}")
    }

    private fun hide() { ball?.let { requireActivity().windowManager.removeView(it) }; ball = null }
}

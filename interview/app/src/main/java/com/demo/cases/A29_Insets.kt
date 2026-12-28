package com.demo.cases

import android.view.View
import android.widget.EditText
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.demo.*

/**
 * A29 WindowInsets
 * 场景：Android 15 起，页面默认画到状态栏和导航条下面，按钮被挡住了。
 */
class A29_Insets : CasePage() {
    override fun build() {
        val activity = requireActivity()
        val root = activity.findViewById<View>(R.id.case_content).parent as View
        val controller = WindowCompat.getInsetsController(activity.window, root)
        val bars = bars()

        fun show() {
            // ① 问系统：上下左右各被占了多少
            val insets = ViewCompat.getRootWindowInsets(root) ?: return
            val top = insets.getInsets(WindowInsetsCompat.Type.statusBars()).top; val bottom = insets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom; val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
            bars.put("状态栏", top.toDouble(), "$top 像素"); bars.put("导航条", bottom.toDouble(), "$bottom 像素"); bars.put("键盘", keyboard.toDouble(), "$keyboard 像素", C.orange)
        }
        root.post { show() }

        title("要不要让开")
        // ② 不让开：标题和时间叠在一起
        buttons("不处理（被挡住）" to { root.setPadding(0, 0, 0, 0); bad("看最上面：标题和时间叠在一起了") },
            // 关键：监听写在 CaseActivity 里
            // ③ 让开：再要一次通知，那边会加上 padding
            "让开" to { ViewCompat.requestApplyInsets(root); good("onApplyWindowInsets 里加 padding，就让开了") })

        title("隐藏系统栏：看视频、玩游戏")
        // ④ 隐藏系统栏
        buttons("隐藏" to { controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE; controller.hide(WindowInsetsCompat.Type.systemBars()); main.postDelayed(::show, 400) },
            "显示" to { controller.show(WindowInsetsCompat.Type.systemBars()); main.postDelayed(::show, 400) })

        title("键盘弹出时，输入框跟着上去")
        val input = add(EditText(requireContext()).apply { hint = "点我弹出键盘" })
        var last = 0
        ViewCompat.setOnApplyWindowInsetsListener(input) { _, insets ->
            // ⑤ 关键：键盘有多高，系统会告诉你
            val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
            if (keyboard != last) { last = keyboard; log("键盘高 $keyboard"); view?.translationY = -keyboard * 0.6f; show() }
            insets
        }
        onClose { controller.show(WindowInsetsCompat.Type.systemBars()) }
        text("WindowInsets 就是“四周被系统占了多少”。以前写死状态栏 24dp，遇到刘海屏、手势条就错；现在问它就行。")
    }
}

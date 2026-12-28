package com.demo.cases

import android.graphics.Canvas
import android.graphics.Paint
import android.view.View
import android.widget.TextView
import com.demo.*

/**
 * A13 子线程能不能更新界面、runOnUiThread、postInvalidate
 * 场景：下载完在子线程里直接 setText，结果崩了。
 */
class A13_ThreadUi : CasePage() {
    /** 每画一次就换一个颜色 */
    class Light(context: android.content.Context) : View(context) {
        var draws = 0
        private val paint = Paint()
        override fun onDraw(canvas: Canvas) { paint.color = C.balls[draws++ % C.balls.size]; canvas.drawCircle(width / 2f, height / 2f, height / 2.4f, paint) }
    }

    override fun build() {
        val target = add(requireContext().box("我是一个 TextView", C.blue), 48)
        title("1. 在子线程里改文字")
        // ① 错：在子线程里直接改
        buttons("直接 setText" to {
            Thread {
                try { target.text = "子线程改的 ${now() % 1000}\n再加一行，高度要变"; target.requestLayout(); Thread.sleep(50); good("没有崩（这次没有检查到）") }
                catch (e: Exception) {
                    bad("${e.javaClass.simpleName}\n        ${e.message}")
                    // 出错后，各层都记着“要重新布局”却没人去做，后面的刷新会全部失灵，这里补一次
                    main.post { target.rootView.parent.requestLayout() }
                }
            }.start()
        // ② 对：回到主线程再改，两种写法
        }, "runOnUiThread" to { Thread { activity?.runOnUiThread { target.text = "runOnUiThread 改的"; good("在 ${Thread.currentThread().name} 线程改的") } }.start() },
            "view.post" to { Thread { target.post { target.text = "view.post 改的"; good("在 ${Thread.currentThread().name} 线程改的") } }.start() })
        text("检查的地方在 ViewRootImpl：不是创建它的那个线程，就报错。所以在它创建之前（onCreate 刚开始时），子线程改界面不会报错，但不要依赖这个。")

        title("2. runOnUiThread：已经在主线程，就马上执行")
        // ③ 已经在主线程：runOnUiThread 马上执行，post 要排队
        buttons("比较顺序" to {
            log("1. 前面"); activity?.runOnUiThread { log("2. runOnUiThread 里面") }; log("3. 后面")
            log("---- 换成 post ----")
            log("1. 前面"); main.post { log("2. post 里面（排到最后去了）") }; log("3. 后面")
        })

        title("3. invalidate 和 postInvalidate")
        val light = Light(requireContext())
        add(light, 60)
        // ④ 主线程里要求重画
        buttons("主线程 invalidate" to { light.invalidate(); light.post { log("画了 ${light.draws} 次") } },
            // ⑤ 子线程里要求重画：它会自己转到主线程（关键）
            "子线程 postInvalidate" to { Thread { light.postInvalidate(); Thread.sleep(50); log("画了 ${light.draws} 次") }.start() })
        text("postInvalidate 就是“发个消息到主线程，再 invalidate”。")
    }
}

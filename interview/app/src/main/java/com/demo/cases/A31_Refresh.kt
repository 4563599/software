package com.demo.cases

import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.view.Choreographer
import android.view.View
import android.widget.TextView
import com.demo.*

/**
 * A31 界面是怎么刷新的
 * 场景：一次点击里改了 100 次文字，会画 100 次吗？主线程忙一下，为什么就掉帧？
 */
class A31_Refresh : CasePage() {
    inner class Watch(context: android.content.Context) : TextView(context) {
        var measured = 0; var laid = 0; var drawn = 0
        override fun onMeasure(w: Int, h: Int) { measured++; super.onMeasure(w, h) }
        override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) { laid++; super.onLayout(changed, l, t, r, b) }
        override fun onDraw(canvas: Canvas) { drawn++; super.onDraw(canvas) }
        fun reset() { measured = 0; laid = 0; drawn = 0 }
        override fun toString() = "量 $measured 次，摆 $laid 次，画 $drawn 次"
    }

    /** 每一帧用了多久，画成柱子；超过一帧的时间就是掉帧 */
    class FrameChart(context: android.content.Context) : View(context) {
        val times = ArrayDeque<Float>(); private val paint = Paint()
        override fun onDraw(canvas: Canvas) {
            val step = width / 80f
            times.forEachIndexed { i, ms -> paint.color = if (ms > 34) C.red else C.green; val h = (ms * 1.2f).dp.coerceAtMost(height.toFloat()); canvas.drawRect(i * step, height - h, i * step + step * 0.7f, height.toFloat(), paint) }
        }
    }

    override fun build() {
        val view = add(Watch(requireContext()).apply { text = "0"; gravity = 17; setBackgroundColor(Color.WHITE) }, 40)
        title("改完不会马上画，等下一帧一起画")
        // ① 改 100 次，看画了几次
        buttons("一口气改 100 次文字" to { view.reset(); for (i in 1..100) view.text = "$i"; log("刚改完：$view"); main.postDelayed({ good("过一会：$view") }, 200) },
            // ② 只重画
            "invalidate" to { view.reset(); view.invalidate(); main.postDelayed({ log("invalidate：$view（只重画）") }, 200) },
            // ③ 重新量、重新摆
            "requestLayout" to { view.reset(); view.requestLayout(); main.postDelayed({ log("requestLayout：$view（重新量、摆，需要时再画）") }, 200) })
        text("改界面只是“登记一下”。屏幕每 16.6 毫秒（60Hz）发一次信号 VSYNC，收到信号才统一做：处理触摸 → 动画 → 测量 → 布局 → 画。")

        title("每一帧用了多久（红色就是掉帧）")
        val chart = add(FrameChart(requireContext()).apply { background = round(Color.WHITE) }, 80)
        var last = 0L; var busy = false; var closed = false
        val callback = object : Choreographer.FrameCallback {
            // 关键：每次 VSYNC 都会来，两次之间的间隔就是一帧的时间
            override fun doFrame(time: Long) {
                // 画满 80 帧就停下
                if (closed || chart.times.size >= 80) return
                if (last > 0) { chart.times.addLast((time - last) / 1e6f); chart.invalidate() }
                last = time
                // ④ 错：主线程干活太久，错过了几次信号
                if (busy && chart.times.size in 30..40) Thread.sleep(60)
                Choreographer.getInstance().postFrameCallback(this)
            }
        }
        var turn = 0
        fun record(name: String, slow: Boolean) {
            chart.times.clear(); last = 0; busy = slow
            Choreographer.getInstance().removeFrameCallback(callback); Choreographer.getInstance().postFrameCallback(callback)
            val mine = ++turn
            main.postDelayed({ if (mine == turn) log("$name：80 帧里，超过两帧时间的有 ${chart.times.count { it > 34 }} 帧") }, 2600)
        }
        onClose { closed = true }
        main.postDelayed({ record("平时", false) }, 1000)
        // ⑤ 两种情况各录 80 帧
        buttons("录 80 帧" to { record("平时", false) }, "录 80 帧，中间 10 帧让主线程多忙 60 毫秒" to { record("主线程忙", true) })
        text("还有两个帮手：同步屏障让画界面插队（案例 A15）；双缓冲、三缓冲让屏幕不会显示画了一半的画面。")
    }
}

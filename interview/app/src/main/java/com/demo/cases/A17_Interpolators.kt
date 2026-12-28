package com.demo.cases

import android.animation.TypeEvaluator
import android.animation.ValueAnimator
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PointF
import android.view.View
import android.view.animation.*
import com.demo.*

/**
 * A17 插值器和估值器
 * 场景：同样 1.5 秒走完同样的路，为什么有的先快后慢，有的会弹一下？
 * 插值器决定“时间过了一半，算走了多少”；估值器决定“走了这么多，数值是几”。
 */
class A17_Interpolators : CasePage() {
    override val logHeight = 110
    private val curves = listOf(
        "Linear 匀速" to LinearInterpolator(), "Accelerate 越来越快" to AccelerateInterpolator(), "Decelerate 越来越慢" to DecelerateInterpolator(),
        "AccelerateDecelerate 两头慢" to AccelerateDecelerateInterpolator(), "Overshoot 冲过头" to OvershootInterpolator(), "Bounce 弹跳" to BounceInterpolator(),
        // 关键：输入 0~1 的时间，输出 0~1 的进度
        "自己写的 分 4 步走" to Interpolator { time -> Math.floor(time * 4.0).toFloat() / 4 })

    /** 小球按各自的曲线跑 */
    inner class Race(context: android.content.Context) : View(context) {
        var time = 0f
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 11f.dp }
        override fun onDraw(canvas: Canvas) {
            curves.forEachIndexed { i, (name, curve) ->
                val y = (i * 34 + 24).dp.toFloat()
                paint.color = C.soft; canvas.drawText(name, 0f, y - 10f.dp, paint)
                paint.color = C.line; canvas.drawRect(0f, y, width.toFloat(), y + 1f.dp, paint)
                paint.color = C.balls[i % C.balls.size]
                // ① 插值器在这里起作用：时间 → 走了多少
                canvas.drawCircle(10f.dp + (width - 40f.dp) * curve.getInterpolation(time), y, 7f.dp, paint)
            }
        }
    }

    /** 估值器：起点、终点都是点，中间走一条抛物线 */
    class Throw : TypeEvaluator<PointF> {
        // 关键：percent 是插值器给的结果
        override fun evaluate(percent: Float, from: PointF, to: PointF): PointF {
            val x = from.x + (to.x - from.x) * percent
            val up = 4 * 90f.dp * percent * (1 - percent)
            return PointF(x, from.y + (to.y - from.y) * percent - up)
        }
    }

    override fun build() {
        val race = Race(requireContext())
        add(race, 250)
        buttons("一起出发" to {
            // ② 点“一起出发”：时间从 0 走到 1
            ValueAnimator.ofFloat(0f, 1f).apply {
                duration = 1500; interpolator = LinearInterpolator()
                addUpdateListener { race.time = it.animatedValue as Float; race.invalidate() }
                start()
            }
            log("时间过了一半时，各走了：" + curves.joinToString("，") { (name, curve) -> name.substringBefore(' ') + " %.0f%%".format(curve.getInterpolation(0.5f) * 100) })
        })

        title("估值器：把东西扔进购物车")
        val ball = requireContext().box("", C.orange)
        val box = android.widget.FrameLayout(requireContext()).apply { addView(ball, android.widget.FrameLayout.LayoutParams(24.dp, 24.dp)) }
        add(box, 130)
        ball.translationY = 100f.dp
        // ③ 两种估值器：走抛物线、走直线
        buttons("走抛物线" to { fly(ball, box.width, Throw()) }, "走直线" to { fly(ball, box.width) { percent, a, b -> PointF(a.x + (b.x - a.x) * percent, a.y + (b.y - a.y) * percent) } })
    }

    // ④ 把估值器交给动画，每一帧给出一个点
    private fun fly(ball: View, width: Int, how: TypeEvaluator<PointF>) = ValueAnimator.ofObject(how, PointF(0f, 100f.dp), PointF(width - 24f.dp, 100f.dp)).apply {
        duration = 700
        addUpdateListener { val at = it.animatedValue as PointF; ball.translationX = at.x; ball.translationY = at.y }
    }.start()
}

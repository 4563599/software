package com.demo.cases

import android.graphics.Color
import android.view.View
import android.widget.FrameLayout
import android.widget.Scroller
import android.view.ViewGroup
import com.demo.*

/**
 * A18 让 View 移动的几种办法
 * 场景：悬浮球要能移动。每种办法移完之后，看 left 和 x 各变了没有，再点它还灵不灵。
 */
class A18_MoveView : CasePage() {
    /** 用 Scroller 平滑滚动：它只负责算数，真正滚的是自己 */
    class SmoothBox(context: android.content.Context) : FrameLayout(context) {
        private val scroller = Scroller(context)
        fun smoothTo(x: Int) { scroller.startScroll(scrollX, 0, x - scrollX, 0, 600); invalidate() }
        // 每次重画都会来问一次
        override fun computeScroll() {
            // 关键：滚一点，再要求重画，直到算完
            if (scroller.computeScrollOffset()) { scrollTo(scroller.currX, 0); postInvalidate() }
        }
    }

    override fun build() {
        val context = requireContext()
        val area = SmoothBox(context).apply { background = round(Color.WHITE) }
        val ball = context.box("点我", C.blue)
        area.addView(ball, FrameLayout.LayoutParams(70.dp, 44.dp))
        ball.setOnClickListener { good("点到了") }
        area.setOnClickListener { bad("点到空白处") }
        add(area, 110)

        fun report(name: String) = ball.post { log("$name\n        left=${ball.left} x=${ball.x.toInt()} translationX=${ball.translationX.toInt()} 父布局 scrollX=${area.scrollX}") }
        fun reset() { ball.translationX = 0f; area.scrollTo(0, 0); ball.layoutParams = FrameLayout.LayoutParams(70.dp, 44.dp) }
        val step = 80.dp

        // ① 自己移动：x 变，left 不变
        buttons("translationX" to { reset(); ball.translationX = step.toFloat(); report("translationX：left 不变，x 变，点击跟着走。最常用") },
            // ② 直接改位置：下次重新布局就没了
            "layout()" to { reset(); ball.post { ball.layout(step, 0, step + ball.width, ball.height); report("layout()：left 变了，但下次重新布局就被打回原形") } },
            // ③ 先点 ②，再点它：球跳回原处
            "请求重新布局" to { ball.requestLayout(); report("requestLayout 之后") },
            // ④ 改边距：旁边的也会跟着让开
            "改 LayoutParams" to { reset(); (ball.layoutParams as ViewGroup.MarginLayoutParams).leftMargin = step; ball.requestLayout(); report("改 margin：会重新测量布局，兄弟也会动") },
            "offsetLeftAndRight" to { reset(); ball.post { ball.offsetLeftAndRight(step); report("offsetLeftAndRight：和 layout() 差不多") } },
            // ⑤ 移动的是里面的内容，方向是反的
            "scrollTo" to { reset(); area.scrollTo(-step, 0); report("父布局 scrollTo：移动的是里面的内容，方向是反的，所以写负数") },
            // ⑥ 平滑滚：走上面的 smoothTo 和 computeScroll
            "Scroller 平滑滚" to { reset(); area.smoothTo(-step); main.postDelayed({ report("Scroller：就是一点点 scrollTo") }, 800) },
            // ⑦ 最简短的动画写法
            "animate()" to { reset(); ball.animate().translationX(step.toFloat()).setDuration(600).withEndAction { report("animate()：就是一点点改 translationX") } })
        text("移完都可以去点它一下，都能点到。只有补间动画点不到（案例 A16）。")
    }
}

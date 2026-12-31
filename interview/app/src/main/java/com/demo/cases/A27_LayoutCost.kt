package com.demo.cases

import android.graphics.Color
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.RelativeLayout
import androidx.constraintlayout.widget.ConstraintLayout
import androidx.constraintlayout.widget.ConstraintLayout.LayoutParams.PARENT_ID
import com.demo.*

/**
 * A27 布局怎么写更快
 * 场景：同一张卡片，嵌套三层 LinearLayout 和一层 ConstraintLayout，每个子 View 被量了几次？
 */
class A27_LayoutCost : CasePage() {
    private var measures = 0
    /** 一段文字，数自己被量了几次 */
    inner class Leaf(context: android.content.Context) : android.widget.TextView(context) {
        override fun onMeasure(widthSpec: Int, heightSpec: Int) { measures++; super.onMeasure(widthSpec, heightSpec) }
    }
    private fun leaf(color: Int) = Leaf(requireContext()).apply { setBackgroundColor(color); text = "120kW 快充" }

    private fun linear(depth: Int, weight: Boolean): View = if (depth == 0) leaf(C.blue) else LinearLayout(context).apply {
        orientation = if (depth % 2 == 0) LinearLayout.VERTICAL else LinearLayout.HORIZONTAL
        // 关键：宽或高写 wrap_content 又带 weight，会先量一遍，再按比例量一遍；每嵌一层就乘 2
        repeat(2) { addView(linear(depth - 1, weight), if (weight) LinearLayout.LayoutParams(WRAP, WRAP, 1f) else LinearLayout.LayoutParams(WRAP, WRAP)) }
    }

    private fun relative() = RelativeLayout(context).apply {
        repeat(8) { i -> addView(leaf(C.orange).apply { id = 500 + i }, RelativeLayout.LayoutParams(WRAP, WRAP).apply { if (i % 4 > 0) addRule(RelativeLayout.RIGHT_OF, 499 + i); if (i >= 4) addRule(RelativeLayout.BELOW, 500) }) }
    }

    private fun constraint() = ConstraintLayout(requireContext()).apply {
        repeat(8) { i -> addView(leaf(C.green).apply { id = 600 + i }, ConstraintLayout.LayoutParams(40.dp, 16.dp).apply {
            width = WRAP; height = WRAP
            if (i % 4 == 0) leftToLeft = PARENT_ID else leftToRight = 599 + i
            if (i < 4) topToTop = PARENT_ID else topToBottom = 600
        }) }
    }

    override fun build() {
        val bars = bars()
        val cost = bars()
        buttons("量一次，数次数" to {
            val exact = View.MeasureSpec.makeMeasureSpec(360.dp, View.MeasureSpec.EXACTLY); val most = View.MeasureSpec.makeMeasureSpec(600.dp, View.MeasureSpec.AT_MOST)
            // ① 五种写法，8 个 View 都一样
            for ((name, make, color) in listOf(Triple("嵌套 3 层，用 weight", { linear(3, true) }, C.red), Triple("嵌套 3 层，不用 weight", { linear(3, false) }, C.blue), Triple("RelativeLayout 一层", { relative() }, C.orange), Triple("ConstraintLayout 一层", { constraint() }, C.green))) {
                val view = make()
                measures = 0
                view.measure(exact, most)
                bars.put(name, measures / 8.0, "8 个 View，共量 $measures 次", color)
                // 预热
                repeat(200) { force(view); view.measure(exact, most) }
                // ② 量一量用了多久
                val start = System.nanoTime()
                repeat(500) { force(view); view.measure(exact, most) }
                val us = (System.nanoTime() - start) / 500 / 1000.0
                cost.put(name, us, "%.0f 微秒".format(us), color)
            }
            log("上面是次数，下面是用时。weight 每嵌一层，次数翻倍")
            log("ConstraintLayout 一层就能排好，次数少；但它自己计算要花时间，简单的一行一列，LinearLayout、FrameLayout 更快")
        })

        title("ViewStub：用到时才创建")
        val holder = FrameLayout(requireContext())
        // ③ ViewStub：先占个位置，还没有创建
        val stub = android.view.ViewStub(context, R.layout.a26_card)
        holder.addView(stub, FrameLayout.LayoutParams(WRAP, WRAP))
        add(holder)
        // ④ 用到时才创建
        buttons("显示错误提示" to {
            if (stub.parent == null) bad("已经展开过了，只能用一次") else { log("展开前：${holder.getChildAt(0).javaClass.simpleName}，不占地方也不画"); stub.inflate(); log("展开后：换成了 ${holder.getChildAt(0).javaClass.simpleName}") }
        })

        title("过度绘制：同一块地方画了好几遍")
        fun layers(count: Int): View { var view: View = requireContext().label("$count 层背景", 13f).apply { setBackgroundColor(Color.WHITE); setPadding(10.dp, 14.dp, 0, 14.dp) }; repeat(count - 1) { view = FrameLayout(requireContext()).apply { setBackgroundColor(Color.WHITE); addView(view) } }; return view }
        // ⑤ 同一块地方画 5 遍和 1 遍
        compare("5 层白背景", layers(5), "1 层", layers(1), 50)
        text("看起来一样，但左边每个点画了 5 遍。打开 开发者选项 → 调试 GPU 过度绘制，左边会变红，右边是蓝色。")
    }

    private fun force(view: View) { view.forceLayout(); if (view is ViewGroup) for (i in 0 until view.childCount) force(view.getChildAt(i)) }
}
